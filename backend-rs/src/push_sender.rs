use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes128Gcm, Nonce,
};
use base64::{
    engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE, URL_SAFE_NO_PAD},
    Engine as _,
};
use chrono::Utc;
use hkdf::Hkdf;
use p256::{
    ecdh::diffie_hellman,
    ecdsa::{signature::Signer, Signature, SigningKey},
    PublicKey, SecretKey,
};
use rand::RngCore;
use serde_json::json;
use sha2::Sha256;
use sqlx::{FromRow, PgPool};
use std::time::Duration;

#[derive(Debug, FromRow)]
struct PushSubRow {
    id: i32,
    endpoint: String,
    p256dh: String,
    auth: String,
}

/// Pure-Rust Web Push sender implementing VAPID (RFC 8292 ES256) and `aes128gcm` (RFC 8291).
/// Gracefully disables sending when placeholder/dev keys are configured (matching Java).
#[derive(Debug)]
pub struct PushSender {
    http: reqwest::Client,
    signing_key: Option<SigningKey>,
    public_key_b64: String,
    subject: String,
}

impl PushSender {
    pub fn new(vapid_public_key: String, vapid_private_key: String, vapid_subject: String) -> Self {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(10))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());

        let (signing_key, public_key_b64) = match (
            decode_b64_any(&vapid_private_key),
            decode_b64_any(&vapid_public_key),
        ) {
            (Some(priv_bytes), Some(pub_bytes))
                if priv_bytes.len() == 32 && pub_bytes.len() == 65 && pub_bytes[0] == 0x04 =>
            {
                let sk = SigningKey::from_slice(&priv_bytes).ok();
                if sk.is_some() && PublicKey::from_sec1_bytes(&pub_bytes).is_ok() {
                    (sk, URL_SAFE_NO_PAD.encode(&pub_bytes))
                } else {
                    tracing::warn!(
                        "PushSender no pudo ser inicializado (ignorar en entorno de test): clave VAPID inválida"
                    );
                    (None, String::new())
                }
            }
            _ => {
                tracing::debug!("PushSender deshabilitado: claves VAPID ausentes o de ejemplo");
                (None, String::new())
            }
        };

        Self {
            http,
            signing_key,
            public_key_b64,
            subject: vapid_subject,
        }
    }

    pub fn is_configured(&self) -> bool {
        self.signing_key.is_some() && !self.public_key_b64.is_empty()
    }

    pub async fn send_to_user(&self, pool: &PgPool, user_id: i32, title: &str, body: &str) {
        if !self.is_configured() {
            return;
        }

        let enabled: Option<bool> =
            sqlx::query_scalar("SELECT push_notifications_enabled FROM appusers WHERE id = $1")
                .bind(user_id)
                .fetch_optional(pool)
                .await
                .ok()
                .flatten();
        if enabled == Some(false) {
            return;
        }

        let subs: Vec<PushSubRow> = match sqlx::query_as::<_, PushSubRow>(
            "SELECT id, endpoint, p256dh, auth FROM push_subscriptions WHERE user_id = $1",
        )
        .bind(user_id)
        .fetch_all(pool)
        .await
        {
            Ok(rows) => rows,
            Err(err) => {
                tracing::warn!(error = %err, user_id, "Failed querying push subscriptions");
                return;
            }
        };

        let payload = json!({
            "title": title,
            "body": body,
            "icon": "/logo.png"
        })
        .to_string();

        for sub in subs {
            self.send_single(pool, &sub, payload.as_bytes()).await;
        }
    }

    async fn send_single(&self, pool: &PgPool, sub: &PushSubRow, plaintext: &[u8]) {
        let Some(ref sk) = self.signing_key else {
            return;
        };

        let ep_preview: String = sub.endpoint.chars().take(50).collect();
        let Ok(auth_header) =
            build_vapid_authorization(&sub.endpoint, sk, &self.public_key_b64, &self.subject)
        else {
            tracing::warn!(endpoint = %ep_preview, "Failed constructing VAPID JWT header");
            return;
        };

        let Ok(encrypted_body) = encrypt_web_push_payload(&sub.p256dh, &sub.auth, plaintext) else {
            tracing::warn!(endpoint = %ep_preview, "Failed encrypting RFC 8291 push payload");
            return;
        };

        match self
            .http
            .post(&sub.endpoint)
            .header("Authorization", auth_header)
            .header("Content-Encoding", "aes128gcm")
            .header("Content-Type", "application/octet-stream")
            .header("TTL", "86400")
            .body(encrypted_body)
            .send()
            .await
        {
            Ok(resp) if resp.status().is_success() => {
                tracing::info!(endpoint = %ep_preview, "Push notification sent");
            }
            Ok(resp) => {
                let code = resp.status().as_u16();
                tracing::warn!(endpoint = %ep_preview, status = code, "Push endpoint rejected message");
                if code == 404 || code == 410 {
                    let _ = sqlx::query("DELETE FROM push_subscriptions WHERE id = $1")
                        .bind(sub.id)
                        .execute(pool)
                        .await;
                    tracing::info!(sub_id = sub.id, "Removed stale push subscription");
                }
            }
            Err(err) => {
                tracing::warn!(endpoint = %ep_preview, error = %err, "Failed sending push notification");
            }
        }
    }
}

fn decode_b64_any(input: &str) -> Option<Vec<u8>> {
    let cleaned: String = input.chars().filter(|c| !c.is_whitespace()).collect();
    if cleaned.is_empty() {
        return None;
    }
    for engine in [&URL_SAFE_NO_PAD, &URL_SAFE, &STANDARD_NO_PAD, &STANDARD] {
        if let Ok(bytes) = engine.decode(&cleaned) {
            return Some(bytes);
        }
    }
    None
}

fn extract_origin(endpoint: &str) -> Result<String, &'static str> {
    let (scheme, rest) = endpoint.split_once("://").ok_or("missing scheme")?;
    let authority = rest.split(['/', '?', '#']).next().ok_or("missing host")?;
    if authority.is_empty() {
        return Err("empty host");
    }
    Ok(format!("{}://{}", scheme.to_ascii_lowercase(), authority))
}

pub fn build_vapid_authorization(
    endpoint: &str,
    signing_key: &SigningKey,
    public_key_b64: &str,
    subject: &str,
) -> Result<String, &'static str> {
    let aud = extract_origin(endpoint)?;
    let exp = Utc::now().timestamp() + 43_200; // 12 hours
    let header_b64 = URL_SAFE_NO_PAD.encode(br#"{"typ":"JWT","alg":"ES256"}"#);
    let claims_json = json!({
        "aud": aud,
        "exp": exp,
        "sub": subject
    })
    .to_string();
    let claims_b64 = URL_SAFE_NO_PAD.encode(claims_json.as_bytes());
    let signing_input = format!("{header_b64}.{claims_b64}");

    let sig: Signature = signing_key.sign(signing_input.as_bytes());
    let sig_b64 = URL_SAFE_NO_PAD.encode(sig.to_bytes().as_slice());
    Ok(format!(
        "vapid t={signing_input}.{sig_b64}, k={public_key_b64}"
    ))
}

/// Encrypts a Web Push message using RFC 8291 (`aes128gcm` content coding).
pub fn encrypt_web_push_payload(
    ua_public_b64: &str,
    auth_secret_b64: &str,
    plaintext: &[u8],
) -> Result<Vec<u8>, &'static str> {
    let ua_pub_bytes = decode_b64_any(ua_public_b64).ok_or("invalid p256dh base64")?;
    let auth_secret = decode_b64_any(auth_secret_b64).ok_or("invalid auth base64")?;
    if auth_secret.len() != 16 {
        return Err("auth secret must be 16 bytes");
    }
    let ua_public =
        PublicKey::from_sec1_bytes(&ua_pub_bytes).map_err(|_| "invalid ua P-256 public key")?;

    // Ephemeral application server keypair (using OS randomness from rand 0.9)
    let mut eph_bytes = [0u8; 32];
    rand::rng().fill_bytes(&mut eph_bytes);
    let as_secret = SecretKey::from_slice(&eph_bytes).map_err(|_| "invalid ephemeral scalar")?;
    let as_public = as_secret.public_key();
    let as_pub_bytes = as_public.to_sec1_bytes();

    let shared_secret = diffie_hellman(as_secret.to_nonzero_scalar(), ua_public.as_affine());

    // RFC 8291 Section 3.4: PRK_key = HKDF-Extract(auth_secret, ecdh_secret)
    let hk_auth = Hkdf::<Sha256>::new(Some(&auth_secret), shared_secret.raw_secret_bytes());
    let mut key_info = Vec::with_capacity(14 + ua_pub_bytes.len() + as_pub_bytes.len());
    key_info.extend_from_slice(b"WebPush: info\0");
    key_info.extend_from_slice(&ua_pub_bytes);
    key_info.extend_from_slice(&as_pub_bytes);

    let mut ikm = [0u8; 32];
    hk_auth
        .expand(&key_info, &mut ikm)
        .map_err(|_| "hkdf ikm expand failed")?;

    // RFC 8188 Section 2.2: derive CEK (16B) and nonce (12B)
    let mut salt = [0u8; 16];
    rand::rng().fill_bytes(&mut salt);
    let hk_content = Hkdf::<Sha256>::new(Some(&salt), &ikm);

    let mut cek = [0u8; 16];
    hk_content
        .expand(b"Content-Encoding: aes128gcm\0", &mut cek)
        .map_err(|_| "hkdf cek expand failed")?;

    let mut nonce_bytes = [0u8; 12];
    hk_content
        .expand(b"Content-Encoding: nonce\0", &mut nonce_bytes)
        .map_err(|_| "hkdf nonce expand failed")?;

    // Single record with final delimiter 0x02
    let mut padded = Vec::with_capacity(plaintext.len() + 1);
    padded.extend_from_slice(plaintext);
    padded.push(0x02);

    let cipher = Aes128Gcm::new_from_slice(&cek).map_err(|_| "aes128gcm init failed")?;
    let ciphertext = cipher
        .encrypt(Nonce::from_slice(&nonce_bytes), padded.as_slice())
        .map_err(|_| "aes128gcm encrypt failed")?;

    // Header: salt(16) || rs(4, 4096) || idlen(1, 65) || as_pub(65) || ciphertext
    let mut out = Vec::with_capacity(16 + 4 + 1 + as_pub_bytes.len() + ciphertext.len());
    out.extend_from_slice(&salt);
    out.extend_from_slice(&4096u32.to_be_bytes());
    out.push(as_pub_bytes.len() as u8);
    out.extend_from_slice(&as_pub_bytes);
    out.extend_from_slice(&ciphertext);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholder_vapid_keys_disable_sender_gracefully() {
        let sender = PushSender::new(
            "defaultPublicKey".to_string(),
            String::new(),
            "mailto:admin@example.com".to_string(),
        );
        assert!(!sender.is_configured());
    }

    #[test]
    fn vapid_jwt_and_rfc8291_encryption_produce_valid_aes128gcm_frame() {
        let as_sk = SigningKey::from_slice(&[0x33u8; 32]).unwrap();
        let as_pub_b64 =
            URL_SAFE_NO_PAD.encode(as_sk.verifying_key().to_encoded_point(false).as_bytes());
        let auth_hdr = build_vapid_authorization(
            "https://fcm.googleapis.com/fcm/send/sample",
            &as_sk,
            &as_pub_b64,
            "mailto:security@example.com",
        )
        .unwrap();
        assert!(auth_hdr.starts_with("vapid t="));
        assert!(auth_hdr.contains(&format!(", k={as_pub_b64}")));

        let ua_sk = SecretKey::from_slice(&[0x77u8; 32]).unwrap();
        let ua_pub_b64 = URL_SAFE_NO_PAD.encode(ua_sk.public_key().to_sec1_bytes());
        let auth_secret_b64 = URL_SAFE_NO_PAD.encode([0x11u8; 16]);
        let msg = br#"{"title":"Test","body":"Hello"}"#;

        let frame = encrypt_web_push_payload(&ua_pub_b64, &auth_secret_b64, msg).unwrap();
        // salt(16) + rs(4) + idlen(1) + as_pub(65) + plaintext + delim(1) + gcm_tag(16)
        assert_eq!(frame.len(), 16 + 4 + 1 + 65 + msg.len() + 1 + 16);
        assert_eq!(&frame[16..20], &4096u32.to_be_bytes());
        assert_eq!(frame[20], 65);
    }
}
