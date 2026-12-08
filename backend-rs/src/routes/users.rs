use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post, put},
    Json, Router,
};
use chrono::NaiveDateTime;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgPool};
use std::collections::HashMap;
use uuid::Uuid;

use crate::{
    error::{AppError, MessageResponse},
    routes::{companies::CompanyDto, formations::is_official_sheet_document},
    security::{
        auth::{hash_token_sha256, AuthUser},
        crypto, password, totp,
    },
    AppState,
};

const USER_SELECT_BASE: &str = r"
    SELECT u.id, u.username, u.email, u.personal_code, u.locator, u.first_name, u.last_name,
           u.is_working, u.is_approved, u.two_factor_enabled, u.two_factor_type,
           u.email_notifications_enabled, u.push_notifications_enabled,
           u.privacy_policy_accepted, u.privacy_policy_accepted_at,
           a.id AS auth_id, a.authority AS auth_name,
           c.id AS comp_id, c.name AS comp_name, c.description AS comp_desc,
           c.address AS comp_addr, c.latitude AS comp_lat, c.longitude AS comp_lng,
           c.radius_meters AS comp_radius
    FROM appusers u
    LEFT JOIN authorities a ON u.authority = a.id
    LEFT JOIN companies c ON u.company_id = c.id
";

#[derive(Debug, Clone, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct AuthorityDto {
    pub id: i32,
    pub authority: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UserDto {
    pub id: i32,
    pub username: String,
    pub email: String,
    pub personal_code: Option<String>,
    pub locator: Option<String>,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub is_working: bool,
    pub is_approved: bool,
    pub two_factor_enabled: bool,
    pub two_factor_type: Option<String>,
    pub email_notifications_enabled: bool,
    pub push_notifications_enabled: bool,
    pub privacy_policy_accepted: bool,
    pub privacy_policy_accepted_at: Option<NaiveDateTime>,
    pub authority: Option<AuthorityDto>,
    pub company: Option<CompanyDto>,
}

#[derive(Debug, FromRow)]
struct UserJoinedRow {
    id: i32,
    username: String,
    email: String,
    personal_code: Option<String>,
    locator: Option<String>,
    first_name: Option<String>,
    last_name: Option<String>,
    is_working: Option<bool>,
    is_approved: Option<bool>,
    two_factor_enabled: Option<bool>,
    two_factor_type: Option<String>,
    email_notifications_enabled: Option<bool>,
    push_notifications_enabled: Option<bool>,
    privacy_policy_accepted: Option<bool>,
    privacy_policy_accepted_at: Option<NaiveDateTime>,
    auth_id: Option<i32>,
    auth_name: Option<String>,
    comp_id: Option<i32>,
    comp_name: Option<String>,
    comp_desc: Option<String>,
    comp_addr: Option<String>,
    comp_lat: Option<f64>,
    comp_lng: Option<f64>,
    comp_radius: Option<i32>,
}

impl From<UserJoinedRow> for UserDto {
    fn from(r: UserJoinedRow) -> Self {
        let authority = match (r.auth_id, r.auth_name) {
            (Some(id), Some(authority)) => Some(AuthorityDto { id, authority }),
            _ => None,
        };
        let company = match (r.comp_id, r.comp_name) {
            (Some(id), Some(name)) => Some(CompanyDto {
                id,
                name,
                description: r.comp_desc,
                address: r.comp_addr,
                latitude: r.comp_lat,
                longitude: r.comp_lng,
                radius_meters: r.comp_radius,
            }),
            _ => None,
        };
        Self {
            id: r.id,
            username: r.username,
            email: r.email,
            personal_code: r.personal_code,
            locator: r.locator,
            first_name: r.first_name,
            last_name: r.last_name,
            is_working: r.is_working.unwrap_or(false),
            is_approved: r.is_approved.unwrap_or(true),
            two_factor_enabled: r.two_factor_enabled.unwrap_or(false),
            two_factor_type: r.two_factor_type,
            email_notifications_enabled: r.email_notifications_enabled.unwrap_or(true),
            push_notifications_enabled: r.push_notifications_enabled.unwrap_or(true),
            privacy_policy_accepted: r.privacy_policy_accepted.unwrap_or(false),
            privacy_policy_accepted_at: r.privacy_policy_accepted_at,
            authority,
            company,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageResponse<T: Serialize> {
    pub content: Vec<T>,
    pub total_elements: i64,
    pub total_pages: i64,
    pub number: i64,
    pub size: i64,
    pub first: bool,
    pub last: bool,
    pub empty: bool,
}

#[derive(Debug, Deserialize)]
pub struct ListUsersQuery {
    pub auth: Option<String>,
    pub search: Option<String>,
    pub page: Option<i64>,
    pub size: Option<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationPreferencesRequest {
    pub email_notifications_enabled: Option<bool>,
    pub push_notifications_enabled: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangePasswordRequest {
    pub current_password: Option<String>,
    pub new_password: Option<String>,
    pub confirm_password: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct PasswordBody {
    pub password: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupTwoFactorQuery {
    #[serde(default = "default_2fa_type")]
    pub r#type: String,
    pub current_password: Option<String>,
}

fn default_2fa_type() -> String {
    "APP".to_string()
}

#[derive(Debug, Deserialize)]
pub struct TwoFactorCodeRequest {
    pub code: String,
    #[serde(rename = "type", default)]
    pub factor_type: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TwoFactorEnableResponse {
    pub message: String,
    pub backup_codes: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum AuthorityInput {
    Obj {
        id: Option<i32>,
        authority: Option<String>,
    },
    Id(i32),
    Name(String),
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum CompanyInput {
    Obj { id: Option<i32> },
    Id(i32),
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserRequestDto {
    pub username: String,
    pub email: String,
    pub password: Option<String>,
    pub first_name: String,
    pub last_name: String,
    pub personal_code: String,
    pub locator: Option<String>,
    pub is_working: Option<bool>,
    pub is_approved: Option<bool>,
    pub authority: Option<AuthorityInput>,
    pub company: Option<CompanyInput>,
    pub two_factor_type: Option<String>,
    pub two_factor_enabled: Option<bool>,
    pub email_notifications_enabled: Option<bool>,
    pub push_notifications_enabled: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FormationSummaryForAttendanceDto {
    pub id: i32,
    pub name: String,
    pub description: Option<String>,
    pub formation_date: Option<NaiveDateTime>,
    pub status: String,
    pub document_urls: Vec<String>,
    pub location: String,
    pub trainer: String,
    pub is_closed: bool,
    pub observations: Option<String>,
    pub trainer_signature: Option<String>,
    pub closed_date: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MyFormationAttendanceDto {
    pub id: i32,
    pub user: UserDto,
    pub formation: FormationSummaryForAttendanceDto,
    pub check_in_date: Option<NaiveDateTime>,
    pub check_out_date: Option<NaiveDateTime>,
    pub signature: Option<String>,
    pub within_working_hours: bool,
}

#[derive(Debug, FromRow)]
struct MyAttendanceJoinedRow {
    att_id: i32,
    check_in_date: Option<NaiveDateTime>,
    check_out_date: Option<NaiveDateTime>,
    signature: Option<String>,
    within_working_hours: Option<bool>,
    form_id: i32,
    form_name: String,
    form_desc: Option<String>,
    form_date: Option<NaiveDateTime>,
    form_status: Option<String>,
    form_location: Option<String>,
    form_trainer: Option<String>,
    form_is_closed: Option<bool>,
    form_observations: Option<String>,
    form_trainer_sig: Option<String>,
    form_closed_date: Option<NaiveDateTime>,
}

#[derive(Debug, FromRow)]
struct FormationDocUrlRow {
    formation_id: i32,
    document_url: String,
}

#[derive(Debug, FromRow)]
struct UserCredentialsRow {
    id: i32,
    username: String,
    password: String,
    two_factor_enabled: Option<bool>,
    two_factor_secret: Option<String>,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/users", get(find_all).post(create_user))
        .route("/api/v1/users/authorities", get(find_all_authorities))
        .route("/api/v1/users/pending", get(find_pending_users))
        .route(
            "/api/v1/users/me",
            get(get_my_profile)
                .put(update_my_profile)
                .delete(delete_my_account),
        )
        .route("/api/v1/users/me/formations", get(get_my_formations))
        .route("/api/v1/users/me/password", put(change_password))
        .route(
            "/api/v1/users/me/verify-password",
            post(verify_current_password),
        )
        .route("/api/v1/users/2fa/setup", post(setup_two_factor))
        .route("/api/v1/users/2fa/enable", post(enable_two_factor))
        .route(
            "/api/v1/users/2fa/backup-codes/regenerate",
            post(regenerate_backup_codes),
        )
        .route("/api/v1/users/2fa/disable", post(disable_two_factor))
        .route("/api/v1/users/{id}/approve", put(approve_user))
        .route(
            "/api/v1/users/{id}",
            get(find_by_id).put(update_user).delete(delete_user),
        )
}

async fn get_my_profile(
    State(state): State<AppState>,
    user: AuthUser,
) -> Result<Json<UserDto>, AppError> {
    let dto = fetch_user_by_username(&state.pool, &user.username)
        .await?
        .ok_or_else(|| AppError::NotFound("Usuario no encontrado.".to_string()))?;
    Ok(Json(dto))
}

async fn update_my_profile(
    State(state): State<AppState>,
    user: AuthUser,
    Json(updates): Json<NotificationPreferencesRequest>,
) -> Result<Json<UserDto>, AppError> {
    sqlx::query(
        r"
        UPDATE appusers
        SET email_notifications_enabled = COALESCE($1, email_notifications_enabled),
            push_notifications_enabled = COALESCE($2, push_notifications_enabled)
        WHERE username = $3
        ",
    )
    .bind(updates.email_notifications_enabled)
    .bind(updates.push_notifications_enabled)
    .bind(&user.username)
    .execute(&state.pool)
    .await?;

    let dto = fetch_user_by_username(&state.pool, &user.username)
        .await?
        .ok_or_else(|| AppError::NotFound("Usuario no encontrado.".to_string()))?;
    Ok(Json(dto))
}

async fn get_my_formations(
    State(state): State<AppState>,
    user: AuthUser,
) -> Result<Json<Vec<MyFormationAttendanceDto>>, AppError> {
    let current_user = fetch_user_by_username(&state.pool, &user.username)
        .await?
        .ok_or_else(|| AppError::NotFound("Usuario no encontrado.".to_string()))?;
    let is_staff = user.has_role("HR_MANAGER");

    let rows = sqlx::query_as::<_, MyAttendanceJoinedRow>(
        r"
        SELECT fa.id AS att_id, fa.check_in_date, fa.check_out_date, fa.signature,
               fa.within_working_hours,
               f.id AS form_id, f.name AS form_name, f.description AS form_desc,
               f.formation_date AS form_date, f.status AS form_status,
               f.location AS form_location, f.trainer AS form_trainer,
               f.is_closed AS form_is_closed, f.observations AS form_observations,
               f.trainer_signature AS form_trainer_sig, f.closed_date AS form_closed_date
        FROM formation_attendances fa
        INNER JOIN formations f ON fa.formation_id = f.id
        WHERE fa.user_id = $1
        ORDER BY fa.id ASC
        ",
    )
    .bind(current_user.id)
    .fetch_all(&state.pool)
    .await?;

    let form_ids: Vec<i32> = rows.iter().map(|r| r.form_id).collect();
    let mut docs_by_form: HashMap<i32, Vec<String>> = HashMap::new();
    if !form_ids.is_empty() {
        let doc_rows = sqlx::query_as::<_, FormationDocUrlRow>(
            "SELECT formation_id, document_url FROM formation_documents WHERE formation_id = ANY($1)",
        )
        .bind(&form_ids)
        .fetch_all(&state.pool)
        .await?;
        for doc in doc_rows {
            docs_by_form
                .entry(doc.formation_id)
                .or_default()
                .push(doc.document_url);
        }
    }

    let result = rows
        .into_iter()
        .map(|r| {
            let status = r.form_status.unwrap_or_else(|| "DRAFT".to_string());
            let is_closed =
                r.form_is_closed.unwrap_or(false) || status.eq_ignore_ascii_case("CLOSED");
            let has_checked_in = r.check_in_date.is_some();

            let raw_docs = docs_by_form.get(&r.form_id).cloned().unwrap_or_default();
            let document_urls = if has_checked_in || is_closed {
                raw_docs
                    .into_iter()
                    .filter(|url| is_staff || !is_official_sheet_document(url))
                    .collect()
            } else {
                Vec::new()
            };

            let (observations, trainer_signature, closed_date) = if has_checked_in || is_closed {
                (r.form_observations, r.form_trainer_sig, r.form_closed_date)
            } else {
                (None, None, None)
            };

            MyFormationAttendanceDto {
                id: r.att_id,
                user: current_user.clone(),
                formation: FormationSummaryForAttendanceDto {
                    id: r.form_id,
                    name: r.form_name,
                    description: r.form_desc,
                    formation_date: r.form_date,
                    status,
                    document_urls,
                    location: r
                        .form_location
                        .unwrap_or_else(|| "BA VILLAFRANCA".to_string()),
                    trainer: r.form_trainer.unwrap_or_else(|| "VICTOR PARDO".to_string()),
                    is_closed,
                    observations,
                    trainer_signature,
                    closed_date,
                },
                check_in_date: r.check_in_date,
                check_out_date: r.check_out_date,
                signature: r.signature,
                within_working_hours: r.within_working_hours.unwrap_or(true),
            }
        })
        .collect();

    Ok(Json(result))
}

async fn delete_my_account(
    State(state): State<AppState>,
    user: AuthUser,
    headers: HeaderMap,
    body: Option<Json<PasswordBody>>,
) -> Result<StatusCode, AppError> {
    let creds = fetch_credentials_by_username(&state.pool, &user.username)
        .await?
        .ok_or_else(|| AppError::NotFound("Usuario no encontrado.".to_string()))?;

    let header_pw = headers
        .get("x-confirm-password")
        .and_then(|v| v.to_str().ok())
        .map(ToString::to_string);
    let provided_pw = header_pw.or_else(|| body.and_then(|b| b.0.password));

    if let Some(pw) = provided_pw {
        if !password::verify_password(&pw, &creds.password) {
            return Err(AppError::Forbidden(
                "Contraseña de confirmación incorrecta.".to_string(),
            ));
        }
    }

    anonymize_user_gdpr(&state.pool, creds.id, &creds.username).await?;
    let _ = state
        .audit
        .record(
            &state.pool,
            &state.ws,
            "GDPR_ACCOUNT_DELETION",
            &user.username,
            Some("User anonymized account via GDPR right to erasure"),
            None,
        )
        .await;
    Ok(StatusCode::NO_CONTENT)
}

async fn change_password(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<ChangePasswordRequest>,
) -> Result<Json<MessageResponse>, AppError> {
    let creds = fetch_credentials_by_username(&state.pool, &user.username)
        .await?
        .ok_or_else(|| AppError::NotFound("Usuario no encontrado.".to_string()))?;

    let current = req.current_password.as_deref().unwrap_or("");
    if current.is_empty() || !password::verify_password(current, &creds.password) {
        return Err(AppError::BadRequest(
            "La contraseña actual no es correcta.".to_string(),
        ));
    }

    let new_pw = req.new_password.as_deref().unwrap_or("");
    if new_pw.trim().len() < 12 {
        return Err(AppError::BadRequest(
            "La nueva contraseña debe tener al menos 12 caracteres.".to_string(),
        ));
    }

    if Some(new_pw) != req.confirm_password.as_deref() {
        return Err(AppError::BadRequest(
            "La confirmación de la contraseña no coincide.".to_string(),
        ));
    }

    if state.hibp.is_password_pwned(new_pw).await {
        return Err(AppError::BadRequest(
            "La nueva contraseña ha aparecido en filtraciones de datos públicas conocidas (HaveIBeenPwned). Por favor, elige una contraseña más segura.".to_string(),
        ));
    }

    let hashed = password::hash_password(new_pw).map_err(|e| AppError::Internal(e.into()))?;
    sqlx::query("UPDATE appusers SET password = $1 WHERE id = $2")
        .bind(&hashed)
        .bind(creds.id)
        .execute(&state.pool)
        .await?;

    let current_hash = hash_token_sha256(&user.token);
    sqlx::query(
        "UPDATE user_sessions SET is_active = FALSE WHERE username = $1 AND is_active = TRUE AND token_hash <> $2",
    )
    .bind(&user.username)
    .bind(&current_hash)
    .execute(&state.pool)
    .await?;

    let _ = state
        .audit
        .record(
            &state.pool,
            &state.ws,
            "PASSWORD_CHANGE",
            &user.username,
            Some("User changed their password"),
            None,
        )
        .await;

    Ok(Json(MessageResponse {
        message: "Contraseña actualizada con éxito.".to_string(),
    }))
}

async fn verify_current_password(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<PasswordBody>,
) -> Result<Json<MessageResponse>, AppError> {
    let creds = fetch_credentials_by_username(&state.pool, &user.username)
        .await?
        .ok_or_else(|| AppError::NotFound("Usuario no encontrado.".to_string()))?;

    let pw = body.password.as_deref().unwrap_or("");
    if pw.is_empty() || !password::verify_password(pw, &creds.password) {
        return Err(AppError::BadRequest(
            "La contraseña introducida no es correcta.".to_string(),
        ));
    }

    Ok(Json(MessageResponse {
        message: "Contraseña válida.".to_string(),
    }))
}

async fn setup_two_factor(
    State(state): State<AppState>,
    user: AuthUser,
    Query(query): Query<SetupTwoFactorQuery>,
) -> Result<Json<HashMap<String, String>>, AppError> {
    let creds = fetch_credentials_by_username(&state.pool, &user.username)
        .await?
        .ok_or_else(|| AppError::NotFound("Usuario no encontrado.".to_string()))?;

    if creds.two_factor_enabled == Some(true) {
        let valid = query
            .current_password
            .as_deref()
            .map(|pw| password::verify_password(pw, &creds.password))
            .unwrap_or(false);
        if !valid {
            return Err(AppError::Unauthorized(
                "Se requiere la contrasena actual para reconfigurar el doble factor.".to_string(),
            ));
        }
    }

    let secret = totp::generate_base32_secret();
    let encrypted = crypto::encrypt_v1(&secret, &state.config.encryption_secret)
        .map_err(|e| AppError::Internal(e.into()))?;

    sqlx::query("UPDATE appusers SET two_factor_secret = $1 WHERE id = $2")
        .bind(&encrypted)
        .bind(creds.id)
        .execute(&state.pool)
        .await?;

    let mut resp = HashMap::new();
    resp.insert("secret".to_string(), secret.clone());
    if !query.r#type.eq_ignore_ascii_case("EMAIL") {
        let qr_uri = format!(
            "otpauth://totp/SmartCheckin:{}?secret={}&issuer=DistributionAcademy",
            creds.username, secret
        );
        resp.insert("qrUri".to_string(), qr_uri);
    }

    Ok(Json(resp))
}

async fn enable_two_factor(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<TwoFactorCodeRequest>,
) -> Result<(StatusCode, Json<TwoFactorEnableResponse>), AppError> {
    let creds = fetch_credentials_by_username(&state.pool, &user.username)
        .await?
        .ok_or_else(|| AppError::NotFound("Usuario no encontrado.".to_string()))?;

    let code = req.code.trim();
    let is_valid = creds
        .two_factor_secret
        .as_deref()
        .map(|enc| totp::verify_encrypted_totp(enc, &state.config.encryption_secret, code))
        .unwrap_or(false);

    if !is_valid {
        return Ok((
            StatusCode::BAD_REQUEST,
            Json(TwoFactorEnableResponse {
                message: "Código de verificación incorrecto.".to_string(),
                backup_codes: None,
            }),
        ));
    }

    let factor_type = req
        .factor_type
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("APP");

    let (plain_codes, hashed_codes) =
        totp::generate_backup_codes().map_err(|e| AppError::Internal(e.into()))?;

    let mut tx = state.pool.begin().await?;
    sqlx::query(
        "UPDATE appusers SET two_factor_enabled = TRUE, two_factor_type = $1 WHERE id = $2",
    )
    .bind(factor_type)
    .bind(creds.id)
    .execute(&mut *tx)
    .await?;

    replace_backup_codes_tx(&mut tx, creds.id, &hashed_codes).await?;
    tx.commit().await?;

    Ok((
        StatusCode::OK,
        Json(TwoFactorEnableResponse {
            message: "2FA activado correctamente.".to_string(),
            backup_codes: Some(plain_codes),
        }),
    ))
}

async fn regenerate_backup_codes(
    State(state): State<AppState>,
    user: AuthUser,
) -> Result<(StatusCode, Json<TwoFactorEnableResponse>), AppError> {
    let creds = fetch_credentials_by_username(&state.pool, &user.username)
        .await?
        .ok_or_else(|| AppError::NotFound("Usuario no encontrado.".to_string()))?;

    if creds.two_factor_enabled != Some(true) {
        return Ok((
            StatusCode::BAD_REQUEST,
            Json(TwoFactorEnableResponse {
                message:
                    "El doble factor debe estar activado para generar códigos de recuperación."
                        .to_string(),
                backup_codes: None,
            }),
        ));
    }

    let (plain_codes, hashed_codes) =
        totp::generate_backup_codes().map_err(|e| AppError::Internal(e.into()))?;

    let mut tx = state.pool.begin().await?;
    replace_backup_codes_tx(&mut tx, creds.id, &hashed_codes).await?;
    tx.commit().await?;

    Ok((
        StatusCode::OK,
        Json(TwoFactorEnableResponse {
            message: "Códigos de recuperación regenerados con éxito.".to_string(),
            backup_codes: Some(plain_codes),
        }),
    ))
}

async fn disable_two_factor(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<TwoFactorCodeRequest>,
) -> Result<(StatusCode, Json<MessageResponse>), AppError> {
    let creds = fetch_credentials_by_username(&state.pool, &user.username)
        .await?
        .ok_or_else(|| AppError::NotFound("Usuario no encontrado.".to_string()))?;

    let is_valid = creds
        .two_factor_secret
        .as_deref()
        .map(|enc| {
            totp::verify_encrypted_totp(enc, &state.config.encryption_secret, req.code.trim())
        })
        .unwrap_or(false);

    if !is_valid {
        return Ok((
            StatusCode::BAD_REQUEST,
            Json(MessageResponse {
                message: "Código de verificación incorrecto.".to_string(),
            }),
        ));
    }

    let mut tx = state.pool.begin().await?;
    sqlx::query(
        "UPDATE appusers SET two_factor_enabled = FALSE, two_factor_secret = NULL WHERE id = $1",
    )
    .bind(creds.id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM user_2fa_backup_codes WHERE user_id = $1")
        .bind(creds.id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    Ok((
        StatusCode::OK,
        Json(MessageResponse {
            message: "2FA desactivado correctamente.".to_string(),
        }),
    ))
}

async fn find_all(
    State(state): State<AppState>,
    user: AuthUser,
    Query(query): Query<ListUsersQuery>,
) -> Result<Response, AppError> {
    user.require_role("HR_MANAGER")?;

    let auth_filter = query
        .auth
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let search_pattern = query
        .search
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{s}%"));

    if let Some(page_raw) = query.page {
        let page = page_raw.max(0);
        let size = query.size.unwrap_or(10).max(1);
        let offset = page * size;

        let total_elements: i64 = sqlx::query_scalar(
            r"
            SELECT COUNT(*)
            FROM appusers u
            LEFT JOIN authorities a ON u.authority = a.id
            WHERE u.username NOT LIKE 'GDPR_DEL_%'
              AND u.is_approved = TRUE
              AND ($1::text IS NULL OR a.authority = $1)
              AND ($2::text IS NULL OR (
                   u.username ILIKE $2 OR u.first_name ILIKE $2
                   OR u.last_name ILIKE $2 OR u.personal_code ILIKE $2
              ))
            ",
        )
        .bind(&auth_filter)
        .bind(&search_pattern)
        .fetch_one(&state.pool)
        .await?;

        let sql = format!(
            "{USER_SELECT_BASE}
            WHERE u.username NOT LIKE 'GDPR_DEL_%'
              AND u.is_approved = TRUE
              AND ($1::text IS NULL OR a.authority = $1)
              AND ($2::text IS NULL OR (
                   u.username ILIKE $2 OR u.first_name ILIKE $2
                   OR u.last_name ILIKE $2 OR u.personal_code ILIKE $2
              ))
            ORDER BY u.id ASC
            LIMIT $3 OFFSET $4"
        );
        let rows = sqlx::query_as::<_, UserJoinedRow>(&sql)
            .bind(&auth_filter)
            .bind(&search_pattern)
            .bind(size)
            .bind(offset)
            .fetch_all(&state.pool)
            .await?;

        let content: Vec<UserDto> = rows.into_iter().map(UserDto::from).collect();
        let total_pages = if total_elements == 0 {
            0
        } else {
            (total_elements + size - 1) / size
        };
        let empty = content.is_empty();
        let last = total_pages == 0 || page >= total_pages - 1;

        return Ok(Json(PageResponse {
            content,
            total_elements,
            total_pages,
            number: page,
            size,
            first: page == 0,
            last,
            empty,
        })
        .into_response());
    }

    let filter_approved = auth_filter.is_none();
    let sql = format!(
        "{USER_SELECT_BASE}
        WHERE u.username NOT LIKE 'GDPR_DEL_%'
          AND ($1::bool = FALSE OR u.is_approved = TRUE)
          AND ($2::text IS NULL OR a.authority = $2)
          AND ($3::text IS NULL OR (
               u.username ILIKE $3 OR u.first_name ILIKE $3
               OR u.last_name ILIKE $3 OR u.personal_code ILIKE $3
          ))
        ORDER BY u.id ASC"
    );
    let rows = sqlx::query_as::<_, UserJoinedRow>(&sql)
        .bind(filter_approved)
        .bind(&auth_filter)
        .bind(&search_pattern)
        .fetch_all(&state.pool)
        .await?;

    let list: Vec<UserDto> = rows.into_iter().map(UserDto::from).collect();
    Ok(Json(list).into_response())
}

async fn find_all_authorities(
    State(state): State<AppState>,
    user: AuthUser,
) -> Result<Json<Vec<AuthorityDto>>, AppError> {
    user.require_role("HR_MANAGER")?;
    let rows =
        sqlx::query_as::<_, AuthorityDto>("SELECT id, authority FROM authorities ORDER BY id ASC")
            .fetch_all(&state.pool)
            .await?;
    Ok(Json(rows))
}

async fn find_pending_users(
    State(state): State<AppState>,
    user: AuthUser,
) -> Result<Json<Vec<UserDto>>, AppError> {
    user.require_role("HR_MANAGER")?;
    let sql = format!(
        "{USER_SELECT_BASE}
        WHERE u.is_approved = FALSE AND u.username NOT LIKE 'GDPR_DEL_%'
        ORDER BY u.id ASC"
    );
    let rows = sqlx::query_as::<_, UserJoinedRow>(&sql)
        .fetch_all(&state.pool)
        .await?;
    Ok(Json(rows.into_iter().map(UserDto::from).collect()))
}

async fn approve_user(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
) -> Result<Json<MessageResponse>, AppError> {
    user.require_role("HR_MANAGER")?;
    let res = sqlx::query("UPDATE appusers SET is_approved = TRUE WHERE id = $1")
        .bind(id)
        .execute(&state.pool)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound(format!("User with ID {id} not found")));
    }
    let detail = format!("Approved user ID {id}");
    let _ = state
        .audit
        .record(
            &state.pool,
            &state.ws,
            "USER_APPROVE",
            &user.username,
            Some(&detail),
            None,
        )
        .await;
    Ok(Json(MessageResponse {
        message: "Usuario aprobado con éxito.".to_string(),
    }))
}

async fn find_by_id(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
) -> Result<Json<UserDto>, AppError> {
    user.require_role("HR_MANAGER")?;
    let dto = fetch_user_by_id(&state.pool, id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("User with id {id} not found")))?;
    Ok(Json(dto))
}

async fn create_user(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<UserRequestDto>,
) -> Result<(StatusCode, Json<UserDto>), AppError> {
    user.require_role("HR_MANAGER")?;
    validate_user_request(&req)?;

    let raw_pw = req
        .password
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::BadRequest("La contraseña es obligatoria.".to_string()))?;

    let hashed_pw = password::hash_password(raw_pw).map_err(|e| AppError::Internal(e.into()))?;
    let authority_id = resolve_authority_id(&state.pool, req.authority.as_ref()).await?;
    let company_id = resolve_company_id(req.company.as_ref());

    let inserted_id: i32 = sqlx::query_scalar(
        r"
        INSERT INTO appusers (
            username, email, password, authority, personal_code, first_name, last_name,
            is_working, is_approved, failed_login_attempts, two_factor_enabled, two_factor_type,
            email_notifications_enabled, push_notifications_enabled, locator, company_id
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, TRUE, 0, $9, $10, $11, $12, $13, $14)
        RETURNING id
        ",
    )
    .bind(req.username.trim())
    .bind(req.email.trim())
    .bind(&hashed_pw)
    .bind(authority_id)
    .bind(req.personal_code.trim())
    .bind(req.first_name.trim())
    .bind(req.last_name.trim())
    .bind(req.is_working.unwrap_or(false))
    .bind(req.two_factor_enabled.unwrap_or(false))
    .bind(req.two_factor_type.as_deref().unwrap_or("APP"))
    .bind(req.email_notifications_enabled.unwrap_or(true))
    .bind(req.push_notifications_enabled.unwrap_or(true))
    .bind(req.locator.as_deref())
    .bind(company_id)
    .fetch_one(&state.pool)
    .await
    .map_err(map_unique_violation)?;

    let created = fetch_user_by_id(&state.pool, inserted_id)
        .await?
        .ok_or_else(|| AppError::Internal(anyhow::anyhow!("Created user missing")))?;
    Ok((StatusCode::CREATED, Json(created)))
}

async fn update_user(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
    Json(req): Json<UserRequestDto>,
) -> Result<Json<UserDto>, AppError> {
    user.require_role("HR_MANAGER")?;
    validate_user_request(&req)?;

    if fetch_user_by_id(&state.pool, id).await?.is_none() {
        return Err(AppError::NotFound(format!("User with ID {id} not found")));
    }

    let authority_id = if req.authority.is_some() {
        Some(resolve_authority_id(&state.pool, req.authority.as_ref()).await?)
    } else {
        None
    };
    let company_id = resolve_company_id(req.company.as_ref());

    let new_pw_hash = match req.password.as_deref().map(str::trim) {
        Some(pw) if !pw.is_empty() => {
            Some(password::hash_password(pw).map_err(|e| AppError::Internal(e.into()))?)
        }
        _ => None,
    };

    sqlx::query(
        r"
        UPDATE appusers
        SET username = $1,
            email = $2,
            first_name = $3,
            last_name = $4,
            personal_code = $5,
            locator = $6,
            is_working = COALESCE($7, is_working),
            is_approved = COALESCE($8, is_approved),
            authority = COALESCE($9, authority),
            company_id = COALESCE($10, company_id),
            two_factor_type = COALESCE($11, two_factor_type),
            email_notifications_enabled = COALESCE($12, email_notifications_enabled),
            push_notifications_enabled = COALESCE($13, push_notifications_enabled),
            password = COALESCE($14, password)
        WHERE id = $15
        ",
    )
    .bind(req.username.trim())
    .bind(req.email.trim())
    .bind(req.first_name.trim())
    .bind(req.last_name.trim())
    .bind(req.personal_code.trim())
    .bind(req.locator.as_deref())
    .bind(req.is_working)
    .bind(req.is_approved)
    .bind(authority_id)
    .bind(company_id)
    .bind(req.two_factor_type.as_deref())
    .bind(req.email_notifications_enabled)
    .bind(req.push_notifications_enabled)
    .bind(new_pw_hash)
    .bind(id)
    .execute(&state.pool)
    .await
    .map_err(map_unique_violation)?;

    let updated = fetch_user_by_id(&state.pool, id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("User with ID {id} not found")))?;
    Ok(Json(updated))
}

async fn delete_user(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
) -> Result<Json<MessageResponse>, AppError> {
    user.require_role("HR_MANAGER")?;

    let target = fetch_user_by_id(&state.pool, id)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("User with ID {id} not found")))?;

    if target.username == user.username {
        return Err(AppError::Forbidden(
            "You can't delete yourself!".to_string(),
        ));
    }

    anonymize_user_gdpr(&state.pool, target.id, &target.username).await?;
    Ok(Json(MessageResponse {
        message: "User deleted!".to_string(),
    }))
}

async fn anonymize_user_gdpr(
    pool: &PgPool,
    user_id: i32,
    old_username: &str,
) -> Result<(), AppError> {
    let uuid_hex = Uuid::new_v4().simple().to_string();
    let random_suffix = &uuid_hex[..8];
    let random_code = &uuid_hex[8..12];
    let anonymized_username = format!("GDPR_DEL_{random_suffix}");
    let anonymized_email = format!("deleted_{random_suffix}@anonymized.local");

    let mut tx = pool.begin().await?;

    sqlx::query("UPDATE audit_logs SET username = $1 WHERE username = $2")
        .bind(&anonymized_username)
        .bind(old_username)
        .execute(&mut *tx)
        .await?;

    sqlx::query(
        r"
        UPDATE appusers
        SET username = $1,
            email = $2,
            first_name = 'Anonymized',
            last_name = 'User',
            personal_code = $3,
            password = 'DELETED_GDPR_INVALID_PASSWORD_HASH',
            two_factor_secret = NULL,
            two_factor_type = NULL,
            two_factor_enabled = FALSE,
            locator = NULL,
            company_id = NULL,
            is_working = FALSE,
            is_approved = FALSE,
            email_notifications_enabled = FALSE,
            push_notifications_enabled = FALSE
        WHERE id = $4
        ",
    )
    .bind(&anonymized_username)
    .bind(&anonymized_email)
    .bind(random_code)
    .bind(user_id)
    .execute(&mut *tx)
    .await?;

    sqlx::query("DELETE FROM user_2fa_backup_codes WHERE user_id = $1")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM user_passkeys WHERE user_id = $1")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM push_subscriptions WHERE user_id = $1")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE user_sessions SET is_active = FALSE WHERE username = $1")
        .bind(old_username)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;
    Ok(())
}

async fn replace_backup_codes_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    user_id: i32,
    hashes: &[String],
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM user_2fa_backup_codes WHERE user_id = $1")
        .bind(user_id)
        .execute(&mut **tx)
        .await?;
    for h in hashes {
        sqlx::query("INSERT INTO user_2fa_backup_codes (user_id, code_hash) VALUES ($1, $2)")
            .bind(user_id)
            .bind(h)
            .execute(&mut **tx)
            .await?;
    }
    Ok(())
}

pub(crate) async fn fetch_user_by_username(
    pool: &PgPool,
    username: &str,
) -> Result<Option<UserDto>, AppError> {
    let sql = format!("{USER_SELECT_BASE} WHERE u.username = $1");
    let row = sqlx::query_as::<_, UserJoinedRow>(&sql)
        .bind(username)
        .fetch_optional(pool)
        .await?;
    Ok(row.map(UserDto::from))
}

pub(crate) async fn fetch_users_by_ids(
    pool: &PgPool,
    ids: &[i32],
) -> Result<HashMap<i32, UserDto>, AppError> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let sql = format!("{USER_SELECT_BASE} WHERE u.id = ANY($1)");
    let rows = sqlx::query_as::<_, UserJoinedRow>(&sql)
        .bind(ids)
        .fetch_all(pool)
        .await?;
    Ok(rows
        .into_iter()
        .map(|r| {
            let dto = UserDto::from(r);
            (dto.id, dto)
        })
        .collect())
}

async fn fetch_user_by_id(pool: &PgPool, id: i32) -> Result<Option<UserDto>, AppError> {
    let sql = format!("{USER_SELECT_BASE} WHERE u.id = $1");
    let row = sqlx::query_as::<_, UserJoinedRow>(&sql)
        .bind(id)
        .fetch_optional(pool)
        .await?;
    Ok(row.map(UserDto::from))
}

async fn fetch_credentials_by_username(
    pool: &PgPool,
    username: &str,
) -> Result<Option<UserCredentialsRow>, AppError> {
    let row = sqlx::query_as::<_, UserCredentialsRow>(
        "SELECT id, username, password, two_factor_enabled, two_factor_secret FROM appusers WHERE username = $1",
    )
    .bind(username)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

async fn resolve_authority_id(
    pool: &PgPool,
    input: Option<&AuthorityInput>,
) -> Result<i32, AppError> {
    match input {
        Some(AuthorityInput::Id(id)) | Some(AuthorityInput::Obj { id: Some(id), .. }) => Ok(*id),
        Some(AuthorityInput::Name(name))
        | Some(AuthorityInput::Obj {
            authority: Some(name),
            ..
        }) => sqlx::query_scalar::<_, i32>("SELECT id FROM authorities WHERE authority = $1")
            .bind(name.trim())
            .fetch_optional(pool)
            .await?
            .ok_or_else(|| AppError::BadRequest(format!("Autoridad no encontrada: {name}"))),
        _ => {
            sqlx::query_scalar::<_, i32>("SELECT id FROM authorities WHERE authority = 'EMPLOYEE'")
                .fetch_optional(pool)
                .await?
                .ok_or_else(|| AppError::BadRequest("Autoridad EMPLOYEE no encontrada".to_string()))
        }
    }
}

fn resolve_company_id(input: Option<&CompanyInput>) -> Option<i32> {
    match input {
        Some(CompanyInput::Id(id)) => Some(*id),
        Some(CompanyInput::Obj { id }) => *id,
        None => None,
    }
}

fn validate_user_request(req: &UserRequestDto) -> Result<(), AppError> {
    if req.username.trim().is_empty()
        || req.email.trim().is_empty()
        || req.first_name.trim().is_empty()
        || req.last_name.trim().is_empty()
    {
        return Err(AppError::BadRequest(
            "Usuario, correo, nombre y apellidos son obligatorios.".to_string(),
        ));
    }
    if req.personal_code.trim().len() != 4 {
        return Err(AppError::BadRequest(
            "El código personal debe tener exactamente 4 caracteres.".to_string(),
        ));
    }
    Ok(())
}

fn map_unique_violation(err: sqlx::Error) -> AppError {
    if let sqlx::Error::Database(ref db_err) = err {
        if db_err.code().as_deref() == Some("23505") {
            return AppError::BadRequest(
                "El usuario, correo o código personal ya se encuentra registrado.".to_string(),
            );
        }
    }
    AppError::from(err)
}
