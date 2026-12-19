use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use chrono::{DateTime, Duration, NaiveDateTime, Utc};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{json, Value};
use sqlx::{FromRow, PgPool};

use crate::{
    error::AppError,
    routes::{
        formations::{complete_user_checkout, register_user_checkin},
        users::{fetch_user_by_username, PageResponse, UserDto},
    },
    security::auth::AuthUser,
    AppState,
};

const MAX_OFFLINE_BATCH: usize = 50;
const MAX_OFFLINE_SIGNATURE_LEN: usize = 500_000;
const DEFAULT_GEOFENCE_RADIUS_METERS: i32 = 50;

#[derive(Debug, Clone, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct CheckinDto {
    pub id: i32,
    pub check_in_date: NaiveDateTime,
    pub check_in_type: String,
    pub signature: Option<String>,
    pub is_auto_checkout: Option<bool>,
    pub is_rectified: Option<bool>,
    #[serde(rename = "rectifiedCheckOutDate")]
    pub rectified_checkout_date: Option<NaiveDateTime>,
    pub rectification_notes: Option<String>,
    pub is_offline: Option<bool>,
    pub offline_timestamp: Option<NaiveDateTime>,
    pub offline_qr_hash: Option<String>,
    pub offline_event_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckinResponseDto {
    pub id: i32,
    pub check_in_date: NaiveDateTime,
    pub check_in_type: String,
    pub user_id: i32,
    pub username: String,
    pub has_signature: bool,
    pub is_auto_checkout: Option<bool>,
    pub is_rectified: Option<bool>,
    #[serde(rename = "rectifiedCheckOutDate")]
    pub rectified_checkout_date: Option<NaiveDateTime>,
    pub is_offline: Option<bool>,
    pub offline_timestamp: Option<NaiveDateTime>,
}

#[derive(Debug, FromRow)]
struct CheckinWithUserRow {
    id: i32,
    check_in_date: NaiveDateTime,
    check_in_type: String,
    user_id: i32,
    signature: Option<String>,
    is_auto_checkout: Option<bool>,
    is_rectified: Option<bool>,
    rectified_checkout_date: Option<NaiveDateTime>,
    rectification_notes: Option<String>,
    is_offline: Option<bool>,
    offline_timestamp: Option<NaiveDateTime>,
}

#[derive(Debug, FromRow)]
struct TargetFormationRow {
    id: i32,
    name: String,
    status: Option<String>,
    is_closed: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct HistoryParams {
    page: Option<i64>,
    size: Option<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CheckinRequest {
    check_in_type: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct QrCheckinRequest {
    token: String,
    formation_id: Option<Value>,
    signature: Option<String>,
    user_lat: Option<f64>,
    user_lng: Option<f64>,
    within_working_hours: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OfflineCheckinRequest {
    #[allow(dead_code)]
    user_lat: Option<f64>,
    #[allow(dead_code)]
    user_lng: Option<f64>,
    signature: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_naive_dt")]
    offline_timestamp: Option<NaiveDateTime>,
    qr_hash: Option<String>,
    offline_event_id: Option<String>,
    #[allow(dead_code)]
    check_in_type: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RectifyCheckinRequest {
    #[serde(default, deserialize_with = "deserialize_opt_naive_dt")]
    rectified_date: Option<NaiveDateTime>,
    signature: Option<String>,
    notes: Option<String>,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/checkins", post(manual_checkin))
        .route("/api/v1/checkins/my-history", get(get_my_history))
        .route("/api/v1/checkins/qr-fichaje", post(qr_checkin))
        .route("/api/v1/checkins/offline-batch", post(offline_batch))
        .route(
            "/api/v1/checkins/pending-rectifications",
            get(get_pending_rectifications),
        )
        .route("/api/v1/checkins/{id}/rectify", post(rectify_checkin))
}

fn deserialize_opt_naive_dt<'de, D>(deserializer: D) -> Result<Option<NaiveDateTime>, D::Error>
where
    D: Deserializer<'de>,
{
    let opt = Option::<String>::deserialize(deserializer)?;
    let Some(raw) = opt else {
        return Ok(None);
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if let Ok(dt) = NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%dT%H:%M:%S%.f") {
        return Ok(Some(dt));
    }
    if let Ok(dt) = NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%dT%H:%M:%S") {
        return Ok(Some(dt));
    }
    if let Ok(dt) = NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%dT%H:%M") {
        return Ok(Some(dt));
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(trimmed) {
        return Ok(Some(dt.naive_utc()));
    }
    Err(serde::de::Error::custom(format!(
        "Formato de fecha inválido: {trimmed}"
    )))
}

async fn get_my_history(
    State(state): State<AppState>,
    user: AuthUser,
    Query(params): Query<HistoryParams>,
) -> Result<Response, AppError> {
    let current = fetch_user_by_username(&state.pool, &user.username)
        .await?
        .ok_or_else(|| AppError::NotFound("Usuario no encontrado.".to_string()))?;

    if let Some(page_num) = params.page {
        let page = page_num.max(0);
        let size = params.size.unwrap_or(10).clamp(1, 200);
        let offset = page * size;

        let total_elements =
            sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM checkins WHERE user_id = $1")
                .bind(current.id)
                .fetch_one(&state.pool)
                .await?;

        let content = sqlx::query_as::<_, CheckinDto>(
            r"
            SELECT id, check_in_date, check_in_type, signature,
                   is_auto_checkout, is_rectified, rectified_checkout_date,
                   rectification_notes, is_offline, offline_timestamp,
                   offline_qr_hash, offline_event_id
            FROM checkins
            WHERE user_id = $1
            ORDER BY check_in_date DESC, id DESC
            LIMIT $2 OFFSET $3
            ",
        )
        .bind(current.id)
        .bind(size)
        .bind(offset)
        .fetch_all(&state.pool)
        .await?;

        let total_pages = if total_elements == 0 {
            0
        } else {
            (total_elements + size - 1) / size
        };
        let empty = content.is_empty();
        return Ok(Json(PageResponse {
            content,
            total_elements,
            total_pages,
            number: page,
            size,
            first: page == 0,
            last: total_pages == 0 || page + 1 >= total_pages,
            empty,
        })
        .into_response());
    }

    let list = sqlx::query_as::<_, CheckinDto>(
        r"
        SELECT id, check_in_date, check_in_type, signature,
               is_auto_checkout, is_rectified, rectified_checkout_date,
               rectification_notes, is_offline, offline_timestamp,
               offline_qr_hash, offline_event_id
        FROM checkins
        WHERE user_id = $1
        ORDER BY check_in_date DESC, id DESC
        ",
    )
    .bind(current.id)
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(list).into_response())
}

async fn manual_checkin(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<CheckinRequest>,
) -> Result<(StatusCode, Json<CheckinDto>), AppError> {
    user.require_role("HR_MANAGER")?;
    let checkin_type = req.check_in_type.trim().to_ascii_uppercase();
    if checkin_type != "ENTRADA" && checkin_type != "SALIDA" {
        return Err(AppError::BadRequest(
            "checkInType debe ser ENTRADA o SALIDA.".to_string(),
        ));
    }

    let current = fetch_user_by_username(&state.pool, &user.username)
        .await?
        .ok_or_else(|| AppError::NotFound("Usuario no encontrado.".to_string()))?;

    let is_working = checkin_type == "ENTRADA";
    let mut tx = state.pool.begin().await?;
    let saved = sqlx::query_as::<_, CheckinDto>(
        r"
        INSERT INTO checkins (user_id, check_in_date, check_in_type, is_offline)
        VALUES ($1, NOW(), $2, FALSE)
        RETURNING id, check_in_date, check_in_type, signature,
                  is_auto_checkout, is_rectified, rectified_checkout_date,
                  rectification_notes, is_offline, offline_timestamp,
                  offline_qr_hash, offline_event_id
        ",
    )
    .bind(current.id)
    .bind(&checkin_type)
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query("UPDATE appusers SET is_working = $1 WHERE id = $2")
        .bind(is_working)
        .bind(current.id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    let detail = format!("Manual checkin {checkin_type}");
    let _ = state
        .audit
        .record(
            &state.pool,
            &state.ws,
            "CHECKIN_SUCCESS",
            &user.username,
            Some(&detail),
            None,
        )
        .await;

    Ok((StatusCode::CREATED, Json(saved)))
}

async fn qr_checkin(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<QrCheckinRequest>,
) -> Result<Response, AppError> {
    let token = req.token.trim().to_string();
    if token.len() != 6 {
        return Err(AppError::BadRequest(
            "El token TOTP debe tener exactamente 6 caracteres.".to_string(),
        ));
    }

    let current = fetch_user_by_username(&state.pool, &user.username)
        .await?
        .ok_or_else(|| AppError::NotFound("Usuario no encontrado.".to_string()))?;

    let explicit_form_id = parse_formation_id_value(req.formation_id.as_ref());
    let has_signature = !is_signature_missing(req.signature.as_deref());
    let target_formation =
        resolve_target_formation(&state, &token, explicit_form_id, has_signature).await?;

    if let Some(formation) = target_formation {
        let key = formation.id.to_string();
        return process_formation_qr_checkin(&state, &current, formation, &req, &token, &key).await;
    }

    if req.formation_id.is_some() {
        return Err(AppError::BadRequest(
            "El código o QR de formación ha expirado o no es válido.".to_string(),
        ));
    }

    process_general_qr_checkin(&state, &current, &req, &token).await
}

async fn resolve_target_formation(
    state: &AppState,
    token: &str,
    explicit_id: Option<i32>,
    allow_checkout_grace: bool,
) -> Result<Option<TargetFormationRow>, AppError> {
    let matches = |fid: i32| {
        if allow_checkout_grace {
            state.qr_totp.verify_checkout_token(token, Some(fid))
        } else {
            state.qr_totp.verify_token(token, Some(fid))
        }
    };

    if let Some(id) = explicit_id {
        if !matches(id) {
            return Ok(None);
        }
        return fetch_target_formation_row(&state.pool, id).await;
    }

    let candidates = sqlx::query_as::<_, TargetFormationRow>(
        r"
        SELECT id, name, status, is_closed
        FROM formations
        WHERE status <> 'DRAFT' AND COALESCE(is_closed, FALSE) = FALSE
        ORDER BY formation_date DESC NULLS LAST, id DESC
        ",
    )
    .fetch_all(&state.pool)
    .await?;

    for f in candidates {
        if matches(f.id) {
            return Ok(Some(f));
        }
    }
    Ok(None)
}

async fn fetch_target_formation_row(
    pool: &PgPool,
    id: i32,
) -> Result<Option<TargetFormationRow>, AppError> {
    let row = sqlx::query_as::<_, TargetFormationRow>(
        "SELECT id, name, status, is_closed FROM formations WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

async fn process_formation_qr_checkin(
    state: &AppState,
    current: &UserDto,
    formation: TargetFormationRow,
    req: &QrCheckinRequest,
    token: &str,
    location_key: &str,
) -> Result<Response, AppError> {
    let status = formation.status.as_deref().unwrap_or("PUBLISHED");
    if status.eq_ignore_ascii_case("DRAFT") {
        return Err(AppError::BadRequest(
            "Esta formación está en borrador y no está publicada. No se admiten fichajes."
                .to_string(),
        ));
    }
    if formation.is_closed.unwrap_or(false) || status.eq_ignore_ascii_case("CLOSED") {
        return Err(AppError::BadRequest(
            "Esta formación ya ha sido finalizada y cerrada. No se admiten nuevos fichajes."
                .to_string(),
        ));
    }

    validate_gps_distance(
        state,
        current,
        req.user_lat,
        req.user_lng,
        Some(location_key),
    )?;

    if state.qr_totp.is_token_consumed_for_user(token, current.id) {
        return Err(AppError::BadRequest(
            "El código o QR ya ha sido utilizado para este fichaje en formación.".to_string(),
        ));
    }

    let has_open_attendance = sqlx::query_scalar::<_, bool>(
        r"
        SELECT EXISTS(
            SELECT 1 FROM formation_attendances
            WHERE formation_id = $1 AND user_id = $2
              AND check_in_date IS NOT NULL AND check_out_date IS NULL
        )
        ",
    )
    .bind(formation.id)
    .bind(current.id)
    .fetch_one(&state.pool)
    .await?;

    if has_open_attendance {
        if is_signature_missing(req.signature.as_deref()) {
            return Ok((
                StatusCode::ACCEPTED,
                Json(json!({
                    "needsSignature": true,
                    "formationId": formation.id,
                    "formationName": formation.name,
                    "message": "Se requiere su firma para registrar la salida de la formación."
                })),
            )
                .into_response());
        }

        let _ = complete_user_checkout(
            state,
            formation.id,
            current.id,
            req.signature.as_deref(),
            true,
        )
        .await?;
        state
            .qr_totp
            .mark_token_consumed_for_user(token, current.id);
        return Ok((
            StatusCode::CREATED,
            Json(json!({
                "formationId": formation.id,
                "formationName": formation.name,
                "checkin": { "type": "SALIDA" }
            })),
        )
            .into_response());
    }

    let within_hours = req.within_working_hours.unwrap_or(true);
    let _ = register_user_checkin(state, formation.id, current.id, within_hours).await?;
    state
        .qr_totp
        .mark_token_consumed_for_user(token, current.id);

    Ok((
        StatusCode::CREATED,
        Json(json!({
            "formationId": formation.id,
            "formationName": formation.name,
            "checkin": { "type": "ENTRADA" }
        })),
    )
        .into_response())
}

async fn process_general_qr_checkin(
    state: &AppState,
    current: &UserDto,
    req: &QrCheckinRequest,
    token: &str,
) -> Result<Response, AppError> {
    if state.qr_totp.is_token_consumed_for_user(token, current.id) {
        return Err(AppError::BadRequest(
            "El código o QR ya ha sido utilizado para este fichaje.".to_string(),
        ));
    }

    if !state.qr_totp.verify_token(token, None) {
        return Err(AppError::BadRequest(
            "El código o QR ha expirado o no es válido.".to_string(),
        ));
    }

    validate_gps_distance(state, current, req.user_lat, req.user_lng, None)?;

    let mut tx = state.pool.begin().await?;
    let locked_is_working = sqlx::query_scalar::<_, Option<bool>>(
        "SELECT is_working FROM appusers WHERE id = $1 FOR UPDATE",
    )
    .bind(current.id)
    .fetch_one(&mut *tx)
    .await?
    .unwrap_or(false);

    let last_type = sqlx::query_scalar::<_, String>(
        "SELECT check_in_type FROM checkins WHERE user_id = $1 ORDER BY check_in_date DESC, id DESC LIMIT 1",
    )
    .bind(current.id)
    .fetch_optional(&mut *tx)
    .await?;

    let derived_type = match last_type.as_deref() {
        Some("ENTRADA") => "SALIDA",
        Some(_) => "ENTRADA",
        None => {
            if locked_is_working {
                "SALIDA"
            } else {
                "ENTRADA"
            }
        }
    };

    if derived_type == "SALIDA" && is_signature_missing(req.signature.as_deref()) {
        tx.rollback().await?;
        return Ok((
            StatusCode::ACCEPTED,
            Json(json!({
                "needsSignature": true,
                "message": "Signature required for checkout"
            })),
        )
            .into_response());
    }

    let sig_file = match req
        .signature
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(raw) => Some(state.storage.save_signature(raw).await?),
        None => None,
    };

    let saved = sqlx::query_as::<_, CheckinDto>(
        r"
        INSERT INTO checkins (user_id, check_in_date, check_in_type, signature, is_offline)
        VALUES ($1, NOW(), $2, $3, FALSE)
        RETURNING id, check_in_date, check_in_type, signature,
                  is_auto_checkout, is_rectified, rectified_checkout_date,
                  rectification_notes, is_offline, offline_timestamp,
                  offline_qr_hash, offline_event_id
        ",
    )
    .bind(current.id)
    .bind(derived_type)
    .bind(&sig_file)
    .fetch_one(&mut *tx)
    .await?;

    let now_working = derived_type == "ENTRADA";
    sqlx::query("UPDATE appusers SET is_working = $1 WHERE id = $2")
        .bind(now_working)
        .bind(current.id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    state
        .qr_totp
        .mark_token_consumed_for_user(token, current.id);

    let detail = format!("QR checkin {derived_type}");
    let _ = state
        .audit
        .record(
            &state.pool,
            &state.ws,
            "CHECKIN_SUCCESS",
            &current.username,
            Some(&detail),
            None,
        )
        .await;

    Ok((StatusCode::CREATED, Json(json!({ "checkin": saved }))).into_response())
}

async fn offline_batch(
    State(state): State<AppState>,
    user: AuthUser,
    Json(requests): Json<Vec<OfflineCheckinRequest>>,
) -> Result<(StatusCode, Json<Value>), AppError> {
    if requests.is_empty() {
        return Err(AppError::BadRequest(
            "La lista de fichajes offline no puede estar vacía.".to_string(),
        ));
    }
    if requests.len() > MAX_OFFLINE_BATCH {
        return Err(AppError::BadRequest(
            "El lote de fichajes offline no puede superar 50 registros por sincronización."
                .to_string(),
        ));
    }

    let current = fetch_user_by_username(&state.pool, &user.username)
        .await?
        .ok_or_else(|| AppError::Unauthorized("Usuario no autenticado o inválido.".to_string()))?;

    let mut sorted = requests;
    sorted.sort_by_key(|r| r.offline_timestamp.unwrap_or(NaiveDateTime::MAX));

    let now = Utc::now().naive_utc();
    let max_future = now + Duration::minutes(2);
    let min_past = now - Duration::hours(72);

    let mut tx = state.pool.begin().await?;
    let mut current_working = sqlx::query_scalar::<_, Option<bool>>(
        "SELECT is_working FROM appusers WHERE id = $1 FOR UPDATE",
    )
    .bind(current.id)
    .fetch_one(&mut *tx)
    .await?
    .unwrap_or(false);

    let mut processed = Vec::with_capacity(sorted.len().min(MAX_OFFLINE_BATCH));

    for req in sorted {
        let ts = req.offline_timestamp.ok_or_else(|| {
            AppError::BadRequest("El timestamp del fichaje offline es obligatorio.".to_string())
        })?;
        if ts > max_future {
            return Err(AppError::BadRequest(
                "La fecha del fichaje offline no puede ser futura.".to_string(),
            ));
        }
        if ts < min_past {
            return Err(AppError::BadRequest(
                "La antigüedad del fichaje offline no puede superar 72 horas.".to_string(),
            ));
        }

        let qr_hash = req.qr_hash.as_deref().map(str::trim).unwrap_or("");
        if qr_hash.len() < 6 {
            return Err(AppError::BadRequest(
                "El hash del código QR offline no es válido o está ausente.".to_string(),
            ));
        }
        if qr_hash.len() > 64 {
            return Err(AppError::BadRequest(
                "El hash del código QR offline excede la longitud máxima permitida.".to_string(),
            ));
        }

        let qr_used = sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM checkins WHERE offline_qr_hash = $1 AND user_id = $2)",
        )
        .bind(qr_hash)
        .bind(current.id)
        .fetch_one(&mut *tx)
        .await?;
        if qr_used {
            return Err(AppError::BadRequest(
                "El código QR offline ya ha sido utilizado para este usuario.".to_string(),
            ));
        }

        let event_id = req
            .offline_event_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if let Some(eid) = event_id {
            let dup = sqlx::query_scalar::<_, bool>(
                "SELECT EXISTS(SELECT 1 FROM checkins WHERE offline_event_id = $1)",
            )
            .bind(eid)
            .fetch_one(&mut *tx)
            .await?;
            if dup {
                continue;
            }
        }

        let derived_type = if current_working { "SALIDA" } else { "ENTRADA" };

        let sig_file = match req
            .signature
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(raw) => {
                if raw.len() > MAX_OFFLINE_SIGNATURE_LEN {
                    return Err(AppError::BadRequest(
                        "La firma digital excede el tamaño máximo permitido (500KB).".to_string(),
                    ));
                }
                Some(state.storage.save_signature(raw).await?)
            }
            None => None,
        };

        let saved = sqlx::query_as::<_, CheckinDto>(
            r"
            INSERT INTO checkins (
                user_id, check_in_date, check_in_type, signature,
                is_offline, offline_timestamp, offline_qr_hash, offline_event_id
            )
            VALUES ($1, $2, $3, $4, TRUE, $2, $5, $6)
            RETURNING id, check_in_date, check_in_type, signature,
                      is_auto_checkout, is_rectified, rectified_checkout_date,
                      rectification_notes, is_offline, offline_timestamp,
                      offline_qr_hash, offline_event_id
            ",
        )
        .bind(current.id)
        .bind(ts)
        .bind(derived_type)
        .bind(&sig_file)
        .bind(qr_hash)
        .bind(event_id)
        .fetch_one(&mut *tx)
        .await?;

        current_working = derived_type == "ENTRADA";
        processed.push(CheckinResponseDto {
            id: saved.id,
            check_in_date: saved.check_in_date,
            check_in_type: saved.check_in_type,
            user_id: current.id,
            username: current.username.clone(),
            has_signature: saved
                .signature
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty()),
            is_auto_checkout: saved.is_auto_checkout,
            is_rectified: saved.is_rectified,
            rectified_checkout_date: saved.rectified_checkout_date,
            is_offline: saved.is_offline,
            offline_timestamp: saved.offline_timestamp,
        });
    }

    sqlx::query("UPDATE appusers SET is_working = $1 WHERE id = $2")
        .bind(current_working)
        .bind(current.id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    let detail = format!("Offline batch checkins count={}", processed.len());
    let _ = state
        .audit
        .record(
            &state.pool,
            &state.ws,
            "OFFLINE_BATCH_REGISTERED",
            &current.username,
            Some(&detail),
            None,
        )
        .await;

    Ok((
        StatusCode::CREATED,
        Json(json!({
            "message": "Fichajes offline registrados con éxito. Pendientes de validación.",
            "count": processed.len(),
            "checkins": processed
        })),
    ))
}

async fn get_pending_rectifications(
    State(state): State<AppState>,
    user: AuthUser,
) -> Result<Json<Vec<CheckinDto>>, AppError> {
    let current = fetch_user_by_username(&state.pool, &user.username)
        .await?
        .ok_or_else(|| AppError::NotFound("Usuario no encontrado.".to_string()))?;

    let rows = sqlx::query_as::<_, CheckinDto>(
        r"
        SELECT id, check_in_date, check_in_type, signature,
               is_auto_checkout, is_rectified, rectified_checkout_date,
               rectification_notes, is_offline, offline_timestamp,
               offline_qr_hash, offline_event_id
        FROM checkins
        WHERE user_id = $1
          AND COALESCE(is_auto_checkout, FALSE) = TRUE
          AND COALESCE(is_rectified, FALSE) = FALSE
        ORDER BY check_in_date DESC, id DESC
        ",
    )
    .bind(current.id)
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(rows))
}

async fn rectify_checkin(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
    Json(req): Json<RectifyCheckinRequest>,
) -> Result<Json<CheckinResponseDto>, AppError> {
    let rectified_date = req.rectified_date.ok_or_else(|| {
        AppError::BadRequest("La fecha y hora de salida rectificada es obligatoria.".to_string())
    })?;

    let current = fetch_user_by_username(&state.pool, &user.username)
        .await?
        .ok_or_else(|| AppError::NotFound("Usuario no encontrado.".to_string()))?;

    let existing = sqlx::query_as::<_, CheckinWithUserRow>(
        r"
        SELECT id, check_in_date, check_in_type, user_id, signature,
               is_auto_checkout, is_rectified, rectified_checkout_date,
               rectification_notes, is_offline, offline_timestamp
        FROM checkins
        WHERE id = $1
        ",
    )
    .bind(id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("Fichaje no encontrado.".to_string()))?;

    if !user.has_role("ADMIN") && existing.user_id != current.id {
        return Err(AppError::Forbidden(
            "No tienes permiso para rectificar este fichaje.".to_string(),
        ));
    }

    if !existing.is_auto_checkout.unwrap_or(false) {
        return Err(AppError::BadRequest(
            "Solo las salidas provisionales automáticas admiten rectificación.".to_string(),
        ));
    }

    if existing.is_rectified.unwrap_or(false) {
        return Err(AppError::BadRequest(
            "Este fichaje ya ha sido rectificado previamente.".to_string(),
        ));
    }

    let now = Utc::now().naive_utc();
    if rectified_date > now {
        return Err(AppError::BadRequest(
            "La fecha de salida rectificada no puede ser futura.".to_string(),
        ));
    }

    let new_sig = match req
        .signature
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(raw) => Some(state.storage.save_signature(raw).await?),
        None => None,
    };

    let mut notes = existing.rectification_notes.unwrap_or_default();
    if let Some(extra) = req
        .notes
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        notes.push_str(&format!(" [Nota rectificación: {extra}]"));
    }
    notes.push_str(&format!(" (Rectificado el {now})"));

    let updated = sqlx::query_as::<_, CheckinWithUserRow>(
        r"
        UPDATE checkins
        SET rectified_checkout_date = $1,
            is_rectified = TRUE,
            signature = COALESCE($2, signature),
            rectification_notes = $3
        WHERE id = $4
        RETURNING id, check_in_date, check_in_type, user_id, signature,
                  is_auto_checkout, is_rectified, rectified_checkout_date,
                  rectification_notes, is_offline, offline_timestamp
        ",
    )
    .bind(rectified_date)
    .bind(new_sig)
    .bind(&notes)
    .bind(id)
    .fetch_one(&state.pool)
    .await?;

    let owner_username =
        sqlx::query_scalar::<_, String>("SELECT username FROM appusers WHERE id = $1")
            .bind(updated.user_id)
            .fetch_optional(&state.pool)
            .await?
            .unwrap_or_default();

    let detail = format!("Rectified checkin ID {}", updated.id);
    let _ = state
        .audit
        .record(
            &state.pool,
            &state.ws,
            "CHECKIN_RECTIFY",
            &user.username,
            Some(&detail),
            None,
        )
        .await;

    Ok(Json(CheckinResponseDto {
        id: updated.id,
        check_in_date: updated.check_in_date,
        check_in_type: updated.check_in_type,
        user_id: updated.user_id,
        username: owner_username,
        has_signature: updated
            .signature
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty()),
        is_auto_checkout: updated.is_auto_checkout,
        is_rectified: updated.is_rectified,
        rectified_checkout_date: updated.rectified_checkout_date,
        is_offline: updated.is_offline,
        offline_timestamp: updated.offline_timestamp,
    }))
}

fn parse_formation_id_value(raw: Option<&Value>) -> Option<i32> {
    let val = raw?;
    match val {
        Value::Number(n) => n.as_i64().and_then(|v| i32::try_from(v).ok()),
        Value::String(s) => s.trim().parse::<i32>().ok(),
        _ => None,
    }
}

fn is_signature_missing(sig: Option<&str>) -> bool {
    sig.map(str::trim).is_none_or(str::is_empty)
}

fn validate_gps_distance(
    state: &AppState,
    user: &UserDto,
    user_lat: Option<f64>,
    user_lng: Option<f64>,
    formation_key: Option<&str>,
) -> Result<(), AppError> {
    let (Some(u_lat), Some(u_lng)) = (user_lat, user_lng) else {
        return Err(AppError::Forbidden(
            "Se requiere ubicación GPS activa para fichar.".to_string(),
        ));
    };

    let admin_coords = state
        .qr_totp
        .get_cached_admin_location(formation_key)
        .or_else(|| {
            let comp = user.company.as_ref()?;
            Some((comp.latitude?, comp.longitude?))
        });

    let Some((a_lat, a_lng)) = admin_coords else {
        return Err(AppError::Forbidden(
            "El código no contiene ubicación válida del administrador para validar la distancia."
                .to_string(),
        ));
    };

    let max_radius = user
        .company
        .as_ref()
        .and_then(|c| c.radius_meters)
        .filter(|&r| r > 0)
        .unwrap_or(DEFAULT_GEOFENCE_RADIUS_METERS);

    let distance = haversine_meters(u_lat, u_lng, a_lat, a_lng);
    if distance > f64::from(max_radius) {
        let rounded = distance.round() as i64;
        return Err(AppError::Forbidden(format!(
            "Demasiado lejos del punto de control o sede. Distancia: {rounded}m (Máx permitido: {max_radius}m)"
        )));
    }

    Ok(())
}

fn haversine_meters(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    let earth_radius_km = 6371.0_f64;
    let d_lat = (lat2 - lat1).to_radians();
    let d_lon = (lon2 - lon1).to_radians();
    let a = (d_lat / 2.0).sin().powi(2)
        + lat1.to_radians().cos() * lat2.to_radians().cos() * (d_lon / 2.0).sin().powi(2);
    let c = 2.0 * a.sqrt().atan2((1.0 - a).sqrt());
    earth_radius_km * c * 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn haversine_computes_zero_for_same_point_and_accurate_distance() {
        assert!((haversine_meters(37.3891, -5.9845, 37.3891, -5.9845) - 0.0).abs() < 1e-6);
        let d = haversine_meters(37.3891, -5.9845, 37.3901, -5.9845);
        assert!(d > 105.0 && d < 115.0);
    }
}
