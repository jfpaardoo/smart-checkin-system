use axum::{
    body::Body,
    extract::State,
    http::{header, HeaderMap, Method, Request, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Json,
};
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use rand::RngCore;
use time::Duration;

use crate::{error::MessageResponse, AppState};

pub const XSRF_COOKIE_NAME: &str = "XSRF-TOKEN";
pub const XSRF_HEADER_NAME: &str = "x-xsrf-token";

fn is_safe_method(method: &Method) -> bool {
    matches!(
        *method,
        Method::GET | Method::HEAD | Method::OPTIONS | Method::TRACE
    )
}

fn is_csrf_exempt_path(path: &str) -> bool {
    path.starts_with("/ws")
        || path == "/api/v1/cloud-settings/oauth/callback"
        || path == "/api/v1/auth/signin"
        || path == "/api/v1/auth/signup"
        || path == "/api/v1/auth/forgot-password"
        || path == "/api/v1/auth/reset-password"
        || path == "/api/v1/auth/verify-2fa"
        || path.starts_with("/api/v1/auth/webauthn/login")
}

fn has_stateless_bearer(headers: &HeaderMap, jar: &CookieJar) -> bool {
    let has_bearer = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.starts_with("Bearer ") && s.len() > 7)
        .unwrap_or(false);
    has_bearer && jar.get("jwt").is_none()
}

fn is_request_https(force_secure: bool, headers: &HeaderMap) -> bool {
    if force_secure {
        return true;
    }
    headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.eq_ignore_ascii_case("https"))
        .unwrap_or(false)
}

fn constant_time_eq(a: &str, b: &str) -> bool {
    let a_bytes = a.as_bytes();
    let b_bytes = b.as_bytes();
    if a_bytes.len() != b_bytes.len() || a_bytes.is_empty() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a_bytes.iter().zip(b_bytes.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub async fn csrf_middleware(
    State(state): State<AppState>,
    req: Request<Body>,
    next: Next,
) -> Response {
    let method = req.method().clone();
    let path = req.uri().path().to_string();
    let jar = CookieJar::from_headers(req.headers());
    let has_xsrf_cookie = jar
        .get(XSRF_COOKIE_NAME)
        .map(|c| !c.value().trim().is_empty())
        .unwrap_or(false);
    let secure_cookie = is_request_https(state.config.jwt_cookie_secure, req.headers());

    if is_safe_method(&method) {
        let mut resp = next.run(req).await;
        if !has_xsrf_cookie {
            let mut token_bytes = [0u8; 32];
            rand::rng().fill_bytes(&mut token_bytes);
            let token = URL_SAFE_NO_PAD.encode(token_bytes);
            // Intentional: readable by SPA JavaScript (Axios) for Double-Submit Cookie pattern
            let cookie = Cookie::build((XSRF_COOKIE_NAME, token))
                .path("/")
                .max_age(Duration::hours(24))
                .http_only(false)
                .same_site(SameSite::Lax)
                .secure(secure_cookie)
                .build();
            if let Ok(val) = cookie.to_string().parse() {
                resp.headers_mut().append(header::SET_COOKIE, val);
            }
        }
        return resp;
    }

    if is_csrf_exempt_path(&path)
        || has_stateless_bearer(req.headers(), &jar)
        || jar.get("jwt").is_none()
    {
        return next.run(req).await;
    }

    let cookie_token = jar
        .get(XSRF_COOKIE_NAME)
        .map(|c| c.value().trim().to_string())
        .unwrap_or_default();
    let header_token = req
        .headers()
        .get(XSRF_HEADER_NAME)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .unwrap_or("");

    if !constant_time_eq(&cookie_token, header_token) {
        return (
            StatusCode::FORBIDDEN,
            Json(MessageResponse {
                message: "Error: Token CSRF inválido o ausente.".to_string(),
            }),
        )
            .into_response();
    }

    next.run(req).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exempt_paths_match_spring_security_config() {
        assert!(is_csrf_exempt_path("/ws/info"));
        assert!(is_csrf_exempt_path("/api/v1/cloud-settings/oauth/callback"));
        assert!(is_csrf_exempt_path("/api/v1/auth/signin"));
        assert!(is_csrf_exempt_path("/api/v1/auth/signup"));
        assert!(is_csrf_exempt_path("/api/v1/auth/forgot-password"));
        assert!(is_csrf_exempt_path("/api/v1/auth/reset-password"));
        assert!(is_csrf_exempt_path("/api/v1/auth/verify-2fa"));
        assert!(is_csrf_exempt_path("/api/v1/auth/webauthn/login/options"));
        assert!(is_csrf_exempt_path("/api/v1/auth/webauthn/login/verify"));

        assert!(!is_csrf_exempt_path("/api/v1/users/me"));
        assert!(!is_csrf_exempt_path(
            "/api/v1/auth/webauthn/register/verify"
        ));
    }

    #[test]
    fn constant_time_eq_checks_exact_match() {
        assert!(constant_time_eq("abc123", "abc123"));
        assert!(!constant_time_eq("abc123", "abc124"));
        assert!(!constant_time_eq("abc123", "abc12"));
        assert!(!constant_time_eq("", ""));
    }
}
