use chrono::{NaiveDate, NaiveDateTime, Utc};
use sqlx::PgPool;
use std::time::Duration;

use crate::{push_sender::PushSender, AppState};

#[derive(Debug, Clone, Default)]
pub struct MaintenanceSummary {
    pub expired_reset_tokens: u64,
    pub expired_blacklist_tokens: u64,
    pub expired_sessions: u64,
    pub purged_audit_logs: u64,
    pub purged_checkins: u64,
    pub purged_attendances: u64,
}

#[derive(Debug, Clone)]
pub struct AutoCheckoutTarget {
    pub user_id: i32,
    pub username: String,
    pub entry_date: NaiveDate,
}

#[derive(Debug, sqlx::FromRow)]
struct StaleEntryRow {
    user_id: i32,
    username: String,
    check_in_date: NaiveDateTime,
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

    if let Err(err) = sqlx::query(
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
    .await
    {
        tracing::warn!(
            error = %err,
            "Skipping platform_statistics snapshot update (legacy schema mismatch or unavailable)"
        );
    }

    Ok(MaintenanceSummary {
        expired_reset_tokens,
        expired_blacklist_tokens,
        expired_sessions,
        purged_audit_logs,
        purged_checkins,
        purged_attendances,
    })
}

/// Closes stale open `ENTRADA` checkins older than `stale_hours`, mirroring `AutoCheckoutScheduledService.java`.
/// Uses `DISTINCT ON (c.user_id)` to guarantee at most one provisional `SALIDA` per user.
pub async fn process_auto_checkouts(
    pool: &PgPool,
    stale_hours: i64,
    default_shift_hours: i64,
) -> Result<Vec<AutoCheckoutTarget>, sqlx::Error> {
    let mut tx = pool.begin().await?;

    let stale_entries = sqlx::query_as::<_, StaleEntryRow>(
        r"
        SELECT DISTINCT ON (c.user_id) c.user_id, u.username, c.check_in_date
        FROM checkins c
        INNER JOIN appusers u ON c.user_id = u.id
        WHERE c.check_in_type = 'ENTRADA'
          AND u.is_working = TRUE
          AND c.check_in_date < NOW() - make_interval(hours => $1)
        ORDER BY c.user_id, c.check_in_date DESC
        ",
    )
    .bind(stale_hours as i32)
    .fetch_all(&mut *tx)
    .await?;

    if stale_entries.is_empty() {
        tx.commit().await?;
        return Ok(Vec::new());
    }

    let now = Utc::now().naive_utc();
    let note = format!(
        "Salida provisional automática por jornada caducada (> {stale_hours}h). Pendiente de confirmación o rectificación."
    );
    let mut targets = Vec::with_capacity(stale_entries.len());

    for entry in stale_entries {
        let mut estimated = entry.check_in_date + chrono::Duration::hours(default_shift_hours);
        if estimated > now {
            estimated = now;
        }

        sqlx::query(
            r"
            INSERT INTO checkins (
                user_id, check_in_date, check_in_type, is_auto_checkout, is_rectified, rectification_notes
            )
            VALUES ($1, $2, 'SALIDA', TRUE, FALSE, $3)
            ",
        )
        .bind(entry.user_id)
        .bind(estimated)
        .bind(&note)
        .execute(&mut *tx)
        .await?;

        sqlx::query("UPDATE appusers SET is_working = FALSE WHERE id = $1")
            .bind(entry.user_id)
            .execute(&mut *tx)
            .await?;

        targets.push(AutoCheckoutTarget {
            user_id: entry.user_id,
            username: entry.username,
            entry_date: entry.check_in_date.date(),
        });
    }

    tx.commit().await?;
    Ok(targets)
}

pub fn spawn_background_schedulers(state: AppState) {
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(15)).await;
        loop {
            match run_maintenance_tick(&state.pool).await {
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

            match process_auto_checkouts(
                &state.pool,
                state.config.auto_checkout_stale_hours,
                state.config.auto_checkout_shift_hours,
            )
            .await
            {
                Ok(targets) if !targets.is_empty() => {
                    tracing::info!(
                        count = targets.len(),
                        "Auto check-out completed; dispatching post-commit push notifications"
                    );
                    dispatch_auto_checkout_notifications(
                        state.pool.clone(),
                        state.push_sender.clone(),
                        targets,
                    );
                }
                Ok(_) => {}
                Err(err) => {
                    tracing::error!(error = %err, "Background auto check-out tick failed");
                }
            }

            tokio::time::sleep(Duration::from_secs(3600)).await;
        }
    });
}

fn dispatch_auto_checkout_notifications(
    pool: PgPool,
    push_sender: std::sync::Arc<PushSender>,
    targets: Vec<AutoCheckoutTarget>,
) {
    tokio::spawn(async move {
        for target in targets {
            let title = "Salida provisional automática registrada";
            let body = format!(
                "Se ha registrado una salida provisional para tu jornada del {}. Por favor, confirma o rectifica tus horas reales de salida mediante firma digital.",
                target.entry_date
            );
            push_sender
                .send_to_user(&pool, target.user_id, title, &body)
                .await;
        }
    });
}
