use axum::{
    extract::{Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Json, Router,
};
use serde::Deserialize;

use crate::{
    audit::{AuditIntegrityResult, AuditLogDto},
    error::AppError,
    routes::users::PageResponse,
    security::auth::AuthUser,
    AppState,
};

#[derive(Debug, Deserialize)]
struct AuditQueryParams {
    page: Option<i64>,
    size: Option<i64>,
    action: Option<String>,
    username: Option<String>,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/audit", get(get_audit_logs))
        .route("/api/v1/audit/verify-integrity", get(verify_integrity))
        .route("/api/v1/audit/csv", get(export_audit_csv))
}

async fn get_audit_logs(
    State(state): State<AppState>,
    user: AuthUser,
    Query(params): Query<AuditQueryParams>,
) -> Result<Response, AppError> {
    user.require_role("ADMIN")?;

    if let Some(page_num) = params.page {
        let page = page_num.max(0);
        let size = params.size.unwrap_or(50).clamp(1, 500);
        let offset = page * size;
        let action_filter = params
            .action
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let user_pattern = params
            .username
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|u| format!("%{}%", u.to_ascii_lowercase()));

        let total_elements = sqlx::query_scalar::<_, i64>(
            r"
            SELECT COUNT(*)
            FROM audit_logs
            WHERE ($1::TEXT IS NULL OR action = $1)
              AND ($2::TEXT IS NULL OR LOWER(username) LIKE $2)
            ",
        )
        .bind(action_filter)
        .bind(user_pattern.as_deref())
        .fetch_one(&state.pool)
        .await?;

        let content = sqlx::query_as::<_, AuditLogDto>(
            r"
            SELECT id, timestamp, action, username, details, ip_address, previous_hash, log_hash, signature_hmac
            FROM audit_logs
            WHERE ($1::TEXT IS NULL OR action = $1)
              AND ($2::TEXT IS NULL OR LOWER(username) LIKE $2)
            ORDER BY timestamp DESC, id DESC
            LIMIT $3 OFFSET $4
            ",
        )
        .bind(action_filter)
        .bind(user_pattern.as_deref())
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

    let logs = sqlx::query_as::<_, AuditLogDto>(
        r"
        SELECT id, timestamp, action, username, details, ip_address, previous_hash, log_hash, signature_hmac
        FROM audit_logs
        ORDER BY timestamp DESC, id DESC
        ",
    )
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(logs).into_response())
}

async fn verify_integrity(
    State(state): State<AppState>,
    user: AuthUser,
) -> Result<Json<AuditIntegrityResult>, AppError> {
    user.require_role("ADMIN")?;
    let result = state.audit.verify_integrity(&state.pool).await?;
    Ok(Json(result))
}

async fn export_audit_csv(
    State(state): State<AppState>,
    user: AuthUser,
) -> Result<Response, AppError> {
    user.require_role("ADMIN")?;

    let logs = sqlx::query_as::<_, AuditLogDto>(
        r"
        SELECT id, timestamp, action, username, details, ip_address, previous_hash, log_hash, signature_hmac
        FROM audit_logs
        ORDER BY timestamp DESC, id DESC
        ",
    )
    .fetch_all(&state.pool)
    .await?;

    let mut csv = String::from("ID,Timestamp,Action,Username,Details,IP Address\n");
    for log in logs {
        let ts = log.timestamp.format("%Y-%m-%dT%H:%M:%S").to_string();
        csv.push_str(&format!(
            "{},{},{},{},{},{}\n",
            log.id,
            ts,
            escape_csv_field(Some(&log.action)),
            escape_csv_field(Some(&log.username)),
            escape_csv_field(log.details.as_deref()),
            escape_csv_field(log.ip_address.as_deref()),
        ));
    }

    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        header::HeaderValue::from_static("text/csv; charset=utf-8"),
    );
    headers.insert(
        header::CONTENT_DISPOSITION,
        header::HeaderValue::from_static("attachment; filename=\"audit.csv\""),
    );
    headers.insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("must-revalidate, post-check=0, pre-check=0"),
    );

    Ok((StatusCode::OK, headers, csv.into_bytes()).into_response())
}

fn escape_csv_field(field: Option<&str>) -> String {
    let Some(raw) = field else {
        return String::new();
    };
    let mut clean = raw.replace(['\r', '\n'], " ");
    // CWE-1236: CSV formula injection protection
    if clean.starts_with(['=', '+', '-', '@', '\t']) {
        clean.insert(0, '\'');
    }
    if clean.contains([',', '"', '\'']) {
        let escaped = clean.replace('"', "\"\"");
        format!("\"{escaped}\"")
    } else {
        clean
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_cwe1236_formulas_and_quotes() {
        assert_eq!(escape_csv_field(None), "");
        assert_eq!(escape_csv_field(Some("=SUM(A1)")), "\"'=SUM(A1)\"");
        assert_eq!(escape_csv_field(Some("+CMD")), "\"'+CMD\"");
        assert_eq!(
            escape_csv_field(Some("Hello, \"World\"")),
            "\"Hello, \"\"World\"\"\""
        );
        assert_eq!(escape_csv_field(Some("LOGIN_SUCCESS")), "LOGIN_SUCCESS");
    }
}
