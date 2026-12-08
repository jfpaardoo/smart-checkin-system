use axum::{
    extract::{Query, State},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

use crate::{error::AppError, security::auth::AuthUser, AppState};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TotpQueryParams {
    pub formation_id: Option<String>,
    pub lat: Option<f64>,
    pub lng: Option<f64>,
    pub force: Option<bool>,
}

#[derive(Debug, Serialize)]
pub struct TotpTokenResponse {
    pub token: String,
}

#[derive(Debug, FromRow)]
struct FormationClosedRow {
    status: Option<String>,
    is_closed: Option<bool>,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/totp/current", get(get_current_token))
        .route("/api/v1/totp/regenerate", post(regenerate_token))
}

async fn get_current_token(
    State(state): State<AppState>,
    _user: AuthUser,
    Query(params): Query<TotpQueryParams>,
) -> Result<Json<TotpTokenResponse>, AppError> {
    generate_token_response(&state, params, false).await
}

async fn regenerate_token(
    State(state): State<AppState>,
    _user: AuthUser,
    Query(params): Query<TotpQueryParams>,
) -> Result<Json<TotpTokenResponse>, AppError> {
    generate_token_response(&state, params, true).await
}

async fn generate_token_response(
    state: &AppState,
    params: TotpQueryParams,
    force_override: bool,
) -> Result<Json<TotpTokenResponse>, AppError> {
    let raw_id = params
        .formation_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    if let Some(id_str) = raw_id {
        if let Ok(parsed_id) = id_str.parse::<i32>() {
            let row = sqlx::query_as::<_, FormationClosedRow>(
                "SELECT status, is_closed FROM formations WHERE id = $1",
            )
            .bind(parsed_id)
            .fetch_optional(&state.pool)
            .await?;

            if let Some(f) = row {
                let closed = f.is_closed.unwrap_or(false)
                    || f.status
                        .as_deref()
                        .is_some_and(|s| s.eq_ignore_ascii_case("CLOSED"));
                if closed {
                    return Err(AppError::BadRequest(
                        "Esta formación ya ha finalizado y está cerrada. No se pueden generar códigos QR ni fichajes.".to_string(),
                    ));
                }
            }
        }
    }

    let should_force = force_override || params.force.unwrap_or(false);
    let token = if should_force {
        state.qr_totp.regenerate_token_for_key(raw_id)?
    } else {
        state.qr_totp.current_token_for_key(raw_id)?
    };

    state
        .qr_totp
        .cache_admin_location(raw_id, params.lat, params.lng);

    Ok(Json(TotpTokenResponse { token }))
}
