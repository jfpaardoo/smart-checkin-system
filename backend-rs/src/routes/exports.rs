use axum::{
    extract::{Path, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Router,
};
use chrono::{Datelike, Duration as ChronoDuration, NaiveDate, NaiveDateTime, Utc};
use rust_xlsxwriter::{
    Color as XlsxColor, Format, FormatAlign, FormatBorder, Image as XlsxImage, Workbook,
};
use serde::Deserialize;
use serde_json::json;
use sqlx::FromRow;

use crate::{
    error::AppError,
    pdf::{
        build_ba_logo_png, build_kpi_table_report_pdf, build_official_for99_pdf,
        build_user_dossier_pdf, generate_attendance_verification_hash, generate_audit_log_hash,
        generate_detail_hash, sha256_hex, trim_signature_png, AttendanceHashInput, KpiCard,
        OfficialFor99Attendee, OfficialFor99Data,
    },
    routes::{checkins::CheckinDto, users::fetch_user_by_username},
    security::auth::AuthUser,
    AppState,
};

const NOT_AVAILABLE: &str = "N/A";
const MAX_CHECKINS_EXPORT: i64 = 10_000;
const MAX_FORMATIONS_EXPORT: i64 = 5_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ExportFormat {
    Csv,
    Excel,
    Pdf,
}

impl ExportFormat {
    fn parse(raw: &str) -> Result<Self, AppError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "csv" => Ok(Self::Csv),
            "excel" | "xlsx" => Ok(Self::Excel),
            "pdf" => Ok(Self::Pdf),
            other => Err(AppError::BadRequest(format!(
                "Unsupported export format: {other}"
            ))),
        }
    }

    fn extension(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Excel => "xlsx",
            Self::Pdf => "pdf",
        }
    }

    fn content_type(self) -> &'static str {
        match self {
            Self::Csv => "text/csv; charset=utf-8",
            Self::Excel => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            Self::Pdf => "application/pdf",
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OfficialSheetQuery {
    formation_word: Option<String>,
    summary_word: Option<String>,
    filename: Option<String>,
    format: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExportFilterQuery {
    search: Option<String>,
    company_id: Option<i32>,
    locator: Option<String>,
    role: Option<String>,
    performance: Option<String>,
    is_working: Option<bool>,
    start_date: Option<String>,
    end_date: Option<String>,
    attendance_status: Option<String>,
    formation_id: Option<i32>,
    user_id: Option<i32>,
}

#[derive(Debug, FromRow)]
struct FormationHeaderRow {
    name: String,
    description: Option<String>,
    formation_date: Option<NaiveDateTime>,
    location: Option<String>,
    trainer: Option<String>,
    observations: Option<String>,
    trainer_signature: Option<String>,
}

#[derive(Debug, FromRow)]
struct OfficialAttendeeRow {
    user_id: i32,
    personal_code: Option<String>,
    first_name: Option<String>,
    last_name: Option<String>,
    username: String,
    is_working: Option<bool>,
    signature: Option<String>,
    within_working_hours: Option<bool>,
}

#[derive(Debug, FromRow)]
struct UserFormationJoinedRow {
    att_id: i32,
    user_id: i32,
    username: String,
    email: String,
    personal_code: Option<String>,
    locator: Option<String>,
    first_name: Option<String>,
    last_name: Option<String>,
    company_id: Option<i32>,
    company_name: Option<String>,
    authority: Option<String>,
    is_working: Option<bool>,
    formation_id: i32,
    formation_name: String,
    formation_date: Option<NaiveDateTime>,
    check_in_date: Option<NaiveDateTime>,
    check_out_date: Option<NaiveDateTime>,
    signature: Option<String>,
}

#[derive(Debug, FromRow)]
struct UserAnalyticsExportRow {
    id: i32,
    username: String,
    personal_code: Option<String>,
    locator: Option<String>,
    first_name: Option<String>,
    last_name: Option<String>,
    company_id: Option<i32>,
    company_name: Option<String>,
    authority: Option<String>,
    is_working: Option<bool>,
    total_checkins: i64,
    formations_assigned: i64,
    formations_attended: i64,
    formations_completed: i64,
    total_formation_minutes: i64,
}

#[derive(Debug, FromRow)]
struct CheckinExportRow {
    id: i32,
    check_in_date: NaiveDateTime,
    check_in_type: String,
    signature: Option<String>,
    user_id: i32,
    username: String,
    personal_code: Option<String>,
    first_name: Option<String>,
    last_name: Option<String>,
    company_id: Option<i32>,
    company_name: Option<String>,
}

#[derive(Debug, FromRow)]
struct AuditLogRow {
    id: i32,
    action: String,
    username: String,
    details: Option<String>,
    ip_address: Option<String>,
    timestamp: NaiveDateTime,
    log_hash: Option<String>,
    current_hash: Option<String>,
}

#[derive(Debug, FromRow)]
struct SessionExportRow {
    id: i32,
    device_info: Option<String>,
    user_agent: Option<String>,
    ip_address: Option<String>,
    created_at: Option<NaiveDateTime>,
    last_activity_at: Option<NaiveDateTime>,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/exports/formations/{id}/official-sheet",
            get(export_official_sheet),
        )
        .route(
            "/api/v1/exports/user-formations/{format}",
            get(export_user_formations),
        )
        .route(
            "/api/v1/exports/user/{user_id}/{format}",
            get(export_single_user_dossier),
        )
        .route("/api/v1/exports/users/{format}", get(export_users))
        .route("/api/v1/exports/checkins/{format}", get(export_checkins))
        .route(
            "/api/v1/exports/formations/{format}",
            get(export_formations),
        )
        .route("/api/v1/exports/audit/{format}", get(export_audit_logs))
        .route("/api/v1/exports/me/export", get(export_my_data))
}

async fn export_official_sheet(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<i32>,
    Query(params): Query<OfficialSheetQuery>,
) -> Result<Response, AppError> {
    user.require_role("HR_MANAGER")?;
    let raw_fmt = params.format.as_deref().unwrap_or("excel");
    let fmt = match ExportFormat::parse(raw_fmt)? {
        ExportFormat::Pdf => ExportFormat::Pdf,
        ExportFormat::Excel | ExportFormat::Csv => ExportFormat::Excel,
    };

    let formation = sqlx::query_as::<_, FormationHeaderRow>(
        "SELECT name, description, formation_date, location, trainer, observations, trainer_signature FROM formations WHERE id = $1",
    )
    .bind(id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("Formación no encontrada".to_string()))?;

    let attendees = sqlx::query_as::<_, OfficialAttendeeRow>(
        r"
        SELECT u.id AS user_id, u.personal_code, u.first_name, u.last_name, u.username,
               u.is_working, fa.signature, fa.within_working_hours
        FROM formation_attendances fa
        INNER JOIN appusers u ON fa.user_id = u.id
        WHERE fa.formation_id = $1
        ORDER BY fa.id ASC
        ",
    )
    .bind(id)
    .fetch_all(&state.pool)
    .await?;

    let mut attendee_meta = Vec::with_capacity(attendees.len());
    let mut sig_tasks = tokio::task::JoinSet::new();
    for (idx, att) in attendees.into_iter().enumerate() {
        let pos = idx + 1;
        let combined = format!(
            "{} {}",
            att.first_name.as_deref().unwrap_or(""),
            att.last_name.as_deref().unwrap_or("")
        )
        .trim()
        .to_string();
        let full_name = if !combined.is_empty() {
            combined
        } else if !att.username.trim().is_empty() {
            att.username
        } else {
            format!("Asistente {pos}")
        };
        let personal_code = att
            .personal_code
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| att.user_id.to_string());
        let within_working_hours = att
            .within_working_hours
            .unwrap_or_else(|| att.is_working != Some(false));
        let sig_ref = att.signature;
        let task_state = state.clone();
        sig_tasks.spawn(async move {
            let bytes = task_state.resolve_signature_bytes(sig_ref.as_deref()).await;
            (Some(idx), bytes)
        });

        attendee_meta.push((full_name, personal_code, within_working_hours));
    }

    let trainer_sig_ref = formation.trainer_signature.clone();
    let trainer_state = state.clone();
    sig_tasks.spawn(async move {
        let bytes = trainer_state
            .resolve_signature_bytes(trainer_sig_ref.as_deref())
            .await;
        (None, bytes)
    });

    let mut attendee_sigs: Vec<Option<Vec<u8>>> = vec![None; attendee_meta.len()];
    let mut trainer_signature: Option<Vec<u8>> = None;
    while let Some(res) = sig_tasks.join_next().await {
        if let Ok((maybe_idx, bytes)) = res {
            match maybe_idx {
                Some(idx) => attendee_sigs[idx] = bytes,
                None => trainer_signature = bytes,
            }
        }
    }

    let for99_attendees = attendee_meta
        .into_iter()
        .zip(attendee_sigs)
        .map(
            |((full_name, personal_code, within_working_hours), signature_bytes)| {
                OfficialFor99Attendee {
                    full_name,
                    personal_code,
                    within_working_hours,
                    signature_bytes,
                }
            },
        )
        .collect();

    let (date_label, start_time, end_time) = match formation.formation_date {
        Some(dt) => {
            let end_dt = dt + ChronoDuration::hours(1);
            (
                format_spanish_for99_date(dt),
                dt.format("%H:%M").to_string(),
                end_dt.format("%H:%M").to_string(),
            )
        }
        None => (String::new(), String::new(), String::new()),
    };

    let for99_data = OfficialFor99Data {
        course_name: formation.name.clone(),
        date_label,
        start_time,
        end_time,
        location: formation
            .location
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "BA VILLAFRANCA".to_string()),
        trainer: formation
            .trainer
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "VICTOR PARDO".to_string()),
        summary: formation.description.clone().unwrap_or_default(),
        observations: formation.observations.clone().unwrap_or_default(),
        trainer_signature,
        attendees: for99_attendees,
    };

    let data = match fmt {
        ExportFormat::Pdf => build_official_for99_pdf(&for99_data),
        ExportFormat::Excel | ExportFormat::Csv => render_official_for99_excel(&for99_data)?,
    };
    let download_name = build_official_sheet_filename(&formation, &params, fmt);

    // Non-blocking background archival to OneDrive (mirrors Java ExportRestController)
    let onedrive = state.onedrive.clone();
    let pool = state.pool.clone();
    let enc_secret = state.config.encryption_secret.clone();
    let upload_bytes = data.clone();
    let upload_name = download_name.clone();
    let upload_folder = formation.name.clone();
    tokio::spawn(async move {
        if let Err(err) = onedrive
            .upload_official_sheet(
                &pool,
                &enc_secret,
                upload_bytes,
                &upload_name,
                &upload_folder,
            )
            .await
        {
            tracing::warn!(error = %err, "Failed archiving official FOR 99 sheet to OneDrive");
        }
    });

    Ok(attachment_response(
        data,
        &download_name,
        fmt.content_type(),
    ))
}

async fn export_user_formations(
    State(state): State<AppState>,
    user: AuthUser,
    Path(format): Path<String>,
    Query(filter): Query<ExportFilterQuery>,
) -> Result<Response, AppError> {
    user.require_role("HR_MANAGER")?;
    let fmt = ExportFormat::parse(&format)?;

    let rows = query_user_formation_rows(&state, &filter).await?;
    let headers = [
        "UserID",
        "Username",
        "PersonalCode",
        "FullName",
        "Email",
        "Locator",
        "Company",
        "Role",
        "WorkingStatus",
        "FormationID",
        "FormationName",
        "ScheduledDate",
        "AttendanceStatus",
        "CheckInTime",
        "CheckOutTime",
        "DurationMinutes",
        "DurationFormatted",
        "SignaturePresent",
        "IntegrityHash",
    ];

    let mut total_mins_sum = 0i64;
    let mut attended_count = 0i64;
    let mut signed_count = 0i64;
    let data_rows: Vec<Vec<String>> = rows
        .into_iter()
        .map(|r| {
            let full_name =
                format_full_name(r.first_name.as_deref(), r.last_name.as_deref(), &r.username);
            let status = compute_attendance_status(r.check_in_date, r.check_out_date);
            if status == "ASISTIÓ" {
                attended_count += 1;
            }
            let mins = duration_minutes(r.check_in_date, r.check_out_date);
            total_mins_sum += mins;
            let has_sig = r.signature.as_deref().is_some_and(|s| !s.trim().is_empty());
            if has_sig {
                signed_count += 1;
            }
            let hash = generate_attendance_verification_hash(&AttendanceHashInput {
                formation_id: r.formation_id,
                formation_date: &iso_opt(r.formation_date),
                user_id: r.user_id,
                personal_code: r.personal_code.as_deref().unwrap_or(""),
                check_in_date: &iso_opt(r.check_in_date),
                check_out_date: &iso_opt(r.check_out_date),
                signature: r.signature.as_deref(),
            });

            vec![
                r.user_id.to_string(),
                r.username,
                r.personal_code.unwrap_or_else(|| NOT_AVAILABLE.to_string()),
                full_name,
                r.email,
                r.locator.unwrap_or_else(|| NOT_AVAILABLE.to_string()),
                r.company_name.unwrap_or_else(|| NOT_AVAILABLE.to_string()),
                r.authority.unwrap_or_else(|| NOT_AVAILABLE.to_string()),
                yes_no(r.is_working.unwrap_or(false)).to_string(),
                r.formation_id.to_string(),
                r.formation_name,
                format_dt(r.formation_date),
                status.to_string(),
                format_dt(r.check_in_date),
                format_dt(r.check_out_date),
                mins.to_string(),
                format_duration_hours_minutes(mins),
                yes_no(has_sig).to_string(),
                hash,
            ]
        })
        .collect();

    let kpis = [
        KpiCard {
            value: data_rows.len().to_string(),
            label: "Registros Totales".to_string(),
        },
        KpiCard {
            value: attended_count.to_string(),
            label: "Asistencias Completadas".to_string(),
        },
        KpiCard {
            value: format!("{}h {}m", total_mins_sum / 60, total_mins_sum % 60),
            label: "Horas Formativas Totales".to_string(),
        },
        KpiCard {
            value: signed_count.to_string(),
            label: "Firmas Digitales".to_string(),
        },
    ];
    let bytes = render_table_bytes(
        fmt,
        "Informe de Asistencia a Formaciones",
        "Distribution Academy",
        &kpis,
        &headers,
        &data_rows,
        None,
    )?;
    let filename = format!("asistencias_formaciones_detallado.{}", fmt.extension());
    Ok(attachment_response(bytes, &filename, fmt.content_type()))
}

async fn export_single_user_dossier(
    State(state): State<AppState>,
    user: AuthUser,
    Path((user_id, format)): Path<(i32, String)>,
) -> Result<Response, AppError> {
    user.require_role("HR_MANAGER")?;
    let fmt = ExportFormat::parse(&format)?;

    let users = query_users_analytics_rows(
        &state,
        &ExportFilterQuery {
            search: None,
            company_id: None,
            locator: None,
            role: None,
            performance: None,
            is_working: None,
            start_date: None,
            end_date: None,
            attendance_status: None,
            formation_id: None,
            user_id: Some(user_id),
        },
        Some(user_id),
    )
    .await?;

    let target = users
        .into_iter()
        .next()
        .ok_or_else(|| AppError::NotFound(format!("User not found: {user_id}")))?;

    let sessions = query_user_formation_rows(
        &state,
        &ExportFilterQuery {
            search: None,
            company_id: None,
            locator: None,
            role: None,
            performance: None,
            is_working: None,
            start_date: None,
            end_date: None,
            attendance_status: None,
            formation_id: None,
            user_id: Some(user_id),
        },
    )
    .await?;

    let full_name = format_full_name(
        target.first_name.as_deref(),
        target.last_name.as_deref(),
        &target.username,
    );
    // Parity fix with AnalyticsService.java:382 and routes/analytics.rs: use formations_attended
    let rate = compute_attendance_pct(target.formations_assigned, target.formations_attended);
    let headers = [
        "FormationID",
        "FormationName",
        "ScheduledDate",
        "Status",
        "CheckInTime",
        "CheckOutTime",
        "DurationMinutes",
        "SignaturePresent",
        "VerificationHash",
    ];

    let session_rows: Vec<Vec<String>> = sessions
        .into_iter()
        .map(|s| {
            let status = compute_attendance_status(s.check_in_date, s.check_out_date);
            let mins = duration_minutes(s.check_in_date, s.check_out_date);
            let has_sig = s.signature.as_deref().is_some_and(|v| !v.trim().is_empty());
            let hash = generate_detail_hash(
                s.formation_id,
                &s.formation_name,
                if has_sig {
                    s.signature.as_deref()
                } else {
                    None
                },
            );
            vec![
                s.formation_id.to_string(),
                s.formation_name,
                format_dt(s.formation_date),
                status.to_string(),
                format_dt(s.check_in_date),
                format_dt(s.check_out_date),
                mins.to_string(),
                yes_no(has_sig).to_string(),
                hash,
            ]
        })
        .collect();

    let bytes = match fmt {
        ExportFormat::Csv => {
            let mut lines = Vec::new();
            lines.push("# --- EMPLOYEE DOSSIER SUMMARY ---".to_string());
            lines.push("Property,Value".to_string());
            lines.push(format!("UserID,{}", target.id));
            lines.push(format!("Username,{}", sanitize_csv_cell(&target.username)));
            lines.push(format!(
                "PersonalCode,{}",
                sanitize_csv_cell(target.personal_code.as_deref().unwrap_or(""))
            ));
            lines.push(format!("FullName,{}", sanitize_csv_cell(&full_name)));
            lines.push(format!(
                "Company,{}",
                sanitize_csv_cell(target.company_name.as_deref().unwrap_or(""))
            ));
            lines.push(format!(
                "Locator,{}",
                sanitize_csv_cell(target.locator.as_deref().unwrap_or(""))
            ));
            lines.push(format!(
                "Role,{}",
                sanitize_csv_cell(target.authority.as_deref().unwrap_or(""))
            ));
            lines.push(format!("AttendanceRate,{rate:.1}%"));
            lines.push(format!(
                "TotalFormationMinutes,{}",
                target.total_formation_minutes
            ));
            lines.push(String::new());
            lines.push("# --- FORMATION SESSIONS ---".to_string());
            lines.push(headers.join(","));
            for row in &session_rows {
                lines.push(
                    row.iter()
                        .map(|c| sanitize_csv_cell(c))
                        .collect::<Vec<_>>()
                        .join(","),
                );
            }
            let mut out = vec![0xEF, 0xBB, 0xBF];
            out.extend_from_slice(lines.join("\n").as_bytes());
            out.push(b'\n');
            out
        }
        ExportFormat::Excel => build_xlsx_bytes(
            &format!("Expediente - {full_name}"),
            &headers,
            &session_rows,
        )?,
        ExportFormat::Pdf => {
            let company_str = target.company_name.as_deref().unwrap_or(NOT_AVAILABLE);
            let locator_str = target.locator.as_deref().unwrap_or(NOT_AVAILABLE);
            let role_str = target.authority.as_deref().unwrap_or(NOT_AVAILABLE);
            let work_status = if target.is_working.unwrap_or(false) {
                "Activo (Trabajando)"
            } else {
                "Inactivo"
            };
            let info_pairs = [
                ("Empresa / Centro", company_str),
                ("Sede / Localizador", locator_str),
                ("Rol en el Sistema", role_str),
                ("Estado de Jornada", work_status),
            ];
            let kpis = [
                KpiCard {
                    value: target.formations_assigned.to_string(),
                    label: "Cursos Asignados".to_string(),
                },
                KpiCard {
                    value: target.formations_attended.to_string(),
                    label: "Cursos Asistidos".to_string(),
                },
                KpiCard {
                    value: format!("{rate:.1}%"),
                    label: "Tasa Asistencia".to_string(),
                },
                KpiCard {
                    value: format!(
                        "{}h {}m",
                        target.total_formation_minutes / 60,
                        target.total_formation_minutes % 60
                    ),
                    label: "Tiempo en Formacion".to_string(),
                },
            ];
            build_user_dossier_pdf(
                "Expediente de Formacion y Asistencias",
                &format!(
                    "Empleado: {full_name} ({})",
                    target.personal_code.as_deref().unwrap_or(NOT_AVAILABLE)
                ),
                &info_pairs,
                &kpis,
                &headers,
                &session_rows,
            )
        }
    };

    let clean_username: String = target
        .username
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let filename = format!("expediente_formativo_{clean_username}.{}", fmt.extension());
    Ok(attachment_response(bytes, &filename, fmt.content_type()))
}

async fn export_users(
    State(state): State<AppState>,
    user: AuthUser,
    Path(format): Path<String>,
    Query(filter): Query<ExportFilterQuery>,
) -> Result<Response, AppError> {
    user.require_role("HR_MANAGER")?;
    let fmt = ExportFormat::parse(&format)?;

    let users = query_users_analytics_rows(&state, &filter, None).await?;
    let headers = [
        "ID",
        "Username",
        "PersonalCode",
        "Locator",
        "FirstName",
        "LastName",
        "Company",
        "Role",
        "CurrentlyWorking",
        "TotalCheckins",
        "TotalWorkMinutes",
        "FormationsAssigned",
        "FormationsAttended",
        "FormationsCompleted",
        "AttendanceRate",
        "TotalFormationMinutes",
    ];

    let total_users = users.len();
    let currently_working = users
        .iter()
        .filter(|u| u.is_working.unwrap_or(false))
        .count();
    let total_formation_mins: i64 = users.iter().map(|u| u.total_formation_minutes).sum();
    let mut sum_rate = 0.0f64;

    let rows: Vec<Vec<String>> = users
        .into_iter()
        .map(|u| {
            let rate = compute_attendance_pct(u.formations_assigned, u.formations_attended);
            sum_rate += rate;
            vec![
                u.id.to_string(),
                u.username,
                u.personal_code.unwrap_or_else(|| NOT_AVAILABLE.to_string()),
                u.locator.unwrap_or_else(|| NOT_AVAILABLE.to_string()),
                u.first_name.unwrap_or_else(|| NOT_AVAILABLE.to_string()),
                u.last_name.unwrap_or_else(|| NOT_AVAILABLE.to_string()),
                u.company_name.unwrap_or_else(|| NOT_AVAILABLE.to_string()),
                u.authority.unwrap_or_else(|| NOT_AVAILABLE.to_string()),
                yes_no(u.is_working.unwrap_or(false)).to_string(),
                u.total_checkins.to_string(),
                "0".to_string(),
                u.formations_assigned.to_string(),
                u.formations_attended.to_string(),
                u.formations_completed.to_string(),
                format!("{rate:.1}"),
                u.total_formation_minutes.to_string(),
            ]
        })
        .collect();

    let avg_rate = if total_users > 0 {
        sum_rate / (total_users as f64)
    } else {
        0.0
    };
    let kpis = [
        KpiCard {
            value: total_users.to_string(),
            label: "Total Empleados".to_string(),
        },
        KpiCard {
            value: currently_working.to_string(),
            label: "Actualmente Fichados".to_string(),
        },
        KpiCard {
            value: format!("{avg_rate:.1}%"),
            label: "Asistencia Media".to_string(),
        },
        KpiCard {
            value: format!(
                "{}h {}m",
                total_formation_mins / 60,
                total_formation_mins % 60
            ),
            label: "Horas Formativas Totales".to_string(),
        },
    ];
    let bytes = render_table_bytes(
        fmt,
        "Informe Ejecutivo de Empleados y Analiticas",
        "Distribution Academy",
        &kpis,
        &headers,
        &rows,
        None,
    )?;
    let filename = format!("empleados_analiticas.{}", fmt.extension());
    Ok(attachment_response(bytes, &filename, fmt.content_type()))
}

async fn export_checkins(
    State(state): State<AppState>,
    user: AuthUser,
    Path(format): Path<String>,
    Query(filter): Query<ExportFilterQuery>,
) -> Result<Response, AppError> {
    user.require_role("HR_MANAGER")?;
    let fmt = ExportFormat::parse(&format)?;

    let start_dt = parse_filter_start(filter.start_date.as_deref())?;
    let end_dt = parse_filter_end(filter.end_date.as_deref())?;
    let search_q = filter
        .search
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());

    let raw_rows = sqlx::query_as::<_, CheckinExportRow>(
        r"
        SELECT ch.id, ch.check_in_date, ch.check_in_type, ch.signature,
               u.id AS user_id, u.username, u.personal_code, u.first_name, u.last_name,
               u.company_id, c.name AS company_name
        FROM checkins ch
        INNER JOIN appusers u ON ch.user_id = u.id
        LEFT JOIN companies c ON u.company_id = c.id
        ORDER BY ch.check_in_date DESC, ch.id DESC
        LIMIT $1
        ",
    )
    .bind(MAX_CHECKINS_EXPORT)
    .fetch_all(&state.pool)
    .await?;

    let mut entradas = 0usize;
    let mut salidas = 0usize;
    let mut con_firma = 0usize;
    let filtered: Vec<Vec<String>> = raw_rows
        .into_iter()
        .filter(|r| {
            filter
                .company_id
                .is_none_or(|cid| r.company_id == Some(cid))
        })
        .filter(|r| filter.user_id.is_none_or(|uid| r.user_id == uid))
        .filter(|r| start_dt.is_none_or(|s| r.check_in_date >= s))
        .filter(|r| end_dt.is_none_or(|e| r.check_in_date <= e))
        .filter(|r| {
            search_q.as_deref().is_none_or(|q| {
                r.username.to_ascii_lowercase().contains(q)
                    || r.first_name
                        .as_deref()
                        .is_some_and(|v| v.to_ascii_lowercase().contains(q))
                    || r.last_name
                        .as_deref()
                        .is_some_and(|v| v.to_ascii_lowercase().contains(q))
                    || r.personal_code
                        .as_deref()
                        .is_some_and(|v| v.to_ascii_lowercase().contains(q))
            })
        })
        .map(|r| {
            let full_name =
                format_full_name(r.first_name.as_deref(), r.last_name.as_deref(), &r.username);
            let has_sig = r.signature.as_deref().is_some_and(|s| !s.trim().is_empty());
            if r.check_in_type.eq_ignore_ascii_case("ENTRADA") {
                entradas += 1;
            } else if r.check_in_type.eq_ignore_ascii_case("SALIDA") {
                salidas += 1;
            }
            if has_sig {
                con_firma += 1;
            }
            vec![
                r.id.to_string(),
                r.username,
                r.personal_code.unwrap_or_else(|| NOT_AVAILABLE.to_string()),
                full_name,
                r.company_name.unwrap_or_else(|| NOT_AVAILABLE.to_string()),
                r.check_in_type,
                format_dt(Some(r.check_in_date)),
                yes_no(has_sig).to_string(),
            ]
        })
        .collect();

    let headers = [
        "ID",
        "Username",
        "PersonalCode",
        "FullName",
        "Company",
        "Direction",
        "Timestamp",
        "SignaturePresent",
    ];
    let kpis = [
        KpiCard {
            value: filtered.len().to_string(),
            label: "Fichajes Totales".to_string(),
        },
        KpiCard {
            value: entradas.to_string(),
            label: "Entradas Registradas".to_string(),
        },
        KpiCard {
            value: salidas.to_string(),
            label: "Salidas Registradas".to_string(),
        },
        KpiCard {
            value: con_firma.to_string(),
            label: "Fichajes con Firma".to_string(),
        },
    ];
    let bytes = render_table_bytes(
        fmt,
        "Informe de Fichajes y Registro de Jornada",
        "Control Horario y Presencialidad",
        &kpis,
        &headers,
        &filtered,
        None,
    )?;
    let filename = format!("checkins.{}", fmt.extension());
    Ok(attachment_response(bytes, &filename, fmt.content_type()))
}

async fn export_formations(
    State(state): State<AppState>,
    user: AuthUser,
    Path(format): Path<String>,
    Query(filter): Query<ExportFilterQuery>,
) -> Result<Response, AppError> {
    user.require_role("HR_MANAGER")?;
    let fmt = ExportFormat::parse(&format)?;

    let start_dt = parse_filter_start(filter.start_date.as_deref())?;
    let end_dt = parse_filter_end(filter.end_date.as_deref())?;
    let search_q = filter
        .search
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());

    let raw_rows = query_user_formation_rows(&state, &filter).await?;
    let mut formation_ids = std::collections::HashSet::new();
    let mut signed_attendances = 0usize;
    let filtered: Vec<Vec<String>> = raw_rows
        .into_iter()
        .filter(|r| start_dt.is_none_or(|s| r.formation_date.is_some_and(|fd| fd >= s)))
        .filter(|r| end_dt.is_none_or(|e| r.formation_date.is_some_and(|fd| fd <= e)))
        .filter(|r| {
            search_q
                .as_deref()
                .is_none_or(|q| r.formation_name.to_ascii_lowercase().contains(q))
        })
        .take(MAX_FORMATIONS_EXPORT as usize)
        .map(|r| {
            formation_ids.insert(r.formation_id);
            let full_name =
                format_full_name(r.first_name.as_deref(), r.last_name.as_deref(), &r.username);
            let mins = duration_minutes(r.check_in_date, r.check_out_date);
            let has_sig = r.signature.as_deref().is_some_and(|s| !s.trim().is_empty());
            if has_sig {
                signed_attendances += 1;
            }
            let hash = generate_attendance_verification_hash(&AttendanceHashInput {
                formation_id: r.formation_id,
                formation_date: &iso_opt(r.formation_date),
                user_id: r.user_id,
                personal_code: r.personal_code.as_deref().unwrap_or(""),
                check_in_date: &iso_opt(r.check_in_date),
                check_out_date: &iso_opt(r.check_out_date),
                signature: r.signature.as_deref(),
            });
            vec![
                r.formation_id.to_string(),
                r.formation_name,
                format_dt(r.formation_date),
                r.user_id.to_string(),
                r.username,
                r.personal_code.unwrap_or_else(|| NOT_AVAILABLE.to_string()),
                full_name,
                r.company_name.unwrap_or_else(|| NOT_AVAILABLE.to_string()),
                format_dt(r.check_in_date),
                format_dt(r.check_out_date),
                mins.to_string(),
                yes_no(has_sig).to_string(),
                hash,
            ]
        })
        .collect();

    let headers = [
        "FormationID",
        "FormationName",
        "ScheduledDate",
        "UserID",
        "Username",
        "PersonalCode",
        "FullName",
        "Company",
        "CheckInTime",
        "CheckOutTime",
        "Duration(Minutes)",
        "SignaturePresent",
        "AuditVerificationHash",
    ];
    let kpis = [
        KpiCard {
            value: formation_ids.len().to_string(),
            label: "Cursos Programados".to_string(),
        },
        KpiCard {
            value: filtered.len().to_string(),
            label: "Asistencias Registradas".to_string(),
        },
        KpiCard {
            value: signed_attendances.to_string(),
            label: "Firmas Digitales Verificadas".to_string(),
        },
    ];
    let bytes = render_table_bytes(
        fmt,
        "Registro Oficial de Formaciones y Asistencias",
        "Expediente de Cumplimiento Normativo",
        &kpis,
        &headers,
        &filtered,
        None,
    )?;
    let filename = format!("formations.{}", fmt.extension());
    Ok(attachment_response(bytes, &filename, fmt.content_type()))
}

async fn export_audit_logs(
    State(state): State<AppState>,
    user: AuthUser,
    Path(format): Path<String>,
) -> Result<Response, AppError> {
    user.require_role("ADMIN")?;
    let fmt = ExportFormat::parse(&format)?;

    let logs = sqlx::query_as::<_, AuditLogRow>(
        r"
        SELECT id, action, username, details, ip_address, timestamp, log_hash, current_hash
        FROM audit_logs
        ORDER BY timestamp DESC, id DESC
        LIMIT $1
        ",
    )
    .bind(MAX_CHECKINS_EXPORT)
    .fetch_all(&state.pool)
    .await?;

    let headers = [
        "ID",
        "Timestamp",
        "Action",
        "Username",
        "Details",
        "IPAddress",
        "LogHash",
    ];
    let mut anomalies = 0usize;
    let mut logins = 0usize;
    let mut raw_for_hash = String::new();
    let rows: Vec<Vec<String>> = logs
        .into_iter()
        .map(|l| {
            let ts_str = format_dt(Some(l.timestamp));
            let ip = l.ip_address.unwrap_or_default();
            if l.action.contains("ANOMALY") {
                anomalies += 1;
            }
            if l.action.contains("LOGIN") {
                logins += 1;
            }
            raw_for_hash.push_str(&ts_str);
            raw_for_hash.push_str(&l.action);
            raw_for_hash.push_str(&l.username);
            raw_for_hash.push_str(&ip);
            let hash = l
                .log_hash
                .or(l.current_hash)
                .filter(|h| !h.trim().is_empty())
                .unwrap_or_else(|| generate_audit_log_hash(&ts_str, &l.action, &l.username, &ip));
            vec![
                l.id.to_string(),
                ts_str,
                l.action,
                l.username,
                l.details.unwrap_or_default(),
                ip,
                hash,
            ]
        })
        .collect();

    let doc_hash = sha256_hex(&raw_for_hash);
    let footer_note = format!("Sello de Integridad del Documento (SHA-256): {doc_hash}");
    let kpis = [
        KpiCard {
            value: rows.len().to_string(),
            label: "Total Eventos Registrados".to_string(),
        },
        KpiCard {
            value: logins.to_string(),
            label: "Inicios de Sesion".to_string(),
        },
        KpiCard {
            value: anomalies.to_string(),
            label: "Anomalias Detectadas".to_string(),
        },
    ];
    let bytes = render_table_bytes(
        fmt,
        "Auditoria de Seguridad y Trazabilidad",
        "Sistema Inmutable y Criptografico (OWASP ASVS L3)",
        &kpis,
        &headers,
        &rows,
        Some(&footer_note),
    )?;
    let filename = format!("audit_log.{}", fmt.extension());
    Ok(attachment_response(bytes, &filename, fmt.content_type()))
}

async fn export_my_data(
    State(state): State<AppState>,
    user: AuthUser,
) -> Result<Response, AppError> {
    let current = fetch_user_by_username(&state.pool, &user.username)
        .await?
        .ok_or_else(|| AppError::NotFound("Usuario no encontrado.".to_string()))?;

    let checkins = sqlx::query_as::<_, CheckinDto>(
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

    let attendances = query_user_formation_rows(
        &state,
        &ExportFilterQuery {
            search: None,
            company_id: None,
            locator: None,
            role: None,
            performance: None,
            is_working: None,
            start_date: None,
            end_date: None,
            attendance_status: None,
            formation_id: None,
            user_id: Some(current.id),
        },
    )
    .await?;

    let att_entries: Vec<_> = attendances
        .iter()
        .map(|att| {
            let has_sig = att
                .signature
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty());
            let hash = generate_attendance_verification_hash(&AttendanceHashInput {
                formation_id: att.formation_id,
                formation_date: &iso_opt(att.formation_date),
                user_id: att.user_id,
                personal_code: att.personal_code.as_deref().unwrap_or(""),
                check_in_date: &iso_opt(att.check_in_date),
                check_out_date: &iso_opt(att.check_out_date),
                signature: att.signature.as_deref(),
            });
            json!({
                "id": att.att_id,
                "formationId": att.formation_id,
                "formationName": att.formation_name,
                "formationDate": att.formation_date,
                "checkInDate": att.check_in_date,
                "checkOutDate": att.check_out_date,
                "signaturePresent": has_sig,
                "digitalVerificationHash": hash,
            })
        })
        .collect();

    let sessions = sqlx::query_as::<_, SessionExportRow>(
        r"
        SELECT id, device_info, user_agent, ip_address, created_at, last_activity_at
        FROM user_sessions
        WHERE username = $1 AND is_active = TRUE
        ORDER BY last_activity_at DESC NULLS LAST
        ",
    )
    .bind(&current.username)
    .fetch_all(&state.pool)
    .await?;

    let session_entries: Vec<_> = sessions
        .into_iter()
        .map(|s| {
            json!({
                "id": s.id,
                "deviceInfo": s.device_info,
                "userAgent": s.user_agent,
                "ipAddress": s.ip_address,
                "createdAt": s.created_at,
                "lastActivityAt": s.last_activity_at,
            })
        })
        .collect();

    let audit_logs = sqlx::query_as::<_, AuditLogRow>(
        r"
        SELECT id, action, username, details, ip_address, timestamp, log_hash, current_hash
        FROM audit_logs
        WHERE username = $1
        ORDER BY timestamp DESC
        ",
    )
    .bind(&current.username)
    .fetch_all(&state.pool)
    .await?;

    let audit_entries: Vec<_> = audit_logs
        .into_iter()
        .map(|l| {
            json!({
                "id": l.id,
                "action": l.action,
                "username": l.username,
                "details": l.details,
                "ipAddress": l.ip_address,
                "timestamp": l.timestamp,
                "logHash": l.log_hash.or(l.current_hash),
            })
        })
        .collect();

    let export_payload = json!({
        "_metadata": {
            "exportTimestamp": Utc::now().naive_utc().format("%Y-%m-%dT%H:%M:%S").to_string(),
            "schemaVersion": "2.0.0",
            "systemName": "Smart Check-in (Distribution Academy)",
            "compliance": "Reglamento General de Protección de Datos (RGPD / EU GDPR 2016/679)",
            "requestingUser": current.username,
        },
        "userProfile": {
            "id": current.id,
            "username": current.username,
            "email": current.email,
            "personalCode": current.personal_code,
            "locator": current.locator,
            "firstName": current.first_name,
            "lastName": current.last_name,
            "authority": current.authority.as_ref().map(|a| &a.authority),
            "company": current.company.as_ref().map(|c| &c.name),
            "isWorking": current.is_working,
            "isApproved": current.is_approved,
            "emailNotificationsEnabled": current.email_notifications_enabled,
            "pushNotificationsEnabled": current.push_notifications_enabled,
            "privacyPolicyAccepted": current.privacy_policy_accepted,
            "privacyPolicyAcceptedAt": current.privacy_policy_accepted_at,
            "twoFactorEnabled": current.two_factor_enabled,
            "twoFactorType": current.two_factor_type,
        },
        "checkinsHistory": {
            "totalCheckinsCount": checkins.len(),
            "records": checkins,
        },
        "formationsHistory": {
            "totalAttendancesCount": att_entries.len(),
            "attendances": att_entries,
        },
        "activeSessions": session_entries,
        "personalAuditLogs": audit_entries,
    });

    let json_bytes = serde_json::to_vec_pretty(&export_payload).map_err(|e| {
        AppError::Internal(anyhow::anyhow!("Error serializando exportación RGPD: {e}"))
    })?;
    Ok(attachment_response(
        json_bytes,
        "my_data.json",
        "application/json",
    ))
}

async fn query_user_formation_rows(
    state: &AppState,
    filter: &ExportFilterQuery,
) -> Result<Vec<UserFormationJoinedRow>, AppError> {
    let start_dt = parse_filter_start(filter.start_date.as_deref())?;
    let end_dt = parse_filter_end(filter.end_date.as_deref())?;
    let search_q = filter
        .search
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());

    let rows = sqlx::query_as::<_, UserFormationJoinedRow>(
        r"
        SELECT fa.id AS att_id, u.id AS user_id, u.username, u.email, u.personal_code, u.locator,
               u.first_name, u.last_name, u.company_id, c.name AS company_name,
               a.authority, u.is_working,
               f.id AS formation_id, f.name AS formation_name, f.formation_date,
               fa.check_in_date, fa.check_out_date, fa.signature
        FROM formation_attendances fa
        INNER JOIN appusers u ON fa.user_id = u.id
        LEFT JOIN companies c ON u.company_id = c.id
        LEFT JOIN authorities a ON u.authority = a.id
        INNER JOIN formations f ON fa.formation_id = f.id
        ORDER BY f.formation_date DESC NULLS LAST, fa.id DESC
        ",
    )
    .fetch_all(&state.pool)
    .await?;

    Ok(rows
        .into_iter()
        .filter(|r| {
            filter
                .company_id
                .is_none_or(|cid| r.company_id == Some(cid))
        })
        .filter(|r| filter.formation_id.is_none_or(|fid| r.formation_id == fid))
        .filter(|r| filter.user_id.is_none_or(|uid| r.user_id == uid))
        .filter(|r| {
            filter
                .is_working
                .is_none_or(|w| r.is_working.unwrap_or(false) == w)
        })
        .filter(|r| {
            filter
                .locator
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .is_none_or(|loc| {
                    r.locator
                        .as_deref()
                        .is_some_and(|v| v.eq_ignore_ascii_case(loc))
                })
        })
        .filter(|r| {
            filter
                .role
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .is_none_or(|role| {
                    r.authority
                        .as_deref()
                        .is_some_and(|v| v.eq_ignore_ascii_case(role))
                })
        })
        .filter(|r| {
            filter
                .attendance_status
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .is_none_or(|st| {
                    compute_attendance_status(r.check_in_date, r.check_out_date)
                        .eq_ignore_ascii_case(st)
                })
        })
        .filter(|r| start_dt.is_none_or(|s| r.formation_date.is_some_and(|fd| fd >= s)))
        .filter(|r| end_dt.is_none_or(|e| r.formation_date.is_some_and(|fd| fd <= e)))
        .filter(|r| {
            search_q.as_deref().is_none_or(|q| {
                r.username.to_ascii_lowercase().contains(q)
                    || r.formation_name.to_ascii_lowercase().contains(q)
                    || r.first_name
                        .as_deref()
                        .is_some_and(|v| v.to_ascii_lowercase().contains(q))
                    || r.last_name
                        .as_deref()
                        .is_some_and(|v| v.to_ascii_lowercase().contains(q))
                    || r.personal_code
                        .as_deref()
                        .is_some_and(|v| v.to_ascii_lowercase().contains(q))
            })
        })
        .collect())
}

async fn query_users_analytics_rows(
    state: &AppState,
    filter: &ExportFilterQuery,
    only_user_id: Option<i32>,
) -> Result<Vec<UserAnalyticsExportRow>, AppError> {
    let search_q = filter
        .search
        .as_deref()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());

    let rows = sqlx::query_as::<_, UserAnalyticsExportRow>(
        r"
        SELECT u.id, u.username, u.personal_code, u.locator, u.first_name, u.last_name,
               u.company_id, c.name AS company_name, a.authority, u.is_working,
               COALESCE(ch_stats.total_checkins, 0) AS total_checkins,
               COALESCE(fa_stats.assigned, 0) AS formations_assigned,
               COALESCE(fa_stats.attended, 0) AS formations_attended,
               COALESCE(fa_stats.completed, 0) AS formations_completed,
               COALESCE(fa_stats.total_mins, 0)::BIGINT AS total_formation_minutes
        FROM appusers u
        LEFT JOIN companies c ON u.company_id = c.id
        LEFT JOIN authorities a ON u.authority = a.id
        LEFT JOIN (
            SELECT user_id, COUNT(*) AS total_checkins
            FROM checkins
            GROUP BY user_id
        ) ch_stats ON ch_stats.user_id = u.id
        LEFT JOIN (
            SELECT user_id,
                   COUNT(*) AS assigned,
                   COUNT(check_in_date) AS attended,
                   COUNT(CASE WHEN check_in_date IS NOT NULL AND check_out_date IS NOT NULL THEN 1 END) AS completed,
                   COALESCE(SUM(CASE
                       WHEN check_in_date IS NOT NULL AND check_out_date IS NOT NULL AND check_out_date >= check_in_date
                       THEN FLOOR(EXTRACT(EPOCH FROM (check_out_date - check_in_date)) / 60)::BIGINT
                       ELSE 0
                   END), 0) AS total_mins
            FROM formation_attendances
            GROUP BY user_id
        ) fa_stats ON fa_stats.user_id = u.id
        WHERE ($1::INTEGER IS NULL OR u.id = $1)
        ORDER BY u.id ASC
        ",
    )
    .bind(only_user_id)
    .fetch_all(&state.pool)
    .await?;

    Ok(rows
        .into_iter()
        .filter(|u| {
            filter
                .company_id
                .is_none_or(|cid| u.company_id == Some(cid))
        })
        .filter(|u| {
            filter
                .is_working
                .is_none_or(|w| u.is_working.unwrap_or(false) == w)
        })
        .filter(|u| {
            filter
                .locator
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .is_none_or(|loc| {
                    u.locator
                        .as_deref()
                        .is_some_and(|v| v.eq_ignore_ascii_case(loc))
                })
        })
        .filter(|u| {
            filter
                .role
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .is_none_or(|role| {
                    u.authority
                        .as_deref()
                        .is_some_and(|v| v.eq_ignore_ascii_case(role))
                })
        })
        .filter(|u| {
            filter
                .performance
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .is_none_or(|perf| {
                    let pct = compute_attendance_pct(u.formations_assigned, u.formations_attended);
                    match perf.to_ascii_uppercase().as_str() {
                        "HIGH" => pct >= 80.0,
                        "MEDIUM" => (50.0..80.0).contains(&pct),
                        "LOW" => pct < 50.0,
                        _ => true,
                    }
                })
        })
        .filter(|u| {
            search_q.as_deref().is_none_or(|q| {
                u.username.to_ascii_lowercase().contains(q)
                    || u.first_name
                        .as_deref()
                        .is_some_and(|v| v.to_ascii_lowercase().contains(q))
                    || u.last_name
                        .as_deref()
                        .is_some_and(|v| v.to_ascii_lowercase().contains(q))
                    || u.personal_code
                        .as_deref()
                        .is_some_and(|v| v.to_ascii_lowercase().contains(q))
            })
        })
        .collect())
}

fn render_table_bytes(
    fmt: ExportFormat,
    title: &str,
    subtitle: &str,
    kpis: &[KpiCard],
    headers: &[&str],
    rows: &[Vec<String>],
    footer_note: Option<&str>,
) -> Result<Vec<u8>, AppError> {
    match fmt {
        ExportFormat::Csv => Ok(build_csv_bytes(headers, rows)),
        ExportFormat::Excel => build_xlsx_bytes(title, headers, rows),
        ExportFormat::Pdf => Ok(build_kpi_table_report_pdf(
            title,
            subtitle,
            kpis,
            headers,
            rows,
            footer_note,
        )),
    }
}

fn build_csv_bytes(headers: &[&str], rows: &[Vec<String>]) -> Vec<u8> {
    let mut out = vec![0xEF, 0xBB, 0xBF];
    out.extend_from_slice(headers.join(",").as_bytes());
    out.push(b'\n');
    for row in rows {
        let line = row
            .iter()
            .map(|c| sanitize_csv_cell(c))
            .collect::<Vec<_>>()
            .join(",");
        out.extend_from_slice(line.as_bytes());
        out.push(b'\n');
    }
    out
}

fn sanitize_csv_cell(value: &str) -> String {
    let cleaned = value.replace([',', '\r', '\n'], " ").trim().to_string();
    if cleaned.is_empty() {
        return NOT_AVAILABLE.to_string();
    }
    if cleaned.starts_with(['=', '+', '-', '@', '\t']) {
        format!("'{cleaned}")
    } else {
        cleaned
    }
}

fn build_xlsx_bytes(
    sheet_title: &str,
    headers: &[&str],
    rows: &[Vec<String>],
) -> Result<Vec<u8>, AppError> {
    let mut workbook = Workbook::new();
    let worksheet = workbook.add_worksheet();
    let safe_title: String = sheet_title
        .chars()
        .filter(|c| !matches!(c, '[' | ']' | ':' | '*' | '?' | '/' | '\\'))
        .take(31)
        .collect();
    if !safe_title.trim().is_empty() {
        let _ = worksheet.set_name(safe_title.trim());
    }

    let header_format = Format::new()
        .set_bold()
        .set_font_color(XlsxColor::White)
        .set_background_color(XlsxColor::RGB(0x0F172A));

    for (col_idx, h) in headers.iter().enumerate() {
        worksheet
            .write_string_with_format(0, col_idx as u16, *h, &header_format)
            .map_err(|e| {
                AppError::Internal(anyhow::anyhow!("Error escribiendo cabecera Excel: {e}"))
            })?;
    }

    for (row_idx, row) in rows.iter().enumerate() {
        let r = (row_idx + 1) as u32;
        for (col_idx, cell) in row.iter().take(headers.len()).enumerate() {
            worksheet
                .write_string(r, col_idx as u16, cell)
                .map_err(|e| {
                    AppError::Internal(anyhow::anyhow!("Error escribiendo celda Excel: {e}"))
                })?;
        }
    }

    worksheet.autofit();
    workbook
        .save_to_buffer()
        .map_err(|e| AppError::Internal(anyhow::anyhow!("Error generando archivo Excel: {e}")))
}

fn format_spanish_for99_date(dt: NaiveDateTime) -> String {
    let month_es = match dt.month() {
        1 => "ene",
        2 => "feb",
        3 => "mar",
        4 => "abr",
        5 => "may",
        6 => "jun",
        7 => "jul",
        8 => "ago",
        9 => "sep",
        10 => "oct",
        11 => "nov",
        _ => "dic",
    };
    format!("{:02}-{}-{:02}", dt.day(), month_es, dt.year() % 100)
}

fn wrap_excel_lines(text: &str, max_chars: usize, max_lines: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        if current.is_empty() {
            current.push_str(word);
        } else if current.chars().count() + 1 + word.chars().count() <= max_chars {
            current.push(' ');
            current.push_str(word);
        } else {
            lines.push(std::mem::take(&mut current));
            if lines.len() >= max_lines {
                break;
            }
            current.push_str(word);
        }
    }
    if !current.is_empty() && lines.len() < max_lines {
        lines.push(current);
    }
    lines
}

fn render_official_for99_excel(data: &OfficialFor99Data) -> Result<Vec<u8>, AppError> {
    let mut wb = Workbook::new();
    let dot_gray = XlsxColor::RGB(0x94A3B8);
    let ba_logo_png = build_ba_logo_png();

    // Header (white boxes with medium black border matching PDF)
    let hdr_box_fmt = Format::new()
        .set_background_color(XlsxColor::White)
        .set_align(FormatAlign::Center)
        .set_align(FormatAlign::VerticalCenter)
        .set_border(FormatBorder::Medium);
    let title_fmt = Format::new()
        .set_bold()
        .set_font_size(14.5)
        .set_background_color(XlsxColor::White)
        .set_align(FormatAlign::Center)
        .set_align(FormatAlign::VerticalCenter)
        .set_border(FormatBorder::Medium);

    let sec_fmt = Format::new()
        .set_bold()
        .set_font_size(9.5)
        .set_align(FormatAlign::VerticalCenter);
    let sec_obs_fmt = Format::new()
        .set_bold()
        .set_font_size(8.5)
        .set_align(FormatAlign::VerticalCenter);

    // Outer-box formats for "Identificación Curso" (no inner solid gridlines, dotted underlines)
    let id_r1_left_fmt = Format::new()
        .set_bold()
        .set_font_size(8.5)
        .set_text_wrap()
        .set_align(FormatAlign::VerticalCenter)
        .set_border_top(FormatBorder::Thin)
        .set_border_left(FormatBorder::Thin)
        .set_border_bottom(FormatBorder::Dotted)
        .set_border_bottom_color(dot_gray);
    let id_r1_right_fmt = Format::new()
        .set_font_size(8.5)
        .set_align(FormatAlign::VerticalCenter)
        .set_border_top(FormatBorder::Thin)
        .set_border_right(FormatBorder::Thin)
        .set_border_bottom(FormatBorder::Dotted)
        .set_border_bottom_color(dot_gray);
    let id_r2_left_fmt = Format::new()
        .set_font_size(8.5)
        .set_align(FormatAlign::VerticalCenter)
        .set_border_left(FormatBorder::Thin)
        .set_border_bottom(FormatBorder::Dotted)
        .set_border_bottom_color(dot_gray);
    let id_r2_mid_fmt = Format::new()
        .set_font_size(8.5)
        .set_align(FormatAlign::VerticalCenter)
        .set_border_bottom(FormatBorder::Dotted)
        .set_border_bottom_color(dot_gray);
    let id_r2_right_fmt = Format::new()
        .set_font_size(8.5)
        .set_align(FormatAlign::VerticalCenter)
        .set_border_right(FormatBorder::Thin)
        .set_border_bottom(FormatBorder::Dotted)
        .set_border_bottom_color(dot_gray);
    let id_r3_left_fmt = Format::new()
        .set_font_size(8.5)
        .set_align(FormatAlign::VerticalCenter)
        .set_border_left(FormatBorder::Thin)
        .set_border_bottom(FormatBorder::Thin);
    let id_r3_mid_fmt = Format::new()
        .set_font_size(8.5)
        .set_align(FormatAlign::VerticalCenter)
        .set_border_bottom(FormatBorder::Thin);
    let id_r3_right_fmt = Format::new()
        .set_font_size(8.5)
        .set_align(FormatAlign::VerticalCenter)
        .set_border_right(FormatBorder::Thin)
        .set_border_bottom(FormatBorder::Thin);

    // 4-line dotted box formats for Sumario & Observaciones
    let line_top_fmt = Format::new()
        .set_font_size(8.5)
        .set_align(FormatAlign::VerticalCenter)
        .set_border_top(FormatBorder::Thin)
        .set_border_left(FormatBorder::Thin)
        .set_border_right(FormatBorder::Thin)
        .set_border_bottom(FormatBorder::Dotted)
        .set_border_bottom_color(dot_gray);
    let line_mid_fmt = Format::new()
        .set_font_size(8.5)
        .set_align(FormatAlign::VerticalCenter)
        .set_border_left(FormatBorder::Thin)
        .set_border_right(FormatBorder::Thin)
        .set_border_bottom(FormatBorder::Dotted)
        .set_border_bottom_color(dot_gray);
    let line_bot_fmt = Format::new()
        .set_font_size(8.5)
        .set_align(FormatAlign::VerticalCenter)
        .set_border_left(FormatBorder::Thin)
        .set_border_right(FormatBorder::Thin)
        .set_border_bottom(FormatBorder::Thin);

    // Attendees table: WHITE headers matching PDF
    let th_fmt = Format::new()
        .set_bold()
        .set_font_size(8.0)
        .set_background_color(XlsxColor::White)
        .set_align(FormatAlign::Center)
        .set_align(FormatAlign::VerticalCenter)
        .set_text_wrap()
        .set_border(FormatBorder::Thin);
    let td_center_fmt = Format::new()
        .set_font_size(8.5)
        .set_align(FormatAlign::Center)
        .set_align(FormatAlign::VerticalCenter)
        .set_border(FormatBorder::Thin);
    let td_code_fmt = Format::new()
        .set_bold()
        .set_font_size(8.5)
        .set_align(FormatAlign::Center)
        .set_align(FormatAlign::VerticalCenter)
        .set_border(FormatBorder::Thin);
    let td_check_fmt = Format::new()
        .set_font_size(11.0)
        .set_align(FormatAlign::Center)
        .set_align(FormatAlign::VerticalCenter)
        .set_border(FormatBorder::Thin);
    let td_name_fmt = Format::new()
        .set_bold()
        .set_font_size(8.5)
        .set_text_wrap()
        .set_align(FormatAlign::VerticalCenter)
        .set_border(FormatBorder::Thin);

    // Footer single outer box
    let footer_left_fmt = Format::new()
        .set_bold()
        .set_font_size(8.5)
        .set_align(FormatAlign::VerticalCenter)
        .set_border_top(FormatBorder::Thin)
        .set_border_left(FormatBorder::Thin)
        .set_border_bottom(FormatBorder::Thin);
    let footer_right_fmt = Format::new()
        .set_bold()
        .set_font_size(8.5)
        .set_align(FormatAlign::Center)
        .set_align(FormatAlign::VerticalCenter)
        .set_border_top(FormatBorder::Thin)
        .set_border_right(FormatBorder::Thin)
        .set_border_bottom(FormatBorder::Thin);
    let code_fmt = Format::new().set_font_size(8.0);

    let total_pages = data.attendees.len().div_ceil(21).max(1);
    let summary_lines = wrap_excel_lines(&data.summary, 125, 4);
    let obs_lines = wrap_excel_lines(&data.observations, 125, 4);
    let course_upper = data.course_name.to_uppercase();
    let r3_height = if course_upper.chars().count() > 62 {
        30.0
    } else {
        22.0
    };

    for page_idx in 0..total_pages {
        let ws = wb.add_worksheet();
        let sheet_name = if total_pages == 1 {
            "FOR99".to_string()
        } else {
            format!("FOR99 ({})", page_idx + 1)
        };
        ws.set_name(&sheet_name)
            .map_err(|e| AppError::Internal(e.into()))?;

        // Print & view setup: clean A4 Portrait fitting on 1x1 page
        let _ = ws.set_portrait();
        ws.set_paper_size(9);
        ws.set_print_fit_to_pages(1, 1);
        ws.set_print_center_horizontally(true);
        ws.set_screen_gridlines(false);
        ws.set_margins(0.3, 0.3, 0.3, 0.3, 0.15, 0.15);

        // 7-column A4 Portrait grid: total width 107 (unmerged col E for centered signatures)
        let col_widths = [6.0, 20.0, 18.0, 11.0, 26.0, 13.0, 13.0];
        for (col_idx, w) in col_widths.iter().enumerate() {
            let _ = ws.set_column_width(col_idx as u16, *w);
        }

        // 1. Header (white BA circle logo + title)
        let _ = ws.set_row_height(0, 48.0);
        let _ = ws.merge_range(0, 0, 0, 1, "", &hdr_box_fmt);
        if let Ok(logo_img) = XlsxImage::new_from_buffer(&ba_logo_png) {
            let logo_img = logo_img.set_scale_width(0.32).set_scale_height(0.32);
            let _ = ws.insert_image_with_offset(0, 0, &logo_img, 65, 6);
        }
        let _ = ws.merge_range(0, 2, 0, 6, "Sumario y Registro de presencias", &title_fmt);
        let _ = ws.set_row_height(1, 6.0);

        // 2. Identificación Curso (rows 2..5)
        let _ = ws.set_row_height(2, 16.0);
        let _ = ws.merge_range(2, 0, 2, 6, "Identificación Curso", &sec_fmt);

        let _ = ws.set_row_height(3, r3_height);
        let _ = ws.merge_range(
            3,
            0,
            3,
            4,
            &format!("Curso:  {course_upper}"),
            &id_r1_left_fmt,
        );
        let _ = ws.merge_range(3, 5, 3, 6, "Registro:", &id_r1_right_fmt);

        let _ = ws.set_row_height(4, 20.0);
        let _ = ws.merge_range(
            4,
            0,
            4,
            1,
            &format!("Fecha:  {}", data.date_label),
            &id_r2_left_fmt,
        );
        let _ = ws.merge_range(
            4,
            2,
            4,
            3,
            &format!(
                "De las:  {}   hasta las  {}",
                data.start_time, data.end_time
            ),
            &id_r2_mid_fmt,
        );
        let _ = ws.write_string_with_format(
            4,
            4,
            format!("Lugar:  {}", data.location.to_uppercase()),
            &id_r2_mid_fmt,
        );
        let _ = ws.merge_range(4, 5, 4, 6, "Duración:  1 H.", &id_r2_right_fmt);

        let _ = ws.set_row_height(5, 20.0);
        let _ = ws.merge_range(5, 0, 5, 1, "N.º Acción:", &id_r3_left_fmt);
        let _ = ws.merge_range(
            5,
            2,
            5,
            4,
            &format!("Formador:  {}", data.trainer.to_uppercase()),
            &id_r3_mid_fmt,
        );
        let _ = ws.merge_range(5, 5, 5, 6, "Duración Total:  1 H.", &id_r3_right_fmt);
        let _ = ws.set_row_height(6, 6.0);

        // 3. Sumario (rows 7..11: 4 dotted guide lines inside one outer box)
        let _ = ws.set_row_height(7, 16.0);
        let _ = ws.merge_range(7, 0, 7, 6, "Sumario", &sec_fmt);
        for i in 0..4usize {
            let r = 8 + i as u32;
            let _ = ws.set_row_height(r, 13.5);
            let fmt = match i {
                0 => &line_top_fmt,
                3 => &line_bot_fmt,
                _ => &line_mid_fmt,
            };
            let txt = summary_lines.get(i).map(String::as_str).unwrap_or("");
            let _ = ws.merge_range(r, 0, r, 6, txt, fmt);
        }
        let _ = ws.set_row_height(12, 6.0);

        // 4. Formandos (rows 13..36: white header + 21 rows)
        let _ = ws.set_row_height(13, 16.0);
        let _ = ws.merge_range(13, 0, 13, 6, "Formandos", &sec_fmt);
        let _ = ws.set_row_height(14, 20.0);
        let _ = ws.set_row_height(15, 26.0);
        let _ = ws.merge_range(14, 0, 15, 0, "Pos.", &th_fmt);
        let _ = ws.merge_range(14, 1, 15, 2, "Nombre del formando", &th_fmt);
        let _ = ws.merge_range(14, 3, 15, 3, "Número", &th_fmt);
        let _ = ws.merge_range(14, 4, 15, 4, "Firma del formando", &th_fmt);
        let _ = ws.merge_range(
            14,
            5,
            14,
            6,
            "En este momento, estoy (márquelo con una cruz):",
            &th_fmt,
        );
        let _ = ws.write_string_with_format(15, 5, "Dentro del horario de trabajo", &th_fmt);
        let _ = ws.write_string_with_format(15, 6, "Fuera del horario de trabajo", &th_fmt);

        let start_idx = page_idx * 21;
        for row_i in 0..21 {
            let r = 16 + row_i as u32;
            let _ = ws.set_row_height(r, 19.5);
            let pos = start_idx + row_i + 1;
            let _ = ws.write_string_with_format(r, 0, pos.to_string(), &td_center_fmt);
            let att_idx = start_idx + row_i;
            if let Some(att) = data.attendees.get(att_idx) {
                let _ = ws.merge_range(r, 1, r, 2, &att.full_name.to_uppercase(), &td_name_fmt);
                let _ = ws.write_string_with_format(r, 3, &att.personal_code, &td_code_fmt);
                let _ = ws.write_string_with_format(r, 4, "", &td_center_fmt);
                if let Some(raw_sig) = att.signature_bytes.as_deref() {
                    let trimmed = trim_signature_png(raw_sig);
                    let sig_buf = trimmed.as_deref().unwrap_or(raw_sig);
                    if let Ok(img) = XlsxImage::new_from_buffer(sig_buf) {
                        let _ = ws.insert_image_fit_to_cell(r, 4, &img, true);
                    }
                }
                let _ = ws.write_string_with_format(
                    r,
                    5,
                    if att.within_working_hours {
                        "☒"
                    } else {
                        "☐"
                    },
                    &td_check_fmt,
                );
                let _ = ws.write_string_with_format(
                    r,
                    6,
                    if !att.within_working_hours {
                        "☒"
                    } else {
                        "☐"
                    },
                    &td_check_fmt,
                );
            } else {
                let _ = ws.merge_range(r, 1, r, 2, "", &td_name_fmt);
                let _ = ws.write_string_with_format(r, 3, "", &td_code_fmt);
                let _ = ws.write_string_with_format(r, 4, "", &td_center_fmt);
                let _ = ws.write_string_with_format(r, 5, "☐", &td_check_fmt);
                let _ = ws.write_string_with_format(r, 6, "☐", &td_check_fmt);
            }
        }

        // 5. Observaciones / Registro de incidencias (rows 38..42)
        let _ = ws.set_row_height(37, 6.0);
        let _ = ws.set_row_height(38, 16.0);
        let _ = ws.merge_range(
            38,
            0,
            38,
            6,
            "Observaciones / Registro de incidencias (en caso de incidencia, describir la situación e identificar los intervinientes)",
            &sec_obs_fmt,
        );
        for i in 0..4usize {
            let r = 39 + i as u32;
            let _ = ws.set_row_height(r, 13.5);
            let fmt = match i {
                0 => &line_top_fmt,
                3 => &line_bot_fmt,
                _ => &line_mid_fmt,
            };
            let txt = obs_lines.get(i).map(String::as_str).unwrap_or("");
            let _ = ws.merge_range(r, 0, r, 6, txt, fmt);
        }
        let _ = ws.set_row_height(43, 6.0);

        // 6. Footer (row 44: single outer box)
        let _ = ws.set_row_height(44, 36.0);
        let _ = ws.merge_range(
            44,
            0,
            44,
            2,
            &format!("Fecha:  {}", data.date_label),
            &footer_left_fmt,
        );
        let _ = ws.merge_range(
            44,
            3,
            44,
            6,
            &format!("Formador:  {}", data.trainer.to_uppercase()),
            &footer_right_fmt,
        );
        if let Some(raw_tsig) = data.trainer_signature.as_deref() {
            let trimmed = trim_signature_png(raw_tsig);
            let sig_buf = trimmed.as_deref().unwrap_or(raw_tsig);
            if let Ok(img) = XlsxImage::new_from_buffer(sig_buf) {
                let _ = ws.insert_image_fit_to_cell(44, 4, &img, true);
            }
        }

        let _ = ws.set_row_height(45, 5.0);
        let _ = ws.merge_range(46, 0, 46, 2, "FOR 99 HRS 103 (es)", &code_fmt);
    }

    wb.save_to_buffer()
        .map_err(|e| AppError::Internal(e.into()))
}

fn build_official_sheet_filename(
    formation: &FormationHeaderRow,
    params: &OfficialSheetQuery,
    fmt: ExportFormat,
) -> String {
    let ext = fmt.extension();
    if let Some(raw_name) = params
        .filename
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let sanitized: String = raw_name
            .chars()
            .filter(|c| !matches!(c, '\r' | '\n' | '"' | '/' | '\\'))
            .collect();
        if sanitized.to_ascii_lowercase().ends_with(&format!(".{ext}")) {
            return sanitized;
        }
        let stem = sanitized
            .rsplit_once('.')
            .map_or(sanitized.as_str(), |(left, _)| left);
        return format!("{stem}.{ext}");
    }

    let f_word = params
        .formation_word
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_uppercase)
        .unwrap_or_else(|| "FORMACION".to_string());
    let s_word = params
        .summary_word
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_uppercase)
        .unwrap_or_else(|| "SUMARIO Y REGISTRO DE PRESENCIAS".to_string());
    let ym = formation
        .formation_date
        .unwrap_or_else(|| Utc::now().naive_utc())
        .format("%Y%m");
    let safe_name: String = formation
        .name
        .to_ascii_uppercase()
        .chars()
        .map(|c| {
            if matches!(
                c,
                '\\' | '/'
                    | ':'
                    | '*'
                    | '?'
                    | '"'
                    | '<'
                    | '>'
                    | '|'
                    | '~'
                    | '#'
                    | '%'
                    | '&'
                    | '{'
                    | '}'
            ) {
                '_'
            } else {
                c
            }
        })
        .collect();

    format!("{ym}_{f_word}_{safe_name}_{s_word}_FOR_99 HRS.{ext}")
}

fn attachment_response(bytes: Vec<u8>, filename: &str, content_type: &str) -> Response {
    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_TYPE,
        header::HeaderValue::from_str(content_type)
            .unwrap_or_else(|_| header::HeaderValue::from_static("application/octet-stream")),
    );
    let safe_file: String = filename
        .chars()
        .filter(|c| !matches!(c, '\r' | '\n' | '"' | '\\' | '/'))
        .collect();
    if let Ok(disp) =
        header::HeaderValue::from_str(&format!("attachment; filename=\"{safe_file}\""))
    {
        headers.insert(header::CONTENT_DISPOSITION, disp);
    }
    (StatusCode::OK, headers, bytes).into_response()
}

fn parse_filter_start(raw: Option<&str>) -> Result<Option<NaiveDateTime>, AppError> {
    let Some(s) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let date = NaiveDate::parse_from_str(s, "%Y-%m-%d")
        .map_err(|_| AppError::BadRequest(format!("Fecha inicial inválida: {s}")))?;
    Ok(date.and_hms_opt(0, 0, 0))
}

fn parse_filter_end(raw: Option<&str>) -> Result<Option<NaiveDateTime>, AppError> {
    let Some(s) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let date = NaiveDate::parse_from_str(s, "%Y-%m-%d")
        .map_err(|_| AppError::BadRequest(format!("Fecha final inválida: {s}")))?;
    Ok(date.and_hms_opt(23, 59, 59))
}

fn format_full_name(first: Option<&str>, last: Option<&str>, fallback: &str) -> String {
    let joined = format!("{} {}", first.unwrap_or(""), last.unwrap_or(""))
        .trim()
        .to_string();
    if joined.is_empty() {
        fallback.to_string()
    } else {
        joined
    }
}

fn format_dt(dt: Option<NaiveDateTime>) -> String {
    dt.map(|d| d.format("%d/%m/%Y %H:%M:%S").to_string())
        .unwrap_or_else(|| NOT_AVAILABLE.to_string())
}

fn iso_opt(dt: Option<NaiveDateTime>) -> String {
    dt.map(|d| d.format("%Y-%m-%dT%H:%M:%S").to_string())
        .unwrap_or_default()
}

fn duration_minutes(start: Option<NaiveDateTime>, end: Option<NaiveDateTime>) -> i64 {
    match (start, end) {
        (Some(s), Some(e)) if e >= s => e.signed_duration_since(s).num_minutes(),
        _ => 0,
    }
}

fn format_duration_hours_minutes(minutes: i64) -> String {
    format!(
        "{}h {}m ({:.1}h)",
        minutes / 60,
        minutes % 60,
        (minutes as f64) / 60.0
    )
}

fn compute_attendance_status(
    check_in: Option<NaiveDateTime>,
    check_out: Option<NaiveDateTime>,
) -> &'static str {
    match (check_in, check_out) {
        (Some(_), Some(_)) => "ASISTIÓ",
        (Some(_), None) => "EN CURSO",
        _ => "PENDIENTE",
    }
}

fn compute_attendance_pct(assigned: i64, completed: i64) -> f64 {
    if assigned <= 0 {
        0.0
    } else {
        (completed as f64) * 100.0 / (assigned as f64)
    }
}

fn yes_no(b: bool) -> &'static str {
    if b {
        "YES"
    } else {
        "NO"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_sanitizes_formula_injection_and_adds_utf8_bom() {
        assert_eq!(sanitize_csv_cell("=CMD|'/C calc'!A0"), "'=CMD|'/C calc'!A0");
        assert_eq!(sanitize_csv_cell("+1+1"), "'+1+1");
        assert_eq!(sanitize_csv_cell("-2"), "'-2");
        assert_eq!(sanitize_csv_cell("@SUM(A1)"), "'@SUM(A1)");
        assert_eq!(sanitize_csv_cell("   "), "N/A");
        assert_eq!(sanitize_csv_cell("Hola, mundo"), "Hola  mundo");

        let csv = build_csv_bytes(
            &["Col1", "Col2"],
            &[vec!["=1+1".to_string(), "ok".to_string()]],
        );
        assert_eq!(&csv[..3], &[0xEF, 0xBB, 0xBF]);
        let body = std::str::from_utf8(&csv[3..]).unwrap();
        assert!(body.contains("Col1,Col2\n'=1+1,ok\n"));
    }

    #[test]
    fn builds_valid_xlsx_zip_magic_bytes() {
        let bytes = build_xlsx_bytes(
            "Test Sheet",
            &["ID", "Name"],
            &[vec!["1".to_string(), "Alice".to_string()]],
        )
        .unwrap();
        assert!(bytes.starts_with(b"PK\x03\x04"));
    }
}
