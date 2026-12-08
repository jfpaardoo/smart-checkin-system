use axum::{
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Redirect, Response},
    routing::{delete, get, post},
    Json, Router,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use chrono::{NaiveDateTime, Utc};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::{FromRow, PgPool};
use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

use crate::{
    error::AppError,
    routes::auth::extract_client_ip,
    security::{auth::AuthUser, crypto},
    AppState,
};

const STATE_TTL_SECS: u64 = 600;
const MAX_PENDING_STATES: usize = 1000;
const DEFAULT_PROVIDER: &str = "ONEDRIVE";
const MASKED_SECRET: &str = "********";
const MASKED_REFRESH_TOKEN: &str = "CONNECTED";

#[derive(Debug, Clone)]
pub struct OAuthStateItem {
    pub admin_username: String,
    pub expires_at: Instant,
    pub target_frontend_url: String,
}

#[derive(Debug, Default)]
pub struct OAuthStateStore {
    states: Mutex<HashMap<String, OAuthStateItem>>,
}

impl OAuthStateStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn generate_state(
        &self,
        admin_username: &str,
        requested_origin: Option<&str>,
        frontend_url: &str,
        allowed_origins: &[String],
        settings_path: &str,
    ) -> String {
        let mut guard = self.states.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        guard.retain(|_, item| now <= item.expires_at);

        if guard.len() >= MAX_PENDING_STATES {
            guard.clear();
        }

        let mut random_bytes = [0u8; 32];
        rand::rng().fill_bytes(&mut random_bytes);
        let state_token = URL_SAFE_NO_PAD.encode(random_bytes);

        let safe_return_url = resolve_safe_return_url(
            requested_origin,
            frontend_url,
            allowed_origins,
            settings_path,
        );

        guard.insert(
            state_token.clone(),
            OAuthStateItem {
                admin_username: admin_username.to_string(),
                expires_at: now + Duration::from_secs(STATE_TTL_SECS),
                target_frontend_url: safe_return_url,
            },
        );
        tracing::info!(
            "Generado OAuth state para administrador '{}' con TTL de {}s",
            admin_username,
            STATE_TTL_SECS
        );
        state_token
    }

    pub fn validate_and_consume_state(&self, state_token: Option<&str>) -> Option<OAuthStateItem> {
        let trimmed = state_token?.trim();
        if trimmed.is_empty() {
            return None;
        }
        let mut guard = self.states.lock().unwrap_or_else(|e| e.into_inner());
        let Some(item) = guard.remove(trimmed) else {
            tracing::warn!("Rechazado callback OAuth: state token no encontrado o ya consumido.");
            return None;
        };
        if Instant::now() > item.expires_at {
            tracing::warn!("Rechazado callback OAuth: state token expirado.");
            return None;
        }
        Some(item)
    }

    pub fn canonical_frontend_settings_url(frontend_url: &str, settings_path: &str) -> String {
        format!("{}{}", trim_trailing_slash(frontend_url), settings_path)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudSettingsDto {
    pub provider: Option<String>,
    pub one_drive_client_id: Option<String>,
    pub one_drive_client_secret: Option<String>,
    pub one_drive_tenant_id: Option<String>,
    pub one_drive_refresh_token: Option<String>,
}

#[derive(Debug, Clone, FromRow)]
struct CloudSettingsRow {
    id: i32,
    provider: String,
    onedrive_client_id: Option<String>,
    onedrive_client_secret: Option<String>,
    onedrive_tenant_id: Option<String>,
    onedrive_refresh_token: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct OAuthCallbackQuery {
    pub code: Option<String>,
    pub state: Option<String>,
}

impl CloudSettingsDto {
    fn from_row(row: &CloudSettingsRow) -> Self {
        Self {
            provider: Some(row.provider.clone()),
            one_drive_client_id: row.onedrive_client_id.clone(),
            one_drive_client_secret: row
                .onedrive_client_secret
                .as_deref()
                .filter(|s| !s.is_empty())
                .map(|_| MASKED_SECRET.to_string()),
            one_drive_tenant_id: row.onedrive_tenant_id.clone(),
            one_drive_refresh_token: row
                .onedrive_refresh_token
                .as_deref()
                .filter(|s| !s.is_empty())
                .map(|_| MASKED_REFRESH_TOKEN.to_string()),
        }
    }

    fn default_empty() -> Self {
        Self {
            provider: Some(DEFAULT_PROVIDER.to_string()),
            one_drive_client_id: None,
            one_drive_client_secret: None,
            one_drive_tenant_id: None,
            one_drive_refresh_token: None,
        }
    }
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/cloud-settings",
            get(get_settings).post(save_settings_handler),
        )
        .route("/api/v1/cloud-settings/backup", post(force_backup))
        .route(
            "/api/v1/cloud-settings/oauth/authorize-url",
            get(get_auth_url),
        )
        .route("/api/v1/cloud-settings/oauth/callback", get(oauth_callback))
        .route(
            "/api/v1/cloud-settings/disconnect",
            delete(disconnect_onedrive),
        )
}

async fn get_settings(
    State(state): State<AppState>,
    user: AuthUser,
) -> Result<Json<CloudSettingsDto>, AppError> {
    user.require_role("ADMIN")?;
    let row = load_first_settings(&state.pool).await?;
    let dto = row
        .as_ref()
        .map(CloudSettingsDto::from_row)
        .unwrap_or_else(CloudSettingsDto::default_empty);
    Ok(Json(dto))
}

async fn save_settings_handler(
    State(state): State<AppState>,
    user: AuthUser,
    headers: HeaderMap,
    Json(payload): Json<CloudSettingsDto>,
) -> Result<Json<CloudSettingsDto>, AppError> {
    user.require_role("ADMIN")?;
    let saved = save_cloud_settings(&state.pool, &state.config.encryption_secret, &payload).await?;

    let ip = extract_client_ip(&headers);
    let _ = state
        .audit
        .record(
            &state.pool,
            &state.ws,
            "CLOUD_SETTINGS_UPDATED",
            &user.username,
            Some("Updated cloud integration settings"),
            Some(&ip),
        )
        .await;

    Ok(Json(CloudSettingsDto::from_row(&saved)))
}

async fn force_backup(
    State(state): State<AppState>,
    user: AuthUser,
    headers: HeaderMap,
) -> Response {
    if let Err(err) = user.require_role("ADMIN") {
        return err.into_response();
    }

    match create_and_upload_backup(&state).await {
        Ok(file_name) => {
            let ip = extract_client_ip(&headers);
            let _ = state
                .audit
                .record(
                    &state.pool,
                    &state.ws,
                    "CLOUD_BACKUP_UPLOADED",
                    &user.username,
                    Some(&format!("Database backup uploaded: {file_name}")),
                    Some(&ip),
                )
                .await;
            StatusCode::OK.into_response()
        }
        Err(err) => {
            tracing::error!("Error forcing backup: {}", err);
            (StatusCode::BAD_REQUEST, "Error forcing database backup").into_response()
        }
    }
}

async fn get_auth_url(
    State(state): State<AppState>,
    user: AuthUser,
    headers: HeaderMap,
) -> Result<Json<Value>, AppError> {
    user.require_role("ADMIN")?;
    let redirect_uri = get_dynamic_redirect_uri(&state, &headers);
    let origin_or_referer = headers
        .get("origin")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            headers
                .get("referer")
                .and_then(|v| v.to_str().ok())
                .map(str::trim)
                .filter(|s| !s.is_empty())
        });

    let oauth_state = state.oauth_states.generate_state(
        &user.username,
        origin_or_referer,
        &state.config.frontend_url,
        &state.config.cors_allowed_origins,
        &state.config.oauth_frontend_settings_path,
    );

    let url = format!(
        "https://login.microsoftonline.com/consumers/oauth2/v2.0/authorize?client_id={}&response_type=code&redirect_uri={}&response_mode=query&scope={}&state={}",
        form_urlencode(&state.config.azure_client_id),
        form_urlencode(&redirect_uri),
        form_urlencode("offline_access Files.ReadWrite"),
        form_urlencode(&oauth_state),
    );

    Ok(Json(json!({ "url": url })))
}

async fn oauth_callback(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<OAuthCallbackQuery>,
) -> Redirect {
    let Some(state_item) = state
        .oauth_states
        .validate_and_consume_state(query.state.as_deref())
    else {
        tracing::warn!(
            "Rechazada petición de callback OAuth: state inválido, expirado o manipulado."
        );
        let canonical = OAuthStateStore::canonical_frontend_settings_url(
            &state.config.frontend_url,
            &state.config.oauth_frontend_settings_path,
        );
        return Redirect::to(&format!("{canonical}?onedrive=invalid_state"));
    };

    let target_frontend = state_item.target_frontend_url;
    let Some(code) = query
        .code
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return Redirect::to(&format!("{target_frontend}?onedrive=error"));
    };

    let redirect_uri = get_dynamic_redirect_uri(&state, &headers);
    match exchange_code_and_persist(&state, code, &redirect_uri).await {
        Ok(()) => {
            let ip = extract_client_ip(&headers);
            let _ = state
                .audit
                .record(
                    &state.pool,
                    &state.ws,
                    "ONEDRIVE_CONNECTED",
                    &state_item.admin_username,
                    Some("OneDrive OAuth connected successfully"),
                    Some(&ip),
                )
                .await;
            Redirect::to(&format!("{target_frontend}?onedrive=connected"))
        }
        Err(err) => {
            tracing::error!("Error en el callback de OAuth2: {}", err);
            Redirect::to(&format!("{target_frontend}?onedrive=error"))
        }
    }
}

async fn disconnect_onedrive(
    State(state): State<AppState>,
    user: AuthUser,
    headers: HeaderMap,
) -> Result<StatusCode, AppError> {
    user.require_role("ADMIN")?;

    if let Some(existing) = load_first_settings(&state.pool).await? {
        sqlx::query(
            "UPDATE cloud_settings SET onedrive_refresh_token = NULL, onedrive_client_id = NULL, onedrive_client_secret = NULL, onedrive_tenant_id = NULL, updated_at = $1 WHERE id = $2",
        )
        .bind(Utc::now().naive_utc())
        .bind(existing.id)
        .execute(&state.pool)
        .await?;
    }

    let ip = extract_client_ip(&headers);
    let _ = state
        .audit
        .record(
            &state.pool,
            &state.ws,
            "ONEDRIVE_DISCONNECTED",
            &user.username,
            Some("Disconnected OneDrive cloud storage"),
            Some(&ip),
        )
        .await;

    Ok(StatusCode::OK)
}

async fn load_first_settings(pool: &PgPool) -> Result<Option<CloudSettingsRow>, AppError> {
    let row = sqlx::query_as::<_, CloudSettingsRow>(
        "SELECT id, provider, onedrive_client_id, onedrive_client_secret, onedrive_tenant_id, onedrive_refresh_token FROM cloud_settings ORDER BY id ASC LIMIT 1",
    )
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

async fn save_cloud_settings(
    pool: &PgPool,
    enc_secret: &str,
    incoming: &CloudSettingsDto,
) -> Result<CloudSettingsRow, AppError> {
    let existing = load_first_settings(pool).await?;

    let provider = incoming
        .provider
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| DEFAULT_PROVIDER.to_string());

    let encrypted_secret = match incoming.one_drive_client_secret.as_deref() {
        Some(secret) if !secret.is_empty() && secret != MASKED_SECRET => {
            Some(crypto::encrypt_v1(secret, enc_secret).map_err(|e| AppError::Internal(e.into()))?)
        }
        Some(_) => existing
            .as_ref()
            .and_then(|e| e.onedrive_client_secret.clone()),
        None => None,
    };

    let encrypted_refresh = match incoming.one_drive_refresh_token.as_deref() {
        Some(rt) if !rt.is_empty() && rt != MASKED_REFRESH_TOKEN => {
            Some(crypto::encrypt_v1(rt, enc_secret).map_err(|e| AppError::Internal(e.into()))?)
        }
        Some(_) => existing
            .as_ref()
            .and_then(|e| e.onedrive_refresh_token.clone()),
        None => None,
    };

    let now = Utc::now().naive_utc();
    let row = if let Some(existing_row) = existing {
        sqlx::query_as::<_, CloudSettingsRow>(
            "UPDATE cloud_settings SET provider = $1, onedrive_client_id = $2, onedrive_client_secret = $3, onedrive_tenant_id = $4, onedrive_refresh_token = $5, updated_at = $6 WHERE id = $7 RETURNING id, provider, onedrive_client_id, onedrive_client_secret, onedrive_tenant_id, onedrive_refresh_token",
        )
        .bind(&provider)
        .bind(&incoming.one_drive_client_id)
        .bind(&encrypted_secret)
        .bind(&incoming.one_drive_tenant_id)
        .bind(&encrypted_refresh)
        .bind(now)
        .bind(existing_row.id)
        .fetch_one(pool)
        .await?
    } else {
        sqlx::query_as::<_, CloudSettingsRow>(
            "INSERT INTO cloud_settings (provider, enabled, onedrive_client_id, onedrive_client_secret, onedrive_tenant_id, onedrive_refresh_token, created_at, updated_at) VALUES ($1, FALSE, $2, $3, $4, $5, $6, $6) RETURNING id, provider, onedrive_client_id, onedrive_client_secret, onedrive_tenant_id, onedrive_refresh_token",
        )
        .bind(&provider)
        .bind(&incoming.one_drive_client_id)
        .bind(&encrypted_secret)
        .bind(&incoming.one_drive_tenant_id)
        .bind(&encrypted_refresh)
        .bind(now)
        .fetch_one(pool)
        .await?
    };

    Ok(row)
}

async fn exchange_code_and_persist(
    state: &AppState,
    code: &str,
    redirect_uri: &str,
) -> Result<(), anyhow::Error> {
    let token_url = "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";
    let form_body = build_form_body(&[
        ("client_id", state.config.azure_client_id.as_str()),
        ("scope", "offline_access Files.ReadWrite"),
        ("code", code),
        ("redirect_uri", redirect_uri),
        ("grant_type", "authorization_code"),
        ("client_secret", state.config.azure_client_secret.as_str()),
    ]);

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()?;
    let resp = client
        .post(token_url)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(form_body)
        .send()
        .await?;

    if !resp.status().is_success() {
        anyhow::bail!(
            "Microsoft OAuth token endpoint returned HTTP {}",
            resp.status().as_u16()
        );
    }

    let token_json: Value = resp.json().await?;
    let refresh_token = token_json
        .get("refresh_token")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow::anyhow!("Respuesta nula o inválida desde Microsoft"))?;

    let dto = CloudSettingsDto {
        provider: Some(DEFAULT_PROVIDER.to_string()),
        one_drive_client_id: Some(state.config.azure_client_id.clone()),
        one_drive_client_secret: Some(state.config.azure_client_secret.clone()),
        one_drive_tenant_id: Some("consumers".to_string()),
        one_drive_refresh_token: Some(refresh_token.to_string()),
    };
    save_cloud_settings(&state.pool, &state.config.encryption_secret, &dto)
        .await
        .map_err(|e| anyhow::anyhow!("Failed to persist OneDrive settings: {e:?}"))?;

    Ok(())
}

async fn create_and_upload_backup(state: &AppState) -> Result<String, anyhow::Error> {
    let settings = load_first_settings(&state.pool)
        .await
        .map_err(|e| anyhow::anyhow!("Database error reading cloud_settings: {e:?}"))?
        .ok_or_else(|| anyhow::anyhow!("OneDrive credentials not configured"))?;

    let client_id = settings
        .onedrive_client_id
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| anyhow::anyhow!("OneDrive credentials not configured"))?;
    let encrypted_secret = settings
        .onedrive_client_secret
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| anyhow::anyhow!("OneDrive client secret not configured"))?;
    let encrypted_refresh = settings
        .onedrive_refresh_token
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| anyhow::anyhow!("OneDrive refresh token not configured"))?;

    let client_secret =
        crypto::decrypt_string(encrypted_secret, &state.config.encryption_secret)
            .map_err(|e| anyhow::anyhow!("Failed decrypting OneDrive client secret: {e}"))?;
    let refresh_token = crypto::decrypt_string(encrypted_refresh, &state.config.encryption_secret)
        .map_err(|e| anyhow::anyhow!("Failed decrypting OneDrive refresh token: {e}"))?;

    let backup_json = build_backup_json(&state.pool).await?;
    let zip_bytes = build_single_file_zip("db_backup.json", backup_json.as_bytes());
    let file_name = format!(
        "smartcheckin_backup_{}.zip",
        Utc::now().format("%Y%m%d_%H%M%S")
    );

    let tenant = settings
        .onedrive_tenant_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("common");
    let token_url = format!(
        "https://login.microsoftonline.com/{}/oauth2/v2.0/token",
        form_urlencode(tenant)
    );
    let form_body = build_form_body(&[
        ("client_id", client_id),
        ("client_secret", client_secret.as_str()),
        ("refresh_token", refresh_token.as_str()),
        ("grant_type", "refresh_token"),
        ("scope", "offline_access files.readwrite"),
    ]);

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()?;
    let token_resp = client
        .post(&token_url)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(form_body)
        .send()
        .await?;
    if !token_resp.status().is_success() {
        anyhow::bail!(
            "OneDrive token refresh failed with HTTP {}",
            token_resp.status().as_u16()
        );
    }
    let token_json: Value = token_resp.json().await?;
    let access_token = token_json
        .get("access_token")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow::anyhow!("Empty or invalid response from OneDrive token endpoint"))?;

    let upload_url =
        format!("https://graph.microsoft.com/v1.0/me/drive/root:/ba/backups/{file_name}:/content");
    let upload_resp = client
        .put(&upload_url)
        .bearer_auth(access_token)
        .header("Content-Type", "application/octet-stream")
        .body(zip_bytes)
        .send()
        .await?;
    if !upload_resp.status().is_success() {
        anyhow::bail!(
            "OneDrive backup upload failed with HTTP {}",
            upload_resp.status().as_u16()
        );
    }
    let upload_json: Value = upload_resp.json().await?;
    let item_id = upload_json
        .get("id")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            anyhow::anyhow!("Empty or invalid response from OneDrive upload endpoint")
        })?;

    // SEC-09: Restrict sharing link to organization scope.
    let link_url = format!("https://graph.microsoft.com/v1.0/me/drive/items/{item_id}/createLink");
    let link_resp = client
        .post(&link_url)
        .bearer_auth(access_token)
        .json(&json!({ "type": "view", "scope": "organization" }))
        .send()
        .await?;
    if !link_resp.status().is_success() {
        anyhow::bail!(
            "OneDrive createLink failed with HTTP {}",
            link_resp.status().as_u16()
        );
    }

    tracing::info!(
        "Database backup created and uploaded successfully: {}",
        file_name
    );
    Ok(file_name)
}

#[derive(Debug, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
struct BackupCompanyRow {
    id: i32,
    name: String,
    description: Option<String>,
    address: Option<String>,
    latitude: Option<f64>,
    longitude: Option<f64>,
    radius_meters: Option<i32>,
}

#[derive(Debug, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
struct BackupUserRow {
    id: i32,
    username: String,
    email: Option<String>,
    first_name: Option<String>,
    last_name: Option<String>,
    personal_code: Option<String>,
    authority: Option<i32>,
    company_id: Option<i32>,
    is_approved: Option<bool>,
}

#[derive(Debug, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
struct BackupFormationRow {
    id: i32,
    name: String,
    description: Option<String>,
    formation_date: Option<NaiveDateTime>,
    trainer: Option<String>,
    status: Option<String>,
    is_closed: Option<bool>,
}

#[derive(Debug, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
struct BackupAttendanceRow {
    id: i32,
    formation_id: i32,
    user_id: i32,
    check_in_date: Option<NaiveDateTime>,
    check_out_date: Option<NaiveDateTime>,
    signature: Option<String>,
}

#[derive(Debug, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
struct BackupAuditRow {
    id: i32,
    action: String,
    username: String,
    details: Option<String>,
    timestamp: NaiveDateTime,
    previous_hash: Option<String>,
    current_hash: Option<String>,
}

#[derive(Debug, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
struct BackupCheckinRow {
    id: i32,
    user_id: i32,
    check_in_type: String,
    check_in_date: Option<NaiveDateTime>,
    is_auto_checkout: Option<bool>,
    is_rectified: Option<bool>,
}

pub async fn build_backup_json(pool: &PgPool) -> Result<String, anyhow::Error> {
    let companies = sqlx::query_as::<_, BackupCompanyRow>(
        "SELECT id, name, description, address, latitude, longitude, radius_meters FROM companies ORDER BY id ASC",
    )
    .fetch_all(pool)
    .await?;
    let users = sqlx::query_as::<_, BackupUserRow>(
        "SELECT id, username, email, first_name, last_name, personal_code, authority, company_id, is_approved FROM appusers ORDER BY id ASC",
    )
    .fetch_all(pool)
    .await?;
    let formations = sqlx::query_as::<_, BackupFormationRow>(
        "SELECT id, name, description, formation_date, trainer, status, is_closed FROM formations ORDER BY id ASC",
    )
    .fetch_all(pool)
    .await?;
    let attendances = sqlx::query_as::<_, BackupAttendanceRow>(
        "SELECT id, formation_id, user_id, check_in_date, check_out_date, signature FROM formation_attendances ORDER BY id ASC",
    )
    .fetch_all(pool)
    .await?;
    let audit_logs = sqlx::query_as::<_, BackupAuditRow>(
        "SELECT id, action, username, details, timestamp, previous_hash, current_hash FROM audit_logs ORDER BY id ASC",
    )
    .fetch_all(pool)
    .await?;
    let checkins = sqlx::query_as::<_, BackupCheckinRow>(
        "SELECT id, user_id, check_in_type, check_in_date, is_auto_checkout, is_rectified FROM checkins ORDER BY id ASC",
    )
    .fetch_all(pool)
    .await?;

    let payload = json!({
        "version": "2.0.0",
        "timestamp": Utc::now().naive_utc().to_string(),
        "companies": companies,
        "users": users,
        "formations": formations,
        "attendances": attendances,
        "auditLogs": audit_logs,
        "checkins": checkins,
    });
    Ok(serde_json::to_string(&payload)?)
}

fn build_single_file_zip(filename: &str, data: &[u8]) -> Vec<u8> {
    let name_bytes = filename.as_bytes();
    let name_len = u16::try_from(name_bytes.len()).unwrap_or(u16::MAX);
    let data_len = u32::try_from(data.len()).unwrap_or(u32::MAX);
    let crc = crc32_ieee(data);

    let mut out = Vec::with_capacity(128 + data.len() + name_bytes.len() * 2);

    // Local file header (30 bytes + filename)
    out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
    out.extend_from_slice(&20u16.to_le_bytes());
    out.extend_from_slice(&0x0800u16.to_le_bytes()); // UTF-8 filename flag
    out.extend_from_slice(&0u16.to_le_bytes()); // STORE compression (0)
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&crc.to_le_bytes());
    out.extend_from_slice(&data_len.to_le_bytes());
    out.extend_from_slice(&data_len.to_le_bytes());
    out.extend_from_slice(&name_len.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&name_bytes[..usize::from(name_len)]);
    out.extend_from_slice(&data[..data_len as usize]);

    let central_offset = u32::try_from(out.len()).unwrap_or(u32::MAX);

    // Central directory header (46 bytes + filename)
    out.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
    out.extend_from_slice(&20u16.to_le_bytes());
    out.extend_from_slice(&20u16.to_le_bytes());
    out.extend_from_slice(&0x0800u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&crc.to_le_bytes());
    out.extend_from_slice(&data_len.to_le_bytes());
    out.extend_from_slice(&data_len.to_le_bytes());
    out.extend_from_slice(&name_len.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // local header offset = 0
    out.extend_from_slice(&name_bytes[..usize::from(name_len)]);

    let central_size = u32::try_from(out.len() - central_offset as usize).unwrap_or(u32::MAX);

    // End of central directory record (22 bytes)
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&central_size.to_le_bytes());
    out.extend_from_slice(&central_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());

    out
}

fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xffff_ffff;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}

fn trim_trailing_slash(url: &str) -> &str {
    url.trim_end_matches('/')
}

fn is_non_local_url(url: &str) -> bool {
    let trimmed = url.trim();
    !trimmed.is_empty() && !trimmed.contains("localhost") && !trimmed.contains("127.0.0.1")
}

fn get_dynamic_redirect_uri(state: &AppState, headers: &HeaderMap) -> String {
    let callback_path = &state.config.oauth_callback_path;
    if is_non_local_url(&state.config.backend_url) {
        return format!(
            "{}{}",
            trim_trailing_slash(&state.config.backend_url),
            callback_path
        );
    }

    let scheme = headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("http");
    let host = headers
        .get("x-forwarded-host")
        .or_else(|| headers.get("host"))
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty());

    if let Some(host_val) = host {
        return format!("{scheme}://{host_val}{callback_path}");
    }

    format!(
        "{}{}",
        trim_trailing_slash(&state.config.backend_url),
        callback_path
    )
}

fn resolve_safe_return_url(
    candidate: Option<&str>,
    frontend_url: &str,
    allowed_origins: &[String],
    settings_path: &str,
) -> String {
    let canonical = OAuthStateStore::canonical_frontend_settings_url(frontend_url, settings_path);
    let Some(raw) = candidate.map(str::trim).filter(|s| !s.is_empty()) else {
        return canonical;
    };

    if let Some(origin) = extract_origin_from_url(raw) {
        if is_origin_in_allowlist(&origin, frontend_url, allowed_origins) {
            return format!("{}{}", trim_trailing_slash(&origin), settings_path);
        }
    }
    canonical
}

fn extract_origin_from_url(raw: &str) -> Option<String> {
    let (scheme, rest) = raw.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return None;
    }
    let authority = rest.split(['/', '?', '#']).next()?.trim();
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    Some(format!("{}://{}", scheme.to_ascii_lowercase(), authority))
}

fn is_origin_in_allowlist(origin: &str, frontend_url: &str, allowed_origins: &[String]) -> bool {
    let normalized = trim_trailing_slash(origin).to_ascii_lowercase();
    if normalized.is_empty() {
        return false;
    }
    let normalized_frontend = trim_trailing_slash(frontend_url.trim()).to_ascii_lowercase();
    if !normalized_frontend.is_empty() && normalized == normalized_frontend {
        return true;
    }
    allowed_origins.iter().any(|allowed| {
        let pat = trim_trailing_slash(allowed.trim()).to_ascii_lowercase();
        if pat.is_empty() {
            return false;
        }
        if let Some(prefix) = pat.strip_suffix(":*") {
            let prefix_colon = format!("{prefix}:");
            return normalized.starts_with(&prefix_colon)
                && normalized[prefix_colon.len()..]
                    .chars()
                    .all(|c| c.is_ascii_digit())
                && !normalized[prefix_colon.len()..].is_empty();
        }
        normalized == pat
    })
}

fn form_urlencode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'*' => {
                out.push(byte as char);
            }
            b' ' => out.push('+'),
            other => out.push_str(&format!("%{:02X}", other)),
        }
    }
    out
}

fn build_form_body(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(k, v)| format!("{}={}", form_urlencode(k), form_urlencode(v)))
        .collect::<Vec<_>>()
        .join("&")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oauth_state_single_use_and_replay_rejected() {
        let store = OAuthStateStore::new();
        let allowed = vec!["http://localhost:*".to_string()];
        let token = store.generate_state(
            "admin1",
            Some("http://localhost:3000/dashboard"),
            "http://localhost:3000",
            &allowed,
            "/admin/cloud-settings",
        );

        let first = store.validate_and_consume_state(Some(&token));
        assert!(first.is_some());
        let item = first.unwrap();
        assert_eq!(item.admin_username, "admin1");
        assert_eq!(
            item.target_frontend_url,
            "http://localhost:3000/admin/cloud-settings"
        );

        // Second attempt must fail (single-use anti-replay SEC-04)
        assert!(store.validate_and_consume_state(Some(&token)).is_none());
        assert!(store.validate_and_consume_state(Some("")).is_none());
        assert!(store.validate_and_consume_state(None).is_none());
    }

    #[test]
    fn oauth_state_origin_allowlist_and_open_redirect_protection() {
        let store = OAuthStateStore::new();
        let allowed = vec![
            "http://localhost:*".to_string(),
            "https://smart-checkin.example.com".to_string(),
        ];

        // Allowed port wildcard
        let ok_token = store.generate_state(
            "admin1",
            Some("http://localhost:5173/settings"),
            "http://localhost:3000",
            &allowed,
            "/admin/cloud-settings",
        );
        let ok_item = store.validate_and_consume_state(Some(&ok_token)).unwrap();
        assert_eq!(
            ok_item.target_frontend_url,
            "http://localhost:5173/admin/cloud-settings"
        );

        // Untrusted evil origin falls back to canonical configured frontendUrl
        let evil_token = store.generate_state(
            "admin1",
            Some("https://evil-phishing.example.org/steal"),
            "https://academy.example.com",
            &allowed,
            "/admin/cloud-settings",
        );
        let evil_item = store.validate_and_consume_state(Some(&evil_token)).unwrap();
        assert_eq!(
            evil_item.target_frontend_url,
            "https://academy.example.com/admin/cloud-settings"
        );
    }

    #[test]
    fn single_file_zip_valid_pkzip_structure_and_crc32() {
        let payload = br#"{"version":"2.0.0","companies":[]}"#;
        let zip = build_single_file_zip("db_backup.json", payload);
        assert_eq!(&zip[0..4], &[0x50, 0x4B, 0x03, 0x04]); // Local file header signature
        assert!(zip.windows(4).any(|w| w == [0x50, 0x4B, 0x01, 0x02])); // Central directory
        assert!(zip.windows(4).any(|w| w == [0x50, 0x4B, 0x05, 0x06])); // EOCD
        assert!(zip.windows(payload.len()).any(|w| w == payload.as_slice()));
        assert_eq!(crc32_ieee(b"123456789"), 0xcbf4_3926);
    }

    #[test]
    fn form_urlencode_encodes_reserved_chars() {
        assert_eq!(
            form_urlencode("offline_access Files.ReadWrite"),
            "offline_access+Files.ReadWrite"
        );
        assert_eq!(
            form_urlencode("https://example.com/a?b=1&c=2"),
            "https%3A%2F%2Fexample.com%2Fa%3Fb%3D1%26c%3D2"
        );
    }
}
