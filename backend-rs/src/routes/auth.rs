use axum::{
    extract::State,
    http::{header::AUTHORIZATION, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use chrono::{DateTime, Duration as ChronoDuration, NaiveDateTime, Utc};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{FromRow, PgPool};
use time::Duration;

use crate::{
    error::{AppError, MessageResponse},
    security::{auth::hash_token_sha256, password, totp},
    AppState,
};

const MAX_FAILED_ATTEMPTS: i32 = 5;
const LOCKOUT_MINUTES: i64 = 15;
const CAPTCHA_ERROR_MSG: &str = "Error: Verificación de seguridad (Captcha) fallida.";

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
    #[serde(default)]
    pub captcha_token: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TwoFactorVerifyRequest {
    #[serde(default)]
    pub username: Option<String>,
    pub code: String,
    #[serde(rename = "type", default)]
    pub verify_type: Option<String>,
    #[serde(default)]
    pub mfa_token: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JwtResponse {
    pub token: Option<String>,
    #[serde(rename = "type")]
    pub token_type: &'static str,
    pub id: Option<i32>,
    pub username: Option<String>,
    pub roles: Option<Vec<String>>,
    pub requires_two_factor: bool,
    pub has_passkeys: bool,
    pub requires_passkey: bool,
    pub mfa_token: Option<String>,
}

#[derive(Debug, FromRow)]
pub(crate) struct UserAuthRow {
    pub(crate) id: i32,
    pub(crate) username: String,
    pub(crate) password: String,
    pub(crate) is_approved: Option<bool>,
    pub(crate) failed_login_attempts: Option<i32>,
    pub(crate) account_locked_until: Option<NaiveDateTime>,
    pub(crate) two_factor_enabled: Option<bool>,
    pub(crate) two_factor_secret: Option<String>,
    pub(crate) authority: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignupRequest {
    pub username: String,
    pub email: String,
    pub password: String,
    pub personal_code: String,
    pub first_name: String,
    pub last_name: String,
    #[serde(default)]
    pub captcha_token: String,
    pub company_id: Option<i32>,
    pub locator: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForgotPasswordRequest {
    pub email: String,
    #[serde(default)]
    pub captcha_token: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResetPasswordRequest {
    pub token: String,
    pub new_password: String,
    pub confirm_password: String,
}

#[derive(Debug, FromRow)]
struct ForgotUserRow {
    id: i32,
    username: String,
    email: String,
    first_name: Option<String>,
    is_approved: Option<bool>,
}

#[derive(Debug, FromRow)]
struct ResetTokenRow {
    id: i32,
    user_id: i32,
    username: String,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/auth/signin", post(signin))
        .route("/api/v1/auth/signup", post(signup))
        .route("/api/v1/auth/logout", post(logout))
        .route("/api/v1/auth/verify-2fa", post(verify_2fa))
        .route("/api/v1/auth/validate", get(validate_token))
        .route("/api/v1/auth/captcha-config", get(captcha_config))
        .route("/api/v1/auth/forgot-password", post(forgot_password))
        .route("/api/v1/auth/reset-password", post(reset_password))
}

async fn signin(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
    Json(payload): Json<LoginRequest>,
) -> Result<Response, AppError> {
    if payload.username.trim().is_empty() || payload.password.trim().is_empty() {
        return Err(AppError::BadRequest(
            "Error: Usuario y contraseña obligatorios.".to_string(),
        ));
    }

    if !state.captcha.validate(&payload.captcha_token).await {
        return Err(AppError::BadRequest(CAPTCHA_ERROR_MSG.to_string()));
    }

    let user = find_user_for_auth(&state.pool, payload.username.trim()).await?;
    let Some(user) = user else {
        let ip = extract_client_ip(&headers);
        let _ = state
            .audit
            .record(
                &state.pool,
                &state.ws,
                "LOGIN_FAILED",
                payload.username.trim(),
                Some("Usuario no encontrado"),
                Some(&ip),
            )
            .await;
        return Err(AppError::BadRequest("Bad Credentials!".to_string()));
    };

    if user.is_approved == Some(false) {
        return Err(AppError::Forbidden(
            "Tu cuenta está pendiente de aprobación por un administrador.".to_string(),
        ));
    }

    check_or_clear_lockout(&state.pool, &user).await?;

    if !password::verify_password(&payload.password, &user.password) {
        record_failed_attempt(&state.pool, user.id, user.failed_login_attempts).await?;
        let ip = extract_client_ip(&headers);
        let _ = state
            .audit
            .record(
                &state.pool,
                &state.ws,
                "LOGIN_FAILED",
                &user.username,
                Some("Contraseña incorrecta"),
                Some(&ip),
            )
            .await;
        return Err(AppError::BadRequest("Bad Credentials!".to_string()));
    }

    let has_passkeys = has_user_passkeys(&state.pool, user.id).await?;
    let has_2fa = user.two_factor_enabled.unwrap_or(false);

    if has_passkeys || has_2fa {
        let mfa_token = state
            .jwt
            .generate_mfa_challenge_token(&user.username)
            .map_err(|e| AppError::Internal(e.into()))?;

        return Ok((
            StatusCode::OK,
            Json(JwtResponse {
                token: None,
                token_type: "Bearer",
                id: None,
                username: Some(user.username),
                roles: None,
                requires_two_factor: has_2fa,
                has_passkeys,
                requires_passkey: has_passkeys,
                mfa_token: Some(mfa_token),
            }),
        )
            .into_response());
    }

    complete_login_response(&state, &headers, jar, &user, has_passkeys).await
}

async fn verify_2fa(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
    Json(payload): Json<TwoFactorVerifyRequest>,
) -> Result<Response, AppError> {
    let trimmed_code = payload.code.trim();
    if trimmed_code.len() < 6 || trimmed_code.len() > 16 {
        return Err(AppError::BadRequest(
            "Error: Formato de código 2FA inválido.".to_string(),
        ));
    }

    let mfa_token = payload
        .mfa_token
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            AppError::Unauthorized(
                "Error: Sesión de verificación 2FA no válida o expirada.".to_string(),
            )
        })?;

    let mfa_claims = state
        .jwt
        .validate_mfa_challenge_token(mfa_token)
        .map_err(|_| {
            AppError::Unauthorized(
                "Error: Sesión de verificación 2FA no válida o expirada.".to_string(),
            )
        })?;

    if let Some(req_user) = payload
        .username
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if !req_user.eq_ignore_ascii_case(&mfa_claims.sub) {
            return Err(AppError::Unauthorized(
                "Error: Sesión de verificación 2FA no válida.".to_string(),
            ));
        }
    }

    let Some(user) = find_user_for_auth(&state.pool, &mfa_claims.sub).await? else {
        return Err(AppError::Unauthorized(
            "Error: Credenciales de autenticación no válidas.".to_string(),
        ));
    };

    check_or_clear_lockout(&state.pool, &user).await?;

    let totp_valid = match user.two_factor_secret.as_deref() {
        Some(encrypted_secret) if !encrypted_secret.is_empty() => totp::verify_encrypted_totp(
            encrypted_secret,
            &state.config.encryption_secret,
            trimmed_code,
        ),
        _ => false,
    };

    let backup_valid = if totp_valid {
        false
    } else {
        verify_and_consume_backup_code(&state.pool, user.id, trimmed_code).await?
    };

    if !totp_valid && !backup_valid {
        record_failed_attempt(&state.pool, user.id, user.failed_login_attempts).await?;
        return Err(AppError::Unauthorized(
            "Error: Código 2FA inválido o expirado.".to_string(),
        ));
    }

    // Consume single-use MFA token after successful second-factor verification to prevent replay.
    state
        .jwt
        .consume_mfa_challenge_token(mfa_token)
        .map_err(|_| {
            AppError::Unauthorized(
                "Error: Sesión de verificación 2FA no válida o expirada.".to_string(),
            )
        })?;

    let has_passkeys = has_user_passkeys(&state.pool, user.id).await?;
    complete_login_response(&state, &headers, jar, &user, has_passkeys).await
}

async fn logout(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
) -> Result<(CookieJar, Json<MessageResponse>), AppError> {
    let token = extract_raw_token(&headers, &jar)
        .ok_or_else(|| AppError::BadRequest("Error: No JWT token found in request.".to_string()))?;

    let expires_at_ts = state
        .jwt
        .decode_unvalidated_exp(&token)
        .unwrap_or_else(|| Utc::now().timestamp() + (state.config.jwt_expiration_ms / 1000));
    let expires_at = DateTime::from_timestamp(expires_at_ts, 0)
        .unwrap_or_else(Utc::now)
        .naive_utc();

    let actor_name = state
        .jwt
        .validate_access_token(&token)
        .map(|c| c.sub)
        .unwrap_or_else(|_| "unknown".to_string());
    let logout_ip = extract_client_ip(&headers);

    sqlx::query(
        "INSERT INTO jwt_blacklisted_tokens (token, expires_at) VALUES ($1, $2) ON CONFLICT (token) DO NOTHING",
    )
    .bind(&token)
    .bind(expires_at)
    .execute(&state.pool)
    .await?;

    let token_hash = hash_token_sha256(&token);

    sqlx::query("UPDATE user_sessions SET is_active = FALSE WHERE token_hash = $1")
        .bind(&token_hash)
        .execute(&state.pool)
        .await?;

    let secure = is_request_secure(state.config.jwt_cookie_secure, &headers);
    let _ = state
        .audit
        .record(
            &state.pool,
            &state.ws,
            "LOGOUT",
            &actor_name,
            Some("User logged out"),
            Some(&logout_ip),
        )
        .await;
    let clear_cookie = Cookie::build(("jwt", ""))
        .path("/")
        .max_age(Duration::seconds(0))
        .http_only(true)
        .same_site(SameSite::Lax)
        .secure(secure)
        .build();

    Ok((
        jar.add(clear_cookie),
        Json(MessageResponse {
            message: "Log out successful!".to_string(),
        }),
    ))
}

async fn validate_token(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
) -> Json<bool> {
    let Some(token) = extract_raw_token(&headers, &jar) else {
        return Json(false);
    };
    let is_valid = crate::security::auth::authenticate_token(&state, &token)
        .await
        .is_ok();
    Json(is_valid)
}

async fn captcha_config(State(state): State<AppState>) -> Json<serde_json::Value> {
    Json(json!({ "siteKey": state.config.captcha_site_key }))
}

async fn signup(
    State(state): State<AppState>,
    Json(req): Json<SignupRequest>,
) -> Result<Json<MessageResponse>, AppError> {
    if !state.captcha.validate(&req.captcha_token).await {
        return Err(AppError::BadRequest(CAPTCHA_ERROR_MSG.to_string()));
    }

    let username = req.username.trim();
    let email = req.email.trim();
    let personal_code = req.personal_code.trim();
    let first_name = req.first_name.trim();
    let last_name = req.last_name.trim();

    if username.len() < 3 || username.len() > 50 {
        return Err(AppError::BadRequest(
            "El nombre de usuario debe tener entre 3 y 50 caracteres.".to_string(),
        ));
    }
    if email.is_empty() || email.len() > 255 || !email.contains('@') {
        return Err(AppError::BadRequest(
            "El correo electrónico no es válido.".to_string(),
        ));
    }
    if req.password.len() < 12 || req.password.len() > 100 {
        return Err(AppError::BadRequest(
            "La contraseña debe tener al menos 12 caracteres.".to_string(),
        ));
    }
    if personal_code.len() != 4 {
        return Err(AppError::BadRequest(
            "El código personal debe tener exactamente 4 dígitos.".to_string(),
        ));
    }
    if first_name.is_empty()
        || first_name.len() > 100
        || last_name.is_empty()
        || last_name.len() > 100
    {
        return Err(AppError::BadRequest(
            "El nombre y los apellidos son obligatorios.".to_string(),
        ));
    }

    let username_taken =
        sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT 1 FROM appusers WHERE username = $1)")
            .bind(username)
            .fetch_one(&state.pool)
            .await?;
    if username_taken {
        return Err(AppError::BadRequest(
            "El nombre de usuario ya se encuentra registrado.".to_string(),
        ));
    }

    let email_taken =
        sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT 1 FROM appusers WHERE email = $1)")
            .bind(email)
            .fetch_one(&state.pool)
            .await?;
    if email_taken {
        return Err(AppError::BadRequest(
            "El correo electrónico ya se encuentra registrado.".to_string(),
        ));
    }

    let code_taken = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM appusers WHERE personal_code = $1)",
    )
    .bind(personal_code)
    .fetch_one(&state.pool)
    .await?;
    if code_taken {
        return Err(AppError::BadRequest(
            "El código personal de 4 dígitos ya se encuentra asignado a otro usuario.".to_string(),
        ));
    }

    if state.hibp.is_password_pwned(&req.password).await {
        return Err(AppError::BadRequest(
            "La contraseña seleccionada ha aparecido en filtraciones de datos públicas conocidas (HaveIBeenPwned). Por favor, elige una contraseña más segura.".to_string(),
        ));
    }

    let emp_auth_id =
        sqlx::query_scalar::<_, i32>("SELECT id FROM authorities WHERE authority = 'EMPLOYEE'")
            .fetch_one(&state.pool)
            .await?;

    let valid_company_id = match req.company_id {
        Some(cid) => {
            let exists = sqlx::query_scalar::<_, bool>(
                "SELECT EXISTS(SELECT 1 FROM companies WHERE id = $1)",
            )
            .bind(cid)
            .fetch_one(&state.pool)
            .await?;
            exists.then_some(cid)
        }
        None => None,
    };

    let clean_locator = req
        .locator
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_uppercase);

    let pw_hash =
        password::hash_password(&req.password).map_err(|e| AppError::Internal(e.into()))?;

    sqlx::query(
        r"
        INSERT INTO appusers
            (username, email, password, authority, personal_code, first_name, last_name,
             locator, company_id, is_approved, is_working, failed_login_attempts)
        VALUES
            ($1, $2, $3, $4, $5, $6, $7, $8, $9, FALSE, FALSE, 0)
        ",
    )
    .bind(username)
    .bind(email)
    .bind(&pw_hash)
    .bind(emp_auth_id)
    .bind(personal_code)
    .bind(first_name)
    .bind(last_name)
    .bind(clean_locator)
    .bind(valid_company_id)
    .execute(&state.pool)
    .await?;

    state.ws.publish_text("/topic/users", "update");
    let _ = state
        .audit
        .record(
            &state.pool,
            &state.ws,
            "USER_SIGNUP",
            username,
            Some("New user registration pending admin approval"),
            None,
        )
        .await;

    Ok(Json(MessageResponse {
        message: "Solicitud de registro enviada con éxito. El administrador activará tu cuenta."
            .to_string(),
    }))
}

async fn forgot_password(
    State(state): State<AppState>,
    Json(req): Json<ForgotPasswordRequest>,
) -> Result<Json<MessageResponse>, AppError> {
    if !state.captcha.validate(&req.captcha_token).await {
        return Err(AppError::BadRequest(CAPTCHA_ERROR_MSG.to_string()));
    }

    let lookup = req.email.trim();
    if !lookup.is_empty() {
        let user_opt = sqlx::query_as::<_, ForgotUserRow>(
            r"
            SELECT id, username, email, first_name, is_approved
            FROM appusers
            WHERE LOWER(username) = LOWER($1) OR LOWER(email) = LOWER($1)
            LIMIT 1
            ",
        )
        .bind(lookup)
        .fetch_optional(&state.pool)
        .await?;

        if let Some(target) = user_opt {
            let approved = target.is_approved.unwrap_or(false);
            if approved && !target.username.starts_with("GDPR_DEL_") {
                let mut raw_bytes = [0u8; 48];
                rand::rng().fill_bytes(&mut raw_bytes);
                let token = URL_SAFE_NO_PAD.encode(raw_bytes);

                let mut tx = state.pool.begin().await?;
                sqlx::query("DELETE FROM password_reset_tokens WHERE user_id = $1")
                    .bind(target.id)
                    .execute(&mut *tx)
                    .await?;
                sqlx::query(
                    "INSERT INTO password_reset_tokens (user_id, token, expiry_date) VALUES ($1, $2, NOW() + INTERVAL '15 minutes')",
                )
                .bind(target.id)
                .bind(&token)
                .execute(&mut *tx)
                .await?;
                tx.commit().await?;

                let base = state.config.frontend_url.trim_end_matches('/');
                let reset_link = format!("{base}/reset-password?token={token}");
                let mail = state.mail.clone();
                let to_email = target.email;
                let fname = target.first_name.unwrap_or_else(|| target.username.clone());
                tokio::spawn(async move {
                    mail.send_password_reset(&to_email, &fname, &reset_link)
                        .await;
                });
            }
        }
    }

    let _ = state
        .audit
        .record(
            &state.pool,
            &state.ws,
            "FORGOT_PASSWORD_REQUEST",
            "anonymous",
            Some("Password reset requested"),
            None,
        )
        .await;

    Ok(Json(MessageResponse {
        message: "Si el usuario o correo está registrado en el sistema, recibirás un enlace de recuperación.".to_string(),
    }))
}

async fn reset_password(
    State(state): State<AppState>,
    Json(req): Json<ResetPasswordRequest>,
) -> Result<Json<MessageResponse>, AppError> {
    let raw_token = req.token.trim();
    if raw_token.is_empty() {
        return Err(AppError::BadRequest(
            "El enlace es inválido o ha expirado.".to_string(),
        ));
    }

    let token_row = sqlx::query_as::<_, ResetTokenRow>(
        r"
        SELECT prt.id, prt.user_id, u.username
        FROM password_reset_tokens prt
        INNER JOIN appusers u ON prt.user_id = u.id
        WHERE prt.token = $1 AND prt.expiry_date > NOW()
        ",
    )
    .bind(raw_token)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::BadRequest("El enlace es inválido o ha expirado.".to_string()))?;

    if req.new_password != req.confirm_password {
        return Err(AppError::BadRequest(
            "Las contraseñas no coinciden.".to_string(),
        ));
    }
    if req.new_password.trim().len() < 12 {
        return Err(AppError::BadRequest(
            "La contraseña debe tener al menos 12 caracteres.".to_string(),
        ));
    }
    if state.hibp.is_password_pwned(&req.new_password).await {
        return Err(AppError::BadRequest(
            "La nueva contraseña ha aparecido en filtraciones de datos públicas conocidas (HaveIBeenPwned). Por favor, elige una contraseña más segura.".to_string(),
        ));
    }

    let new_hash =
        password::hash_password(&req.new_password).map_err(|e| AppError::Internal(e.into()))?;

    let mut tx = state.pool.begin().await?;
    sqlx::query(
        "UPDATE appusers SET password = $1, failed_login_attempts = 0, account_locked_until = NULL WHERE id = $2",
    )
    .bind(&new_hash)
    .bind(token_row.user_id)
    .execute(&mut *tx)
    .await?;

    sqlx::query("DELETE FROM password_reset_tokens WHERE id = $1")
        .bind(token_row.id)
        .execute(&mut *tx)
        .await?;

    sqlx::query("UPDATE user_sessions SET is_active = FALSE WHERE username = $1")
        .bind(&token_row.username)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    let _ = state
        .audit
        .record(
            &state.pool,
            &state.ws,
            "PASSWORD_RESET_SUCCESS",
            &token_row.username,
            Some("User successfully reset their password via token"),
            None,
        )
        .await;

    Ok(Json(MessageResponse {
        message:
            "Contraseña restablecida con éxito. Ya puedes iniciar sesión con tu nueva contraseña."
                .to_string(),
    }))
}

async fn complete_login_response(
    state: &AppState,
    headers: &HeaderMap,
    jar: CookieJar,
    user: &UserAuthRow,
    has_passkeys: bool,
) -> Result<Response, AppError> {
    complete_login_response_with_audit(
        state,
        headers,
        jar,
        user,
        has_passkeys,
        "API Client",
        "LOGIN_SUCCESS",
        "User logged in",
    )
    .await
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn complete_login_response_with_audit(
    state: &AppState,
    headers: &HeaderMap,
    jar: CookieJar,
    user: &UserAuthRow,
    has_passkeys: bool,
    device_info: &str,
    audit_action: &str,
    audit_details: &str,
) -> Result<Response, AppError> {
    if user.failed_login_attempts.unwrap_or(0) > 0 {
        sqlx::query("UPDATE appusers SET failed_login_attempts = 0 WHERE id = $1")
            .bind(user.id)
            .execute(&state.pool)
            .await?;
    }

    let roles: Vec<String> = user.authority.clone().into_iter().collect();
    let jwt = state
        .jwt
        .generate_access_token(&user.username, &roles)
        .map_err(|e| AppError::Internal(e.into()))?;

    let token_hash = hash_token_sha256(&jwt);
    let ip_address = extract_client_ip(headers);
    let user_agent = headers
        .get("user-agent")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.chars().take(500).collect::<String>())
        .unwrap_or_else(|| "Desconocido".to_string());

    sqlx::query(
        "INSERT INTO user_sessions (username, token_hash, ip_address, user_agent, device_info, last_activity_at, is_active) VALUES ($1, $2, $3, $4, $5, $6, TRUE)",
    )
    .bind(&user.username)
    .bind(&token_hash)
    .bind(&ip_address)
    .bind(&user_agent)
    .bind(device_info)
    .bind(Utc::now().naive_utc())
    .execute(&state.pool)
    .await?;

    let max_age_secs = (state.config.jwt_expiration_ms / 1000).max(1);
    let _ = state
        .audit
        .record(
            &state.pool,
            &state.ws,
            audit_action,
            &user.username,
            Some(audit_details),
            Some(&ip_address),
        )
        .await;
    let secure = is_request_secure(state.config.jwt_cookie_secure, headers);
    let jwt_cookie = Cookie::build(("jwt", jwt))
        .path("/")
        .max_age(Duration::seconds(max_age_secs))
        .http_only(true)
        .same_site(SameSite::Lax)
        .secure(secure)
        .build();

    let body = JwtResponse {
        token: None,
        token_type: "Bearer",
        id: Some(user.id),
        username: Some(user.username.clone()),
        roles: Some(roles),
        requires_two_factor: false,
        has_passkeys,
        requires_passkey: false,
        mfa_token: None,
    };

    Ok((jar.add(jwt_cookie), Json(body)).into_response())
}

pub(crate) async fn find_user_for_auth(
    pool: &PgPool,
    username: &str,
) -> Result<Option<UserAuthRow>, AppError> {
    let row = sqlx::query_as::<_, UserAuthRow>(
        r"
        SELECT u.id, u.username, u.password, u.is_approved, u.failed_login_attempts,
               u.account_locked_until, u.two_factor_enabled, u.two_factor_secret,
               a.authority
        FROM appusers u
        LEFT JOIN authorities a ON u.authority = a.id
        WHERE u.username = $1
        ",
    )
    .bind(username)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

pub(crate) async fn check_or_clear_lockout(
    pool: &PgPool,
    user: &UserAuthRow,
) -> Result<(), AppError> {
    if let Some(locked_until) = user.account_locked_until {
        let now = Utc::now().naive_utc();
        if locked_until > now {
            return Err(AppError::Forbidden(
                "Account is locked due to too many failed attempts. Try again later.".to_string(),
            ));
        }
        sqlx::query(
            "UPDATE appusers SET account_locked_until = NULL, failed_login_attempts = 0 WHERE id = $1",
        )
        .bind(user.id)
        .execute(pool)
        .await?;
    }
    Ok(())
}

async fn record_failed_attempt(
    pool: &PgPool,
    user_id: i32,
    current_attempts: Option<i32>,
) -> Result<(), AppError> {
    let next = current_attempts.unwrap_or(0) + 1;
    let locked_until = if next >= MAX_FAILED_ATTEMPTS {
        Some(Utc::now().naive_utc() + ChronoDuration::minutes(LOCKOUT_MINUTES))
    } else {
        None
    };

    sqlx::query(
        "UPDATE appusers SET failed_login_attempts = $1, account_locked_until = COALESCE($2, account_locked_until) WHERE id = $3",
    )
    .bind(next)
    .bind(locked_until)
    .bind(user_id)
    .execute(pool)
    .await?;
    Ok(())
}

async fn has_user_passkeys(pool: &PgPool, user_id: i32) -> Result<bool, AppError> {
    let exists = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM user_passkeys WHERE user_id = $1)",
    )
    .bind(user_id)
    .fetch_one(pool)
    .await?;
    Ok(exists)
}

async fn verify_and_consume_backup_code(
    pool: &PgPool,
    user_id: i32,
    provided_code: &str,
) -> Result<bool, AppError> {
    let normalized: String = provided_code.trim().replace('-', "").to_ascii_uppercase();
    if normalized.len() != 8 {
        return Ok(false);
    }

    let hashes: Vec<String> =
        sqlx::query_scalar("SELECT code_hash FROM user_2fa_backup_codes WHERE user_id = $1")
            .bind(user_id)
            .fetch_all(pool)
            .await?;

    for code_hash in hashes {
        if password::verify_password(&normalized, &code_hash) {
            sqlx::query("DELETE FROM user_2fa_backup_codes WHERE user_id = $1 AND code_hash = $2")
                .bind(user_id)
                .bind(&code_hash)
                .execute(pool)
                .await?;
            return Ok(true);
        }
    }

    Ok(false)
}

fn extract_raw_token(headers: &HeaderMap, jar: &CookieJar) -> Option<String> {
    if let Some(cookie) = jar.get("jwt") {
        let v = cookie.value().trim();
        if !v.is_empty() {
            return Some(v.to_string());
        }
    }
    if let Some(auth_val) = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok()) {
        if let Some(bearer) = auth_val.strip_prefix("Bearer ") {
            let trimmed = bearer.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

pub(crate) fn extract_client_ip(headers: &HeaderMap) -> String {
    headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.split(',').next())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("127.0.0.1")
        .to_string()
}

fn is_request_secure(force_secure: bool, headers: &HeaderMap) -> bool {
    if force_secure {
        return true;
    }
    headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.eq_ignore_ascii_case("https"))
        .unwrap_or(false)
}
