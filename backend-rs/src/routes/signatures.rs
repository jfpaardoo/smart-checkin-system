use axum::{
    extract::{Path, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Router,
};

use crate::{
    error::AppError, routes::users::fetch_user_by_username, security::auth::AuthUser, AppState,
};

pub fn router() -> Router<AppState> {
    Router::new().route("/api/v1/signatures/{file_name}", get(get_signature))
}

async fn get_signature(
    State(state): State<AppState>,
    user: AuthUser,
    Path(file_name): Path<String>,
) -> Result<Response, AppError> {
    let safe_name: String = file_name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '!' | '-'))
        .collect();
    if safe_name.is_empty() {
        return Err(AppError::NotFound("Firma no encontrada.".to_string()));
    }

    let current = fetch_user_by_username(&state.pool, &user.username)
        .await?
        .ok_or_else(|| AppError::NotFound("Usuario no encontrado.".to_string()))?;

    if !user.has_role("ADMIN") {
        let is_own_checkin = sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM checkins WHERE signature = $1 AND user_id = $2)",
        )
        .bind(&safe_name)
        .bind(current.id)
        .fetch_one(&state.pool)
        .await?;

        let is_own_attendance = sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM formation_attendances WHERE signature = $1 AND user_id = $2)",
        )
        .bind(&safe_name)
        .bind(current.id)
        .fetch_one(&state.pool)
        .await?;

        let full_name = format!(
            "{} {}",
            current.first_name.as_deref().unwrap_or(""),
            current.last_name.as_deref().unwrap_or("")
        )
        .trim()
        .to_string();

        let is_trainer_att = sqlx::query_scalar::<_, bool>(
            r"
            SELECT EXISTS(
                SELECT 1
                FROM formation_attendances fa
                INNER JOIN formations f ON fa.formation_id = f.id
                WHERE fa.signature = $1
                  AND (LOWER(COALESCE(f.trainer, '')) = LOWER($2)
                       OR ($3 <> '' AND LOWER(COALESCE(f.trainer, '')) = LOWER($3)))
            )
            ",
        )
        .bind(&safe_name)
        .bind(&current.username)
        .bind(&full_name)
        .fetch_one(&state.pool)
        .await?;

        let is_trainer_form = sqlx::query_scalar::<_, bool>(
            r"
            SELECT EXISTS(
                SELECT 1
                FROM formations
                WHERE trainer_signature = $1
                  AND (LOWER(COALESCE(trainer, '')) = LOWER($2)
                       OR ($3 <> '' AND LOWER(COALESCE(trainer, '')) = LOWER($3)))
            )
            ",
        )
        .bind(&safe_name)
        .bind(&current.username)
        .bind(&full_name)
        .fetch_one(&state.pool)
        .await?;

        if !is_own_checkin && !is_own_attendance && !is_trainer_att && !is_trainer_form {
            return Err(AppError::Forbidden(
                "No tienes autorización para acceder a esta firma digitalizada.".to_string(),
            ));
        }
    }

    let bytes = match state
        .storage
        .load_signature(&safe_name)
        .await?
        .filter(|b| !b.is_empty())
    {
        Some(local_bytes) => local_bytes,
        None => state
            .onedrive
            .download_file(&state.pool, &state.config.encryption_secret, &safe_name)
            .await
            .ok()
            .filter(|b| !b.is_empty())
            .ok_or_else(|| AppError::NotFound("Firma no encontrada.".to_string()))?,
    };

    let content_type = if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "image/jpeg"
    } else {
        "image/png"
    };

    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        header::HeaderValue::from_static(content_type),
    );
    if let Ok(len_val) = header::HeaderValue::from_str(&bytes.len().to_string()) {
        headers.insert(header::CONTENT_LENGTH, len_val);
    }
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        header::HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("private, no-cache, no-store, must-revalidate"),
    );

    Ok((StatusCode::OK, headers, bytes).into_response())
}
