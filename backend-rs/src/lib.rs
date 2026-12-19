pub mod audit;
pub mod cloud;
pub mod config;
pub mod db;
pub mod error;
pub mod mail;
pub mod pdf;
pub mod push_sender;
pub mod routes;
pub mod scheduler;
pub mod security;
pub mod storage;
pub mod ws;

use axum::{
    body::Body,
    extract::Request,
    http::{header, header::HeaderValue, request::Parts, Method, StatusCode},
    response::IntoResponse,
    Json, Router,
};
use sqlx::PgPool;
use std::path::Path;
use std::sync::Arc;
use tower::ServiceExt;
use tower_http::{
    compression::CompressionLayer,
    cors::{AllowHeaders, AllowOrigin, CorsLayer},
    limit::RequestBodyLimitLayer,
    services::{ServeDir, ServeFile},
    trace::TraceLayer,
};

use audit::AuditService;
use cloud::OneDriveClient;
use config::AppConfig;
use mail::MailService;
use push_sender::PushSender;
use security::{
    captcha::CaptchaService, csrf, headers, hibp::HibpService, jwt::JwtService, rate_limit,
    rate_limit::RateLimiter, totp::QrTotpService,
};
use storage::StorageService;
use ws::WsBroker;

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub config: Arc<AppConfig>,
    pub jwt: Arc<JwtService>,
    pub captcha: Arc<CaptchaService>,
    pub hibp: Arc<HibpService>,
    pub qr_totp: Arc<QrTotpService>,
    pub storage: Arc<StorageService>,
    pub ws: Arc<WsBroker>,
    pub audit: Arc<AuditService>,
    pub mail: Arc<MailService>,
    pub onedrive: Arc<OneDriveClient>,
    pub push_sender: Arc<PushSender>,
    pub oauth_states: Arc<routes::cloud_settings::OAuthStateStore>,
    pub webauthn_challenges: Arc<routes::webauthn::WebAuthnChallengeStore>,
    pub rate_limiter: Arc<RateLimiter>,
}

impl AppState {
    pub fn new(pool: PgPool, config: AppConfig) -> anyhow::Result<Self> {
        config.validate_security_config();
        let jwt = JwtService::new(&config.jwt_secret, config.jwt_expiration_ms)?;
        let captcha =
            CaptchaService::new(config.captcha_secret.clone(), config.captcha_bypass_enabled);
        let hibp = HibpService::new(config.hibp_enabled);
        let qr_totp = QrTotpService::new(config.totp_secret.clone());
        let storage = StorageService::new(config.upload_dir.clone());
        let ws = WsBroker::new();
        let audit = AuditService::new(config.audit_hmac_secret.clone());
        let mail = MailService::new(config.brevo_api_key.clone(), config.mail_from.clone());
        let onedrive = OneDriveClient::new();
        let push_sender = PushSender::new(
            config.vapid_public_key.clone(),
            config.vapid_private_key.clone(),
            config.vapid_subject.clone(),
        );
        let oauth_states = routes::cloud_settings::OAuthStateStore::new();
        let webauthn_challenges = routes::webauthn::WebAuthnChallengeStore::new();
        let rate_limiter = RateLimiter::new();
        Ok(Self {
            pool,
            config: Arc::new(config),
            jwt: Arc::new(jwt),
            captcha: Arc::new(captcha),
            hibp: Arc::new(hibp),
            qr_totp: Arc::new(qr_totp),
            storage: Arc::new(storage),
            ws: Arc::new(ws),
            audit: Arc::new(audit),
            mail: Arc::new(mail),
            onedrive: Arc::new(onedrive),
            push_sender: Arc::new(push_sender),
            oauth_states: Arc::new(oauth_states),
            webauthn_challenges: Arc::new(webauthn_challenges),
            rate_limiter: Arc::new(rate_limiter),
        })
    }

    /// Resolves raw signature bytes from local storage / data URI / Base64 first,
    /// falling back to OneDrive Graph for remote `itemId` references.
    pub async fn resolve_signature_bytes(&self, raw: Option<&str>) -> Option<Vec<u8>> {
        if let Some(bytes) = self.storage.resolve_signature_bytes(raw).await {
            return Some(bytes);
        }
        let sig = raw.map(str::trim).filter(|s| !s.is_empty())?;
        if sig == "ADMIN_MANUAL_CHECKOUT"
            || sig.starts_with("data:image")
            || !cloud::is_valid_item_id(sig)
        {
            return None;
        }
        self.onedrive
            .download_file(&self.pool, &self.config.encryption_secret, sig)
            .await
            .ok()
            .filter(|b| !b.is_empty())
    }
}

pub fn build_router(state: AppState) -> Router {
    let cors = build_cors_layer(&state.config.cors_allowed_origins);
    let secure_hsts = state.config.jwt_cookie_secure;
    let static_dir = state.config.static_dir.clone();

    let mut router = Router::new()
        .merge(routes::health::router())
        .merge(routes::auth::router())
        .merge(routes::companies::router())
        .merge(routes::sessions::router())
        .merge(routes::users::router())
        .merge(routes::formations::router())
        .merge(routes::totp::router())
        .merge(routes::checkins::router())
        .merge(routes::signatures::router())
        .merge(routes::certificates::router())
        .merge(routes::exports::router())
        .merge(routes::audit::router())
        .merge(routes::push::router())
        .merge(routes::cloud_settings::router())
        .merge(routes::webauthn::router())
        .merge(routes::analytics::router())
        .merge(routes::openapi::router())
        .merge(ws::router());

    if let Some(dir) = static_dir.filter(|d| Path::new(d).is_dir()) {
        router = router.fallback(move |req: Request| {
            let dir = dir.clone();
            async move { serve_spa_fallback(dir, req).await }
        });
    }

    let mut router = router
        .with_state(state.clone())
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            csrf::csrf_middleware,
        ))
        .layer(axum::middleware::from_fn_with_state(
            state,
            rate_limit::rate_limit_middleware,
        ))
        .layer(headers::x_frame_options_layer())
        .layer(headers::x_content_type_options_layer())
        .layer(headers::referrer_policy_layer())
        .layer(headers::csp_layer())
        .layer(headers::permissions_policy_layer())
        .layer(headers::coop_layer())
        .layer(headers::corp_layer())
        .layer(CompressionLayer::new())
        .layer(RequestBodyLimitLayer::new(8 * 1024 * 1024))
        .layer(cors)
        .layer(TraceLayer::new_for_http());

    if secure_hsts {
        router = router.layer(headers::hsts_layer());
    }

    router
}

fn origin_matches_pattern(origin: &str, pattern: &str) -> bool {
    if pattern == "*" {
        return true;
    }
    if let Some((prefix, suffix)) = pattern.split_once('*') {
        origin.starts_with(prefix) && origin.ends_with(suffix)
    } else {
        origin == pattern
    }
}

fn build_cors_layer(allowed_patterns: &[String]) -> CorsLayer {
    let patterns = allowed_patterns.to_vec();
    CorsLayer::new()
        .allow_origin(AllowOrigin::predicate(
            move |origin: &HeaderValue, _parts: &Parts| {
                let Ok(origin_str) = origin.to_str() else {
                    return false;
                };
                patterns
                    .iter()
                    .any(|pattern| origin_matches_pattern(origin_str, pattern))
            },
        ))
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::DELETE,
            Method::OPTIONS,
            Method::PATCH,
        ])
        .allow_headers(AllowHeaders::mirror_request())
        .allow_credentials(true)
}

fn is_backend_only_path(path: &str) -> bool {
    path == "/api"
        || path.starts_with("/api/")
        || path == "/ws"
        || path.starts_with("/ws/")
        || path == "/actuator"
        || path.starts_with("/actuator/")
}

fn spa_cache_control(path: &str) -> &'static str {
    if path.starts_with("/static/") {
        "public, max-age=31536000, immutable"
    } else if path.starts_with("/locales/") {
        "no-cache"
    } else {
        "no-store, must-revalidate"
    }
}

async fn serve_spa_fallback(static_dir: String, req: Request) -> axum::response::Response {
    let path = req.uri().path().to_string();
    if is_backend_only_path(&path) {
        return (
            StatusCode::NOT_FOUND,
            Json(error::MessageResponse {
                message: "Recurso no encontrado".to_string(),
            }),
        )
            .into_response();
    }

    let index_path = Path::new(&static_dir).join("index.html");
    let service = ServeDir::new(&static_dir).fallback(ServeFile::new(index_path));
    let mut response = match service.oneshot(req).await {
        Ok(res) => res.map(Body::new),
        Err(err) => {
            tracing::error!(error = %err, "Failed to serve static asset");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(error::MessageResponse {
                    message: "Error sirviendo recurso estático".to_string(),
                }),
            )
                .into_response();
        }
    };

    let cache_val = spa_cache_control(&path);
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static(cache_val));

    if path.ends_with(".wasm") && response.status() == StatusCode::OK {
        response.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/wasm"),
        );
    }

    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use http_body_util::BodyExt;
    use sqlx::postgres::PgPoolOptions;
    use std::fs;
    use uuid::Uuid;

    fn spa_test_config(static_dir: String) -> AppConfig {
        AppConfig {
            port: 8080,
            database_url: "postgres://postgres:test@127.0.0.1:5432/smartcheckin".to_string(),
            db_max_pool_size: 10,
            jwt_secret: "unSecretoFalsoParaTestMuyLargo123456789".to_string(),
            jwt_expiration_ms: 86_400_000,
            jwt_cookie_secure: false,
            encryption_secret: "SuperSecretTestKeyFalsa1234567890".to_string(),
            cors_allowed_origins: vec!["http://localhost:3000".to_string()],
            captcha_secret: config::DEFAULT_TEST_CAPTCHA_SECRET.to_string(),
            captcha_bypass_enabled: true,
            hibp_enabled: false,
            totp_secret: config::DEFAULT_TOTP_SECRET.to_string(),
            upload_dir: std::env::temp_dir()
                .join(format!("sc_spa_uploads_{}", Uuid::new_v4()))
                .to_string_lossy()
                .to_string(),
            static_dir: Some(static_dir),
            audit_hmac_secret: config::DEFAULT_AUDIT_HMAC_SECRET.to_string(),
            vapid_public_key: "BTestVapidPublicKey".to_string(),
            vapid_private_key: String::new(),
            vapid_subject: "mailto:admin@example.com".to_string(),
            auto_checkout_stale_hours: 12,
            auto_checkout_shift_hours: 8,
            captcha_site_key: "1x00000000000000000000AA".to_string(),
            frontend_url: "http://localhost:3000".to_string(),
            brevo_api_key: String::new(),
            mail_from: String::new(),
            azure_client_id: "test".to_string(),
            azure_client_secret: "test".to_string(),
            backend_url: "http://localhost:8080".to_string(),
            oauth_callback_path: "/api/v1/cloud-settings/oauth/callback".to_string(),
            oauth_frontend_settings_path: "/admin/cloud-settings".to_string(),
            webauthn_rp_name: "Distribution Academy".to_string(),
            webauthn_rp_id: "localhost".to_string(),
            rate_limit_enabled: true,
            is_prod: false,
        }
    }

    #[tokio::test]
    async fn serves_spa_assets_fallback_and_api_404() {
        let dir = std::env::temp_dir().join(format!("sc_spa_static_{}", Uuid::new_v4()));
        fs::create_dir_all(dir.join("static")).unwrap();
        fs::create_dir_all(dir.join("wasm")).unwrap();
        fs::write(
            dir.join("index.html"),
            "<!doctype html><html><body><div id=\"root\"></div></body></html>",
        )
        .unwrap();
        fs::write(dir.join("static/app.js"), "console.log('ok');").unwrap();
        fs::write(dir.join("wasm/zxing_reader.wasm"), b"\0asm\x01\0\0\0").unwrap();

        let pool = PgPoolOptions::new()
            .connect_lazy("postgres://postgres:test@127.0.0.1:5432/smartcheckin")
            .unwrap();
        let state =
            AppState::new(pool, spa_test_config(dir.to_string_lossy().to_string())).expect("state");
        let app = build_router(state);

        // GET / -> 200 index.html, no-store
        let res = app
            .clone()
            .oneshot(Request::get("/").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        assert_eq!(
            res.headers()
                .get(header::CACHE_CONTROL)
                .and_then(|v| v.to_str().ok()),
            Some("no-store, must-revalidate")
        );
        let body = res.into_body().collect().await.unwrap().to_bytes();
        assert!(String::from_utf8_lossy(&body).contains("<div id=\"root\">"));

        // GET /dashboard -> 200 SPA fallback
        let res = app
            .clone()
            .oneshot(Request::get("/dashboard").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = res.into_body().collect().await.unwrap().to_bytes();
        assert!(String::from_utf8_lossy(&body).contains("<div id=\"root\">"));

        // GET /static/app.js -> 200 immutable cache
        let res = app
            .clone()
            .oneshot(Request::get("/static/app.js").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        assert_eq!(
            res.headers()
                .get(header::CACHE_CONTROL)
                .and_then(|v| v.to_str().ok()),
            Some("public, max-age=31536000, immutable")
        );

        // GET /wasm/zxing_reader.wasm -> 200 application/wasm
        let res = app
            .clone()
            .oneshot(
                Request::get("/wasm/zxing_reader.wasm")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        assert_eq!(
            res.headers()
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok()),
            Some("application/wasm")
        );

        // GET /api/v1/does-not-exist -> 404 JSON, NOT HTML
        let res = app
            .oneshot(
                Request::get("/api/v1/does-not-exist")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::NOT_FOUND);
        let body = res.into_body().collect().await.unwrap().to_bytes();
        let text = String::from_utf8_lossy(&body);
        assert!(text.contains("Recurso no encontrado"));
        assert!(!text.contains("<html"));

        let _ = fs::remove_dir_all(&dir);
    }
}
