use std::env;

pub const DEFAULT_TEST_CAPTCHA_SECRET: &str = "1x0000000000000000000000000000000AA";
pub const DEFAULT_TOTP_SECRET: &str = "secretoFalsoTotp";
pub const DEFAULT_AUDIT_HMAC_SECRET: &str = "auditHmacSecretKeyDefaultDevLocal1234567890";

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub port: u16,
    pub database_url: String,
    pub db_max_pool_size: u32,
    pub jwt_secret: String,
    pub jwt_expiration_ms: i64,
    pub jwt_cookie_secure: bool,
    pub encryption_secret: String,
    pub cors_allowed_origins: Vec<String>,
    pub captcha_secret: String,
    pub captcha_bypass_enabled: bool,
    pub hibp_enabled: bool,
    pub totp_secret: String,
    pub upload_dir: String,
    pub static_dir: Option<String>,
    pub audit_hmac_secret: String,
    pub vapid_public_key: String,
    pub vapid_private_key: String,
    pub vapid_subject: String,
    pub auto_checkout_stale_hours: i64,
    pub auto_checkout_shift_hours: i64,
    pub captcha_site_key: String,
    pub frontend_url: String,
    pub brevo_api_key: String,
    pub mail_from: String,
    pub azure_client_id: String,
    pub azure_client_secret: String,
    pub backend_url: String,
    pub oauth_callback_path: String,
    pub oauth_frontend_settings_path: String,
    pub webauthn_rp_name: String,
    pub webauthn_rp_id: String,
    pub rate_limit_enabled: bool,
    pub is_prod: bool,
}

impl AppConfig {
    pub fn from_env() -> Self {
        let _ = dotenvy::dotenv();

        let port = env::var("PORT")
            .ok()
            .and_then(|v| v.parse::<u16>().ok())
            .unwrap_or(8081);

        let env_profile = env::var("ENVIRONMENT")
            .or_else(|_| env::var("SPRING_PROFILES_ACTIVE"))
            .unwrap_or_default();
        let is_prod = env_profile
            .split(',')
            .map(str::trim)
            .any(|p| p.eq_ignore_ascii_case("prod") || p.eq_ignore_ascii_case("production"));

        let database_url = if let Some(url) = first_non_empty_env(&["DATABASE_URL"]) {
            normalize_jdbc_postgres_url(&url, None, None)
        } else if let Some(url) = first_non_empty_env(&["SPRING_DATASOURCE_URL"]) {
            let user = env::var("SPRING_DATASOURCE_USERNAME").ok();
            let password = env::var("SPRING_DATASOURCE_PASSWORD").ok();
            normalize_jdbc_postgres_url(&url, user.as_deref(), password.as_deref())
        } else {
            let host = env::var("POSTGRES_HOST").unwrap_or_else(|_| "localhost".to_string());
            let pg_port = env::var("POSTGRES_PORT").unwrap_or_else(|_| "15432".to_string());
            let db = env::var("POSTGRES_DB").unwrap_or_else(|_| "smartcheckin".to_string());
            let user = env::var("POSTGRES_USER").unwrap_or_else(|_| "checkin_user".to_string());
            let password = env::var("POSTGRES_PASSWORD").unwrap_or_default();
            format!("postgres://{user}:{password}@{host}:{pg_port}/{db}")
        };

        let db_max_pool_size = env::var("DB_MAX_POOL_SIZE")
            .ok()
            .and_then(|v| v.parse::<u32>().ok())
            .filter(|v| *v >= 1)
            .unwrap_or(10);

        let jwt_secret = env::var("JWT_SECRET").unwrap_or_else(|_| {
            panic!("CRÍTICO: JWT_SECRET debe estar definido y tener al menos 32 caracteres.")
        });
        assert!(
            jwt_secret.len() >= 32,
            "CRÍTICO: JWT_SECRET debe tener al menos 32 caracteres (256 bits) para HMAC."
        );

        let jwt_expiration_ms = env::var("JWT_EXPIRATION_MS")
            .ok()
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(86_400_000);

        let jwt_cookie_secure = env::var("JWT_COOKIE_SECURE")
            .map(|v| v.eq_ignore_ascii_case("true") || v == "1")
            .unwrap_or(is_prod);

        let encryption_secret = first_non_empty_env(&[
            "ENCRYPTION_SECRET",
            "APP_ENCRYPTION_SECRET",
        ])
        .unwrap_or_else(|| {
            panic!("CRÍTICO: ENCRYPTION_SECRET debe estar definido y tener al menos 16 caracteres.")
        });
        assert!(
            encryption_secret.len() >= 16,
            "CRÍTICO: ENCRYPTION_SECRET debe tener al menos 16 caracteres."
        );

        let frontend_url = env::var("FRONTEND_URL")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "http://localhost:3000".to_string());

        let cors_raw = env::var("CORS_ALLOWED_ORIGINS").unwrap_or_else(|_| {
            "http://localhost:3000,http://localhost:*,http://127.0.0.1:*,https://smart-checkin-system.onrender.com".to_string()
        });
        let mut cors_allowed_origins: Vec<String> = cors_raw
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let frontend_origin = frontend_url.trim().trim_end_matches('/');
        if !frontend_origin.is_empty()
            && !cors_allowed_origins
                .iter()
                .any(|o| o.eq_ignore_ascii_case(frontend_origin))
        {
            cors_allowed_origins.push(frontend_origin.to_string());
        }

        let captcha_secret = first_non_empty_env(&["CAPTCHA_SECRET", "APP_CAPTCHA_SECRET"])
            .unwrap_or_else(|| DEFAULT_TEST_CAPTCHA_SECRET.to_string());

        let captcha_bypass_enabled = env::var("CAPTCHA_BYPASS_ENABLED")
            .map(|v| v.eq_ignore_ascii_case("true") || v == "1")
            .unwrap_or(false);

        let hibp_enabled = env::var("HIBP_ENABLED")
            .map(|v| !(v.eq_ignore_ascii_case("false") || v == "0"))
            .unwrap_or(true);

        let totp_secret = first_non_empty_env(&["TOTP_SECRET", "SMARTCHECKIN_APP_TOTPSECRET"])
            .unwrap_or_else(|| DEFAULT_TOTP_SECRET.to_string());

        let upload_dir = env::var("APP_UPLOAD_DIR")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "uploads/signatures".to_string());

        let static_dir = first_non_empty_env(&["STATIC_DIR"]);

        let audit_hmac_secret = first_non_empty_env(&[
            "AUDIT_HMAC_SECRET",
            "SMARTCHECKIN_SECURITY_AUDIT_HMAC_SECRET",
        ])
        .unwrap_or_else(|| DEFAULT_AUDIT_HMAC_SECRET.to_string());

        let vapid_public_key = env::var("VAPID_PUBLIC_KEY")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "defaultPublicKey".to_string());
        let vapid_private_key = env::var("VAPID_PRIVATE_KEY").unwrap_or_default();
        let vapid_subject = env::var("VAPID_SUBJECT")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "mailto:admin@example.com".to_string());
        let auto_checkout_stale_hours = env::var("AUTO_CHECKOUT_STALE_HOURS")
            .ok()
            .and_then(|v| v.parse::<i64>().ok())
            .filter(|v| *v > 0)
            .unwrap_or(12);
        let auto_checkout_shift_hours = env::var("AUTO_CHECKOUT_SHIFT_HOURS")
            .ok()
            .and_then(|v| v.parse::<i64>().ok())
            .filter(|v| *v > 0)
            .unwrap_or(8);

        let captcha_site_key = env::var("REACT_APP_CAPTCHA_SITE_KEY")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                env::var("CAPTCHA_SITE_KEY")
                    .ok()
                    .filter(|s| !s.trim().is_empty())
            })
            .unwrap_or_else(|| "1x00000000000000000000AA".to_string());

        let brevo_api_key = env::var("BREVO_API_KEY").unwrap_or_default();
        let mail_from = env::var("MAIL_FROM").unwrap_or_default();

        let azure_client_id = env::var("AZURE_CLIENT_ID")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "test-client-id".to_string());
        let azure_client_secret = env::var("AZURE_CLIENT_SECRET")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "test-client-secret".to_string());
        let backend_url = env::var("BACKEND_URL")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "http://localhost:8080".to_string());
        let oauth_callback_path = env::var("OAUTH_CALLBACK_PATH")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "/api/v1/cloud-settings/oauth/callback".to_string());
        let oauth_frontend_settings_path = env::var("OAUTH_FRONTEND_SETTINGS_PATH")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "/admin/cloud-settings".to_string());
        let webauthn_rp_name = first_non_empty_env(&["WEBAUTHN_RP_NAME", "WEBAUTHN_RPNAME"])
            .unwrap_or_else(|| "Distribution Academy".to_string());
        let webauthn_rp_id = first_non_empty_env(&["WEBAUTHN_RP_ID", "WEBAUTHN_RPID"])
            .unwrap_or_else(|| "localhost".to_string());
        let rate_limit_enabled = env::var("RATE_LIMIT_ENABLED")
            .map(|v| !(v.eq_ignore_ascii_case("false") || v == "0"))
            .unwrap_or(true);

        let cfg = Self {
            port,
            database_url,
            db_max_pool_size,
            jwt_secret,
            jwt_expiration_ms,
            jwt_cookie_secure,
            encryption_secret,
            cors_allowed_origins,
            captcha_secret,
            captcha_bypass_enabled,
            hibp_enabled,
            totp_secret,
            upload_dir,
            static_dir,
            audit_hmac_secret,
            vapid_public_key,
            vapid_private_key,
            vapid_subject,
            auto_checkout_stale_hours,
            auto_checkout_shift_hours,
            captcha_site_key,
            frontend_url,
            brevo_api_key,
            mail_from,
            azure_client_id,
            azure_client_secret,
            backend_url,
            oauth_callback_path,
            oauth_frontend_settings_path,
            webauthn_rp_name,
            webauthn_rp_id,
            rate_limit_enabled,
            is_prod,
        };
        cfg.validate_security_config();
        cfg
    }

    pub fn validate_security_config(&self) {
        if self.is_prod {
            assert!(
                self.rate_limit_enabled,
                "CRÍTICO: RATE_LIMIT_ENABLED no puede desactivarse en producción."
            );
            assert!(
                !self.captcha_bypass_enabled,
                "CRÍTICO: CAPTCHA_BYPASS_ENABLED no puede estar activo en producción."
            );
            assert!(
                !self.captcha_secret.trim().is_empty()
                    && self.captcha_secret != DEFAULT_TEST_CAPTCHA_SECRET,
                "CRÍTICO: CAPTCHA_SECRET no puede usar el secreto de prueba en producción."
            );
            assert!(
                !self.totp_secret.trim().is_empty() && self.totp_secret != DEFAULT_TOTP_SECRET,
                "CRÍTICO: TOTP_SECRET no puede usar el secreto por defecto en producción."
            );
            assert!(
                !self.audit_hmac_secret.trim().is_empty()
                    && self.audit_hmac_secret.len() >= 32
                    && self.audit_hmac_secret != DEFAULT_AUDIT_HMAC_SECRET
                    && self.audit_hmac_secret != "auditHmacSecretKeyDefault12345",
                "CRÍTICO: AUDIT_HMAC_SECRET debe configurarse con >= 32 caracteres no por defecto en producción."
            );
            assert!(
                self.audit_hmac_secret != self.jwt_secret,
                "CRÍTICO: Violación de separación de dominios criptográficos. AUDIT_HMAC_SECRET no puede coincidir con JWT_SECRET."
            );
        }
    }
}

fn first_non_empty_env(keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|k| env::var(k).ok().filter(|s| !s.trim().is_empty()))
}

fn percent_encode_userinfo(s: &str) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if matches!(
            b,
            b'%' | b'@' | b':' | b'/' | b'?' | b'#' | b'&' | b'=' | b'+' | b' '
        ) || !b.is_ascii()
        {
            let _ = write!(out, "%{b:02X}");
        } else {
            out.push(b as char);
        }
    }
    out
}

pub fn normalize_jdbc_postgres_url(
    raw_url: &str,
    username: Option<&str>,
    password: Option<&str>,
) -> String {
    let trimmed = raw_url.trim().trim_matches('"').trim_matches('\'').trim();
    let stripped = if trimmed.len() >= 5 && trimmed[..5].eq_ignore_ascii_case("jdbc:") {
        &trimmed[5..]
    } else {
        trimmed
    };

    let Some((scheme, rest)) = stripped.split_once("://") else {
        return stripped.to_string();
    };

    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(authority_end);

    if authority.contains('@') {
        return stripped.to_string();
    }

    let user = username
        .map(|s| s.trim().trim_matches('"').trim_matches('\'').trim())
        .unwrap_or("");
    if user.is_empty() {
        return stripped.to_string();
    }

    let encoded_user = percent_encode_userinfo(user);
    let userinfo = match password
        .map(|s| s.trim_matches('"').trim_matches('\''))
        .filter(|p| !p.is_empty())
    {
        Some(pass) => format!("{encoded_user}:{}", percent_encode_userinfo(pass)),
        None => encoded_user,
    };

    format!("{scheme}://{userinfo}@{authority}{tail}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_plain_postgres_url() {
        let url = "postgres://user:pass@db.render.com:5432/smartcheckin";
        assert_eq!(normalize_jdbc_postgres_url(url, None, None), url);
    }

    #[test]
    fn normalize_jdbc_url_with_separate_credentials() {
        let url = "jdbc:postgresql://db:5432/smartcheckin";
        assert_eq!(
            normalize_jdbc_postgres_url(url, Some("checkin_user"), Some("secret")),
            "postgresql://checkin_user:secret@db:5432/smartcheckin"
        );
    }

    #[test]
    fn normalize_jdbc_url_percent_encodes_special_chars() {
        let url = "jdbc:postgresql://db:5432/smartcheckin";
        assert_eq!(
            normalize_jdbc_postgres_url(url, Some("user@corp"), Some("p@ss:w/rd?x#1&y=2+3 4%")),
            "postgresql://user%40corp:p%40ss%3Aw%2Frd%3Fx%231%26y%3D2%2B3%204%25@db:5432/smartcheckin"
        );
    }

    #[test]
    fn normalize_jdbc_url_keeps_existing_credentials() {
        let url = "jdbc:postgresql://already:there@db:5432/smartcheckin";
        assert_eq!(
            normalize_jdbc_postgres_url(url, Some("other"), Some("ignored")),
            "postgresql://already:there@db:5432/smartcheckin"
        );
    }

    #[test]
    fn normalize_jdbc_url_preserves_query_params() {
        let url =
            "jdbc:postgresql://ep-cool.neon.tech:5432/neondb?sslmode=require&connectTimeout=10";
        assert_eq!(
            normalize_jdbc_postgres_url(url, Some("app"), Some("pw")),
            "postgresql://app:pw@ep-cool.neon.tech:5432/neondb?sslmode=require&connectTimeout=10"
        );
    }
}
