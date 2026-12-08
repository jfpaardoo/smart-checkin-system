use axum::{
    extract::{Path, State},
    routing::get,
    Json, Router,
};
use serde::Serialize;
use sqlx::FromRow;

use crate::{
    error::AppError,
    security::auth::{AuthUser, OptionalAuthUser},
    AppState,
};

#[derive(Debug, Clone, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct CompanyDto {
    pub id: i32,
    pub name: String,
    pub description: Option<String>,
    pub address: Option<String>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub radius_meters: Option<i32>,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/companies", get(find_all))
        .route("/api/v1/companies/{id}", get(find_by_id))
}

async fn find_all(
    State(state): State<AppState>,
    OptionalAuthUser(maybe_user): OptionalAuthUser,
) -> Result<Json<Vec<CompanyDto>>, AppError> {
    let is_admin = maybe_user
        .as_ref()
        .map(|u| u.has_role("ADMIN"))
        .unwrap_or(false);

    let mut rows = sqlx::query_as::<_, CompanyDto>(
        "SELECT id, name, description, address, latitude, longitude, radius_meters FROM companies ORDER BY id ASC",
    )
    .fetch_all(&state.pool)
    .await?;

    if !is_admin {
        for c in &mut rows {
            c.latitude = None;
            c.longitude = None;
            c.radius_meters = None;
        }
    }

    Ok(Json(rows))
}

async fn find_by_id(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
) -> Result<Json<CompanyDto>, AppError> {
    user.require_role("ADMIN")?;

    let company = sqlx::query_as::<_, CompanyDto>(
        "SELECT id, name, description, address, latitude, longitude, radius_meters FROM companies WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Company with id {id} not found")))?;

    Ok(Json(company))
}
