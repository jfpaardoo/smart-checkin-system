use sqlx::PgPool;
use std::time::Duration;

#[derive(Debug, Clone, Default)]
pub struct MaintenanceSummary {
    pub expired_reset_tokens: u64,
    pub expired_blacklist_tokens: u64,
    pub expired_sessions: u64,
    pub purged_audit_logs: u64,
    pub purged_checkins: u64,
    pub purged_attendances: u64,
}

pub async fn run_maintenance_tick(pool: &PgPool) -> Result<MaintenanceSummary, sqlx::Error> {
    let expired_reset_tokens =
        sqlx::query("DELETE FROM password_reset_tokens WHERE expiry_date < NOW()")
            .execute(pool)
            .await?
            .rows_affected();

    let expired_blacklist_tokens =
        sqlx::query("DELETE FROM jwt_blacklisted_tokens WHERE expires_at < NOW()")
            .execute(pool)
            .await?
            .rows_affected();

    let expired_sessions = sqlx::query(
        "UPDATE user_sessions SET is_active = FALSE, updated_at = NOW() WHERE is_active = TRUE AND last_activity_at < NOW() - INTERVAL '24 hours'",
    )
    .execute(pool)
    .await?
    .rows_affected();

    // RGPD DataRetentionScheduler retention windows (1 year for audit logs, 4 years for attendance/checkins)
    let purged_audit_logs =
        sqlx::query("DELETE FROM audit_logs WHERE timestamp < NOW() - INTERVAL '1 year'")
            .execute(pool)
            .await?
            .rows_affected();

    let purged_checkins =
        sqlx::query("DELETE FROM checkins WHERE check_in_date < NOW() - INTERVAL '4 years'")
            .execute(pool)
            .await?
            .rows_affected();

    let purged_attendances = sqlx::query(
        "DELETE FROM formation_attendances WHERE check_in_date < NOW() - INTERVAL '4 years'",
    )
    .execute(pool)
    .await?
    .rows_affected();

    let total_users: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM appusers WHERE is_approved = TRUE AND (username IS NULL OR username NOT LIKE 'GDPR_DEL_%')",
    )
    .fetch_one(pool)
    .await?;

    let total_checkins: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM checkins WHERE check_in_date >= DATE_TRUNC('day', NOW())",
    )
    .fetch_one(pool)
    .await?;

    let active_formations: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM formations WHERE status = 'ACTIVE'")
            .fetch_one(pool)
            .await?;

    let (total_att, attended_att): (i64, i64) = sqlx::query_as(
        "SELECT COUNT(*), COUNT(*) FILTER (WHERE check_in_date IS NOT NULL) FROM formation_attendances",
    )
    .fetch_one(pool)
    .await?;

    let formation_attendance_rate = if total_att > 0 {
        ((attended_att as f64 / total_att as f64) * 100.0 * 10.0).round() / 10.0
    } else {
        100.0
    };

    sqlx::query(
        r"
        INSERT INTO platform_statistics (
            date, total_users, total_checkins, active_formations,
            average_hours_per_employee, formation_attendance_rate, created_at, updated_at
        )
        VALUES (CURRENT_DATE, $1, $2, $3, 0.0, $4, NOW(), NOW())
        ON CONFLICT (date) DO UPDATE SET
            total_users = EXCLUDED.total_users,
            total_checkins = EXCLUDED.total_checkins,
            active_formations = EXCLUDED.active_formations,
            formation_attendance_rate = EXCLUDED.formation_attendance_rate,
            updated_at = NOW()
        ",
    )
    .bind(total_users as i32)
    .bind(total_checkins)
    .bind(active_formations)
    .bind(formation_attendance_rate)
    .execute(pool)
    .await?;

    Ok(MaintenanceSummary {
        expired_reset_tokens,
        expired_blacklist_tokens,
        expired_sessions,
        purged_audit_logs,
        purged_checkins,
        purged_attendances,
    })
}

pub fn spawn_background_schedulers(pool: PgPool) {
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(15)).await;
        loop {
            match run_maintenance_tick(&pool).await {
                Ok(summary) => {
                    tracing::info!(
                        expired_reset_tokens = summary.expired_reset_tokens,
                        expired_blacklist_tokens = summary.expired_blacklist_tokens,
                        expired_sessions = summary.expired_sessions,
                        purged_audit_logs = summary.purged_audit_logs,
                        purged_checkins = summary.purged_checkins,
                        purged_attendances = summary.purged_attendances,
                        "Completed background RGPD & token maintenance tick"
                    );
                }
                Err(err) => {
                    tracing::error!(error = %err, "Background maintenance tick failed");
                }
            }
            tokio::time::sleep(Duration::from_secs(3600)).await;
        }
    });
}
