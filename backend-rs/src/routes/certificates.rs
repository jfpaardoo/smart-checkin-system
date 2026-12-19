use axum::{
    extract::{Path, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Router,
};
use chrono::{Datelike, NaiveDateTime};
use sqlx::FromRow;

use crate::{
    error::AppError,
    pdf::{
        build_certificate_pdf, generate_attendance_verification_hash, AttendanceHashInput,
        CertificatePdfData,
    },
    security::auth::AuthUser,
    AppState,
};

#[derive(Debug, FromRow)]
struct CertificateRow {
    att_id: i32,
    check_in_date: Option<NaiveDateTime>,
    check_out_date: Option<NaiveDateTime>,
    signature: Option<String>,
    within_working_hours: Option<bool>,
    user_id: i32,
    username: String,
    personal_code: Option<String>,
    locator: Option<String>,
    first_name: Option<String>,
    last_name: Option<String>,
    company_name: Option<String>,
    formation_id: i32,
    formation_name: String,
    formation_description: Option<String>,
    formation_date: Option<NaiveDateTime>,
    location: Option<String>,
    trainer: Option<String>,
    trainer_signature: Option<String>,
}

pub fn router() -> Router<AppState> {
    Router::new().route(
        "/api/v1/certificates/attendance/{attendance_id}",
        get(download_certificate),
    )
}

async fn download_certificate(
    State(state): State<AppState>,
    user: AuthUser,
    Path(attendance_id): Path<i32>,
) -> Result<Response, AppError> {
    let row = sqlx::query_as::<_, CertificateRow>(
        r"
        SELECT fa.id AS att_id, fa.check_in_date, fa.check_out_date, fa.signature,
               fa.within_working_hours,
               u.id AS user_id, u.username, u.personal_code, u.locator, u.first_name, u.last_name,
               c.name AS company_name,
               f.id AS formation_id, f.name AS formation_name, f.description AS formation_description,
               f.formation_date, f.location, f.trainer, f.trainer_signature
        FROM formation_attendances fa
        INNER JOIN appusers u ON fa.user_id = u.id
        LEFT JOIN companies c ON u.company_id = c.id
        INNER JOIN formations f ON fa.formation_id = f.id
        WHERE fa.id = $1
        ",
    )
    .bind(attendance_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("Asistencia no encontrada.".to_string()))?;

    let (Some(cin), Some(cout)) = (row.check_in_date, row.check_out_date) else {
        return Err(AppError::NotFound(
            "El certificado solo está disponible tras completar entrada y salida.".to_string(),
        ));
    };

    if !user.has_role("ADMIN") && !user.username.eq(&row.username) {
        return Err(AppError::Forbidden(
            "No tienes permiso para descargar este certificado.".to_string(),
        ));
    }

    let full_name = format!(
        "{} {}",
        row.first_name.as_deref().unwrap_or(""),
        row.last_name.as_deref().unwrap_or("")
    )
    .trim()
    .to_string();
    let student_name = if full_name.is_empty() {
        row.username.clone()
    } else {
        full_name
    };

    let personal_code = row.personal_code.unwrap_or_default();
    let date_label = format_spanish_long_date(row.formation_date.unwrap_or(cin));
    let duration_label = format_schedule_and_duration(cin, cout);

    let f_date_iso = row
        .formation_date
        .map(|d| d.format("%Y-%m-%dT%H:%M:%S").to_string())
        .unwrap_or_default();
    let cin_iso = cin.format("%Y-%m-%dT%H:%M:%S").to_string();
    let cout_iso = cout.format("%Y-%m-%dT%H:%M:%S").to_string();

    let verification_hash = generate_attendance_verification_hash(&AttendanceHashInput {
        formation_id: row.formation_id,
        formation_date: &f_date_iso,
        user_id: row.user_id,
        personal_code: &personal_code,
        check_in_date: &cin_iso,
        check_out_date: &cout_iso,
        signature: row.signature.as_deref(),
    });

    let student_signature = state
        .storage
        .resolve_signature_bytes(row.signature.as_deref())
        .await;
    let trainer_signature = state
        .storage
        .resolve_signature_bytes(row.trainer_signature.as_deref())
        .await;

    let pdf_bytes = build_certificate_pdf(&CertificatePdfData {
        student_name,
        student_code: personal_code.clone(),
        locator: row.locator.unwrap_or_default(),
        company_name: row.company_name.unwrap_or_else(|| "BA Glass".to_string()),
        formation_name: row.formation_name,
        formation_description: row.formation_description.unwrap_or_default(),
        date_label,
        duration_label,
        location: row
            .location
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "BA Glass Sede".to_string()),
        trainer: row
            .trainer
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "Dirección de Formación".to_string()),
        attendance_id: row.att_id,
        verification_hash,
        within_working_hours: row.within_working_hours.unwrap_or(true),
        student_signature,
        trainer_signature,
    });

    let safe_code: String = personal_code
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        .collect();
    let download_name = if safe_code.is_empty() {
        format!("Certificado_{attendance_id}.pdf")
    } else {
        format!("Certificado_{safe_code}.pdf")
    };

    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        header::HeaderValue::from_static("application/pdf"),
    );
    if let Ok(disp) =
        header::HeaderValue::from_str(&format!("attachment; filename=\"{download_name}\""))
    {
        headers.insert(header::CONTENT_DISPOSITION, disp);
    }
    headers.insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("must-revalidate, post-check=0, pre-check=0"),
    );

    Ok((StatusCode::OK, headers, pdf_bytes).into_response())
}

fn format_spanish_long_date(dt: NaiveDateTime) -> String {
    let month = match dt.month() {
        1 => "enero",
        2 => "febrero",
        3 => "marzo",
        4 => "abril",
        5 => "mayo",
        6 => "junio",
        7 => "julio",
        8 => "agosto",
        9 => "septiembre",
        10 => "octubre",
        11 => "noviembre",
        _ => "diciembre",
    };
    format!("{} de {month} de {}", dt.day(), dt.year())
}

fn format_schedule_and_duration(check_in: NaiveDateTime, check_out: NaiveDateTime) -> String {
    let cin_str = check_in.format("%H:%M").to_string();
    let cout_str = check_out.format("%H:%M").to_string();
    let mins = check_out
        .signed_duration_since(check_in)
        .num_minutes()
        .max(0);
    let hours = mins / 60;
    let rem = mins % 60;
    let dur_str = if hours > 0 && rem > 0 {
        format!("{hours} h {rem:02} min")
    } else if hours > 0 {
        format!("{hours} h")
    } else if rem > 0 {
        format!("{rem} min")
    } else {
        "< 1 min".to_string()
    };
    format!("{cin_str} - {cout_str} ({dur_str})")
}
