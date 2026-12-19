use axum::{
    extract::{Path, Query, State},
    routing::get,
    Json, Router,
};
use chrono::{NaiveDate, NaiveDateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgPool};
use std::collections::HashMap;

use crate::{error::AppError, security::auth::AuthUser, AppState};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalyticsRangeQuery {
    pub start_date: Option<String>,
    pub end_date: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsersAnalyticsQuery {
    pub search: Option<String>,
    pub company_id: Option<i32>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct PlatformStatisticDto {
    pub id: Option<i32>,
    pub date: NaiveDate,
    pub total_checkins: i64,
    pub average_hours_per_employee: Option<f64>,
    pub active_formations: i64,
    pub formation_attendance_rate: Option<f64>,
}

#[derive(Debug, FromRow)]
struct PlatformStatisticRow {
    id: i32,
    date: NaiveDate,
    total_checkins: Option<i64>,
    average_hours_per_employee: Option<f64>,
    active_formations: Option<i64>,
    formation_attendance_rate: Option<f64>,
}

impl From<PlatformStatisticRow> for PlatformStatisticDto {
    fn from(r: PlatformStatisticRow) -> Self {
        Self {
            id: Some(r.id),
            date: r.date,
            total_checkins: r.total_checkins.unwrap_or(0),
            average_hours_per_employee: r.average_hours_per_employee,
            active_formations: r.active_formations.unwrap_or(0),
            formation_attendance_rate: r.formation_attendance_rate,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UserFormationDetailDto {
    pub formation_id: i32,
    pub formation_name: String,
    pub description: Option<String>,
    pub formation_date: Option<NaiveDateTime>,
    pub check_in_date: Option<NaiveDateTime>,
    pub check_out_date: Option<NaiveDateTime>,
    pub duration_minutes: i64,
    pub has_signature: bool,
    pub signature: Option<String>,
    pub status: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UserAnalyticsDto {
    pub user_id: i32,
    pub username: String,
    pub email: Option<String>,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub personal_code: Option<String>,
    pub authority: String,
    pub company_id: Option<i32>,
    pub company_name: Option<String>,
    pub locator: Option<String>,
    pub is_working: bool,
    pub total_checkins: i32,
    pub total_work_minutes: i64,
    pub formations_assigned: i32,
    pub formations_attended: i32,
    pub formations_completed: i32,
    pub attendance_percentage: f64,
    pub total_formation_minutes: i64,
    pub formation_details: Vec<UserFormationDetailDto>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FormationAnalyticsDto {
    pub formation_id: i32,
    pub formation_name: String,
    pub formation_date: Option<NaiveDateTime>,
    pub total_expected: i32,
    pub total_attended: i32,
    pub attendance_percentage: f64,
}

#[derive(Debug, FromRow)]
struct EligibleUserRow {
    id: i32,
    username: String,
    email: Option<String>,
    first_name: Option<String>,
    last_name: Option<String>,
    personal_code: Option<String>,
    authority: Option<String>,
    company_id: Option<i32>,
    company_name: Option<String>,
    locator: Option<String>,
    is_working: Option<bool>,
}

#[derive(Debug, Clone, FromRow)]
struct CheckinMetricRow {
    user_id: i32,
    check_in_date: Option<NaiveDateTime>,
    check_in_type: String,
    rectified_checkout_date: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, FromRow)]
struct UserAttendanceRow {
    user_id: i32,
    formation_id: Option<i32>,
    formation_name: Option<String>,
    description: Option<String>,
    formation_date: Option<NaiveDateTime>,
    check_in_date: Option<NaiveDateTime>,
    check_out_date: Option<NaiveDateTime>,
    signature: Option<String>,
}

#[derive(Debug, FromRow)]
struct FormationSummaryRow {
    formation_id: i32,
    formation_name: String,
    formation_date: Option<NaiveDateTime>,
    total_attended: Option<i64>,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/v1/analytics", get(get_analytics))
        .route("/api/v1/analytics/users", get(get_all_users_analytics))
        .route("/api/v1/analytics/users/{userId}", get(get_user_analytics))
        .route("/api/v1/analytics/formations", get(get_formation_analytics))
}

async fn get_analytics(
    State(state): State<AppState>,
    user: AuthUser,
    Query(query): Query<AnalyticsRangeQuery>,
) -> Result<Json<Vec<PlatformStatisticDto>>, AppError> {
    user.require_role("HR_MANAGER")?;

    let start_raw = query
        .start_date
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let end_raw = query
        .end_date
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let rows: Vec<PlatformStatisticRow> = match (start_raw, end_raw) {
        (Some(start_s), Some(end_s)) => {
            let start = NaiveDate::parse_from_str(start_s, "%Y-%m-%d").map_err(|_| {
                AppError::BadRequest(format!("Formato de startDate inválido: {start_s}"))
            })?;
            let end = NaiveDate::parse_from_str(end_s, "%Y-%m-%d").map_err(|_| {
                AppError::BadRequest(format!("Formato de endDate inválido: {end_s}"))
            })?;
            sqlx::query_as::<_, PlatformStatisticRow>(
                "SELECT id, date, total_checkins, average_hours_per_employee, active_formations, formation_attendance_rate FROM platform_statistics WHERE date BETWEEN $1 AND $2 ORDER BY date ASC",
            )
            .bind(start)
            .bind(end)
            .fetch_all(&state.pool)
            .await?
        }
        _ => {
            sqlx::query_as::<_, PlatformStatisticRow>(
                "SELECT id, date, total_checkins, average_hours_per_employee, active_formations, formation_attendance_rate FROM platform_statistics ORDER BY date DESC LIMIT 30",
            )
            .fetch_all(&state.pool)
            .await?
        }
    };

    let mut stats: Vec<PlatformStatisticDto> =
        rows.into_iter().map(PlatformStatisticDto::from).collect();
    let today = Utc::now().date_naive();

    if !stats.iter().any(|s| s.date == today) {
        let synthetic = if let Some(first) = stats.first() {
            PlatformStatisticDto {
                id: None,
                date: today,
                total_checkins: 0,
                average_hours_per_employee: first.average_hours_per_employee,
                active_formations: first.active_formations,
                formation_attendance_rate: first.formation_attendance_rate,
            }
        } else {
            PlatformStatisticDto {
                id: None,
                date: today,
                total_checkins: 0,
                average_hours_per_employee: Some(0.0),
                active_formations: 0,
                formation_attendance_rate: Some(100.0),
            }
        };
        stats.insert(0, synthetic);
        if stats.len() > 30 {
            stats.pop();
        }
    }

    Ok(Json(stats))
}

async fn get_all_users_analytics(
    State(state): State<AppState>,
    user: AuthUser,
    Query(query): Query<UsersAnalyticsQuery>,
) -> Result<Json<Vec<UserAnalyticsDto>>, AppError> {
    user.require_role("HR_MANAGER")?;

    let eligible_users = sqlx::query_as::<_, EligibleUserRow>(
        r"
        SELECT u.id, u.username, u.email, u.first_name, u.last_name, u.personal_code,
               a.authority, u.company_id, c.name AS company_name, u.locator, u.is_working
        FROM appusers u
        LEFT JOIN authorities a ON u.authority = a.id
        LEFT JOIN companies c ON u.company_id = c.id
        WHERE (a.authority IS NULL OR a.authority <> 'ADMIN')
          AND ($1::INTEGER IS NULL OR u.company_id = $1)
        ",
    )
    .bind(query.company_id)
    .fetch_all(&state.pool)
    .await?;

    if eligible_users.is_empty() {
        return Ok(Json(Vec::new()));
    }

    let user_ids: Vec<i32> = eligible_users.iter().map(|u| u.id).collect();
    let checkins = sqlx::query_as::<_, CheckinMetricRow>(
        "SELECT user_id, check_in_date, check_in_type, rectified_checkout_date FROM checkins WHERE user_id = ANY($1) ORDER BY check_in_date ASC NULLS LAST",
    )
    .bind(&user_ids)
    .fetch_all(&state.pool)
    .await?;

    let attendances = sqlx::query_as::<_, UserAttendanceRow>(
        r"
        SELECT fa.user_id, f.id AS formation_id, f.name AS formation_name, f.description,
               f.formation_date, fa.check_in_date, fa.check_out_date, fa.signature
        FROM formation_attendances fa
        LEFT JOIN formations f ON fa.formation_id = f.id
        WHERE fa.user_id = ANY($1)
        ",
    )
    .bind(&user_ids)
    .fetch_all(&state.pool)
    .await?;

    let mut checkins_by_user: HashMap<i32, Vec<CheckinMetricRow>> = HashMap::new();
    for ch in checkins {
        checkins_by_user.entry(ch.user_id).or_default().push(ch);
    }

    let mut attendances_by_user: HashMap<i32, Vec<UserAttendanceRow>> = HashMap::new();
    for att in attendances {
        attendances_by_user
            .entry(att.user_id)
            .or_default()
            .push(att);
    }

    let search_q = query
        .search
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase);

    let mut dtos: Vec<UserAnalyticsDto> = eligible_users
        .iter()
        .map(|u| {
            let user_checkins = checkins_by_user
                .get(&u.id)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let user_atts = attendances_by_user
                .get(&u.id)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            build_user_analytics_dto(u, false, user_checkins, user_atts)
        })
        .filter(|dto| match search_q.as_deref() {
            Some(q) => matches_search_query(dto, q),
            None => true,
        })
        .collect();

    dtos.sort_by(|a, b| match (&a.first_name, &b.first_name) {
        (Some(fa), Some(fb)) => fa.to_lowercase().cmp(&fb.to_lowercase()),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    });

    Ok(Json(dtos))
}

async fn get_user_analytics(
    State(state): State<AppState>,
    user: AuthUser,
    Path(user_id): Path<i32>,
) -> Result<Json<UserAnalyticsDto>, AppError> {
    user.require_role("HR_MANAGER")?;

    let target = sqlx::query_as::<_, EligibleUserRow>(
        r"
        SELECT u.id, u.username, u.email, u.first_name, u.last_name, u.personal_code,
               a.authority, u.company_id, c.name AS company_name, u.locator, u.is_working
        FROM appusers u
        LEFT JOIN authorities a ON u.authority = a.id
        LEFT JOIN companies c ON u.company_id = c.id
        WHERE u.id = $1
        ",
    )
    .bind(user_id)
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("Usuario no encontrado".to_string()))?;

    let checkins = sqlx::query_as::<_, CheckinMetricRow>(
        "SELECT user_id, check_in_date, check_in_type, rectified_checkout_date FROM checkins WHERE user_id = $1 ORDER BY check_in_date ASC NULLS LAST",
    )
    .bind(user_id)
    .fetch_all(&state.pool)
    .await?;

    let attendances = sqlx::query_as::<_, UserAttendanceRow>(
        r"
        SELECT fa.user_id, f.id AS formation_id, f.name AS formation_name, f.description,
               f.formation_date, fa.check_in_date, fa.check_out_date, fa.signature
        FROM formation_attendances fa
        LEFT JOIN formations f ON fa.formation_id = f.id
        WHERE fa.user_id = $1
        ",
    )
    .bind(user_id)
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(build_user_analytics_dto(
        &target,
        true,
        &checkins,
        &attendances,
    )))
}

async fn get_formation_analytics(
    State(state): State<AppState>,
    user: AuthUser,
) -> Result<Json<Vec<FormationAnalyticsDto>>, AppError> {
    user.require_role("HR_MANAGER")?;

    let total_active = count_active_employees(&state.pool).await?;
    let expected = total_active.max(1);

    let rows = sqlx::query_as::<_, FormationSummaryRow>(
        r"
        SELECT f.id AS formation_id,
               f.name AS formation_name,
               f.formation_date,
               COUNT(fa.id) FILTER (WHERE fa.check_in_date IS NOT NULL) AS total_attended
        FROM formations f
        LEFT JOIN formation_attendances fa ON fa.formation_id = f.id
        GROUP BY f.id, f.name, f.formation_date
        ORDER BY f.formation_date DESC NULLS LAST, f.id DESC
        ",
    )
    .fetch_all(&state.pool)
    .await?;

    let dtos = rows
        .into_iter()
        .map(|row| {
            let attended = row.total_attended.unwrap_or(0);
            let pct = round_1dp_clamped((attended as f64 / expected as f64) * 100.0);
            FormationAnalyticsDto {
                formation_id: row.formation_id,
                formation_name: row.formation_name,
                formation_date: row.formation_date,
                total_expected: expected as i32,
                total_attended: attended as i32,
                attendance_percentage: pct,
            }
        })
        .collect();

    Ok(Json(dtos))
}

async fn count_active_employees(pool: &PgPool) -> Result<i64, AppError> {
    let count: i64 = sqlx::query_scalar(
        r"
        SELECT COUNT(*)
        FROM appusers u
        INNER JOIN authorities a ON u.authority = a.id
        WHERE a.authority IN ('EMPLOYEE', 'USER')
          AND u.is_approved = TRUE
          AND (u.username IS NULL OR u.username NOT LIKE 'GDPR_DEL_%')
        ",
    )
    .fetch_one(pool)
    .await?;
    Ok(count)
}

fn build_user_analytics_dto(
    user: &EligibleUserRow,
    include_details: bool,
    checkins: &[CheckinMetricRow],
    attendances: &[UserAttendanceRow],
) -> UserAnalyticsDto {
    let total_checkins = checkins.len() as i32;
    let total_work_minutes = calculate_work_minutes(checkins);

    let formations_assigned = attendances.len() as i32;
    let formations_attended = attendances
        .iter()
        .filter(|a| a.check_in_date.is_some())
        .count() as i32;
    let formations_completed = attendances
        .iter()
        .filter(|a| a.check_out_date.is_some())
        .count() as i32;

    let attendance_percentage = if formations_assigned > 0 {
        ((f64::from(formations_attended) / f64::from(formations_assigned)) * 100.0 * 10.0).round()
            / 10.0
    } else {
        0.0
    };

    let total_formation_minutes: i64 = attendances
        .iter()
        .filter_map(|a| match (a.check_in_date, a.check_out_date) {
            (Some(ci), Some(co)) => Some((co - ci).num_minutes()),
            _ => None,
        })
        .sum();

    let formation_details = if include_details {
        let mut details: Vec<UserFormationDetailDto> = attendances
            .iter()
            .filter_map(|att| {
                let fid = att.formation_id?;
                let (status, minutes) = match (att.check_in_date, att.check_out_date) {
                    (Some(ci), Some(co)) => ("COMPLETED".to_string(), (co - ci).num_minutes()),
                    (Some(_), None) => ("IN_PROGRESS".to_string(), 0),
                    (None, _) => ("PENDING".to_string(), 0),
                };
                let has_signature = att
                    .signature
                    .as_deref()
                    .map(|s| !s.trim().is_empty())
                    .unwrap_or(false);
                Some(UserFormationDetailDto {
                    formation_id: fid,
                    formation_name: att.formation_name.clone().unwrap_or_default(),
                    description: att.description.clone(),
                    formation_date: att.formation_date,
                    check_in_date: att.check_in_date,
                    check_out_date: att.check_out_date,
                    duration_minutes: minutes,
                    has_signature,
                    signature: att.signature.clone(),
                    status,
                })
            })
            .collect();
        details.sort_by_key(|a| std::cmp::Reverse(a.formation_date));
        details
    } else {
        Vec::new()
    };

    UserAnalyticsDto {
        user_id: user.id,
        username: user.username.clone(),
        email: user.email.clone(),
        first_name: user.first_name.clone(),
        last_name: user.last_name.clone(),
        personal_code: user.personal_code.clone(),
        authority: user.authority.clone().unwrap_or_else(|| "USER".to_string()),
        company_id: user.company_id,
        company_name: user.company_name.clone(),
        locator: user.locator.clone(),
        is_working: user.is_working.unwrap_or(false),
        total_checkins,
        total_work_minutes,
        formations_assigned,
        formations_attended,
        formations_completed,
        attendance_percentage,
        total_formation_minutes,
        formation_details,
    }
}

fn calculate_work_minutes(checkins: &[CheckinMetricRow]) -> i64 {
    let mut chronological: Vec<&CheckinMetricRow> = checkins.iter().collect();
    chronological.sort_by(|a, b| match (a.check_in_date, b.check_in_date) {
        (Some(da), Some(db)) => da.cmp(&db),
        (None, Some(_)) => std::cmp::Ordering::Less,
        (Some(_), None) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    });

    let mut total_minutes = 0i64;
    let mut last_entrada: Option<NaiveDateTime> = None;

    for row in chronological {
        if row.check_in_type.eq_ignore_ascii_case("ENTRADA") {
            last_entrada = row.check_in_date;
        } else if row.check_in_type.eq_ignore_ascii_case("SALIDA") {
            if let Some(entrada) = last_entrada {
                let salida = row.rectified_checkout_date.or(row.check_in_date);
                if let Some(salida_dt) = salida {
                    if salida_dt > entrada {
                        total_minutes += (salida_dt - entrada).num_minutes();
                    }
                }
                last_entrada = None;
            }
        }
    }

    total_minutes
}

fn matches_search_query(dto: &UserAnalyticsDto, q: &str) -> bool {
    let contains = |opt: Option<&str>| opt.map(|v| v.to_lowercase().contains(q)).unwrap_or(false);
    contains(dto.first_name.as_deref())
        || contains(dto.last_name.as_deref())
        || dto.username.to_lowercase().contains(q)
        || contains(dto.personal_code.as_deref())
        || contains(dto.company_name.as_deref())
        || contains(dto.locator.as_deref())
}

fn round_1dp_clamped(pct: f64) -> f64 {
    ((pct * 10.0).round() / 10.0).min(100.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn dt(y: i32, m: u32, d: u32, hh: u32, mm: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(y, m, d)
            .unwrap()
            .and_hms_opt(hh, mm, 0)
            .unwrap()
    }

    #[test]
    fn calculate_work_minutes_pairs_entrada_salida_and_prefers_rectified_date() {
        let rows = vec![
            // Out-of-order slice to prove sorting
            CheckinMetricRow {
                user_id: 1,
                check_in_date: Some(dt(2026, 5, 1, 12, 0)),
                check_in_type: "SALIDA".to_string(),
                rectified_checkout_date: Some(dt(2026, 5, 1, 12, 30)),
            },
            CheckinMetricRow {
                user_id: 1,
                check_in_date: Some(dt(2026, 5, 1, 8, 0)),
                check_in_type: "ENTRADA".to_string(),
                rectified_checkout_date: None,
            },
            // Unpaired trailing ENTRADA does not contribute
            CheckinMetricRow {
                user_id: 1,
                check_in_date: Some(dt(2026, 5, 1, 14, 0)),
                check_in_type: "ENTRADA".to_string(),
                rectified_checkout_date: None,
            },
        ];

        assert_eq!(calculate_work_minutes(&rows), 270);
    }

    #[test]
    fn rounds_and_clamps_attendance_percentage() {
        assert_eq!(round_1dp_clamped(66.6666), 66.7);
        assert_eq!(round_1dp_clamped(135.4), 100.0);
    }
}
