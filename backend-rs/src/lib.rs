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
    http::{header::HeaderValue, request::Parts, Method},
    Router,
};
use sqlx::PgPool;
use std::sync::Arc;
use tower_http::{
    compression::CompressionLayer,
    cors::{AllowHeaders, AllowOrigin, CorsLayer},
    limit::RequestBodyLimitLayer,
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
        .merge(ws::router())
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
