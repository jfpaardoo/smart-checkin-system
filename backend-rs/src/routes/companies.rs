use axum::{
    extract::{Path, State},
    http::{header, HeaderMap, StatusCode},
    routing::get,
    Json, Router,
};
use serde::{Deserialize, Serialize};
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

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CompanyRequest {
    name: String,
    description: Option<String>,
    address: Option<String>,
    latitude: Option<f64>,
    longitude: Option<f64>,
    radius_meters: Option<i32>,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/companies", get(find_all).post(create_company))
        .route(
            "/api/v1/companies/{id}",
            get(find_by_id).put(update_company).delete(delete_company),
        )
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

async fn create_company(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<CompanyRequest>,
) -> Result<(StatusCode, HeaderMap, Json<CompanyDto>), AppError> {
    user.require_role("ADMIN")?;
    let name = req.name.trim();
    if name.is_empty() {
        return Err(AppError::BadRequest(
            "El nombre de la empresa es obligatorio.".to_string(),
        ));
    }

    let created = sqlx::query_as::<_, CompanyDto>(
        r"
        INSERT INTO companies (name, description, address, latitude, longitude, radius_meters)
        VALUES ($1, $2, $3, $4, $5, $6)
        RETURNING id, name, description, address, latitude, longitude, radius_meters
        ",
    )
    .bind(name)
    .bind(req.description.as_deref())
    .bind(req.address.as_deref())
    .bind(req.latitude)
    .bind(req.longitude)
    .bind(req.radius_meters)
    .fetch_one(&state.pool)
    .await?;

    let detail = format!("Creating new company ID {} ({})", created.id, created.name);
    let _ = state
        .audit
        .record(
            &state.pool,
            &state.ws,
            "CREATE_COMPANY",
            &user.username,
            Some(&detail),
            None,
        )
        .await;

    let mut headers = HeaderMap::new();
    if let Ok(loc) = header::HeaderValue::from_str(&format!("/api/v1/companies/{}", created.id)) {
        headers.insert(header::LOCATION, loc);
    }
    Ok((StatusCode::CREATED, headers, Json(created)))
}

async fn update_company(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
    Json(req): Json<CompanyRequest>,
) -> Result<Json<CompanyDto>, AppError> {
    user.require_role("ADMIN")?;
    let name = req.name.trim();
    if name.is_empty() {
        return Err(AppError::BadRequest(
            "El nombre de la empresa es obligatorio.".to_string(),
        ));
    }

    let updated = sqlx::query_as::<_, CompanyDto>(
        r"
        UPDATE companies
        SET name = $1,
            description = $2,
            address = $3,
            latitude = $4,
            longitude = $5,
            radius_meters = $6
        WHERE id = $7
        RETURNING id, name, description, address, latitude, longitude, radius_meters
        ",
    )
    .bind(name)
    .bind(req.description.as_deref())
    .bind(req.address.as_deref())
    .bind(req.latitude)
    .bind(req.longitude)
    .bind(req.radius_meters)
    .bind(id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Company with id {id} not found")))?;

    let detail = format!("Updating company ID {id}");
    let _ = state
        .audit
        .record(
            &state.pool,
            &state.ws,
            "UPDATE_COMPANY",
            &user.username,
            Some(&detail),
            None,
        )
        .await;

    Ok(Json(updated))
}

async fn delete_company(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
) -> Result<StatusCode, AppError> {
    user.require_role("ADMIN")?;
    let res = sqlx::query("DELETE FROM companies WHERE id = $1")
        .bind(id)
        .execute(&state.pool)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound(format!(
            "Company with id {id} not found"
        )));
    }

    let detail = format!("Deleting company ID {id}");
    let _ = state
        .audit
        .record(
            &state.pool,
            &state.ws,
            "DELETE_COMPANY",
            &user.username,
            Some(&detail),
            None,
        )
        .await;

    Ok(StatusCode::NO_CONTENT)
}
