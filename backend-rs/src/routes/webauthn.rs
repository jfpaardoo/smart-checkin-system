use axum::{
    extract::{rejection::JsonRejection, Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{delete, get, post},
    Json, Router,
};
use axum_extra::extract::cookie::CookieJar;
use base64::{
    engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD},
    Engine as _,
};
use chrono::{NaiveDateTime, Utc};
use p256::{
    ecdsa::{signature::Verifier, Signature, VerifyingKey},
    pkcs8::{DecodePublicKey, EncodePublicKey},
};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::FromRow;
use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

use crate::{
    error::{AppError, MessageResponse},
    routes::auth::{
        check_or_clear_lockout, complete_login_response_with_audit, extract_client_ip,
        find_user_for_auth,
    },
    security::auth::AuthUser,
    AppState,
};

const CHALLENGE_TTL_SECS: u64 = 120;
const MAX_CACHE_ENTRIES: usize = 10_000;
const PUBLIC_KEY_TYPE: &str = "public-key";
const PREFERRED: &str = "preferred";
const DEFAULT_DEVICE_TYPE: &str = "Biometric Device";
const LOCALHOST: &str = "localhost";

#[derive(Debug, Clone)]
struct ChallengeItem {
    expires_at: Instant,
    user_id: Option<i32>,
}

#[derive(Debug, Default)]
pub struct WebAuthnChallengeStore {
    challenges: Mutex<HashMap<String, ChallengeItem>>,
}

impl WebAuthnChallengeStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn generate_challenge(&self, user_id: Option<i32>) -> String {
        let mut guard = self.challenges.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        guard.retain(|_, item| now <= item.expires_at);

        // SEC-12: Bounded in-memory cache against exhaustion
        if guard.len() >= MAX_CACHE_ENTRIES {
            guard.clear();
        }

        let mut bytes = [0u8; 32];
        rand::rng().fill_bytes(&mut bytes);
        let challenge = URL_SAFE_NO_PAD.encode(bytes);

        guard.insert(
            challenge.clone(),
            ChallengeItem {
                expires_at: now + Duration::from_secs(CHALLENGE_TTL_SECS),
                user_id,
            },
        );
        challenge
    }

    pub fn validate_and_consume(&self, challenge: &str, expected_user_id: Option<i32>) -> bool {
        let trimmed = challenge.trim();
        if trimmed.is_empty() {
            return false;
        }
        let mut guard = self.challenges.lock().unwrap_or_else(|e| e.into_inner());
        let Some(item) = guard.remove(trimmed) else {
            return false;
        };
        if Instant::now() > item.expires_at {
            return false;
        }
        match (expected_user_id, item.user_id) {
            (Some(exp), Some(stored)) => exp == stored,
            _ => true,
        }
    }
}

#[derive(Debug, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct PasskeyDto {
    pub id: i32,
    pub credential_id: String,
    pub nickname: Option<String>,
    pub device_type: Option<String>,
    pub created_at: Option<NaiveDateTime>,
    pub last_used_at: Option<NaiveDateTime>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistrationOptionsResponse {
    pub challenge: String,
    pub rp: RpInfo,
    pub user: WebAuthnUserDetails,
    pub pub_key_cred_params: Vec<PubKeyCredParam>,
    pub authenticator_selection: AuthenticatorSelection,
    pub timeout: u64,
    pub attestation: &'static str,
    pub exclude_credentials: Vec<CredentialDescriptor>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RpInfo {
    pub name: String,
    pub id: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WebAuthnUserDetails {
    pub id: String,
    pub name: String,
    pub display_name: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PubKeyCredParam {
    #[serde(rename = "type")]
    pub cred_type: &'static str,
    pub alg: i32,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthenticatorSelection {
    pub authenticator_attachment: Option<String>,
    pub resident_key: &'static str,
    pub user_verification: &'static str,
    pub require_resident_key: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CredentialDescriptor {
    #[serde(rename = "type")]
    pub cred_type: &'static str,
    pub id: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistrationVerifyRequest {
    pub id: String,
    pub raw_id: String,
    #[serde(rename = "type")]
    pub cred_type: String,
    pub response: Option<RegistrationResponseData>,
    pub nickname: Option<String>,
    pub device_type: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistrationResponseData {
    #[serde(rename = "clientDataJSON")]
    pub client_data_json: Option<String>,
    pub attestation_object: Option<String>,
    pub public_key: Option<String>,
    pub authenticator_data: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LoginOptionsRequest {
    pub username: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginOptionsResponse {
    pub challenge: String,
    pub timeout: u64,
    pub rp_id: Option<String>,
    pub user_verification: &'static str,
    pub allow_credentials: Vec<CredentialDescriptor>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginVerifyRequest {
    pub id: String,
    pub raw_id: String,
    #[serde(rename = "type")]
    pub cred_type: String,
    pub response: Option<LoginResponseData>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginResponseData {
    #[serde(rename = "clientDataJSON")]
    pub client_data_json: Option<String>,
    pub authenticator_data: Option<String>,
    pub signature: Option<String>,
    pub user_handle: Option<String>,
}

#[derive(Debug, FromRow)]
struct UserSummaryRow {
    id: i32,
    username: String,
    first_name: String,
    last_name: String,
}

#[derive(Debug, FromRow)]
struct PasskeyLookupRow {
    id: i32,
    public_key: String,
    sign_count: Option<i64>,
    nickname: Option<String>,
    username: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct AuthDataResult {
    sign_count: i64,
    user_present: bool,
    user_verified: bool,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/auth/webauthn/register/options",
            post(get_register_options),
        )
        .route(
            "/api/v1/auth/webauthn/register/verify",
            post(verify_register),
        )
        .route(
            "/api/v1/auth/webauthn/login/options",
            post(get_login_options),
        )
        .route("/api/v1/auth/webauthn/login/verify", post(verify_login))
        .route("/api/v1/auth/webauthn/credentials", get(get_my_passkeys))
        .route(
            "/api/v1/auth/webauthn/credentials/{id}",
            delete(delete_passkey),
        )
}

async fn resolve_user_id(pool: &sqlx::PgPool, username: &str) -> Result<i32, AppError> {
    sqlx::query_scalar::<_, i32>("SELECT id FROM appusers WHERE username = $1")
        .bind(username)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| AppError::NotFound("Usuario no encontrado".to_string()))
}

async fn get_register_options(
    State(state): State<AppState>,
    auth_user: AuthUser,
) -> Result<Json<RegistrationOptionsResponse>, AppError> {
    let user = sqlx::query_as::<_, UserSummaryRow>(
        "SELECT id, username, first_name, last_name FROM appusers WHERE username = $1",
    )
    .bind(&auth_user.username)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("Usuario no encontrado".to_string()))?;

    let existing_ids: Vec<String> = sqlx::query_scalar(
        "SELECT credential_id FROM user_passkeys WHERE user_id = $1 ORDER BY id",
    )
    .bind(user.id)
    .fetch_all(&state.pool)
    .await?;

    let exclude_credentials = existing_ids
        .into_iter()
        .map(|id| CredentialDescriptor {
            cred_type: PUBLIC_KEY_TYPE,
            id,
        })
        .collect();

    let challenge = state.webauthn_challenges.generate_challenge(Some(user.id));
    let user_id_b64 = URL_SAFE_NO_PAD.encode(user.id.to_string().as_bytes());
    let rp_id = if state.config.webauthn_rp_id.eq_ignore_ascii_case(LOCALHOST) {
        None
    } else {
        Some(state.config.webauthn_rp_id.clone())
    };

    Ok(Json(RegistrationOptionsResponse {
        challenge,
        rp: RpInfo {
            name: state.config.webauthn_rp_name.clone(),
            id: rp_id,
        },
        user: WebAuthnUserDetails {
            id: user_id_b64,
            name: user.username,
            display_name: format!("{} {}", user.first_name, user.last_name),
        },
        pub_key_cred_params: vec![
            PubKeyCredParam {
                cred_type: PUBLIC_KEY_TYPE,
                alg: -7,
            },
            PubKeyCredParam {
                cred_type: PUBLIC_KEY_TYPE,
                alg: -257,
            },
            PubKeyCredParam {
                cred_type: PUBLIC_KEY_TYPE,
                alg: -8,
            },
        ],
        authenticator_selection: AuthenticatorSelection {
            authenticator_attachment: None,
            resident_key: PREFERRED,
            user_verification: PREFERRED,
            require_resident_key: false,
        },
        timeout: 60_000,
        attestation: "none",
        exclude_credentials,
    }))
}

async fn verify_register(
    State(state): State<AppState>,
    auth_user: AuthUser,
    headers: HeaderMap,
    Json(payload): Json<RegistrationVerifyRequest>,
) -> Result<(StatusCode, Json<PasskeyDto>), AppError> {
    if payload.id.trim().is_empty()
        || payload.raw_id.trim().is_empty()
        || payload.cred_type.trim().is_empty()
    {
        return Err(AppError::BadRequest(
            "Datos de credencial WebAuthn incompletos.".to_string(),
        ));
    }

    let Some(response_data) = payload.response.as_ref() else {
        return Err(AppError::BadRequest(
            "Datos de respuesta de autenticador inválidos.".to_string(),
        ));
    };
    let Some(client_data_json) = response_data
        .client_data_json
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    else {
        return Err(AppError::BadRequest(
            "Datos de respuesta de autenticador inválidos.".to_string(),
        ));
    };

    let user_id = resolve_user_id(&state.pool, &auth_user.username).await?;
    let _ = verify_client_data(&state, client_data_json, "webauthn.create", Some(user_id))
        .map_err(AppError::BadRequest)?;

    let raw_public_key = response_data
        .public_key
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            response_data
                .attestation_object
                .as_deref()
                .filter(|s| !s.trim().is_empty())
        })
        .unwrap_or(payload.id.as_str());

    let saved_public_key = normalize_public_key(raw_public_key);
    let device_type = payload
        .device_type
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_DEVICE_TYPE)
        .to_string();
    let nickname = payload
        .nickname
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| format!("Llave de Acceso ({device_type})"));

    let now = Utc::now().naive_utc();
    let saved = sqlx::query_as::<_, PasskeyDto>(
        "INSERT INTO user_passkeys (user_id, credential_id, public_key, sign_count, created_at, device_type, nickname, last_used_at, updated_at) VALUES ($1, $2, $3, 0, $4, $5, $6, $4, $4) RETURNING id, credential_id, nickname, device_type, created_at, last_used_at",
    )
    .bind(user_id)
    .bind(payload.id.trim())
    .bind(&saved_public_key)
    .bind(now)
    .bind(&device_type)
    .bind(&nickname)
    .fetch_one(&state.pool)
    .await?;

    let ip = extract_client_ip(&headers);
    let _ = state
        .audit
        .record(
            &state.pool,
            &state.ws,
            "PASSKEY_REGISTER",
            &auth_user.username,
            Some("User registered a new Passkey"),
            Some(&ip),
        )
        .await;

    tracing::info!(
        "Passkey registrada con éxito para el usuario: {} (ID: {})",
        auth_user.username,
        saved.id
    );
    Ok((StatusCode::CREATED, Json(saved)))
}

async fn get_login_options(
    State(state): State<AppState>,
    payload: Result<Json<LoginOptionsRequest>, JsonRejection>,
) -> Result<Json<LoginOptionsResponse>, AppError> {
    let req = match payload {
        Ok(Json(req)) => req,
        Err(JsonRejection::MissingJsonContentType(_) | JsonRejection::JsonSyntaxError(_)) => {
            LoginOptionsRequest::default()
        }
        Err(_) => {
            return Err(AppError::BadRequest(
                "JSON inválido en opciones WebAuthn.".to_string(),
            ));
        }
    };

    let mut target_user_id: Option<i32> = None;
    let mut allow_credentials: Vec<CredentialDescriptor> = Vec::new();

    if let Some(username) = req
        .username
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if let Some(uid) =
            sqlx::query_scalar::<_, i32>("SELECT id FROM appusers WHERE username = $1")
                .bind(username)
                .fetch_optional(&state.pool)
                .await?
        {
            target_user_id = Some(uid);
            let cred_ids: Vec<String> = sqlx::query_scalar(
                "SELECT credential_id FROM user_passkeys WHERE user_id = $1 ORDER BY id",
            )
            .bind(uid)
            .fetch_all(&state.pool)
            .await?;
            allow_credentials = cred_ids
                .into_iter()
                .map(|id| CredentialDescriptor {
                    cred_type: PUBLIC_KEY_TYPE,
                    id,
                })
                .collect();
        }
    }

    let challenge = state.webauthn_challenges.generate_challenge(target_user_id);
    let rp_id = if state.config.webauthn_rp_id.eq_ignore_ascii_case(LOCALHOST) {
        None
    } else {
        Some(state.config.webauthn_rp_id.clone())
    };

    Ok(Json(LoginOptionsResponse {
        challenge,
        timeout: 60_000,
        rp_id,
        user_verification: PREFERRED,
        allow_credentials,
    }))
}

async fn verify_login(
    State(state): State<AppState>,
    headers: HeaderMap,
    jar: CookieJar,
    Json(payload): Json<LoginVerifyRequest>,
) -> Response {
    match verify_login_inner(&state, &headers, jar, payload).await {
        Ok(resp) => resp,
        Err(PasskeyLoginError::Locked(msg)) => (
            StatusCode::FORBIDDEN,
            Json(MessageResponse { message: msg }),
        )
            .into_response(),
        Err(PasskeyLoginError::Failed(msg)) => {
            tracing::warn!("Error durante el inicio de sesión con Passkey: {}", msg);
            (
                StatusCode::BAD_REQUEST,
                Json(MessageResponse {
                    message: format!("Error en inicio de sesión biométrico: {msg}"),
                }),
            )
                .into_response()
        }
    }
}

enum PasskeyLoginError {
    Locked(String),
    Failed(String),
}

async fn verify_login_inner(
    state: &AppState,
    headers: &HeaderMap,
    jar: CookieJar,
    payload: LoginVerifyRequest,
) -> Result<Response, PasskeyLoginError> {
    if payload.id.trim().is_empty()
        || payload.raw_id.trim().is_empty()
        || payload.cred_type.trim().is_empty()
    {
        return Err(PasskeyLoginError::Failed(
            "Datos de autenticación WebAuthn inválidos.".to_string(),
        ));
    }

    let response_data = payload.response.as_ref().ok_or_else(|| {
        PasskeyLoginError::Failed("Datos de autenticación WebAuthn inválidos.".to_string())
    })?;
    let client_data_b64 = response_data
        .client_data_json
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| {
            PasskeyLoginError::Failed("Datos de autenticación WebAuthn inválidos.".to_string())
        })?;
    let auth_data_b64 = response_data
        .authenticator_data
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| {
            PasskeyLoginError::Failed(
                "Firma o datos de autenticacion WebAuthn no proporcionados.".to_string(),
            )
        })?;
    let signature_b64 = response_data
        .signature
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| {
            PasskeyLoginError::Failed(
                "Firma o datos de autenticacion WebAuthn no proporcionados.".to_string(),
            )
        })?;

    let passkey = sqlx::query_as::<_, PasskeyLookupRow>(
        r"
        SELECT pk.id, pk.public_key, pk.sign_count, pk.nickname, u.username
        FROM user_passkeys pk
        JOIN appusers u ON pk.user_id = u.id
        WHERE pk.credential_id = $1
        ",
    )
    .bind(payload.id.trim())
    .fetch_optional(&state.pool)
    .await
    .map_err(|e| PasskeyLoginError::Failed(format!("Error interno de base de datos: {e}")))?
    .ok_or_else(|| {
        PasskeyLoginError::Failed(
            "Credencial Passkey no encontrada o no vinculada a ningún usuario.".to_string(),
        )
    })?;

    let user = find_user_for_auth(&state.pool, &passkey.username)
        .await
        .map_err(|_| PasskeyLoginError::Failed("Error al cargar usuario de Passkey.".to_string()))?
        .ok_or_else(|| {
            PasskeyLoginError::Failed("Usuario vinculado a Passkey no encontrado.".to_string())
        })?;

    let origin_host = verify_client_data(state, client_data_b64, "webauthn.get", Some(user.id))
        .map_err(PasskeyLoginError::Failed)?;

    if user.is_approved == Some(false) {
        return Err(PasskeyLoginError::Failed(
            "Tu cuenta está pendiente de aprobación por un administrador.".to_string(),
        ));
    }

    if let Err(AppError::Forbidden(msg)) = check_or_clear_lockout(&state.pool, &user).await {
        return Err(PasskeyLoginError::Locked(msg));
    }

    let auth_data_bytes = decode_b64_flexible(auth_data_b64).map_err(|e| {
        PasskeyLoginError::Failed(format!(
            "Verificacion criptografica de Passkey fallida: {e}"
        ))
    })?;
    let client_data_bytes = decode_b64_flexible(client_data_b64).map_err(|e| {
        PasskeyLoginError::Failed(format!(
            "Verificacion criptografica de Passkey fallida: {e}"
        ))
    })?;
    let signature_bytes = decode_b64_flexible(signature_b64).map_err(|e| {
        PasskeyLoginError::Failed(format!(
            "Verificacion criptografica de Passkey fallida: {e}"
        ))
    })?;

    let verifying_key = parse_webauthn_public_key(&passkey.public_key).map_err(|e| {
        PasskeyLoginError::Failed(format!(
            "Verificacion criptografica de Passkey fallida: {e}"
        ))
    })?;
    let expected_rp_id = if state.config.webauthn_rp_id.eq_ignore_ascii_case(LOCALHOST) {
        origin_host.as_deref().unwrap_or(LOCALHOST)
    } else {
        state.config.webauthn_rp_id.as_str()
    };
    let auth_result =
        parse_and_verify_auth_data(&auth_data_bytes, expected_rp_id, false).map_err(|e| {
            PasskeyLoginError::Failed(format!(
                "Verificacion criptografica de Passkey fallida: {e}"
            ))
        })?;
    verify_webauthn_assertion_signature(
        &verifying_key,
        &auth_data_bytes,
        &client_data_bytes,
        &signature_bytes,
    )
    .map_err(|e| {
        PasskeyLoginError::Failed(format!(
            "Verificacion criptografica de Passkey fallida: {e}"
        ))
    })?;

    let stored_count = passkey.sign_count.unwrap_or(0);
    if stored_count > 0 && auth_result.sign_count > 0 && auth_result.sign_count <= stored_count {
        tracing::warn!(
            "Alerta de seguridad WebAuthn: signCount recibido ({}) no supera el almacenado ({}) para {}",
            auth_result.sign_count,
            stored_count,
            user.username
        );
        return Err(PasskeyLoginError::Failed(
            "Aserción de seguridad sospechosa: contador de firma WebAuthn no incrementó."
                .to_string(),
        ));
    }

    let new_sign_count = if auth_result.sign_count > 0 {
        auth_result.sign_count
    } else {
        stored_count + 1
    };
    let now = Utc::now().naive_utc();
    sqlx::query(
        "UPDATE user_passkeys SET sign_count = $1, last_used_at = $2, updated_at = $2 WHERE id = $3",
    )
    .bind(new_sign_count)
    .bind(now)
    .bind(passkey.id)
    .execute(&state.pool)
    .await
    .map_err(|e| PasskeyLoginError::Failed(format!("Error al actualizar contador de Passkey: {e}")))?;

    tracing::info!(
        "Autenticación con Passkey exitosa para el usuario: {} usando la llave: {}",
        user.username,
        passkey.nickname.as_deref().unwrap_or("Passkey")
    );

    complete_login_response_with_audit(
        state,
        headers,
        jar,
        &user,
        true,
        "Passkey / FIDO2",
        "PASSKEY_LOGIN",
        "User authenticated via Passkey",
    )
    .await
    .map_err(|e| PasskeyLoginError::Failed(format!("Error emitiendo sesión: {e:?}")))
}

async fn get_my_passkeys(
    State(state): State<AppState>,
    auth_user: AuthUser,
) -> Result<Json<Vec<PasskeyDto>>, AppError> {
    let user_id = resolve_user_id(&state.pool, &auth_user.username).await?;
    let passkeys = sqlx::query_as::<_, PasskeyDto>(
        "SELECT id, credential_id, nickname, device_type, created_at, last_used_at FROM user_passkeys WHERE user_id = $1 ORDER BY id ASC",
    )
    .bind(user_id)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(passkeys))
}

async fn delete_passkey(
    State(state): State<AppState>,
    auth_user: AuthUser,
    headers: HeaderMap,
    Path(id): Path<i32>,
) -> Result<Json<MessageResponse>, AppError> {
    let user_id = resolve_user_id(&state.pool, &auth_user.username).await?;
    let result = sqlx::query("DELETE FROM user_passkeys WHERE id = $1 AND user_id = $2")
        .bind(id)
        .bind(user_id)
        .execute(&state.pool)
        .await?;

    if result.rows_affected() == 0 {
        return Err(AppError::NotFound(
            "Llave de acceso no encontrada.".to_string(),
        ));
    }

    let ip = extract_client_ip(&headers);
    let _ = state
        .audit
        .record(
            &state.pool,
            &state.ws,
            "PASSKEY_DELETE",
            &auth_user.username,
            Some("User deleted a Passkey"),
            Some(&ip),
        )
        .await;

    tracing::info!(
        "Passkey eliminada con éxito: ID {} para el usuario ID {}",
        id,
        user_id
    );
    Ok(Json(MessageResponse {
        message: "Llave de acceso eliminada correctamente.".to_string(),
    }))
}

fn verify_client_data(
    state: &AppState,
    client_data_b64: &str,
    expected_type: &str,
    expected_user_id: Option<i32>,
) -> Result<Option<String>, String> {
    let decoded = decode_b64_flexible(client_data_b64)
        .map_err(|_| "Error al verificar los datos del cliente WebAuthn.".to_string())?;
    let root: serde_json::Value = serde_json::from_slice(&decoded)
        .map_err(|_| "Error al verificar los datos del cliente WebAuthn.".to_string())?;

    let op_type = root.get("type").and_then(|v| v.as_str()).unwrap_or("");
    if op_type != expected_type {
        return Err(format!("Tipo de operación WebAuthn no válida: {op_type}"));
    }

    let challenge = root.get("challenge").and_then(|v| v.as_str()).unwrap_or("");
    if !state
        .webauthn_challenges
        .validate_and_consume(challenge, expected_user_id)
    {
        return Err("El desafío criptográfico (challenge) ha expirado o es inválido.".to_string());
    }

    let mut origin_host: Option<String> = None;
    if let Some(origin) = root
        .get("origin")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if !is_origin_allowed(
            origin,
            &state.config.webauthn_rp_id,
            &state.config.frontend_url,
            &state.config.cors_allowed_origins,
        ) {
            return Err(format!(
                "Origen de la petición WebAuthn no autorizado: {origin}"
            ));
        }
        origin_host = extract_host_from_origin(origin);
    }

    Ok(origin_host)
}

fn extract_host_from_origin(origin: &str) -> Option<String> {
    let trimmed = origin.trim();
    let (_, rest) = trimmed.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next()?.trim();
    if authority.is_empty() {
        return None;
    }
    let host = if let Some(after_bracket) = authority.strip_prefix('[') {
        let (ipv6, _) = after_bracket.split_once(']')?;
        ipv6
    } else {
        authority.split(':').next()?
    };
    let host = host.trim().to_ascii_lowercase();
    if host.is_empty() {
        None
    } else {
        Some(host)
    }
}

fn is_origin_allowed(
    client_origin: &str,
    rp_id: &str,
    frontend_url: &str,
    allowed_origins: &[String],
) -> bool {
    let normalized = client_origin.trim().to_ascii_lowercase();
    if normalized.is_empty() {
        return false;
    }

    if rp_id.eq_ignore_ascii_case(LOCALHOST)
        && (normalized.starts_with("http://localhost:")
            || normalized == "http://localhost"
            || normalized.starts_with("http://127.0.0.1:")
            || normalized == "http://127.0.0.1")
    {
        return true;
    }

    if !rp_id.eq_ignore_ascii_case(LOCALHOST) && !rp_id.trim().is_empty() {
        let expected_https = format!("https://{}", rp_id.trim().to_ascii_lowercase());
        if normalized == expected_https {
            return true;
        }
    }

    let normalized_frontend = frontend_url
        .trim()
        .trim_end_matches('/')
        .to_ascii_lowercase();
    if !normalized_frontend.is_empty() && normalized == normalized_frontend {
        return true;
    }

    allowed_origins.iter().any(|pattern| {
        let pat = pattern.trim().trim_end_matches('/').to_ascii_lowercase();
        if pat.is_empty() {
            return false;
        }
        if let Some((prefix, suffix)) = pat.split_once('*') {
            normalized.starts_with(prefix) && normalized.ends_with(suffix)
        } else {
            normalized == pat
        }
    })
}

pub fn decode_b64_flexible(input: &str) -> Result<Vec<u8>, String> {
    let sanitized: String = input.chars().filter(|c| !c.is_whitespace()).collect();
    if sanitized.is_empty() {
        return Err("Cadena base64 vacía".to_string());
    }

    for engine in [&URL_SAFE_NO_PAD, &URL_SAFE, &STANDARD_NO_PAD, &STANDARD] {
        if let Ok(bytes) = engine.decode(&sanitized) {
            return Ok(bytes);
        }
    }
    Err("No se pudo decodificar cadena Base64/Base64URL".to_string())
}

pub fn normalize_public_key(raw_key: &str) -> String {
    match parse_p256_verifying_key(raw_key) {
        Ok(vk) => match vk.to_public_key_der() {
            Ok(der) => URL_SAFE_NO_PAD.encode(der.as_bytes()),
            Err(_) => raw_key.to_string(),
        },
        Err(_) => raw_key.to_string(),
    }
}

pub enum WebAuthnPublicKey {
    EcP256(VerifyingKey),
    RsaPkcs1Der(Vec<u8>),
    Ed25519(Vec<u8>),
}

const RSA_ENCRYPTION_OID: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01];
const ED25519_OID: &[u8] = &[0x2b, 0x65, 0x70];

fn read_der_tlv<'a>(data: &'a [u8], pos: &mut usize) -> Option<(u8, &'a [u8])> {
    let tag = *data.get(*pos)?;
    *pos += 1;
    let first_len = *data.get(*pos)?;
    *pos += 1;
    let len = if first_len & 0x80 == 0 {
        usize::from(first_len)
    } else {
        let count = usize::from(first_len & 0x7f);
        if count == 0 || count > 2 {
            return None;
        }
        let mut acc = 0usize;
        for _ in 0..count {
            let b = *data.get(*pos)?;
            *pos += 1;
            acc = (acc << 8) | usize::from(b);
        }
        acc
    };
    let end = pos.checked_add(len)?;
    let value = data.get(*pos..end)?;
    *pos = end;
    Some((tag, value))
}

fn extract_spki_key(der: &[u8]) -> Option<WebAuthnPublicKey> {
    let mut outer_pos = 0;
    let (seq_tag, seq_val) = read_der_tlv(der, &mut outer_pos)?;
    if seq_tag != 0x30 || outer_pos != der.len() {
        return None;
    }

    let mut inner_pos = 0;
    let (alg_tag, alg_val) = read_der_tlv(seq_val, &mut inner_pos)?;
    let (bit_tag, bit_val) = read_der_tlv(seq_val, &mut inner_pos)?;
    if alg_tag != 0x30 || bit_tag != 0x03 || inner_pos != seq_val.len() {
        return None;
    }

    let payload = bit_val.strip_prefix(&[0x00])?;

    let mut alg_pos = 0;
    let (oid_tag, oid_val) = read_der_tlv(alg_val, &mut alg_pos)?;
    if oid_tag != 0x06 {
        return None;
    }

    if oid_val == RSA_ENCRYPTION_OID {
        return Some(WebAuthnPublicKey::RsaPkcs1Der(payload.to_vec()));
    }
    if oid_val == ED25519_OID && payload.len() == 32 {
        return Some(WebAuthnPublicKey::Ed25519(payload.to_vec()));
    }

    None
}

fn is_raw_rsa_pkcs1_der(bytes: &[u8]) -> bool {
    let mut outer_pos = 0;
    let Some((0x30, seq_val)) = read_der_tlv(bytes, &mut outer_pos) else {
        return false;
    };
    if outer_pos != bytes.len() {
        return false;
    }
    let mut inner_pos = 0;
    let Some((0x02, _n)) = read_der_tlv(seq_val, &mut inner_pos) else {
        return false;
    };
    let Some((0x02, _e)) = read_der_tlv(seq_val, &mut inner_pos) else {
        return false;
    };
    inner_pos == seq_val.len()
}

pub fn parse_webauthn_public_key(pub_key_b64: &str) -> Result<WebAuthnPublicKey, String> {
    if let Ok(vk) = parse_p256_verifying_key(pub_key_b64) {
        return Ok(WebAuthnPublicKey::EcP256(vk));
    }

    let bytes = decode_b64_flexible(pub_key_b64)?;
    if let Some(key) = extract_spki_key(&bytes) {
        return Ok(key);
    }

    if is_raw_rsa_pkcs1_der(&bytes) {
        return Ok(WebAuthnPublicKey::RsaPkcs1Der(bytes));
    }

    Err(
        "Formato de clave pública WebAuthn no soportado (se esperaba P-256, RSA RS256 o Ed25519)"
            .to_string(),
    )
}

fn verify_webauthn_assertion_signature(
    public_key: &WebAuthnPublicKey,
    auth_data: &[u8],
    client_data_json: &[u8],
    signature_bytes: &[u8],
) -> Result<(), String> {
    match public_key {
        WebAuthnPublicKey::EcP256(vk) => {
            verify_assertion_signature(vk, auth_data, client_data_json, signature_bytes)
        }
        WebAuthnPublicKey::RsaPkcs1Der(pkcs1_der) => {
            if signature_bytes.is_empty() {
                return Err("Firma WebAuthn vacía".to_string());
            }
            let client_data_hash = Sha256::digest(client_data_json);
            let mut signed_data = Vec::with_capacity(auth_data.len() + client_data_hash.len());
            signed_data.extend_from_slice(auth_data);
            signed_data.extend_from_slice(&client_data_hash);

            ring::signature::UnparsedPublicKey::new(
                &ring::signature::RSA_PKCS1_2048_8192_SHA256,
                pkcs1_der.as_slice(),
            )
            .verify(&signed_data, signature_bytes)
            .map_err(|_| "Firma criptográfica RSA (RS256) WebAuthn inválida".to_string())
        }
        WebAuthnPublicKey::Ed25519(raw) => {
            if signature_bytes.is_empty() {
                return Err("Firma WebAuthn vacía".to_string());
            }
            let client_data_hash = Sha256::digest(client_data_json);
            let mut signed_data = Vec::with_capacity(auth_data.len() + client_data_hash.len());
            signed_data.extend_from_slice(auth_data);
            signed_data.extend_from_slice(&client_data_hash);

            ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, raw.as_slice())
                .verify(&signed_data, signature_bytes)
                .map_err(|_| "Firma criptográfica Ed25519 WebAuthn inválida".to_string())
        }
    }
}

pub fn parse_p256_verifying_key(pub_key_b64: &str) -> Result<VerifyingKey, String> {
    let bytes = decode_b64_flexible(pub_key_b64)?;

    if let Ok(vk) = VerifyingKey::from_public_key_der(&bytes) {
        return Ok(vk);
    }

    if bytes.len() == 65 && bytes[0] == 0x04 {
        if let Ok(vk) = VerifyingKey::from_sec1_bytes(&bytes) {
            return Ok(vk);
        }
    }

    if let Some((x, y)) = parse_cose_p256_xy(&bytes) {
        let mut sec1 = [0u8; 65];
        sec1[0] = 0x04;
        sec1[1..33].copy_from_slice(&x);
        sec1[33..65].copy_from_slice(&y);
        if let Ok(vk) = VerifyingKey::from_sec1_bytes(&sec1) {
            return Ok(vk);
        }
    }

    Err(
        "Formato de clave pública WebAuthn no soportado (se esperaba SPKI DER, SEC1 o COSE P-256)"
            .to_string(),
    )
}

fn parse_cose_p256_xy(cbor: &[u8]) -> Option<([u8; 32], [u8; 32])> {
    let mut pos = 0;
    let map_len = read_cbor_map_len(cbor, &mut pos)?;
    let mut x: Option<[u8; 32]> = None;
    let mut y: Option<[u8; 32]> = None;

    for _ in 0..map_len {
        let key = read_cbor_item(cbor, &mut pos)?;
        let val = read_cbor_item(cbor, &mut pos)?;
        match (key, val) {
            (CborVal::Int(-2), CborVal::Bytes(b)) if b.len() == 32 => {
                let mut arr = [0u8; 32];
                arr.copy_from_slice(&b);
                x = Some(arr);
            }
            (CborVal::Int(-3), CborVal::Bytes(b)) if b.len() == 32 => {
                let mut arr = [0u8; 32];
                arr.copy_from_slice(&b);
                y = Some(arr);
            }
            _ => {}
        }
    }
    Some((x?, y?))
}

enum CborVal {
    Int(i64),
    Bytes(Vec<u8>),
    Other,
}

fn read_cbor_head(data: &[u8], pos: &mut usize) -> Option<(u8, usize)> {
    let first = *data.get(*pos)?;
    *pos += 1;
    let major = first >> 5;
    let add = first & 0x1f;
    let val = match add {
        0..=23 => usize::from(add),
        24 => {
            let b = *data.get(*pos)?;
            *pos += 1;
            usize::from(b)
        }
        25 => {
            let slice = data.get(*pos..*pos + 2)?;
            *pos += 2;
            usize::from(u16::from_be_bytes([slice[0], slice[1]]))
        }
        26 => {
            let slice = data.get(*pos..*pos + 4)?;
            *pos += 4;
            u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]) as usize
        }
        _ => return None,
    };
    Some((major, val))
}

fn read_cbor_map_len(data: &[u8], pos: &mut usize) -> Option<usize> {
    let (major, len) = read_cbor_head(data, pos)?;
    if major == 5 {
        Some(len)
    } else {
        None
    }
}

fn read_cbor_item(data: &[u8], pos: &mut usize) -> Option<CborVal> {
    let (major, arg) = read_cbor_head(data, pos)?;
    match major {
        0 => Some(CborVal::Int(i64::try_from(arg).ok()?)),
        1 => Some(CborVal::Int(-1 - i64::try_from(arg).ok()?)),
        2 => {
            let end = pos.checked_add(arg)?;
            let slice = data.get(*pos..end)?;
            *pos = end;
            Some(CborVal::Bytes(slice.to_vec()))
        }
        3 => {
            let end = pos.checked_add(arg)?;
            if end > data.len() {
                return None;
            }
            *pos = end;
            Some(CborVal::Other)
        }
        4 => {
            for _ in 0..arg {
                read_cbor_item(data, pos)?;
            }
            Some(CborVal::Other)
        }
        5 => {
            for _ in 0..arg {
                read_cbor_item(data, pos)?;
                read_cbor_item(data, pos)?;
            }
            Some(CborVal::Other)
        }
        6 => {
            read_cbor_item(data, pos)?;
            Some(CborVal::Other)
        }
        7 => Some(CborVal::Other),
        _ => None,
    }
}

fn parse_and_verify_auth_data(
    auth_data: &[u8],
    expected_rp_id: &str,
    require_uv: bool,
) -> Result<AuthDataResult, String> {
    if auth_data.len() < 37 {
        return Err("authenticatorData inválido o truncado (< 37 bytes)".to_string());
    }

    let rp_hash = &auth_data[..32];
    let expected_hash = Sha256::digest(expected_rp_id.as_bytes());
    let mut rp_matches = rp_hash == expected_hash.as_slice();
    if !rp_matches && expected_rp_id.eq_ignore_ascii_case(LOCALHOST) {
        let loopback_hash = Sha256::digest(b"127.0.0.1");
        rp_matches = rp_hash == loopback_hash.as_slice();
    }
    if !rp_matches {
        return Err(format!(
            "RP ID Hash no coincide con el dominio esperado ({expected_rp_id})"
        ));
    }

    let flags = auth_data[32];
    let user_present = (flags & 0x01) != 0;
    let user_verified = (flags & 0x04) != 0;
    if !user_present {
        return Err("La bandera User Present (UP) no está activa en authenticatorData".to_string());
    }
    if require_uv && !user_verified {
        return Err(
            "La verificación biométrica/PIN de usuario (UV) es requerida pero no se realizó"
                .to_string(),
        );
    }

    let sign_count =
        u32::from_be_bytes([auth_data[33], auth_data[34], auth_data[35], auth_data[36]]) as i64;
    Ok(AuthDataResult {
        sign_count,
        user_present,
        user_verified,
    })
}

fn verify_assertion_signature(
    verifying_key: &VerifyingKey,
    auth_data: &[u8],
    client_data_json: &[u8],
    signature_bytes: &[u8],
) -> Result<(), String> {
    if signature_bytes.is_empty() {
        return Err("Firma WebAuthn vacía".to_string());
    }

    let client_data_hash = Sha256::digest(client_data_json);
    let mut signed_data = Vec::with_capacity(auth_data.len() + client_data_hash.len());
    signed_data.extend_from_slice(auth_data);
    signed_data.extend_from_slice(&client_data_hash);

    let signature = if let Ok(der_sig) = Signature::from_der(signature_bytes) {
        der_sig
    } else if signature_bytes.len() == 64 {
        Signature::from_slice(signature_bytes)
            .map_err(|e| format!("Firma P1363 ECDSA inválida: {e}"))?
    } else {
        return Err("Firma criptográfica ECDSA inválida o malformada".to_string());
    };

    verifying_key
        .verify(&signed_data, &signature)
        .map_err(|_| "Firma criptográfica de aserción WebAuthn inválida".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::ecdsa::{signature::Signer, SigningKey};

    fn test_signing_key() -> SigningKey {
        let raw = [0x42u8; 32];
        SigningKey::from_slice(&raw).expect("valid fixed test key")
    }

    #[test]
    fn challenge_store_single_use_and_user_binding() {
        let store = WebAuthnChallengeStore::new();
        let ch = store.generate_challenge(Some(10));

        // Mismatched user must fail and consume challenge (single-use anti-replay)
        assert!(!store.validate_and_consume(&ch, Some(99)));
        assert!(!store.validate_and_consume(&ch, Some(10)));

        let ch2 = store.generate_challenge(Some(10));
        assert!(store.validate_and_consume(&ch2, Some(10)));
        assert!(!store.validate_and_consume(&ch2, Some(10)));

        // Unbound login challenge accepts any matching credential user
        let ch3 = store.generate_challenge(None);
        assert!(store.validate_and_consume(&ch3, Some(77)));
    }

    #[test]
    fn p256_spki_raw_sec1_and_cose_key_parsing() {
        let sk = test_signing_key();
        let vk = sk.verifying_key();

        // 1. SPKI DER round-trip
        let spki_der = vk.to_public_key_der().unwrap();
        let spki_b64 = URL_SAFE_NO_PAD.encode(spki_der.as_bytes());
        let parsed_spki = parse_p256_verifying_key(&spki_b64).unwrap();
        assert_eq!(parsed_spki, *vk);
        assert_eq!(normalize_public_key(&spki_b64), spki_b64);

        // 2. Uncompressed SEC1 65 bytes
        let encoded_point = vk.to_encoded_point(false);
        let sec1_bytes = encoded_point.as_bytes();
        assert_eq!(sec1_bytes.len(), 65);
        let sec1_b64 = URL_SAFE_NO_PAD.encode(sec1_bytes);
        let parsed_sec1 = parse_p256_verifying_key(&sec1_b64).unwrap();
        assert_eq!(parsed_sec1, *vk);

        // 3. COSE_Key CBOR map: {1: 2, 3: -7, -1: 1, -2: x(32), -3: y(32)}
        let mut cose = vec![
            0xa5, // map(5)
            0x01, 0x02, // kty: EC2
            0x03, 0x26, // alg: -7 (ES256)
            0x20, 0x01, // crv: 1 (P-256)
            0x21, 0x58, 0x20, // -2: bytes(32)
        ];
        cose.extend_from_slice(&sec1_bytes[1..33]);
        cose.extend_from_slice(&[0x22, 0x58, 0x20]); // -3: bytes(32)
        cose.extend_from_slice(&sec1_bytes[33..65]);
        let cose_b64 = URL_SAFE_NO_PAD.encode(&cose);
        let parsed_cose = parse_p256_verifying_key(&cose_b64).unwrap();
        assert_eq!(parsed_cose, *vk);
    }

    #[test]
    fn auth_data_verification_rp_hash_flags_and_sign_count() {
        let mut auth_data = Vec::new();
        auth_data.extend_from_slice(&Sha256::digest(b"localhost"));
        auth_data.push(0x05); // UP | UV
        auth_data.extend_from_slice(&42u32.to_be_bytes());

        let parsed = parse_and_verify_auth_data(&auth_data, "localhost", true).unwrap();
        assert_eq!(parsed.sign_count, 42);
        assert!(parsed.user_present);
        assert!(parsed.user_verified);

        // Wrong RP hash rejected
        let mut bad_rp = auth_data.clone();
        bad_rp[0] ^= 0xff;
        assert!(parse_and_verify_auth_data(&bad_rp, "localhost", false).is_err());

        // Missing UP rejected
        let mut no_up = auth_data.clone();
        no_up[32] = 0x00;
        assert!(parse_and_verify_auth_data(&no_up, "localhost", false).is_err());
    }

    #[test]
    fn assertion_signature_verification_der_and_p1363_and_tamper_rejected() {
        let sk = test_signing_key();
        let vk = sk.verifying_key();

        let mut auth_data = Vec::new();
        auth_data.extend_from_slice(&Sha256::digest(b"localhost"));
        auth_data.push(0x01);
        auth_data.extend_from_slice(&1u32.to_be_bytes());

        let client_data_json =
            br#"{"type":"webauthn.get","challenge":"abc","origin":"http://localhost:3000"}"#;
        let mut signed = auth_data.clone();
        signed.extend_from_slice(&Sha256::digest(client_data_json));

        let sig: Signature = sk.sign(&signed);
        let der = sig.to_der();
        verify_assertion_signature(vk, &auth_data, client_data_json, der.as_bytes()).unwrap();
        verify_assertion_signature(vk, &auth_data, client_data_json, sig.to_bytes().as_slice())
            .unwrap();

        // Tampered clientDataJSON rejected
        let tampered_client =
            br#"{"type":"webauthn.get","challenge":"abd","origin":"http://localhost:3000"}"#;
        assert!(
            verify_assertion_signature(vk, &auth_data, tampered_client, der.as_bytes()).is_err()
        );
    }

    #[test]
    fn extract_host_from_origin_handles_render_localhost_and_invalid() {
        assert_eq!(
            extract_host_from_origin("https://smart-checkin-system.onrender.com"),
            Some("smart-checkin-system.onrender.com".to_string())
        );
        assert_eq!(
            extract_host_from_origin("https://smart-checkin-system.onrender.com/"),
            Some("smart-checkin-system.onrender.com".to_string())
        );
        assert_eq!(
            extract_host_from_origin("http://localhost:3000"),
            Some("localhost".to_string())
        );
        assert_eq!(
            extract_host_from_origin("http://[::1]:3000/login"),
            Some("::1".to_string())
        );
        assert_eq!(extract_host_from_origin("invalid-origin"), None);
        assert_eq!(extract_host_from_origin(""), None);
    }

    #[test]
    fn extract_spki_key_supports_rsa_and_ed25519_with_ring_verification() {
        use ring::signature::{Ed25519KeyPair, KeyPair};

        // Synthetic RSA SPKI DER: SEQUENCE { SEQUENCE { OID rsaEncryption, NULL }, BIT STRING (0x00 || PKCS#1) }
        let rsa_spki = vec![
            0x30, 0x18, 0x30, 0x0d, 0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01,
            0x01, 0x05, 0x00, 0x03, 0x07, 0x00, 0x30, 0x04, 0x02, 0x00, 0x02, 0x00,
        ];
        match extract_spki_key(&rsa_spki) {
            Some(WebAuthnPublicKey::RsaPkcs1Der(der)) => {
                assert_eq!(der, vec![0x30, 0x04, 0x02, 0x00, 0x02, 0x00]);
            }
            _ => panic!("expected RSA PKCS#1 key"),
        }

        // Real Ed25519 keypair wrapped in SPKI DER
        let kp = Ed25519KeyPair::from_seed_unchecked(&[7u8; 32]).unwrap();
        let pub_bytes = kp.public_key().as_ref();
        let mut ed_spki = vec![
            0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00,
        ];
        ed_spki.extend_from_slice(pub_bytes);

        let parsed =
            parse_webauthn_public_key(&URL_SAFE_NO_PAD.encode(&ed_spki)).expect("ed25519 spki");
        let auth_data = b"authenticator-data-sample-37-bytes-ok";
        let client_data_json =
            br#"{"type":"webauthn.get","challenge":"abc","origin":"https://smart-checkin-system.onrender.com"}"#;
        let client_hash = Sha256::digest(client_data_json);
        let mut signed = Vec::with_capacity(auth_data.len() + client_hash.len());
        signed.extend_from_slice(auth_data);
        signed.extend_from_slice(&client_hash);
        let sig = kp.sign(&signed);

        verify_webauthn_assertion_signature(&parsed, auth_data, client_data_json, sig.as_ref())
            .expect("valid Ed25519 assertion should verify");
        assert!(verify_webauthn_assertion_signature(
            &parsed,
            auth_data,
            br#"{"type":"webauthn.get","challenge":"tampered"}"#,
            sig.as_ref()
        )
        .is_err());
    }
}
