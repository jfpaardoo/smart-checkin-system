use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes128Gcm, Aes256Gcm, Nonce,
};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use rand::RngCore;
use sha2::{Digest, Sha256};

const ACTIVE_VERSION: &str = "v1";
const GCM_IV_LENGTH: usize = 12;

#[derive(Debug, thiserror::Error)]
pub enum CryptoError {
    #[error("Encryption secret must be at least 16 bytes")]
    InvalidSecret,
    #[error("Cryptographic failure decrypting versioned attribute")]
    DecryptionFailed,
    #[error("Failed to encrypt attribute")]
    EncryptionFailed,
}

fn derive_v1_key(secret: &str) -> Result<[u8; 32], CryptoError> {
    if secret.len() < 16 {
        return Err(CryptoError::InvalidSecret);
    }
    let mut hasher = Sha256::new();
    hasher.update(secret.as_bytes());
    let digest = hasher.finalize();
    let mut key = [0u8; 32];
    key.copy_from_slice(&digest);
    Ok(key)
}

fn derive_v0_key(secret: &str) -> Result<[u8; 16], CryptoError> {
    if secret.len() < 16 {
        return Err(CryptoError::InvalidSecret);
    }
    let mut key = [0u8; 16];
    key.copy_from_slice(&secret.as_bytes()[..16]);
    Ok(key)
}

fn decrypt_aes256(ciphertext: &[u8], iv: &[u8], key: &[u8; 32]) -> Result<String, CryptoError> {
    if iv.len() != GCM_IV_LENGTH {
        return Err(CryptoError::DecryptionFailed);
    }
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|_| CryptoError::DecryptionFailed)?;
    let plaintext = cipher
        .decrypt(Nonce::from_slice(iv), ciphertext)
        .map_err(|_| CryptoError::DecryptionFailed)?;
    String::from_utf8(plaintext).map_err(|_| CryptoError::DecryptionFailed)
}

fn decrypt_aes128(ciphertext: &[u8], iv: &[u8], key: &[u8; 16]) -> Result<String, CryptoError> {
    if iv.len() != GCM_IV_LENGTH {
        return Err(CryptoError::DecryptionFailed);
    }
    let cipher = Aes128Gcm::new_from_slice(key).map_err(|_| CryptoError::DecryptionFailed)?;
    let plaintext = cipher
        .decrypt(Nonce::from_slice(iv), ciphertext)
        .map_err(|_| CryptoError::DecryptionFailed)?;
    String::from_utf8(plaintext).map_err(|_| CryptoError::DecryptionFailed)
}

/// Encrypts plaintext using the byte-for-byte `StringCryptoConverter` v1 format: `v1:<b64(iv)>:<b64(ct||tag)>`.
pub fn encrypt_v1(plaintext: &str, secret: &str) -> Result<String, CryptoError> {
    let key = derive_v1_key(secret)?;
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|_| CryptoError::EncryptionFailed)?;
    let mut iv = [0u8; GCM_IV_LENGTH];
    rand::rng().fill_bytes(&mut iv);
    let encrypted = cipher
        .encrypt(Nonce::from_slice(&iv), plaintext.as_bytes())
        .map_err(|_| CryptoError::EncryptionFailed)?;
    Ok(format!(
        "{}:{}:{}",
        ACTIVE_VERSION,
        B64.encode(iv),
        B64.encode(encrypted)
    ))
}

/// Decrypts strings encoded by `StringCryptoConverter` (v1, legacy v0, or plaintext fallback).
pub fn decrypt_string(db_data: &str, secret: &str) -> Result<String, CryptoError> {
    let parts: Vec<&str> = db_data.split(':').collect();
    if parts.len() == 3 && parts[0].eq_ignore_ascii_case(ACTIVE_VERSION) {
        let iv = B64
            .decode(parts[1])
            .map_err(|_| CryptoError::DecryptionFailed)?;
        let encrypted = B64
            .decode(parts[2])
            .map_err(|_| CryptoError::DecryptionFailed)?;
        let key = derive_v1_key(secret)?;
        return decrypt_aes256(&encrypted, &iv, &key);
    }

    if parts.len() == 2 {
        let Ok(iv) = B64.decode(parts[0]) else {
            return Ok(db_data.to_string());
        };
        let Ok(encrypted) = B64.decode(parts[1]) else {
            return Ok(db_data.to_string());
        };
        let v0_key = derive_v0_key(secret)?;
        if let Ok(text) = decrypt_aes128(&encrypted, &iv, &v0_key) {
            return Ok(text);
        }
        let v1_key = derive_v1_key(secret)?;
        if let Ok(text) = decrypt_aes256(&encrypted, &iv, &v1_key) {
            return Ok(text);
        }
        return Err(CryptoError::DecryptionFailed);
    }

    Ok(db_data.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v1_round_trip_matches_format() {
        let secret = "SuperSecretTestKeyFalsa1234567890";
        let plaintext = "JBSWY3DPEHPK3PXP";
        let encrypted = encrypt_v1(plaintext, secret).unwrap();
        assert!(encrypted.starts_with("v1:"));
        assert_eq!(encrypted.split(':').count(), 3);
        let decrypted = decrypt_string(&encrypted, secret).unwrap();
        assert_eq!(decrypted, plaintext);
    }

    #[test]
    fn v1_tamper_fails() {
        let secret = "SuperSecretTestKeyFalsa1234567890";
        let encrypted = encrypt_v1("secret-totp", secret).unwrap();
        let mut parts: Vec<String> = encrypted.split(':').map(ToString::to_string).collect();
        parts[2].push_str("AA");
        let tampered = parts.join(":");
        assert!(decrypt_string(&tampered, secret).is_err());
    }

    #[test]
    fn decrypts_java_string_crypto_converter_v1_vector() {
        let secret = "SuperSecretTestKeyFalsa1234567890";
        let java_ciphertext = "v1:AQIDBAUGBwgJCgsM:7l5KuplY4umJ7bi8rmzLFBjuZl5Rnm3o4LwY0SdSBAE=";
        let decrypted = decrypt_string(java_ciphertext, secret).unwrap();
        assert_eq!(decrypted, "JBSWY3DPEHPK3PXP");
    }
}
