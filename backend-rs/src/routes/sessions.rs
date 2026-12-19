use axum::{
    extract::{Path, State},
    routing::{delete, get},
    Json, Router,
};
use chrono::{Duration, NaiveDateTime, Utc};
use serde::Serialize;
use sqlx::FromRow;

use crate::{
    error::{AppError, MessageResponse},
    security::auth::{hash_token_sha256, AuthUser},
    AppState,
};

#[derive(Debug, FromRow)]
struct SessionRow {
    id: i32,
    token_hash: String,
    ip_address: Option<String>,
    user_agent: Option<String>,
    device_info: Option<String>,
    created_at: Option<NaiveDateTime>,
    last_activity_at: Option<NaiveDateTime>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UserSessionDto {
    pub id: i32,
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
    pub device_info: Option<String>,
    pub created_at: Option<NaiveDateTime>,
    pub last_activity_at: Option<NaiveDateTime>,
    pub is_current: bool,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/users/me/sessions", get(get_my_active_sessions))
        .route(
            "/api/v1/users/me/sessions/others",
            delete(revoke_other_sessions),
        )
        .route("/api/v1/users/me/sessions/{id}", delete(revoke_session))
}

async fn get_my_active_sessions(
    State(state): State<AppState>,
    user: AuthUser,
) -> Result<Json<Vec<UserSessionDto>>, AppError> {
    let current_hash = hash_token_sha256(&user.token);
    let rows = sqlx::query_as::<_, SessionRow>(
        r"
        SELECT id, token_hash, ip_address, user_agent, device_info, created_at, last_activity_at
        FROM user_sessions
        WHERE username = $1 AND is_active = TRUE
        ORDER BY last_activity_at DESC NULLS LAST
        ",
    )
    .bind(&user.username)
    .fetch_all(&state.pool)
    .await?;

    let expiration_cutoff = Utc::now().naive_utc() - Duration::hours(24);
    let mut active_dtos = Vec::with_capacity(rows.len());

    for row in rows {
        let is_expired = row
            .last_activity_at
            .map(|ts| ts < expiration_cutoff)
            .unwrap_or(false);
        if is_expired {
            sqlx::query("UPDATE user_sessions SET is_active = FALSE WHERE id = $1")
                .bind(row.id)
                .execute(&state.pool)
                .await?;
            continue;
        }
        let is_current = row.token_hash == current_hash;
        active_dtos.push(UserSessionDto {
            id: row.id,
            ip_address: row.ip_address,
            user_agent: row.user_agent,
            device_info: row.device_info,
            created_at: row.created_at,
            last_activity_at: row.last_activity_at,
            is_current,
        });
    }

    Ok(Json(active_dtos))
}

async fn revoke_session(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
) -> Result<Json<MessageResponse>, AppError> {
    let result = sqlx::query(
        "UPDATE user_sessions SET is_active = FALSE WHERE id = $1 AND username = $2 AND is_active = TRUE",
    )
    .bind(id)
    .bind(&user.username)
    .execute(&state.pool)
    .await?;

    if result.rows_affected() == 0 {
        return Err(AppError::NotFound(
            "Sesión no encontrada o ya revocada.".to_string(),
        ));
    }

    Ok(Json(MessageResponse {
        message: "Sesión cerrada correctamente.".to_string(),
    }))
}

async fn revoke_other_sessions(
    State(state): State<AppState>,
    user: AuthUser,
) -> Result<Json<MessageResponse>, AppError> {
    let current_hash = hash_token_sha256(&user.token);
    let result = sqlx::query(
        "UPDATE user_sessions SET is_active = FALSE WHERE username = $1 AND is_active = TRUE AND token_hash <> $2",
    )
    .bind(&user.username)
    .bind(&current_hash)
    .execute(&state.pool)
    .await?;

    Ok(Json(MessageResponse {
        message: format!(
            "Se han cerrado {} sesiones en otros dispositivos.",
            result.rows_affected()
        ),
    }))
}
