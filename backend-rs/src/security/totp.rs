use base32::Alphabet;
use rand::RngCore;
use totp_rs::{Algorithm, Secret, TOTP};

use crate::security::{crypto, password};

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
}
