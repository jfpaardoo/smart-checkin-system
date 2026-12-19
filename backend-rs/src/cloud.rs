use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::{FromRow, PgPool};
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

use crate::security::crypto;

const SAFE_CHARS_REGEX_CHARS: [char; 16] = [
    '\\', '/', ':', '*', '?', '"', '<', '>', '|', '~', '#', '%', '&', '{', '}', '\0',
];
const FOLDER_GENERAL: &str = "general";

#[derive(Debug, Clone)]
struct CachedToken {
    token: String,
    expires_at: Instant,
    refresh_token_hash: String,
}

#[derive(Debug, FromRow)]
struct OneDriveCredsRow {
    onedrive_client_id: Option<String>,
    onedrive_client_secret: Option<String>,
    onedrive_tenant_id: Option<String>,
    onedrive_refresh_token: Option<String>,
}

/// Pooled OneDrive Graph adapter mirroring `OneDriveAdapterImpl.java` (token caching,
/// 401 invalidation, org-scoped share links SEC-09, and official sheet archival).
#[derive(Debug)]
pub struct OneDriveClient {
    http: reqwest::Client,
    cached_token: Mutex<Option<CachedToken>>,
}

impl Default for OneDriveClient {
    fn default() -> Self {
        Self::new()
    }
}

impl OneDriveClient {
    pub fn new() -> Self {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(30))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            http,
            cached_token: Mutex::new(None),
        }
    }

    pub fn invalidate_cached_token(&self) {
        let mut guard = self.cached_token.lock().unwrap_or_else(|e| e.into_inner());
        *guard = None;
    }

    fn invalidate_on_401(&self, status: reqwest::StatusCode) {
        if status == reqwest::StatusCode::UNAUTHORIZED {
            tracing::debug!("OneDrive 401 Unauthorized encountered, invalidating cached token");
            self.invalidate_cached_token();
        }
    }

    async fn load_creds(
        pool: &PgPool,
        enc_secret: &str,
    ) -> Result<Option<(String, String, String, String)>, anyhow::Error> {
        let row = sqlx::query_as::<_, OneDriveCredsRow>(
            "SELECT onedrive_client_id, onedrive_client_secret, onedrive_tenant_id, onedrive_refresh_token FROM cloud_settings ORDER BY id ASC LIMIT 1",
        )
        .fetch_optional(pool)
        .await?;

        let Some(r) = row else {
            return Ok(None);
        };
        let (Some(client_id), Some(enc_cs), Some(enc_rt)) = (
            r.onedrive_client_id.filter(|s| !s.trim().is_empty()),
            r.onedrive_client_secret.filter(|s| !s.trim().is_empty()),
            r.onedrive_refresh_token.filter(|s| !s.trim().is_empty()),
        ) else {
            return Ok(None);
        };

        let client_secret = crypto::decrypt_string(&enc_cs, enc_secret)
            .map_err(|e| anyhow::anyhow!("Failed decrypting OneDrive client secret: {e}"))?;
        let refresh_token = crypto::decrypt_string(&enc_rt, enc_secret)
            .map_err(|e| anyhow::anyhow!("Failed decrypting OneDrive refresh token: {e}"))?;
        let tenant = r
            .onedrive_tenant_id
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "common".to_string());

        Ok(Some((client_id, client_secret, tenant, refresh_token)))
    }

    async fn get_access_token(
        &self,
        client_id: &str,
        client_secret: &str,
        tenant: &str,
        refresh_token: &str,
    ) -> Result<String, anyhow::Error> {
        let rt_hash = format!("{:x}", Sha256::digest(refresh_token.as_bytes()));
        let now = Instant::now();
        {
            let guard = self.cached_token.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(ref cached) = *guard {
                if now < cached.expires_at && cached.refresh_token_hash == rt_hash {
                    return Ok(cached.token.clone());
                }
            }
        }

        let token_url = format!(
            "https://login.microsoftonline.com/{}/oauth2/v2.0/token",
            form_urlencode(tenant)
        );
        let form_body = build_form_body(&[
            ("client_id", client_id),
            ("client_secret", client_secret),
            ("refresh_token", refresh_token),
            ("grant_type", "refresh_token"),
            ("scope", "offline_access files.readwrite"),
        ]);

        let resp = self
            .http
            .post(&token_url)
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body(form_body)
            .send()
            .await?;

        if !resp.status().is_success() {
            anyhow::bail!(
                "OneDrive token refresh failed with HTTP {}",
                resp.status().as_u16()
            );
        }

        let body_json: Value = resp.json().await?;
        let access_token = body_json
            .get("access_token")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                anyhow::anyhow!("Empty or invalid response from OneDrive token endpoint")
            })?
            .to_string();

        let expires_in = body_json
            .get("expires_in")
            .and_then(|v| v.as_i64())
            .unwrap_or(3600);
        let ttl_secs = (expires_in - 300).max(60) as u64;

        let mut guard = self.cached_token.lock().unwrap_or_else(|e| e.into_inner());
        *guard = Some(CachedToken {
            token: access_token.clone(),
            expires_at: Instant::now() + Duration::from_secs(ttl_secs),
            refresh_token_hash: rt_hash,
        });

        Ok(access_token)
    }

    pub async fn exchange_auth_code(
        &self,
        client_id: &str,
        client_secret: &str,
        code: &str,
        redirect_uri: &str,
    ) -> Result<String, anyhow::Error> {
        let token_url = "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";
        let form_body = build_form_body(&[
            ("client_id", client_id),
            ("scope", "offline_access Files.ReadWrite"),
            ("code", code),
            ("redirect_uri", redirect_uri),
            ("grant_type", "authorization_code"),
            ("client_secret", client_secret),
        ]);

        let resp = self
            .http
            .post(token_url)
            .header("Content-Type", "application/x-www-form-urlencoded")
            .body(form_body)
            .send()
            .await?;

        if !resp.status().is_success() {
            anyhow::bail!(
                "Microsoft OAuth token endpoint returned HTTP {}",
                resp.status().as_u16()
            );
        }

        let token_json: Value = resp.json().await?;
        token_json
            .get("refresh_token")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .ok_or_else(|| anyhow::anyhow!("Respuesta nula o inválida desde Microsoft"))
    }

    pub async fn upload_backup(
        &self,
        pool: &PgPool,
        enc_secret: &str,
        zip_bytes: Vec<u8>,
        file_name: &str,
    ) -> Result<String, anyhow::Error> {
        let (client_id, client_secret, tenant, refresh_token) = Self::load_creds(pool, enc_secret)
            .await?
            .ok_or_else(|| anyhow::anyhow!("OneDrive credentials not configured"))?;

        let access_token = self
            .get_access_token(&client_id, &client_secret, &tenant, &refresh_token)
            .await?;

        let safe_name = sanitize_path_segment(file_name, "backup.zip");
        let upload_url = format!(
            "https://graph.microsoft.com/v1.0/me/drive/root:/ba/backups/{}:/content",
            form_urlencode(&safe_name)
        );
        let upload_resp = self
            .http
            .put(&upload_url)
            .bearer_auth(&access_token)
            .header("Content-Type", "application/octet-stream")
            .body(zip_bytes)
            .send()
            .await?;
        if !upload_resp.status().is_success() {
            let status = upload_resp.status();
            self.invalidate_on_401(status);
            anyhow::bail!(
                "OneDrive backup upload failed with HTTP {}",
                status.as_u16()
            );
        }
        let upload_json: Value = upload_resp.json().await?;
        let item_id = upload_json
            .get("id")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                anyhow::anyhow!("Empty or invalid response from OneDrive upload endpoint")
            })?;

        // SEC-09: Restrict share link to organization scope
        let link_url =
            format!("https://graph.microsoft.com/v1.0/me/drive/items/{item_id}/createLink");
        let link_resp = self
            .http
            .post(&link_url)
            .bearer_auth(&access_token)
            .json(&json!({ "type": "view", "scope": "organization" }))
            .send()
            .await?;
        if !link_resp.status().is_success() {
            let status = link_resp.status();
            self.invalidate_on_401(status);
            anyhow::bail!("OneDrive createLink failed with HTTP {}", status.as_u16());
        }
        let link_json: Value = link_resp.json().await?;
        let web_url = link_json
            .pointer("/link/webUrl")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();

        Ok(web_url)
    }

    /// Uploads an official FOR 99 sheet to OneDrive when credentials are configured.
    /// Returns `Ok(None)` without failing when OneDrive is not configured (matching Java).
    pub async fn upload_official_sheet(
        &self,
        pool: &PgPool,
        enc_secret: &str,
        data: Vec<u8>,
        file_name: &str,
        folder_name: &str,
    ) -> Result<Option<String>, anyhow::Error> {
        let Some((client_id, client_secret, tenant, refresh_token)) =
            Self::load_creds(pool, enc_secret).await?
        else {
            return Ok(None);
        };

        let access_token = self
            .get_access_token(&client_id, &client_secret, &tenant, &refresh_token)
            .await?;

        let safe_name = sanitize_path_segment(file_name, "official_sheet.pdf");
        let safe_folder = sanitize_path_segment(folder_name, FOLDER_GENERAL);
        let upload_url = format!(
            "https://graph.microsoft.com/v1.0/me/drive/root:/ba/formations/{}/official_sheets/{}:/content",
            form_urlencode(&safe_folder),
            form_urlencode(&safe_name)
        );
        let resp = self
            .http
            .put(&upload_url)
            .bearer_auth(&access_token)
            .header("Content-Type", "application/octet-stream")
            .body(data)
            .send()
            .await?;
        if !resp.status().is_success() {
            let status = resp.status();
            self.invalidate_on_401(status);
            anyhow::bail!(
                "OneDrive official sheet upload failed with HTTP {}",
                status.as_u16()
            );
        }
        let body: Value = resp.json().await?;
        Ok(body
            .get("id")
            .and_then(|v| v.as_str())
            .map(ToString::to_string))
    }

    /// Uploads a formation attachment to OneDrive (`ba/formations/{folder}/{file}`) and creates an
    /// organization-scoped share link (SEC-09). Returns `Ok(None)` when OneDrive is not configured.
    pub async fn upload_formation_document(
        &self,
        pool: &PgPool,
        enc_secret: &str,
        data: Vec<u8>,
        original_filename: &str,
        folder_name: &str,
    ) -> Result<Option<String>, anyhow::Error> {
        let Some((client_id, client_secret, tenant, refresh_token)) =
            Self::load_creds(pool, enc_secret).await?
        else {
            return Ok(None);
        };

        let access_token = self
            .get_access_token(&client_id, &client_secret, &tenant, &refresh_token)
            .await?;

        let safe_name = sanitize_path_segment(original_filename, "document");
        let safe_folder = sanitize_path_segment(folder_name, FOLDER_GENERAL);
        let upload_url = format!(
            "https://graph.microsoft.com/v1.0/me/drive/root:/ba/formations/{}/{}:/content",
            form_urlencode(&safe_folder),
            form_urlencode(&safe_name)
        );
        let upload_resp = self
            .http
            .put(&upload_url)
            .bearer_auth(&access_token)
            .header("Content-Type", "application/octet-stream")
            .body(data)
            .send()
            .await?;
        if !upload_resp.status().is_success() {
            let status = upload_resp.status();
            self.invalidate_on_401(status);
            anyhow::bail!(
                "OneDrive formation document upload failed with HTTP {}",
                status.as_u16()
            );
        }
        let upload_json: Value = upload_resp.json().await?;
        let item_id = upload_json
            .get("id")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                anyhow::anyhow!("Empty or invalid response from OneDrive upload endpoint")
            })?;

        // SEC-09: Restrict share link to organization scope
        let link_url =
            format!("https://graph.microsoft.com/v1.0/me/drive/items/{item_id}/createLink");
        let link_resp = self
            .http
            .post(&link_url)
            .bearer_auth(&access_token)
            .json(&json!({ "type": "view", "scope": "organization" }))
            .send()
            .await?;
        if !link_resp.status().is_success() {
            let status = link_resp.status();
            self.invalidate_on_401(status);
            anyhow::bail!("OneDrive createLink failed with HTTP {}", status.as_u16());
        }
        let link_json: Value = link_resp.json().await?;
        let web_url = link_json
            .pointer("/link/webUrl")
            .and_then(|v| v.as_str())
            .unwrap_or_default();

        Ok(Some(format!("{original_filename}||{web_url}||{item_id}")))
    }

    /// Downloads a file from OneDrive Graph by `item_id`, retrying once after invalidating the
    /// cached token if Microsoft Graph returns `401 Unauthorized`.
    pub async fn download_file(
        &self,
        pool: &PgPool,
        enc_secret: &str,
        item_id: &str,
    ) -> Result<Vec<u8>, anyhow::Error> {
        let trimmed = item_id.trim();
        if !is_valid_item_id(trimmed) {
            anyhow::bail!("Invalid OneDrive itemId");
        }

        let (client_id, client_secret, tenant, refresh_token) = Self::load_creds(pool, enc_secret)
            .await?
            .ok_or_else(|| anyhow::anyhow!("OneDrive credentials not configured"))?;

        let download_url =
            format!("https://graph.microsoft.com/v1.0/me/drive/items/{trimmed}/content");

        let mut access_token = self
            .get_access_token(&client_id, &client_secret, &tenant, &refresh_token)
            .await?;
        let mut resp = self
            .http
            .get(&download_url)
            .bearer_auth(&access_token)
            .send()
            .await?;

        if resp.status() == reqwest::StatusCode::UNAUTHORIZED {
            tracing::debug!("OneDrive 401 on downloadFile, refreshing token and retrying once");
            self.invalidate_cached_token();
            access_token = self
                .get_access_token(&client_id, &client_secret, &tenant, &refresh_token)
                .await?;
            resp = self
                .http
                .get(&download_url)
                .bearer_auth(&access_token)
                .send()
                .await?;
        }

        if !resp.status().is_success() {
            let status = resp.status();
            self.invalidate_on_401(status);
            anyhow::bail!("OneDrive download failed with HTTP {}", status.as_u16());
        }

        Ok(resp.bytes().await?.to_vec())
    }

    /// Best-effort deletion of a file in OneDrive by `itemId` or `name||url||itemId` descriptor.
    pub async fn delete_file(&self, pool: &PgPool, enc_secret: &str, file_id_or_url: &str) {
        let raw = file_id_or_url.trim();
        if raw.is_empty() {
            return;
        }
        let item_id = if raw.contains("||") {
            let parts: Vec<&str> = raw.split("||").collect();
            parts
                .get(2)
                .or_else(|| parts.get(1))
                .or_else(|| parts.first())
                .map(|s| s.trim())
                .unwrap_or("")
        } else {
            raw
        };
        if item_id.starts_with("local:")
            || item_id.starts_with("http://")
            || item_id.starts_with("https://")
            || !is_valid_item_id(item_id)
        {
            return;
        }

        let Ok(Some((client_id, client_secret, tenant, refresh_token))) =
            Self::load_creds(pool, enc_secret).await
        else {
            return;
        };
        let Ok(access_token) = self
            .get_access_token(&client_id, &client_secret, &tenant, &refresh_token)
            .await
        else {
            return;
        };

        let delete_url = format!("https://graph.microsoft.com/v1.0/me/drive/items/{item_id}");
        match self
            .http
            .delete(&delete_url)
            .bearer_auth(&access_token)
            .send()
            .await
        {
            Ok(resp) if !resp.status().is_success() => {
                let status = resp.status();
                self.invalidate_on_401(status);
                tracing::warn!(
                    status = status.as_u16(),
                    "No se pudo eliminar el archivo en OneDrive"
                );
            }
            Err(err) => {
                tracing::warn!(error = %err, "Error eliminando archivo en OneDrive");
            }
            Ok(_) => {}
        }
    }
}

pub fn is_valid_item_id(item_id: &str) -> bool {
    let trimmed = item_id.trim();
    !trimmed.is_empty()
        && !trimmed.contains("..")
        && !trimmed
            .chars()
            .any(|c| matches!(c, '/' | '\\' | '?' | '#') || c.is_whitespace() || c.is_control())
}

pub fn sanitize_path_segment(input: &str, fallback: &str) -> String {
    let cleaned: String = input
        .chars()
        .map(|c| {
            if SAFE_CHARS_REGEX_CHARS.contains(&c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn form_urlencode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'*' => {
                out.push(byte as char);
            }
            b' ' => out.push('+'),
            other => out.push_str(&format!("%{:02X}", other)),
        }
    }
    out
}

pub fn build_form_body(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(k, v)| format!("{}={}", form_urlencode(k), form_urlencode(v)))
        .collect::<Vec<_>>()
        .join("&")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_path_segment_replaces_unsafe_chars() {
        assert_eq!(
            sanitize_path_segment("FOR 99/test:name*?.pdf", "fallback.pdf"),
            "FOR 99_test_name__.pdf"
        );
        assert_eq!(sanitize_path_segment("   ", "general"), "general");
    }

    #[test]
    fn form_urlencode_encodes_reserved_chars() {
        assert_eq!(
            form_urlencode("offline_access Files.ReadWrite"),
            "offline_access+Files.ReadWrite"
        );
        assert_eq!(
            form_urlencode("https://example.com/a?b=1&c=2"),
            "https%3A%2F%2Fexample.com%2Fa%3Fb%3D1%26c%3D2"
        );
    }

    #[test]
    fn validates_onedrive_item_ids_safely() {
        assert!(is_valid_item_id(
            "B0188967A1B42D45!s91d49aef34154245895fa522102949a8"
        ));
        assert!(!is_valid_item_id(""));
        assert!(!is_valid_item_id("   "));
        assert!(!is_valid_item_id("../etc/passwd"));
        assert!(!is_valid_item_id("a/b"));
        assert!(!is_valid_item_id("id?foo=1"));
        assert!(!is_valid_item_id("id#frag"));
        assert!(!is_valid_item_id("id with space"));
    }
}
