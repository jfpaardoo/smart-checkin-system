use axum::{
    body::Body,
    extract::State,
    http::{header, Request, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
};
use axum_extra::extract::cookie::CookieJar;
use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

use crate::{security::auth::extract_token_from_parts, AppState};

const IDLE_EXPIRE_SECS: u64 = 600;
const STRICT_MAX_KEYS: usize = 10_000;
const QR_MAX_KEYS: usize = 20_000;
const GLOBAL_MAX_KEYS: usize = 20_000;

#[derive(Debug, Clone)]
struct TokenBucket {
    tokens: f64,
    last_refill: Instant,
    last_access: Instant,
}

impl TokenBucket {
    fn new(capacity: f64, now: Instant) -> Self {
        Self {
            tokens: capacity,
            last_refill: now,
            last_access: now,
        }
    }

    fn try_consume(&mut self, capacity: f64, refill_per_sec: f64, now: Instant) -> bool {
        let elapsed = now.duration_since(self.last_refill).as_secs_f64();
        if elapsed > 0.0 {
            self.tokens = (self.tokens + elapsed * refill_per_sec).min(capacity);
            self.last_refill = now;
        }
        self.last_access = now;
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            true
        } else {
            false
        }
    }
}

#[derive(Debug)]
struct BucketStore {
    buckets: Mutex<HashMap<String, TokenBucket>>,
    capacity: f64,
    refill_per_sec: f64,
    max_entries: usize,
}

impl BucketStore {
    fn new(capacity: usize, window_secs: f64, max_entries: usize) -> Self {
        Self {
            buckets: Mutex::new(HashMap::new()),
            capacity: capacity as f64,
            refill_per_sec: (capacity as f64) / window_secs,
            max_entries,
        }
    }

    fn try_consume(&self, key: &str, now: Instant) -> bool {
        let mut guard = self.buckets.lock().unwrap_or_else(|e| e.into_inner());
        let idle_cutoff = Duration::from_secs(IDLE_EXPIRE_SECS);

        if guard.len() >= self.max_entries && !guard.contains_key(key) {
            guard.retain(|_, b| now.duration_since(b.last_access) <= idle_cutoff);
            if guard.len() >= self.max_entries {
                guard.clear();
            }
        }

        let bucket = guard
            .entry(key.to_string())
            .or_insert_with(|| TokenBucket::new(self.capacity, now));
        bucket.try_consume(self.capacity, self.refill_per_sec, now)
    }
}

#[derive(Debug)]
pub struct RateLimiter {
    strict: BucketStore,
    qr_fichaje: BucketStore,
    global: BucketStore,
}

impl Default for RateLimiter {
    fn default() -> Self {
        Self::new()
    }
}

impl RateLimiter {
    pub fn new() -> Self {
        Self {
            // 10 req/min on auth / credential-stuffing endpoints
            strict: BucketStore::new(10, 60.0, STRICT_MAX_KEYS),
            // 30 req/min per user/IP on QR fichaje endpoint
            qr_fichaje: BucketStore::new(30, 60.0, QR_MAX_KEYS),
            // 200 req/min per IP globally
            global: BucketStore::new(200, 60.0, GLOBAL_MAX_KEYS),
        }
    }

    pub fn check_strict(&self, key: &str) -> bool {
        self.strict.try_consume(key, Instant::now())
    }

    pub fn check_qr_fichaje(&self, key: &str) -> bool {
        self.qr_fichaje.try_consume(key, Instant::now())
    }

    pub fn check_global(&self, key: &str) -> bool {
        self.global.try_consume(key, Instant::now())
    }
}

fn is_static_asset_path(path: &str) -> bool {
    path.starts_with("/static/")
        || path.starts_with("/locales/")
        || path.starts_with("/wasm/")
        || path == "/manifest.json"
        || path == "/sw.js"
        || path == "/favicon.ico"
        || path.starts_with("/logo")
}

fn is_strict_path(uri: &str) -> bool {
    uri.starts_with("/api/v1/auth/signin")
        || uri.starts_with("/api/v1/auth/signup")
        || uri.starts_with("/api/v1/auth/verify-2fa")
        || uri.starts_with("/api/v1/auth/forgot-password")
        || uri.starts_with("/api/v1/auth/reset-password")
        || uri.starts_with("/api/v1/auth/webauthn/login")
}

fn extract_ip(req: &Request<Body>) -> String {
    req.headers()
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.split(',').next())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("127.0.0.1")
        .to_string()
}

pub async fn rate_limit_middleware(
    State(state): State<AppState>,
    req: Request<Body>,
    next: Next,
) -> Response {
    if !state.config.rate_limit_enabled {
        return next.run(req).await;
    }

    let path = req.uri().path().to_string();
    if is_static_asset_path(&path) {
        return next.run(req).await;
    }
    let ip = extract_ip(&req);

    let allowed = if path.starts_with("/api/v1/checkins/qr-fichaje") {
        // Avoid blocking shared classroom NAT/CGNAT: prefer authenticated username key
        let (parts, body) = req.into_parts();
        let jar = CookieJar::from_headers(&parts.headers);
        let user_key = extract_token_from_parts(&parts, &jar)
            .and_then(|tok| state.jwt.validate_access_token(&tok).ok())
            .map(|claims| format!("user:{}", claims.sub))
            .unwrap_or_else(|| format!("ip:{ip}"));
        let req = Request::from_parts(parts, body);
        if !state.rate_limiter.check_qr_fichaje(&user_key) {
            return too_many_requests_response();
        }
        return next.run(req).await;
    } else if is_strict_path(&path) {
        state.rate_limiter.check_strict(&format!("ip:{ip}"))
    } else {
        state.rate_limiter.check_global(&format!("ip:{ip}"))
    };

    if allowed {
        next.run(req).await
    } else {
        too_many_requests_response()
    }
}

fn too_many_requests_response() -> Response {
    (
        StatusCode::TOO_MANY_REQUESTS,
        [(header::RETRY_AFTER, "60")],
        "Too many requests. Please try again later.",
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strict_tier_allows_10_and_blocks_11th() {
        let limiter = RateLimiter::new();
        for _ in 0..10 {
            assert!(limiter.check_strict("ip:10.0.0.1"));
        }
        assert!(!limiter.check_strict("ip:10.0.0.1"));
    }

    #[test]
    fn qr_tier_allows_30_and_blocks_31st() {
        let limiter = RateLimiter::new();
        for _ in 0..30 {
            assert!(limiter.check_qr_fichaje("user:emp1"));
        }
        assert!(!limiter.check_qr_fichaje("user:emp1"));
    }

    #[test]
    fn static_assets_are_exempt_from_rate_limit() {
        assert!(is_static_asset_path("/static/vendor-react.js"));
        assert!(is_static_asset_path("/locales/es/translation.json"));
        assert!(is_static_asset_path("/wasm/zxing_reader.wasm"));
        assert!(is_static_asset_path("/manifest.json"));
        assert!(is_static_asset_path("/sw.js"));
        assert!(is_static_asset_path("/favicon.ico"));
        assert!(is_static_asset_path("/logo192.png"));

        assert!(!is_static_asset_path("/api/v1/users/me"));
        assert!(!is_static_asset_path("/api/v1/auth/signin"));
    }

    #[test]
    fn different_keys_have_independent_buckets() {
        let limiter = RateLimiter::new();
        for _ in 0..10 {
            assert!(limiter.check_strict("ip:10.0.0.1"));
        }
        assert!(!limiter.check_strict("ip:10.0.0.1"));
        assert!(limiter.check_strict("ip:10.0.0.2"));
    }
}
