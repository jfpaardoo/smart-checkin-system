use axum::{
    extract::State,
    http::StatusCode,
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

use crate::{
    error::AppError, routes::users::fetch_user_by_username, security::auth::AuthUser, AppState,
};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VapidKeyResponse {
    pub public_key: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PushSubscriptionKeys {
    p256dh: String,
    auth: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PushSubscriptionDto {
    endpoint: String,
    #[allow(dead_code)]
    expiration_time: Option<serde_json::Value>,
    keys: PushSubscriptionKeys,
}

#[derive(Debug, Deserialize)]
struct UnsubscribeBody {
    endpoint: Option<String>,
}

#[derive(Debug, FromRow)]
struct PushSubRow {
    id: i32,
    user_id: Option<i32>,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/push/vapid-key", get(get_vapid_key))
        .route("/api/v1/push/subscribe", post(subscribe))
        .route("/api/v1/push/unsubscribe", post(unsubscribe))
}

async fn get_vapid_key(State(state): State<AppState>) -> Json<VapidKeyResponse> {
    Json(VapidKeyResponse {
        public_key: state.config.vapid_public_key.clone(),
    })
}

async fn subscribe(
    State(state): State<AppState>,
    user: AuthUser,
    Json(dto): Json<PushSubscriptionDto>,
) -> Result<StatusCode, AppError> {
    let endpoint = dto.endpoint.trim();
    let p256dh = dto.keys.p256dh.trim();
    let auth = dto.keys.auth.trim();
    if endpoint.is_empty() || p256dh.is_empty() || auth.is_empty() {
        return Err(AppError::BadRequest(
            "Endpoint y claves p256dh/auth son obligatorios.".to_string(),
        ));
    }

    let current = fetch_user_by_username(&state.pool, &user.username)
        .await?
        .ok_or_else(|| AppError::NotFound("Usuario no encontrado.".to_string()))?;

    let mut tx = state.pool.begin().await?;
    let existing = sqlx::query_as::<_, PushSubRow>(
        "SELECT id, user_id FROM push_subscriptions WHERE endpoint = $1 ORDER BY id ASC",
    )
    .bind(endpoint)
    .fetch_all(&mut *tx)
    .await?;

    if let Some(first) = existing.first() {
        for dup in existing.iter().skip(1) {
            sqlx::query("DELETE FROM push_subscriptions WHERE id = $1")
                .bind(dup.id)
                .execute(&mut *tx)
                .await?;
        }
        if first.user_id != Some(current.id) {
            sqlx::query(
                "UPDATE push_subscriptions SET user_id = $1, p256dh = $2, auth = $3 WHERE id = $4",
            )
            .bind(current.id)
            .bind(p256dh)
            .bind(auth)
            .bind(first.id)
            .execute(&mut *tx)
            .await?;
        } else {
            sqlx::query("UPDATE push_subscriptions SET p256dh = $1, auth = $2 WHERE id = $3")
                .bind(p256dh)
                .bind(auth)
                .bind(first.id)
                .execute(&mut *tx)
                .await?;
        }
    } else {
        sqlx::query(
            "INSERT INTO push_subscriptions (user_id, endpoint, p256dh, auth) VALUES ($1, $2, $3, $4)",
        )
        .bind(current.id)
        .bind(endpoint)
        .bind(p256dh)
        .bind(auth)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;
    Ok(StatusCode::OK)
}

async fn unsubscribe(
    State(state): State<AppState>,
    _user: AuthUser,
    Json(body): Json<UnsubscribeBody>,
) -> Result<StatusCode, AppError> {
    if let Some(ep) = body
        .endpoint
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        sqlx::query("DELETE FROM push_subscriptions WHERE endpoint = $1")
            .bind(ep)
            .execute(&state.pool)
            .await?;
    }
    Ok(StatusCode::OK)
}
