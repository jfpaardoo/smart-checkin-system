use axum::{
    extract::State,
    http::{header::AUTHORIZATION, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use chrono::{DateTime, Duration as ChronoDuration, NaiveDateTime, Utc};
use serde::{Deserialize, Serialize};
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
struct UserAuthRow {
    id: i32,
    username: String,
    password: String,
    is_approved: Option<bool>,
    failed_login_attempts: Option<i32>,
    account_locked_until: Option<NaiveDateTime>,
    two_factor_enabled: Option<bool>,
    two_factor_secret: Option<String>,
    authority: Option<String>,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/auth/signin", post(signin))
        .route("/api/v1/auth/logout", post(logout))
        .route("/api/v1/auth/verify-2fa", post(verify_2fa))
        .route("/api/v1/auth/validate", get(validate_token))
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

async fn complete_login_response(
    state: &AppState,
    headers: &HeaderMap,
    jar: CookieJar,
    user: &UserAuthRow,
    has_passkeys: bool,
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
    .bind("API Client")
    .bind(Utc::now().naive_utc())
    .execute(&state.pool)
    .await?;

    let max_age_secs = (state.config.jwt_expiration_ms / 1000).max(1);
    let _ = state
        .audit
        .record(
            &state.pool,
            &state.ws,
            "LOGIN_SUCCESS",
            &user.username,
            Some("User logged in"),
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

async fn find_user_for_auth(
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

async fn check_or_clear_lockout(pool: &PgPool, user: &UserAuthRow) -> Result<(), AppError> {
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

fn extract_client_ip(headers: &HeaderMap) -> String {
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
