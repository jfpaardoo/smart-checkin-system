use base32::Alphabet;
use rand::RngCore;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::RwLock;
use totp_rs::{Algorithm, Secret, TOTP};

use crate::security::{crypto, password};

const QR_PERIOD_SECS: u64 = 20;
const QR_DIGITS: usize = 6;
const QR_SKEW: u8 = 1;

#[derive(Debug)]
pub struct QrTotpService {
    secret: String,
    rotations: RwLock<HashMap<String, u32>>,
}

impl QrTotpService {
    pub fn new(secret: String) -> Self {
        Self {
            secret,
            rotations: RwLock::new(HashMap::new()),
        }
    }

    fn key_for(formation_id: Option<i32>) -> String {
        match formation_id {
            Some(id) => id.to_string(),
            None => "GLOBAL".to_string(),
        }
    }

    fn derive_totp(&self, formation_id: Option<i32>, rotation: u32) -> TOTP {
        let mut base = match formation_id {
            Some(id) => format!("{}_FORMATION_{}", self.secret, id),
            None => self.secret.clone(),
        };
        if rotation > 0 {
            base.push_str(&format!("_ROTATION_{rotation}"));
        }
        let hash = Sha256::digest(base.as_bytes()).to_vec();
        TOTP::new_unchecked(Algorithm::SHA1, QR_DIGITS, QR_SKEW, QR_PERIOD_SECS, hash)
    }

    fn current_rotation(&self, key: &str) -> u32 {
        self.rotations
            .read()
            .ok()
            .and_then(|guard| guard.get(key).copied())
            .unwrap_or(0)
    }

    pub fn current_token(&self, formation_id: Option<i32>) -> anyhow::Result<String> {
        let key = Self::key_for(formation_id);
        let rot = self.current_rotation(&key);
        let totp = self.derive_totp(formation_id, rot);
        totp.generate_current()
            .map_err(|e| anyhow::anyhow!("Error generando código TOTP QR: {e}"))
    }

    pub fn regenerate_token(&self, formation_id: Option<i32>) -> anyhow::Result<String> {
        let key = Self::key_for(formation_id);
        let new_rot = {
            let mut guard = self
                .rotations
                .write()
                .map_err(|_| anyhow::anyhow!("RwLock envenenado en QrTotpService"))?;
            let entry = guard.entry(key).or_insert(0);
            *entry = entry.saturating_add(1);
            *entry
        };
        let totp = self.derive_totp(formation_id, new_rot);
        totp.generate_current()
            .map_err(|e| anyhow::anyhow!("Error regenerando código TOTP QR: {e}"))
    }

    pub fn verify_token(&self, token: &str, formation_id: Option<i32>) -> bool {
        let trimmed = token.trim();
        if trimmed.len() != QR_DIGITS || !trimmed.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        let key = Self::key_for(formation_id);
        let rot = self.current_rotation(&key);
        if self
            .derive_totp(formation_id, rot)
            .check_current(trimmed)
            .unwrap_or(false)
        {
            return true;
        }
        if rot > 0 {
            return self
                .derive_totp(formation_id, rot - 1)
                .check_current(trimmed)
                .unwrap_or(false);
        }
        false
    }
}

const BACKUP_CODES_COUNT: usize = 8;
const CODE_LENGTH: usize = 8;
const ALLOWED_CHARS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

pub fn generate_base32_secret() -> String {
    let mut buffer = [0u8; 10];
    rand::rng().fill_bytes(&mut buffer);
    base32::encode(Alphabet::Rfc4648 { padding: false }, &buffer)
}

pub fn verify_encrypted_totp(encrypted_secret: &str, encryption_secret: &str, code: &str) -> bool {
    let Ok(raw_secret) = crypto::decrypt_string(encrypted_secret, encryption_secret) else {
        return false;
    };
    let clean_b32: String = raw_secret
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .collect::<String>()
        .to_ascii_uppercase();
    let Ok(secret_bytes) = Secret::Encoded(clean_b32).to_bytes() else {
        return false;
    };
    let totp = TOTP::new_unchecked(Algorithm::SHA1, 6, 1, 30, secret_bytes);
    totp.check_current(code).unwrap_or(false)
}

pub fn generate_backup_codes() -> Result<(Vec<String>, Vec<String>), bcrypt::BcryptError> {
    let mut rng = rand::rng();
    let mut formatted_codes = Vec::with_capacity(BACKUP_CODES_COUNT);
    let mut hashed_codes = Vec::with_capacity(BACKUP_CODES_COUNT);

    for _ in 0..BACKUP_CODES_COUNT {
        let mut raw = String::with_capacity(CODE_LENGTH);
        for _ in 0..CODE_LENGTH {
            let idx = (rng.next_u32() as usize) % ALLOWED_CHARS.len();
            raw.push(ALLOWED_CHARS[idx] as char);
        }
        let formatted = format!("{}-{}", &raw[..4], &raw[4..]);
        let hashed = password::hash_password(&raw)?;
        formatted_codes.push(formatted);
        hashed_codes.push(hashed);
    }

    Ok((formatted_codes, hashed_codes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_unpadded_base32_secret() {
        let secret = generate_base32_secret();
        assert_eq!(secret.len(), 16);
        assert!(!secret.contains('='));
        assert!(Secret::Encoded(secret).to_bytes().is_ok());
    }

    #[test]
    fn generates_8_formatted_backup_codes_matching_bcrypt_hashes() {
        let (plain, hashes) = generate_backup_codes().unwrap();
        assert_eq!(plain.len(), 8);
        assert_eq!(hashes.len(), 8);
        for (code, hash) in plain.iter().zip(hashes.iter()) {
            assert_eq!(code.len(), 9);
            assert_eq!(code.as_bytes()[4], b'-');
            let normalized = code.replace('-', "");
            assert!(password::verify_password(&normalized, hash));
        }
    }

    #[test]
    fn verify_encrypted_totp_round_trip() {
        let enc_secret = "SuperSecretTestKeyFalsa1234567890";
        let raw_b32 = generate_base32_secret();
        let encrypted = crypto::encrypt_v1(&raw_b32, enc_secret).unwrap();

        let bytes = Secret::Encoded(raw_b32).to_bytes().unwrap();
        let totp = TOTP::new_unchecked(Algorithm::SHA1, 6, 1, 30, bytes);
        let code = totp.generate_current().unwrap();

        assert!(verify_encrypted_totp(&encrypted, enc_secret, &code));
        assert!(!verify_encrypted_totp(&encrypted, enc_secret, "000000"));
    }

    #[test]
    fn qr_totp_derives_distinct_secrets_per_formation_and_rotation() {
        let svc = QrTotpService::new("test-qr-secret-key".to_string());
        let global_code = svc.current_token(None).unwrap();
        let f1_code = svc.current_token(Some(42)).unwrap();

        assert_eq!(global_code.len(), 6);
        assert_eq!(f1_code.len(), 6);
        assert!(svc.verify_token(&f1_code, Some(42)));
        assert!(!svc.verify_token("abcdef", Some(42)));

        let old_code = f1_code.clone();
        let rotated_code = svc.regenerate_token(Some(42)).unwrap();
        assert_eq!(rotated_code.len(), 6);
        assert!(svc.verify_token(&rotated_code, Some(42)));
        // El código de la rotación anterior (N-1) sigue siendo válido en ventana de gracia
        assert!(svc.verify_token(&old_code, Some(42)));
    }
}
