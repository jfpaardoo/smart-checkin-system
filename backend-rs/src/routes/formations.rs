use axum::{
    extract::{Multipart, Path, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{delete, get, post},
    Json, Router,
};
use chrono::{DateTime, Duration, NaiveDateTime, Utc};
use serde::{Deserialize, Deserializer, Serialize};
use sqlx::{FromRow, PgPool};
use std::collections::{HashMap, HashSet};

use crate::{
    error::{AppError, MessageResponse},
    routes::users::{fetch_user_by_username, fetch_users_by_ids, PageResponse, UserDto},
    security::auth::AuthUser,
    AppState,
};

const ADMIN_MANUAL_CHECKOUT_MARKER: &str = "ADMIN_MANUAL_CHECKOUT";
const FORMATION_NOT_FOUND_MSG: &str = "Formación no encontrada.";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FormationAttendanceDto {
    pub id: i32,
    pub user: Option<UserDto>,
    pub check_in_date: Option<NaiveDateTime>,
    pub check_out_date: Option<NaiveDateTime>,
    pub signature: Option<String>,
    pub within_working_hours: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FormationDto {
    pub id: i32,
    pub name: String,
    pub description: Option<String>,
    pub formation_date: Option<NaiveDateTime>,
    pub status: String,
    pub document_urls: Vec<String>,
    pub attendances: Vec<FormationAttendanceDto>,
    pub location: String,
    pub trainer: String,
    pub is_closed: bool,
    pub observations: Option<String>,
    pub trainer_signature: Option<String>,
    pub closed_date: Option<NaiveDateTime>,
}

#[derive(Debug, FromRow)]
struct FormationRow {
    id: i32,
    name: String,
    description: Option<String>,
    formation_date: Option<NaiveDateTime>,
    status: Option<String>,
    location: Option<String>,
    trainer: Option<String>,
    is_closed: Option<bool>,
    observations: Option<String>,
    trainer_signature: Option<String>,
    closed_date: Option<NaiveDateTime>,
}

#[derive(Debug, FromRow)]
struct FormationDocRow {
    formation_id: i32,
    document_url: String,
}

#[derive(Debug, FromRow)]
struct AttendanceRow {
    id: i32,
    formation_id: i32,
    user_id: i32,
    check_in_date: Option<NaiveDateTime>,
    check_out_date: Option<NaiveDateTime>,
    signature: Option<String>,
    within_working_hours: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FormationListParams {
    search: Option<String>,
    page: Option<i64>,
    size: Option<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DownloadDocParams {
    #[serde(rename = "itemId")]
    item_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FormationRequest {
    name: String,
    description: Option<String>,
    #[serde(default, deserialize_with = "deserialize_opt_naive_dt")]
    formation_date: Option<NaiveDateTime>,
    location: String,
    trainer: String,
    existing_document_urls: Option<Vec<String>>,
    status: Option<String>,
    publish_immediately: Option<bool>,
    #[allow(dead_code)]
    target_user_ids: Option<Vec<i32>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FormationPublishRequest {
    #[allow(dead_code)]
    notify_all: Option<bool>,
    target_user_ids: Option<Vec<i32>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AttendRequest {
    personal_code: Option<String>,
    within_working_hours: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FormationCheckoutRequest {
    signature: String,
    token: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AddAttendeePayload {
    user_id: i32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AdminCheckinRequest {
    within_working_hours: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AdminCheckoutRequest {
    signature: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CloseFormationRequest {
    signature: Option<String>,
    observations: Option<String>,
    trainer_name: Option<String>,
    location: Option<String>,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/formations",
            get(get_all_formations).post(create_formation),
        )
        .route(
            "/api/v1/formations/{id}",
            get(get_formation_by_id)
                .put(update_formation)
                .delete(delete_formation),
        )
        .route("/api/v1/formations/{id}/publish", post(publish_formation))
        .route("/api/v1/formations/{id}/attend", post(register_attendance))
        .route(
            "/api/v1/formations/{id}/checkout",
            post(checkout_attendance),
        )
        .route(
            "/api/v1/formations/{formation_id}/attendances",
            post(add_attendee),
        )
        .route(
            "/api/v1/formations/{formation_id}/attendances/{user_id}",
            delete(remove_attendee),
        )
        .route(
            "/api/v1/formations/{formation_id}/attendances/{user_id}/checkin",
            post(admin_checkin_attendee),
        )
        .route(
            "/api/v1/formations/{formation_id}/attendances/{user_id}/checkout",
            post(admin_checkout_attendee),
        )
        .route(
            "/api/v1/formations/{id}/documents/download",
            get(download_formation_document),
        )
        .route("/api/v1/formations/{id}/close", post(close_formation))
        .route(
            "/api/v1/formations/{id}/calendar.ics",
            get(get_formation_calendar_ics),
        )
}

pub(crate) fn is_official_sheet_document(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.contains("for_99")
        || lower.contains("for99")
        || lower.contains("for 99")
        || lower.contains("official_sheets")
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

async fn get_all_formations(
    State(state): State<AppState>,
    user: AuthUser,
    Query(params): Query<FormationListParams>,
) -> Result<Response, AppError> {
    let is_staff = user.has_role("HR_MANAGER");
    let current_user_id = if is_staff {
        None
    } else {
        fetch_user_by_username(&state.pool, &user.username)
            .await?
            .map(|u| u.id)
    };

    let clean_search = params
        .search
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    if let Some(page_num) = params.page {
        let page = page_num.max(0);
        let size = params.size.unwrap_or(10).clamp(1, 200);
        let paged = fetch_formations_paged(
            &state.pool,
            is_staff,
            clean_search,
            page,
            size,
            current_user_id,
        )
        .await?;
        return Ok(Json(paged).into_response());
    }

    let list = fetch_formations_list(&state.pool, is_staff, clean_search, current_user_id).await?;
    Ok(Json(list).into_response())
}

async fn get_formation_by_id(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
) -> Result<Json<FormationDto>, AppError> {
    let is_staff = user.has_role("HR_MANAGER");
    let current_user_id = if is_staff {
        None
    } else {
        fetch_user_by_username(&state.pool, &user.username)
            .await?
            .map(|u| u.id)
    };

    let formation = fetch_formation_by_id(&state.pool, id)
        .await?
        .ok_or_else(|| AppError::NotFound(FORMATION_NOT_FOUND_MSG.to_string()))?;

    if !is_staff && formation.status.eq_ignore_ascii_case("DRAFT") {
        return Err(AppError::NotFound(FORMATION_NOT_FOUND_MSG.to_string()));
    }

    Ok(Json(sanitize_formation_for_user(
        formation,
        is_staff,
        current_user_id,
    )))
}

async fn create_formation(
    State(state): State<AppState>,
    user: AuthUser,
    multipart: Multipart,
) -> Result<Json<FormationDto>, AppError> {
    user.require_role("HR_MANAGER")?;
    let (req, files) = parse_formation_multipart(multipart).await?;
    validate_formation_request(&req)?;

    let formation_date = req
        .formation_date
        .ok_or_else(|| AppError::BadRequest("La fecha de formación es obligatoria.".to_string()))?;

    let status = resolve_initial_status(&req)?;
    let location = non_blank_or(&req.location, "BA VILLAFRANCA");
    let trainer = non_blank_or(&req.trainer, "VICTOR PARDO");

    let formation_id = sqlx::query_scalar::<_, i32>(
        r"
        INSERT INTO formations (name, description, formation_date, location, trainer, status, is_closed, created_at, updated_at)
        VALUES ($1, $2, $3, $4, $5, $6, FALSE, NOW(), NOW())
        RETURNING id
        ",
    )
    .bind(req.name.trim())
    .bind(req.description.as_deref())
    .bind(formation_date)
    .bind(&location)
    .bind(&trainer)
    .bind(&status)
    .fetch_one(&state.pool)
    .await?;

    let mut doc_urls = Vec::with_capacity(files.len());
    for (orig_name, bytes) in files {
        let entry =
            persist_formation_document(&state, formation_id, &req.name, &orig_name, bytes).await?;
        doc_urls.push(entry);
    }

    for doc_url in &doc_urls {
        sqlx::query("INSERT INTO formation_documents (formation_id, document_url) VALUES ($1, $2)")
            .bind(formation_id)
            .bind(doc_url)
            .execute(&state.pool)
            .await?;
    }

    let created = fetch_formation_by_id(&state.pool, formation_id)
        .await?
        .ok_or_else(|| AppError::NotFound(FORMATION_NOT_FOUND_MSG.to_string()))?;
    state.ws.publish_text("/topic/formations", "UPDATED");
    let detail = format!("Created formation {}", created.name);
    let _ = state
        .audit
        .record(
            &state.pool,
            &state.ws,
            "FORMATION_CREATE",
            &user.username,
            Some(&detail),
            None,
        )
        .await;
    Ok(Json(created))
}

async fn update_formation(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
    multipart: Multipart,
) -> Result<Json<FormationDto>, AppError> {
    user.require_role("HR_MANAGER")?;
    let (req, files) = parse_formation_multipart(multipart).await?;
    validate_formation_request(&req)?;

    let formation_date = req
        .formation_date
        .ok_or_else(|| AppError::BadRequest("La fecha de formación es obligatoria.".to_string()))?;

    let existing = fetch_formation_by_id(&state.pool, id)
        .await?
        .ok_or_else(|| AppError::NotFound(FORMATION_NOT_FOUND_MSG.to_string()))?;

    if existing.is_closed {
        return Err(AppError::BadRequest(
            "La formación está finalizada y cerrada, no se puede modificar.".to_string(),
        ));
    }

    let kept_docs: HashSet<String> = req
        .existing_document_urls
        .unwrap_or_default()
        .into_iter()
        .collect();
    let (kept_entries, removed_entries): (Vec<String>, Vec<String>) = existing
        .document_urls
        .into_iter()
        .partition(|doc| kept_docs.contains(doc));
    let mut final_docs = kept_entries;

    for (orig_name, bytes) in files {
        let entry = persist_formation_document(&state, id, &req.name, &orig_name, bytes).await?;
        final_docs.push(entry);
    }

    for removed in removed_entries {
        let onedrive = state.onedrive.clone();
        let pool = state.pool.clone();
        let enc_secret = state.config.encryption_secret.clone();
        tokio::spawn(async move {
            onedrive.delete_file(&pool, &enc_secret, &removed).await;
        });
    }

    let mut tx = state.pool.begin().await?;
    sqlx::query(
        r"
        UPDATE formations
        SET name = $1,
            description = $2,
            formation_date = $3,
            location = CASE WHEN $4 <> '' THEN $4 ELSE location END,
            trainer = CASE WHEN $5 <> '' THEN $5 ELSE trainer END,
            updated_at = NOW()
        WHERE id = $6
        ",
    )
    .bind(req.name.trim())
    .bind(req.description.as_deref())
    .bind(formation_date)
    .bind(req.location.trim())
    .bind(req.trainer.trim())
    .bind(id)
    .execute(&mut *tx)
    .await?;

    sqlx::query("DELETE FROM formation_documents WHERE formation_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;

    for doc_url in &final_docs {
        sqlx::query("INSERT INTO formation_documents (formation_id, document_url) VALUES ($1, $2)")
            .bind(id)
            .bind(doc_url)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;

    let updated = fetch_formation_by_id(&state.pool, id)
        .await?
        .ok_or_else(|| AppError::NotFound(FORMATION_NOT_FOUND_MSG.to_string()))?;
    state.ws.publish_text("/topic/formations", "UPDATED");
    Ok(Json(updated))
}

async fn publish_formation(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
    body: Option<Json<FormationPublishRequest>>,
) -> Result<Json<FormationDto>, AppError> {
    user.require_role("HR_MANAGER")?;

    let existing = fetch_formation_by_id(&state.pool, id)
        .await?
        .ok_or_else(|| AppError::BadRequest(FORMATION_NOT_FOUND_MSG.to_string()))?;

    if existing.is_closed || existing.status.eq_ignore_ascii_case("CLOSED") {
        return Err(AppError::BadRequest(
            "No se puede publicar una formación que ya ha sido finalizada y cerrada.".to_string(),
        ));
    }

    let mut tx = state.pool.begin().await?;
    sqlx::query(
        "UPDATE formations SET status = 'PUBLISHED', is_closed = FALSE, updated_at = NOW() WHERE id = $1",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?;

    if let Some(Json(req)) = body {
        if let Some(target_ids) = req.target_user_ids {
            for uid in target_ids {
                sqlx::query(
                    r"
                    INSERT INTO formation_attendances (formation_id, user_id, within_working_hours)
                    VALUES ($1, $2, TRUE)
                    ON CONFLICT (formation_id, user_id) DO NOTHING
                    ",
                )
                .bind(id)
                .bind(uid)
                .execute(&mut *tx)
                .await?;
            }
        }
    }
    tx.commit().await?;

    let published = fetch_formation_by_id(&state.pool, id)
        .await?
        .ok_or_else(|| AppError::NotFound(FORMATION_NOT_FOUND_MSG.to_string()))?;
    state.ws.publish_text("/topic/formations", "UPDATED");
    let detail = format!("Published formation ID {id}");
    let _ = state
        .audit
        .record(
            &state.pool,
            &state.ws,
            "FORMATION_PUBLISH",
            &user.username,
            Some(&detail),
            None,
        )
        .await;
    Ok(Json(published))
}

async fn register_attendance(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
    body: Option<Json<AttendRequest>>,
) -> Result<Json<FormationDto>, AppError> {
    user.require_role("HR_MANAGER")?;
    let payload = body.map(|b| b.0);
    let requested_code = payload
        .as_ref()
        .and_then(|r| r.personal_code.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let within_hours = payload
        .as_ref()
        .and_then(|r| r.within_working_hours)
        .unwrap_or(true);

    let target_user_id: i32 = if user.has_role("ADMIN") {
        if let Some(code) = requested_code {
            sqlx::query_scalar::<_, i32>("SELECT id FROM appusers WHERE personal_code = $1")
                .bind(code)
                .fetch_optional(&state.pool)
                .await?
                .ok_or_else(|| {
                    AppError::BadRequest(
                        "Usuario no encontrado para el código personal indicado.".to_string(),
                    )
                })?
        } else {
            resolve_current_user_id_with_code(&state.pool, &user.username).await?
        }
    } else {
        resolve_current_user_id_with_code(&state.pool, &user.username).await?
    };

    register_user_checkin(&state, id, target_user_id, within_hours).await
}

async fn checkout_attendance(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
    Json(req): Json<FormationCheckoutRequest>,
) -> Result<Json<FormationDto>, AppError> {
    if let Some(token) = req
        .token
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if !state.qr_totp.verify_checkout_token(token, Some(id)) {
            let other_ids =
                sqlx::query_scalar::<_, i32>("SELECT id FROM formations WHERE id <> $1")
                    .bind(id)
                    .fetch_all(&state.pool)
                    .await?;
            let is_other_formation = other_ids
                .into_iter()
                .any(|other_id| state.qr_totp.verify_checkout_token(token, Some(other_id)));
            if is_other_formation {
                return Err(AppError::BadRequest(
                    "El código o QR introducido pertenece a otra formación diferente.".to_string(),
                ));
            }
            return Err(AppError::BadRequest(
                "El código o QR de formación ha expirado o no es válido.".to_string(),
            ));
        }
    }

    let current_user = fetch_user_by_username(&state.pool, &user.username)
        .await?
        .ok_or_else(|| AppError::BadRequest("Usuario no encontrado.".to_string()))?;

    complete_user_checkout(
        &state,
        id,
        current_user.id,
        Some(req.signature.as_str()),
        true,
    )
    .await
}

async fn add_attendee(
    State(state): State<AppState>,
    user: AuthUser,
    Path(formation_id): Path<i32>,
    Json(payload): Json<AddAttendeePayload>,
) -> Result<String, AppError> {
    user.require_role("HR_MANAGER")?;

    let row = fetch_formation_row(&state.pool, formation_id)
        .await?
        .ok_or_else(|| AppError::BadRequest("Failed to add attendee".to_string()))?;

    if row.is_closed.unwrap_or(false) {
        return Err(AppError::BadRequest("Failed to add attendee".to_string()));
    }

    let user_exists = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM appusers WHERE id = $1")
        .bind(payload.user_id)
        .fetch_one(&state.pool)
        .await?;
    if user_exists == 0 {
        return Err(AppError::BadRequest("Failed to add attendee".to_string()));
    }

    sqlx::query(
        r"
        INSERT INTO formation_attendances (formation_id, user_id, within_working_hours)
        VALUES ($1, $2, TRUE)
        ON CONFLICT (formation_id, user_id) DO NOTHING
        ",
    )
    .bind(formation_id)
    .bind(payload.user_id)
    .execute(&state.pool)
    .await?;

    state.ws.publish_text("/topic/formations", "UPDATED");
    Ok("Successfully added attendee".to_string())
}

async fn remove_attendee(
    State(state): State<AppState>,
    user: AuthUser,
    Path((formation_id, user_id)): Path<(i32, i32)>,
) -> Result<String, AppError> {
    user.require_role("HR_MANAGER")?;

    let row = fetch_formation_row(&state.pool, formation_id)
        .await?
        .ok_or_else(|| AppError::BadRequest("Failed to remove attendee".to_string()))?;

    if row.is_closed.unwrap_or(false) {
        return Err(AppError::BadRequest(
            "Failed to remove attendee".to_string(),
        ));
    }

    let att = sqlx::query_as::<_, AttendanceRow>(
        r"
        SELECT id, formation_id, user_id, check_in_date, check_out_date, signature, within_working_hours
        FROM formation_attendances
        WHERE formation_id = $1 AND user_id = $2
        ",
    )
    .bind(formation_id)
    .bind(user_id)
    .fetch_optional(&state.pool)
    .await?;

    if let Some(existing) = att {
        let mut tx = state.pool.begin().await?;
        if existing.check_in_date.is_some() && existing.check_out_date.is_none() {
            sqlx::query("UPDATE appusers SET is_working = FALSE WHERE id = $1")
                .bind(user_id)
                .execute(&mut *tx)
                .await?;
        }
        sqlx::query("DELETE FROM formation_attendances WHERE id = $1")
            .bind(existing.id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
    }

    state.ws.publish_text("/topic/formations", "UPDATED");
    Ok("Successfully removed attendee".to_string())
}

async fn admin_checkin_attendee(
    State(state): State<AppState>,
    user: AuthUser,
    Path((formation_id, user_id)): Path<(i32, i32)>,
    body: Option<Json<AdminCheckinRequest>>,
) -> Result<Json<FormationDto>, AppError> {
    user.require_role("HR_MANAGER")?;
    let user_exists = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM appusers WHERE id = $1")
        .bind(user_id)
        .fetch_one(&state.pool)
        .await?;
    if user_exists == 0 {
        return Err(AppError::BadRequest("Usuario no encontrado.".to_string()));
    }
    let within_hours = body.and_then(|b| b.0.within_working_hours).unwrap_or(true);
    register_user_checkin(&state, formation_id, user_id, within_hours).await
}

async fn admin_checkout_attendee(
    State(state): State<AppState>,
    user: AuthUser,
    Path((formation_id, user_id)): Path<(i32, i32)>,
    body: Option<Json<AdminCheckoutRequest>>,
) -> Result<Json<FormationDto>, AppError> {
    user.require_role("HR_MANAGER")?;
    let user_exists = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM appusers WHERE id = $1")
        .bind(user_id)
        .fetch_one(&state.pool)
        .await?;
    if user_exists == 0 {
        return Err(AppError::BadRequest("Usuario no encontrado.".to_string()));
    }
    let sig = body.and_then(|b| b.0.signature);
    complete_user_checkout(&state, formation_id, user_id, sig.as_deref(), false).await
}

async fn download_formation_document(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
    Query(params): Query<DownloadDocParams>,
) -> Result<Response, AppError> {
    let item_id = params
        .item_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::NotFound("Documento no especificado.".to_string()))?;

    let formation = fetch_formation_by_id(&state.pool, id)
        .await?
        .ok_or_else(|| AppError::NotFound(FORMATION_NOT_FOUND_MSG.to_string()))?;

    let is_staff = user.has_role("HR_MANAGER");
    let current_user_id = if is_staff {
        None
    } else {
        fetch_user_by_username(&state.pool, &user.username)
            .await?
            .map(|u| u.id)
    };

    if !can_access_documents(&formation, is_staff, current_user_id) {
        return Err(AppError::Forbidden(
            "No tienes permiso para acceder a los documentos de esta formación.".to_string(),
        ));
    }

    let matched = formation
        .document_urls
        .iter()
        .filter(|doc| is_staff || !is_official_sheet_document(doc))
        .find(|doc| {
            let parts: Vec<&str> = doc.split("||").collect();
            parts.len() >= 3 && parts[2].trim() == item_id
        })
        .ok_or_else(|| AppError::NotFound("Documento no encontrado.".to_string()))?;

    let file_name = matched
        .split("||")
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("document");
    let safe_name: String = file_name
        .chars()
        .map(|c| match c {
            '\r' | '\n' | '"' | '\\' | '/' => '_',
            _ => c,
        })
        .collect();

    let bytes = if item_id.starts_with("local:") {
        state.storage.read_formation_document(id, item_id).await?
    } else {
        state
            .onedrive
            .download_file(&state.pool, &state.config.encryption_secret, item_id)
            .await
            .map_err(|err| {
                tracing::error!(error = %err, "Error downloading formation document from OneDrive");
                AppError::BadGateway(
                    "No se pudo descargar el documento desde OneDrive.".to_string(),
                )
            })?
    };
    let content_type = guess_content_type(&safe_name);

    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        header::HeaderValue::from_str(content_type)
            .unwrap_or_else(|_| header::HeaderValue::from_static("application/octet-stream")),
    );
    headers.insert(
        header::CONTENT_DISPOSITION,
        header::HeaderValue::from_str(&format!("inline; filename=\"{safe_name}\""))
            .unwrap_or_else(|_| header::HeaderValue::from_static("inline")),
    );
    headers.insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("private, max-age=300"),
    );

    Ok((StatusCode::OK, headers, bytes).into_response())
}

async fn persist_formation_document(
    state: &AppState,
    formation_id: i32,
    folder_name: &str,
    orig_name: &str,
    bytes: Vec<u8>,
) -> Result<String, AppError> {
    match state
        .onedrive
        .upload_formation_document(
            &state.pool,
            &state.config.encryption_secret,
            bytes.clone(),
            orig_name,
            folder_name,
        )
        .await
    {
        Ok(Some(entry)) => Ok(entry),
        Ok(None) => {
            let (clean_name, item_id) = state
                .storage
                .save_formation_document(formation_id, orig_name, &bytes)
                .await?;
            Ok(format!("{clean_name}||{item_id}||{item_id}"))
        }
        Err(err) => {
            tracing::error!(error = %err, "Error uploading formation document to OneDrive");
            Err(AppError::BadGateway(
                "Error al subir el documento a OneDrive.".to_string(),
            ))
        }
    }
}

async fn close_formation(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
    body: Option<Json<CloseFormationRequest>>,
) -> Result<Json<FormationDto>, AppError> {
    user.require_role("HR_MANAGER")?;
    let formation = fetch_formation_by_id(&state.pool, id)
        .await?
        .ok_or_else(|| AppError::BadRequest(FORMATION_NOT_FOUND_MSG.to_string()))?;

    if formation.is_closed {
        return Err(AppError::BadRequest(
            "La formación ya ha sido finalizada y cerrada.".to_string(),
        ));
    }

    let all_completed = formation.attendances.iter().all(|att| {
        att.check_out_date.is_some()
            && att
                .signature
                .as_deref()
                .map(|s| !s.trim().is_empty())
                .unwrap_or(false)
    });
    if !all_completed {
        return Err(AppError::BadRequest(
            "Todos los asistentes deben haber realizado el checkout y firmado para poder finalizar la formación.".to_string(),
        ));
    }

    let req = body.map(|b| b.0);
    let trainer_sig = match req.as_ref().and_then(|r| r.signature.as_deref()) {
        Some(sig) if !sig.trim().is_empty() => Some(state.storage.save_signature(sig).await?),
        _ => None,
    };
    let observations = req.as_ref().and_then(|r| r.observations.clone());
    let trainer_name = req
        .as_ref()
        .and_then(|r| r.trainer_name.as_deref())
        .map(str::trim)
        .unwrap_or("");
    let location = req
        .as_ref()
        .and_then(|r| r.location.as_deref())
        .map(str::trim)
        .unwrap_or("");

    sqlx::query(
        r"
        UPDATE formations
        SET is_closed = TRUE,
            status = 'CLOSED',
            observations = $1,
            trainer_signature = COALESCE($2, trainer_signature),
            trainer = CASE WHEN $3 <> '' THEN $3 ELSE trainer END,
            location = CASE WHEN $4 <> '' THEN $4 ELSE location END,
            closed_date = NOW(),
            updated_at = NOW()
        WHERE id = $5
        ",
    )
    .bind(observations)
    .bind(trainer_sig)
    .bind(trainer_name)
    .bind(location)
    .bind(id)
    .execute(&state.pool)
    .await?;

    let closed = fetch_formation_by_id(&state.pool, id)
        .await?
        .ok_or_else(|| AppError::NotFound(FORMATION_NOT_FOUND_MSG.to_string()))?;
    state.ws.publish_text("/topic/formations", "UPDATED");
    let detail = format!("Closed formation ID {id}");
    let _ = state
        .audit
        .record(
            &state.pool,
            &state.ws,
            "FORMATION_CLOSE",
            &user.username,
            Some(&detail),
            None,
        )
        .await;
    Ok(Json(closed))
}

async fn delete_formation(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
) -> Result<Json<MessageResponse>, AppError> {
    user.require_role("HR_MANAGER")?;

    let row = fetch_formation_row(&state.pool, id)
        .await?
        .ok_or_else(|| AppError::BadRequest(FORMATION_NOT_FOUND_MSG.to_string()))?;

    let att_count = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM formation_attendances WHERE formation_id = $1",
    )
    .bind(row.id)
    .fetch_one(&state.pool)
    .await?;

    if att_count > 0 {
        return Err(AppError::BadRequest(
            "No se puede eliminar la formación porque contiene usuarios inscritos. Elimine primero a los asistentes.".to_string(),
        ));
    }

    sqlx::query("DELETE FROM formations WHERE id = $1")
        .bind(id)
        .execute(&state.pool)
        .await?;

    state.ws.publish_text("/topic/formations", "UPDATED");
    let detail = format!("Deleted formation ID {id}");
    let _ = state
        .audit
        .record(
            &state.pool,
            &state.ws,
            "FORMATION_DELETE",
            &user.username,
            Some(&detail),
            None,
        )
        .await;
    Ok(Json(MessageResponse {
        message: "Formación eliminada correctamente".to_string(),
    }))
}

async fn get_formation_calendar_ics(
    State(state): State<AppState>,
    _user: AuthUser,
    Path(id): Path<i32>,
) -> Result<Response, AppError> {
    let row = fetch_formation_row(&state.pool, id)
        .await?
        .ok_or_else(|| AppError::NotFound(FORMATION_NOT_FOUND_MSG.to_string()))?;

    let dt_start = row
        .formation_date
        .map(|d| d.format("%Y%m%dT%H%M%SZ").to_string())
        .unwrap_or_default();
    let dt_end = row
        .formation_date
        .map(|d| {
            (d + Duration::hours(2))
                .format("%Y%m%dT%H%M%SZ")
                .to_string()
        })
        .unwrap_or_else(|| dt_start.clone());
    let now = Utc::now().format("%Y%m%dT%H%M%SZ").to_string();

    let mut ics = String::new();
    ics.push_str("BEGIN:VCALENDAR\r\n");
    ics.push_str("VERSION:2.0\r\n");
    ics.push_str("PRODID:-//SmartCheckin//Distribution Academy//ES\r\n");
    ics.push_str("CALSCALE:GREGORIAN\r\n");
    ics.push_str("METHOD:PUBLISH\r\n");
    ics.push_str("BEGIN:VEVENT\r\n");
    ics.push_str(&format!("UID:formation-{}@smartcheckin.system\r\n", row.id));
    ics.push_str(&format!("DTSTAMP:{now}\r\n"));
    if !dt_start.is_empty() {
        ics.push_str(&format!("DTSTART:{dt_start}\r\n"));
    }
    if !dt_end.is_empty() {
        ics.push_str(&format!("DTEND:{dt_end}\r\n"));
    }
    ics.push_str(&format!("SUMMARY:{}\r\n", escape_ics(&row.name)));
    if let Some(ref desc) = row.description {
        ics.push_str(&format!("DESCRIPTION:{}\r\n", escape_ics(desc)));
    }
    if let Some(ref loc) = row.location {
        ics.push_str(&format!("LOCATION:{}\r\n", escape_ics(loc)));
    }
    ics.push_str("STATUS:CONFIRMED\r\n");
    ics.push_str("END:VEVENT\r\n");
    ics.push_str("END:VCALENDAR\r\n");

    let safe_file: String = row
        .name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();

    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        header::HeaderValue::from_static("text/calendar; charset=utf-8"),
    );
    headers.insert(
        header::CONTENT_DISPOSITION,
        header::HeaderValue::from_str(&format!("attachment; filename=\"{safe_file}.ics\""))
            .unwrap_or_else(|_| {
                header::HeaderValue::from_static("attachment; filename=\"formation.ics\"")
            }),
    );

    Ok((StatusCode::OK, headers, ics.into_bytes()).into_response())
}

async fn resolve_current_user_id_with_code(pool: &PgPool, username: &str) -> Result<i32, AppError> {
    let user = fetch_user_by_username(pool, username)
        .await?
        .ok_or_else(|| {
            AppError::BadRequest(
                "El usuario no tiene un código de empleado válido asignado.".to_string(),
            )
        })?;
    let valid_code = user
        .personal_code
        .as_deref()
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false);
    if !valid_code {
        return Err(AppError::BadRequest(
            "El usuario no tiene un código de empleado válido asignado.".to_string(),
        ));
    }
    Ok(user.id)
}

pub(crate) async fn register_user_checkin(
    state: &AppState,
    formation_id: i32,
    user_id: i32,
    within_working_hours: bool,
) -> Result<Json<FormationDto>, AppError> {
    let pool = &state.pool;
    let row = fetch_formation_row(pool, formation_id)
        .await?
        .ok_or_else(|| AppError::BadRequest(FORMATION_NOT_FOUND_MSG.to_string()))?;

    let status = row.status.as_deref().unwrap_or("PUBLISHED");
    if row.is_closed.unwrap_or(false) || status.eq_ignore_ascii_case("CLOSED") {
        return Err(AppError::BadRequest(
            "Esta formación ya está finalizada y cerrada. No se admiten nuevos registros."
                .to_string(),
        ));
    }
    if status.eq_ignore_ascii_case("DRAFT") {
        return Err(AppError::BadRequest(
            "Esta formación se encuentra en borrador y todavía no ha sido publicada para registrar asistencia.".to_string(),
        ));
    }

    let mut tx = pool.begin().await?;
    let existing = sqlx::query_as::<_, AttendanceRow>(
        r"
        SELECT id, formation_id, user_id, check_in_date, check_out_date, signature, within_working_hours
        FROM formation_attendances
        WHERE formation_id = $1 AND user_id = $2
        ",
    )
    .bind(formation_id)
    .bind(user_id)
    .fetch_optional(&mut *tx)
    .await?;

    match existing {
        None => {
            sqlx::query(
                r"
                INSERT INTO formation_attendances (formation_id, user_id, check_in_date, within_working_hours)
                VALUES ($1, $2, NOW(), $3)
                ",
            )
            .bind(formation_id)
            .bind(user_id)
            .bind(within_working_hours)
            .execute(&mut *tx)
            .await?;
        }
        Some(att) if att.check_in_date.is_none() => {
            sqlx::query(
                r"
                UPDATE formation_attendances
                SET check_in_date = NOW(), within_working_hours = $1
                WHERE id = $2
                ",
            )
            .bind(within_working_hours)
            .bind(att.id)
            .execute(&mut *tx)
            .await?;
        }
        Some(_) => {
            return Err(AppError::BadRequest(
                "Ya estás registrado en esta formación (entrada ya registrada previamente)."
                    .to_string(),
            ));
        }
    }

    sqlx::query("UPDATE appusers SET is_working = TRUE WHERE id = $1")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    let updated = fetch_formation_by_id(pool, formation_id)
        .await?
        .ok_or_else(|| AppError::NotFound(FORMATION_NOT_FOUND_MSG.to_string()))?;
    state.ws.publish_text("/topic/formations", "UPDATED");
    Ok(Json(updated))
}

pub(crate) async fn complete_user_checkout(
    state: &AppState,
    formation_id: i32,
    user_id: i32,
    signature_opt: Option<&str>,
    require_signature: bool,
) -> Result<Json<FormationDto>, AppError> {
    let row = fetch_formation_row(&state.pool, formation_id)
        .await?
        .ok_or_else(|| AppError::BadRequest(FORMATION_NOT_FOUND_MSG.to_string()))?;

    if row.is_closed.unwrap_or(false) {
        return Err(AppError::BadRequest(
            "Esta formación ya está finalizada y cerrada. No se admiten nuevos registros de salida.".to_string(),
        ));
    }

    let att = sqlx::query_as::<_, AttendanceRow>(
        r"
        SELECT id, formation_id, user_id, check_in_date, check_out_date, signature, within_working_hours
        FROM formation_attendances
        WHERE formation_id = $1 AND user_id = $2
        ",
    )
    .bind(formation_id)
    .bind(user_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| {
        AppError::BadRequest(
            "No puedes realizar el checkout porque no tienes un check-in de entrada previo en esta formación.".to_string(),
        )
    })?;

    if att.check_in_date.is_none() {
        return Err(AppError::BadRequest(
            "El usuario debe tener un check-in previo antes de registrar su salida.".to_string(),
        ));
    }
    if att.check_out_date.is_some() {
        return Err(AppError::BadRequest(
            "El usuario ya tiene registrada su salida en esta formación.".to_string(),
        ));
    }

    let stored_signature = match signature_opt.map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => state.storage.save_signature(raw).await?,
        None if require_signature => {
            return Err(AppError::BadRequest(
                "La firma digital es obligatoria para confirmar la salida.".to_string(),
            ));
        }
        None => ADMIN_MANUAL_CHECKOUT_MARKER.to_string(),
    };

    let mut tx = state.pool.begin().await?;
    sqlx::query(
        r"
        UPDATE formation_attendances
        SET check_out_date = NOW(), signature = $1
        WHERE id = $2
        ",
    )
    .bind(&stored_signature)
    .bind(att.id)
    .execute(&mut *tx)
    .await?;

    sqlx::query("UPDATE appusers SET is_working = FALSE WHERE id = $1")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;

    let updated = fetch_formation_by_id(&state.pool, formation_id)
        .await?
        .ok_or_else(|| AppError::NotFound(FORMATION_NOT_FOUND_MSG.to_string()))?;
    state.ws.publish_text("/topic/formations", "UPDATED");
    Ok(Json(updated))
}

async fn parse_formation_multipart(
    mut multipart: Multipart,
) -> Result<(FormationRequest, Vec<(String, Vec<u8>)>), AppError> {
    let mut request: Option<FormationRequest> = None;
    let mut files = Vec::new();

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(format!("Multipart inválido: {e}")))?
    {
        let name = field.name().unwrap_or_default().to_string();
        if name == "formation" {
            let bytes = field
                .bytes()
                .await
                .map_err(|e| AppError::BadRequest(format!("Error leyendo campo formation: {e}")))?;
            let parsed: FormationRequest = serde_json::from_slice(&bytes)
                .map_err(|e| AppError::BadRequest(format!("JSON de formación inválido: {e}")))?;
            request = Some(parsed);
        } else if name == "files" {
            let file_name = field.file_name().unwrap_or("document").to_string();
            let bytes = field
                .bytes()
                .await
                .map_err(|e| AppError::BadRequest(format!("Error leyendo archivo adjunto: {e}")))?;
            if !bytes.is_empty() {
                files.push((file_name, bytes.to_vec()));
            }
        }
    }

    let req = request.ok_or_else(|| {
        AppError::BadRequest("Falta la parte 'formation' en la petición multipart.".to_string())
    })?;
    Ok((req, files))
}

fn validate_formation_request(req: &FormationRequest) -> Result<(), AppError> {
    if req.name.trim().is_empty() || req.name.trim().len() > 255 {
        return Err(AppError::BadRequest(
            "El nombre de la formación es obligatorio (máx. 255 caracteres).".to_string(),
        ));
    }
    if req.description.as_deref().is_some_and(|d| d.len() > 255) {
        return Err(AppError::BadRequest(
            "La descripción no puede superar los 255 caracteres.".to_string(),
        ));
    }
    if req.location.trim().is_empty() || req.location.trim().len() > 255 {
        return Err(AppError::BadRequest(
            "La ubicación es obligatoria (máx. 255 caracteres).".to_string(),
        ));
    }
    if req.trainer.trim().is_empty() || req.trainer.trim().len() > 255 {
        return Err(AppError::BadRequest(
            "El formador es obligatorio (máx. 255 caracteres).".to_string(),
        ));
    }
    Ok(())
}

fn resolve_initial_status(req: &FormationRequest) -> Result<String, AppError> {
    if let Some(ref raw) = req.status {
        let upper = raw.trim().to_ascii_uppercase();
        if matches!(upper.as_str(), "DRAFT" | "PUBLISHED" | "CLOSED") {
            return Ok(upper);
        }
        return Err(AppError::BadRequest(format!(
            "Estado de formación inválido: {raw}"
        )));
    }
    if req.publish_immediately.unwrap_or(false) {
        Ok("PUBLISHED".to_string())
    } else {
        Ok("DRAFT".to_string())
    }
}

fn non_blank_or(val: &str, fallback: &str) -> String {
    let trimmed = val.trim();
    if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed.to_string()
    }
}

fn can_access_documents(
    formation: &FormationDto,
    is_staff: bool,
    current_user_id: Option<i32>,
) -> bool {
    if is_staff {
        return true;
    }
    if formation.status.eq_ignore_ascii_case("DRAFT") {
        return false;
    }
    if formation.is_closed || formation.status.eq_ignore_ascii_case("CLOSED") {
        return true;
    }
    has_user_checked_in(&formation.attendances, current_user_id)
}

fn has_user_checked_in(
    attendances: &[FormationAttendanceDto],
    current_user_id: Option<i32>,
) -> bool {
    let Some(uid) = current_user_id else {
        return false;
    };
    attendances
        .iter()
        .any(|att| att.user.as_ref().is_some_and(|u| u.id == uid) && att.check_in_date.is_some())
}

fn sanitize_formation_for_user(
    f: FormationDto,
    is_staff: bool,
    current_user_id: Option<i32>,
) -> FormationDto {
    if is_staff {
        return f;
    }
    let is_closed = f.is_closed || f.status.eq_ignore_ascii_case("CLOSED");
    let checked_in = has_user_checked_in(&f.attendances, current_user_id);
    let docs = if is_closed || checked_in {
        f.document_urls
            .into_iter()
            .filter(|url| !is_official_sheet_document(url))
            .collect()
    } else {
        Vec::new()
    };

    FormationDto {
        id: f.id,
        name: f.name,
        description: f.description,
        formation_date: f.formation_date,
        status: f.status,
        document_urls: docs,
        attendances: Vec::new(),
        location: f.location,
        trainer: f.trainer,
        is_closed: f.is_closed,
        observations: None,
        trainer_signature: None,
        closed_date: None,
    }
}

async fn fetch_formation_row(pool: &PgPool, id: i32) -> Result<Option<FormationRow>, AppError> {
    let row = sqlx::query_as::<_, FormationRow>(
        r"
        SELECT id, name, description, formation_date, status, location, trainer,
               is_closed, observations, trainer_signature, closed_date
        FROM formations
        WHERE id = $1
        ",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

pub(crate) async fn fetch_formation_by_id(
    pool: &PgPool,
    id: i32,
) -> Result<Option<FormationDto>, AppError> {
    let Some(row) = fetch_formation_row(pool, id).await? else {
        return Ok(None);
    };
    let mut hydrated = hydrate_formations(pool, vec![row]).await?;
    Ok(hydrated.pop())
}

async fn fetch_formations_list(
    pool: &PgPool,
    is_staff: bool,
    search: Option<&str>,
    current_user_id: Option<i32>,
) -> Result<Vec<FormationDto>, AppError> {
    let pattern = search.map(|s| format!("%{}%", s.to_ascii_lowercase()));
    let rows = match (is_staff, pattern) {
        (true, None) => {
            sqlx::query_as::<_, FormationRow>(
                r"
                SELECT id, name, description, formation_date, status, location, trainer,
                       is_closed, observations, trainer_signature, closed_date
                FROM formations
                ORDER BY formation_date DESC NULLS LAST, id DESC
                ",
            )
            .fetch_all(pool)
            .await?
        }
        (true, Some(pat)) => {
            sqlx::query_as::<_, FormationRow>(
                r"
                SELECT id, name, description, formation_date, status, location, trainer,
                       is_closed, observations, trainer_signature, closed_date
                FROM formations
                WHERE LOWER(name) LIKE $1
                   OR LOWER(COALESCE(description, '')) LIKE $1
                   OR LOWER(COALESCE(trainer, '')) LIKE $1
                   OR LOWER(COALESCE(location, '')) LIKE $1
                ORDER BY formation_date DESC NULLS LAST, id DESC
                ",
            )
            .bind(pat)
            .fetch_all(pool)
            .await?
        }
        (false, None) => {
            sqlx::query_as::<_, FormationRow>(
                r"
                SELECT id, name, description, formation_date, status, location, trainer,
                       is_closed, observations, trainer_signature, closed_date
                FROM formations
                WHERE status IN ('PUBLISHED', 'CLOSED')
                ORDER BY formation_date DESC NULLS LAST, id DESC
                ",
            )
            .fetch_all(pool)
            .await?
        }
        (false, Some(pat)) => {
            sqlx::query_as::<_, FormationRow>(
                r"
                SELECT id, name, description, formation_date, status, location, trainer,
                       is_closed, observations, trainer_signature, closed_date
                FROM formations
                WHERE status IN ('PUBLISHED', 'CLOSED')
                  AND (LOWER(name) LIKE $1
                   OR LOWER(COALESCE(description, '')) LIKE $1
                   OR LOWER(COALESCE(trainer, '')) LIKE $1
                   OR LOWER(COALESCE(location, '')) LIKE $1)
                ORDER BY formation_date DESC NULLS LAST, id DESC
                ",
            )
            .bind(pat)
            .fetch_all(pool)
            .await?
        }
    };

    let hydrated = hydrate_formations(pool, rows).await?;
    Ok(hydrated
        .into_iter()
        .map(|f| sanitize_formation_for_user(f, is_staff, current_user_id))
        .collect())
}

async fn fetch_formations_paged(
    pool: &PgPool,
    is_staff: bool,
    search: Option<&str>,
    page: i64,
    size: i64,
    current_user_id: Option<i32>,
) -> Result<PageResponse<FormationDto>, AppError> {
    let pattern = search.map(|s| format!("%{}%", s.to_ascii_lowercase()));
    let offset = page * size;

    let (total_elements, rows) = match (is_staff, pattern) {
        (true, None) => {
            let total = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM formations")
                .fetch_one(pool)
                .await?;
            let r = sqlx::query_as::<_, FormationRow>(
                r"
                SELECT id, name, description, formation_date, status, location, trainer,
                       is_closed, observations, trainer_signature, closed_date
                FROM formations
                ORDER BY formation_date DESC NULLS LAST, id DESC
                LIMIT $1 OFFSET $2
                ",
            )
            .bind(size)
            .bind(offset)
            .fetch_all(pool)
            .await?;
            (total, r)
        }
        (true, Some(pat)) => {
            let total = sqlx::query_scalar::<_, i64>(
                r"
                SELECT COUNT(*) FROM formations
                WHERE LOWER(name) LIKE $1
                   OR LOWER(COALESCE(description, '')) LIKE $1
                   OR LOWER(COALESCE(trainer, '')) LIKE $1
                   OR LOWER(COALESCE(location, '')) LIKE $1
                ",
            )
            .bind(&pat)
            .fetch_one(pool)
            .await?;
            let r = sqlx::query_as::<_, FormationRow>(
                r"
                SELECT id, name, description, formation_date, status, location, trainer,
                       is_closed, observations, trainer_signature, closed_date
                FROM formations
                WHERE LOWER(name) LIKE $1
                   OR LOWER(COALESCE(description, '')) LIKE $1
                   OR LOWER(COALESCE(trainer, '')) LIKE $1
                   OR LOWER(COALESCE(location, '')) LIKE $1
                ORDER BY formation_date DESC NULLS LAST, id DESC
                LIMIT $2 OFFSET $3
                ",
            )
            .bind(&pat)
            .bind(size)
            .bind(offset)
            .fetch_all(pool)
            .await?;
            (total, r)
        }
        (false, None) => {
            let total = sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM formations WHERE status IN ('PUBLISHED', 'CLOSED')",
            )
            .fetch_one(pool)
            .await?;
            let r = sqlx::query_as::<_, FormationRow>(
                r"
                SELECT id, name, description, formation_date, status, location, trainer,
                       is_closed, observations, trainer_signature, closed_date
                FROM formations
                WHERE status IN ('PUBLISHED', 'CLOSED')
                ORDER BY formation_date DESC NULLS LAST, id DESC
                LIMIT $1 OFFSET $2
                ",
            )
            .bind(size)
            .bind(offset)
            .fetch_all(pool)
            .await?;
            (total, r)
        }
        (false, Some(pat)) => {
            let total = sqlx::query_scalar::<_, i64>(
                r"
                SELECT COUNT(*) FROM formations
                WHERE status IN ('PUBLISHED', 'CLOSED')
                  AND (LOWER(name) LIKE $1
                   OR LOWER(COALESCE(description, '')) LIKE $1
                   OR LOWER(COALESCE(trainer, '')) LIKE $1
                   OR LOWER(COALESCE(location, '')) LIKE $1)
                ",
            )
            .bind(&pat)
            .fetch_one(pool)
            .await?;
            let r = sqlx::query_as::<_, FormationRow>(
                r"
                SELECT id, name, description, formation_date, status, location, trainer,
                       is_closed, observations, trainer_signature, closed_date
                FROM formations
                WHERE status IN ('PUBLISHED', 'CLOSED')
                  AND (LOWER(name) LIKE $1
                   OR LOWER(COALESCE(description, '')) LIKE $1
                   OR LOWER(COALESCE(trainer, '')) LIKE $1
                   OR LOWER(COALESCE(location, '')) LIKE $1)
                ORDER BY formation_date DESC NULLS LAST, id DESC
                LIMIT $2 OFFSET $3
                ",
            )
            .bind(&pat)
            .bind(size)
            .bind(offset)
            .fetch_all(pool)
            .await?;
            (total, r)
        }
    };

    let total_pages = if total_elements == 0 {
        0
    } else {
        (total_elements + size - 1) / size
    };
    let hydrated = hydrate_formations(pool, rows).await?;
    let content: Vec<FormationDto> = hydrated
        .into_iter()
        .map(|f| sanitize_formation_for_user(f, is_staff, current_user_id))
        .collect();
    let empty = content.is_empty();

    Ok(PageResponse {
        content,
        total_elements,
        total_pages,
        number: page,
        size,
        first: page == 0,
        last: total_pages == 0 || page + 1 >= total_pages,
        empty,
    })
}

async fn hydrate_formations(
    pool: &PgPool,
    rows: Vec<FormationRow>,
) -> Result<Vec<FormationDto>, AppError> {
    if rows.is_empty() {
        return Ok(Vec::new());
    }

    let formation_ids: Vec<i32> = rows.iter().map(|r| r.id).collect();
    let doc_rows = sqlx::query_as::<_, FormationDocRow>(
        "SELECT formation_id, document_url FROM formation_documents WHERE formation_id = ANY($1)",
    )
    .bind(&formation_ids)
    .fetch_all(pool)
    .await?;

    let mut docs_by_form: HashMap<i32, Vec<String>> = HashMap::new();
    for doc in doc_rows {
        docs_by_form
            .entry(doc.formation_id)
            .or_default()
            .push(doc.document_url);
    }

    let att_rows = sqlx::query_as::<_, AttendanceRow>(
        r"
        SELECT id, formation_id, user_id, check_in_date, check_out_date, signature, within_working_hours
        FROM formation_attendances
        WHERE formation_id = ANY($1)
        ORDER BY id ASC
        ",
    )
    .bind(&formation_ids)
    .fetch_all(pool)
    .await?;

    let user_ids: Vec<i32> = att_rows
        .iter()
        .map(|a| a.user_id)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    let users_map = fetch_users_by_ids(pool, &user_ids).await?;

    let mut atts_by_form: HashMap<i32, Vec<FormationAttendanceDto>> = HashMap::new();
    for att in att_rows {
        atts_by_form
            .entry(att.formation_id)
            .or_default()
            .push(FormationAttendanceDto {
                id: att.id,
                user: users_map.get(&att.user_id).cloned(),
                check_in_date: att.check_in_date,
                check_out_date: att.check_out_date,
                signature: att.signature,
                within_working_hours: att.within_working_hours.unwrap_or(true),
            });
    }

    Ok(rows
        .into_iter()
        .map(|r| FormationDto {
            id: r.id,
            name: r.name,
            description: r.description,
            formation_date: r.formation_date,
            status: r.status.unwrap_or_else(|| "DRAFT".to_string()),
            document_urls: docs_by_form.remove(&r.id).unwrap_or_default(),
            attendances: atts_by_form.remove(&r.id).unwrap_or_default(),
            location: r.location.unwrap_or_else(|| "BA VILLAFRANCA".to_string()),
            trainer: r.trainer.unwrap_or_else(|| "VICTOR PARDO".to_string()),
            is_closed: r.is_closed.unwrap_or(false),
            observations: r.observations,
            trainer_signature: r.trainer_signature,
            closed_date: r.closed_date,
        })
        .collect())
}

fn escape_ics(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace('\n', "\\n")
        .replace('\r', "")
}

fn guess_content_type(file_name: &str) -> &'static str {
    let lower = file_name.to_ascii_lowercase();
    if lower.ends_with(".pdf") {
        "application/pdf"
    } else if lower.ends_with(".png") {
        "image/png"
    } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        "image/jpeg"
    } else if lower.ends_with(".txt") {
        "text/plain; charset=utf-8"
    } else if lower.ends_with(".csv") {
        "text/csv; charset=utf-8"
    } else if lower.ends_with(".xlsx") {
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
    } else if lower.ends_with(".docx") {
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
    } else {
        "application/octet-stream"
    }
}
