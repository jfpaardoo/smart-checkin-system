use std::env;

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub port: u16,
    pub database_url: String,
    pub jwt_secret: String,
    pub jwt_expiration_ms: i64,
    pub jwt_cookie_secure: bool,
    pub encryption_secret: String,
    pub cors_allowed_origins: Vec<String>,
}

impl AppConfig {
    pub fn from_env() -> Self {
        let _ = dotenvy::dotenv();

        let port = env::var("PORT")
            .ok()
            .and_then(|v| v.parse::<u16>().ok())
            .unwrap_or(8081);

        let database_url = match env::var("DATABASE_URL") {
            Ok(url) if !url.trim().is_empty() => url,
            _ => {
                let host = env::var("POSTGRES_HOST").unwrap_or_else(|_| "localhost".to_string());
                let pg_port = env::var("POSTGRES_PORT").unwrap_or_else(|_| "15432".to_string());
                let db = env::var("POSTGRES_DB").unwrap_or_else(|_| "smartcheckin".to_string());
                let user = env::var("POSTGRES_USER").unwrap_or_else(|_| "checkin_user".to_string());
                let password = env::var("POSTGRES_PASSWORD").unwrap_or_default();
                format!("postgres://{user}:{password}@{host}:{pg_port}/{db}")
            }
        };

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
            .unwrap_or(false);

        let encryption_secret = env::var("ENCRYPTION_SECRET").unwrap_or_else(|_| {
            panic!("CRÍTICO: ENCRYPTION_SECRET debe estar definido y tener al menos 16 caracteres.")
        });
        assert!(
            encryption_secret.len() >= 16,
            "CRÍTICO: ENCRYPTION_SECRET debe tener al menos 16 caracteres."
        );

        let cors_raw = env::var("CORS_ALLOWED_ORIGINS").unwrap_or_else(|_| {
            "http://localhost:3000,http://localhost:*,http://127.0.0.1:*".to_string()
        });
        let cors_allowed_origins = cors_raw
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();

        Self {
            port,
            database_url,
            jwt_secret,
            jwt_expiration_ms,
            jwt_cookie_secure,
            encryption_secret,
            cors_allowed_origins,
        }
    }
}
