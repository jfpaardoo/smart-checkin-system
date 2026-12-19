use chrono::{NaiveDateTime, Timelike, Utc};
use hmac::{Hmac, Mac};
use serde::Serialize;
use sha2::{Digest, Sha256};
use sqlx::{FromRow, PgPool};
use std::fmt::Write as _;

use crate::{error::AppError, ws::WsBroker};

pub const GENESIS_PREVIOUS_HASH: &str =
    "0000000000000000000000000000000000000000000000000000000000000000";
const AUDIT_ADVISORY_LOCK_ID: i64 = 6_000_415_544_495;

#[derive(Debug, Clone, Serialize, FromRow)]
#[serde(rename_all = "camelCase")]
pub struct AuditLogDto {
    pub id: i32,
    pub timestamp: NaiveDateTime,
    pub action: String,
    pub username: String,
    pub details: Option<String>,
    pub ip_address: Option<String>,
    pub previous_hash: Option<String>,
    pub log_hash: Option<String>,
    pub signature_hmac: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditIntegrityResult {
    pub valid: bool,
    pub tampered_log_id: Option<i32>,
    pub message: String,
    pub total_logs_verified: i64,
}

#[derive(Debug, Clone)]
pub struct AuditService {
    hmac_secret: String,
}

impl AuditService {
    pub fn new(hmac_secret: String) -> Self {
        Self { hmac_secret }
    }

    pub async fn record(
        &self,
        pool: &PgPool,
        ws: &WsBroker,
        action: &str,
        username: &str,
        details: Option<&str>,
        ip_address: Option<&str>,
    ) -> Result<AuditLogDto, AppError> {
        let mut tx = pool.begin().await?;
        sqlx::query("SELECT pg_advisory_xact_lock($1)")
            .bind(AUDIT_ADVISORY_LOCK_ID)
            .execute(&mut *tx)
            .await?;

        let last_hash = sqlx::query_scalar::<_, Option<String>>(
            "SELECT COALESCE(NULLIF(log_hash, ''), NULLIF(current_hash, '')) FROM audit_logs ORDER BY id DESC LIMIT 1",
        )
        .fetch_optional(&mut *tx)
        .await?
        .flatten();

        let prev_hash = last_hash
            .filter(|h| !h.trim().is_empty())
            .unwrap_or_else(|| GENESIS_PREVIOUS_HASH.to_string());

        let now_raw = Utc::now().naive_utc();
        let ts = now_raw.with_nanosecond(0).unwrap_or(now_raw);

        let current_hash = calculate_hash(
            Some(&prev_hash),
            Some(ts),
            action,
            username,
            details,
            ip_address,
        );
        let signature_hmac = calculate_hmac(&current_hash, &self.hmac_secret);

        let inserted = sqlx::query_as::<_, AuditLogDto>(
            r"
            INSERT INTO audit_logs
                (timestamp, action, username, details, ip_address, previous_hash, log_hash, current_hash, signature_hmac)
            VALUES
                ($1, $2, $3, $4, $5, $6, $7, $7, $8)
            RETURNING id, timestamp, action, username, details, ip_address, previous_hash, log_hash, signature_hmac
            ",
        )
        .bind(ts)
        .bind(action)
        .bind(username)
        .bind(details)
        .bind(ip_address)
        .bind(&prev_hash)
        .bind(&current_hash)
        .bind(&signature_hmac)
        .fetch_one(&mut *tx)
        .await?;

        tx.commit().await?;
        ws.publish_text("/topic/audit", "NEW_LOG");
        Ok(inserted)
    }

    pub async fn verify_integrity(&self, pool: &PgPool) -> Result<AuditIntegrityResult, AppError> {
        let logs = sqlx::query_as::<_, AuditLogDto>(
            r"
            SELECT id, timestamp, action, username, details, ip_address, previous_hash, log_hash, signature_hmac
            FROM audit_logs
            ORDER BY id ASC
            ",
        )
        .fetch_all(pool)
        .await?;

        if logs.is_empty() {
            return Ok(AuditIntegrityResult {
                valid: true,
                tampered_log_id: None,
                message: "No audit logs in system.".to_string(),
                total_logs_verified: 0,
            });
        }

        let first = &logs[0];
        let mut expected_prev = match first.previous_hash.as_deref() {
            Some(prev) if first.id > 1 && !prev.eq_ignore_ascii_case(GENESIS_PREVIOUS_HASH) => {
                prev.to_string()
            }
            _ => GENESIS_PREVIOUS_HASH.to_string(),
        };

        let mut verified_count: i64 = 0;
        for log in &logs {
            let Some(log_hash) = log.log_hash.as_deref().filter(|h| !h.trim().is_empty()) else {
                continue;
            };

            if let Some(failure) =
                self.validate_log_entry(log, log_hash, &expected_prev, verified_count)
            {
                return Ok(failure);
            }

            expected_prev = log_hash.to_string();
            verified_count += 1;
        }

        Ok(AuditIntegrityResult {
            valid: true,
            tampered_log_id: None,
            message: format!(
                "Cryptographic integrity verified. All {verified_count} audit logs in the SHA-256 chain are authentic and intact."
            ),
            total_logs_verified: verified_count,
        })
    }

    fn validate_log_entry(
        &self,
        log: &AuditLogDto,
        log_hash: &str,
        expected_prev: &str,
        verified_count: i64,
    ) -> Option<AuditIntegrityResult> {
        let prev_matches = log
            .previous_hash
            .as_deref()
            .is_some_and(|p| p.eq_ignore_ascii_case(expected_prev));
        if !prev_matches {
            return Some(AuditIntegrityResult {
                valid: false,
                tampered_log_id: Some(log.id),
                message: format!(
                    "Cryptographic chain broken at Log ID {}: previous hash mismatch.",
                    log.id
                ),
                total_logs_verified: verified_count,
            });
        }

        if let Some(recorded_hmac) = log.signature_hmac.as_deref() {
            if let Some(expected_hmac) = calculate_hmac(log_hash, &self.hmac_secret) {
                if !expected_hmac.eq_ignore_ascii_case(recorded_hmac) {
                    return Some(AuditIntegrityResult {
                        valid: false,
                        tampered_log_id: Some(log.id),
                        message: format!(
                            "HMAC signature mismatch at Log ID {}: unauthorized database manipulation detected.",
                            log.id
                        ),
                        total_logs_verified: verified_count,
                    });
                }
            }
        }

        if log.username.starts_with("GDPR_DEL_") {
            return None;
        }

        let computed = calculate_hash(
            log.previous_hash.as_deref(),
            Some(log.timestamp),
            &log.action,
            &log.username,
            log.details.as_deref(),
            log.ip_address.as_deref(),
        );
        if !computed.eq_ignore_ascii_case(log_hash) {
            return Some(AuditIntegrityResult {
                valid: false,
                tampered_log_id: Some(log.id),
                message: format!(
                    "Tampering detected at Log ID {}: recorded data does not match SHA-256 hash.",
                    log.id
                ),
                total_logs_verified: verified_count,
            });
        }

        None
    }
}

pub fn format_java_local_datetime_secs(dt: NaiveDateTime) -> String {
    let truncated = dt.with_nanosecond(0).unwrap_or(dt);
    if truncated.second() == 0 {
        truncated.format("%Y-%m-%dT%H:%M").to_string()
    } else {
        truncated.format("%Y-%m-%dT%H:%M:%S").to_string()
    }
}

pub fn calculate_hash(
    previous_hash: Option<&str>,
    timestamp: Option<NaiveDateTime>,
    action: &str,
    username: &str,
    details: Option<&str>,
    ip_address: Option<&str>,
) -> String {
    let prev = previous_hash.unwrap_or(GENESIS_PREVIOUS_HASH);
    let ts_str = timestamp
        .map(format_java_local_datetime_secs)
        .unwrap_or_default();
    let payload = format!(
        "{prev}|{ts_str}|{action}|{username}|{}|{}",
        details.unwrap_or(""),
        ip_address.unwrap_or("")
    );
    to_hex(&Sha256::digest(payload.as_bytes()))
}

pub fn calculate_hmac(log_hash: &str, secret_key: &str) -> Option<String> {
    if log_hash.is_empty() || secret_key.trim().is_empty() {
        return None;
    }
    let Ok(mut mac) = Hmac::<Sha256>::new_from_slice(secret_key.as_bytes()) else {
        return None;
    };
    mac.update(log_hash.as_bytes());
    Some(to_hex(&mac.finalize().into_bytes()))
}

fn to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    #[test]
    fn java_local_datetime_omits_zero_seconds_and_keeps_nonzero() {
        let dt_zero = NaiveDate::from_ymd_opt(2026, 12, 8)
            .unwrap()
            .and_hms_opt(15, 30, 0)
            .unwrap();
        assert_eq!(format_java_local_datetime_secs(dt_zero), "2026-12-08T15:30");

        let dt_sec = NaiveDate::from_ymd_opt(2026, 12, 8)
            .unwrap()
            .and_hms_opt(15, 30, 45)
            .unwrap();
        assert_eq!(
            format_java_local_datetime_secs(dt_sec),
            "2026-12-08T15:30:45"
        );
    }

    #[test]
    fn sha256_hash_and_hmac_detect_tampering_and_allow_gdpr_anonymized() {
        let svc = AuditService::new("auditHmacSecretKeyDefaultDevLocal1234567890".to_string());
        let ts = NaiveDate::from_ymd_opt(2026, 12, 8)
            .unwrap()
            .and_hms_opt(10, 0, 5)
            .unwrap();
        let h1 = calculate_hash(
            Some(GENESIS_PREVIOUS_HASH),
            Some(ts),
            "LOGIN_SUCCESS",
            "admin1",
            Some("Login ok"),
            Some("127.0.0.1"),
        );
        let mac1 = calculate_hmac(&h1, "auditHmacSecretKeyDefaultDevLocal1234567890").unwrap();
        assert_eq!(h1.len(), 64);
        assert_eq!(mac1.len(), 64);

        let entry = AuditLogDto {
            id: 1,
            timestamp: ts,
            action: "LOGIN_SUCCESS".to_string(),
            username: "admin1".to_string(),
            details: Some("Login ok".to_string()),
            ip_address: Some("127.0.0.1".to_string()),
            previous_hash: Some(GENESIS_PREVIOUS_HASH.to_string()),
            log_hash: Some(h1.clone()),
            signature_hmac: Some(mac1.clone()),
        };

        assert!(svc
            .validate_log_entry(&entry, &h1, GENESIS_PREVIOUS_HASH, 0)
            .is_none());

        // Anonimización RGPD preserva validez HMAC/cadena sin disparar alerta de datos
        let mut gdpr = entry.clone();
        gdpr.username = "GDPR_DEL_abcd1234".to_string();
        assert!(svc
            .validate_log_entry(&gdpr, &h1, GENESIS_PREVIOUS_HASH, 0)
            .is_none());

        // Manipulación de detalles en registro normal falla
        let mut tampered = entry.clone();
        tampered.details = Some("Modified".to_string());
        let err = svc
            .validate_log_entry(&tampered, &h1, GENESIS_PREVIOUS_HASH, 0)
            .unwrap();
        assert!(!err.valid);
        assert!(err.message.contains("Tampering detected"));

        // Manipulación de HMAC falla
        let mut bad_hmac = entry;
        bad_hmac.signature_hmac = Some("0".repeat(64));
        let err = svc
            .validate_log_entry(&bad_hmac, &h1, GENESIS_PREVIOUS_HASH, 0)
            .unwrap();
        assert!(!err.valid);
        assert!(err.message.contains("HMAC signature mismatch"));
    }
}
