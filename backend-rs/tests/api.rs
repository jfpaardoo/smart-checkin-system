use axum::{
    body::Body,
    http::{header, Method, Request, StatusCode},
};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use smartcheckin_api::{
    build_router,
    config::{AppConfig, DEFAULT_TEST_CAPTCHA_SECRET},
    db,
    security::{crypto, password},
    AppState,
};
use sqlx::{PgPool, Pool, Postgres};
use std::{env, fs, path::PathBuf};
use totp_rs::{Algorithm, Secret, TOTP};
use tower::ServiceExt;

const TEST_JWT_SECRET: &str = "unSecretoFalsoParaTestMuyLargo123456789";
const TEST_ENC_SECRET: &str = "SuperSecretTestKeyFalsa1234567890";

fn test_config(database_url: String) -> AppConfig {
    AppConfig {
        port: 8081,
        database_url,
        jwt_secret: TEST_JWT_SECRET.to_string(),
        jwt_expiration_ms: 86_400_000,
        jwt_cookie_secure: false,
        encryption_secret: TEST_ENC_SECRET.to_string(),
        cors_allowed_origins: vec!["http://localhost:3000".to_string()],
        captcha_secret: DEFAULT_TEST_CAPTCHA_SECRET.to_string(),
        captcha_bypass_enabled: true,
        is_prod: false,
    }
}

fn migration_version(filename: &str) -> Option<u32> {
    let rest = filename.strip_prefix('V')?;
    let (ver, _) = rest.split_once("__")?;
    ver.parse::<u32>().ok()
}

async fn apply_flyway_sql_migrations(pool: &PgPool) {
    let dir = env::var("MIGRATIONS_DIR").unwrap_or_else(|_| "/migrations".to_string());
    let mut files: Vec<(u32, PathBuf)> = fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("Failed to read MIGRATIONS_DIR '{dir}': {e}"))
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let name = entry.file_name().to_string_lossy().to_string();
            if name.ends_with(".sql") {
                migration_version(&name).map(|v| (v, entry.path()))
            } else {
                None
            }
        })
        .collect();

    files.sort_by_key(|(v, _)| *v);
    assert!(!files.is_empty(), "No Flyway SQL migrations found in {dir}");

    for (ver, path) in files {
        let sql = fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("Failed reading migration V{ver} ({path:?}): {e}"));
        sqlx::raw_sql(&sql)
            .execute(pool)
            .await
            .unwrap_or_else(|e| panic!("Failed executing migration V{ver} ({path:?}): {e}"));
    }
}

async fn seed_test_fixtures(pool: &PgPool) {
    // Ensure clean test users (idempotent across runs)
    sqlx::query("DELETE FROM user_sessions WHERE username IN ('rust_admin', 'rust_2fa')")
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM jwt_blacklisted_tokens")
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM appusers WHERE username IN ('rust_admin', 'rust_2fa')")
        .execute(pool)
        .await
        .unwrap();

    // Update company 1 geofencing to verify admin vs anonymous sanitization
    sqlx::query(
        "UPDATE companies SET address = 'Av. Principal 1', latitude = 37.3891, longitude = -5.9845, radius_meters = 150 WHERE id = 1",
    )
    .execute(pool)
    .await
    .unwrap();

    let admin_auth_id: i32 =
        sqlx::query_scalar("SELECT id FROM authorities WHERE authority = 'ADMIN'")
            .fetch_one(pool)
            .await
            .unwrap();
    let emp_auth_id: i32 =
        sqlx::query_scalar("SELECT id FROM authorities WHERE authority = 'EMPLOYEE'")
            .fetch_one(pool)
            .await
            .unwrap();

    let pw_hash = password::hash_password("Password123!").unwrap();

    sqlx::query(
        r"
        INSERT INTO appusers
            (username, email, password, authority, personal_code, first_name, last_name,
             is_working, is_approved, failed_login_attempts, two_factor_enabled, company_id)
        VALUES
            ('rust_admin', 'rust_admin@test.local', $1, $2, '9001', 'Rust', 'Admin',
             FALSE, TRUE, 0, FALSE, 1)
        ",
    )
    .bind(&pw_hash)
    .bind(admin_auth_id)
    .execute(pool)
    .await
    .unwrap();

    let totp_b32 = "JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP";
    let encrypted_secret = crypto::encrypt_v1(totp_b32, TEST_ENC_SECRET).unwrap();

    sqlx::query(
        r"
        INSERT INTO appusers
            (username, email, password, authority, personal_code, first_name, last_name,
             is_working, is_approved, failed_login_attempts, two_factor_enabled, two_factor_secret, company_id)
        VALUES
            ('rust_2fa', 'rust_2fa@test.local', $1, $2, '9002', 'Rust', 'TwoFA',
             FALSE, TRUE, 0, TRUE, $3, 1)
        ",
    )
    .bind(&pw_hash)
    .bind(emp_auth_id)
    .bind(&encrypted_secret)
    .execute(pool)
    .await
    .unwrap();
}

async fn read_json(res: axum::response::Response) -> (StatusCode, header::HeaderMap, Value) {
    let status = res.status();
    let headers = res.headers().clone();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, headers, body)
}

fn extract_jwt_cookie(headers: &header::HeaderMap) -> Option<String> {
    for val in headers.get_all(header::SET_COOKIE) {
        if let Ok(s) = val.to_str() {
            if let Some(after) = s.strip_prefix("jwt=") {
                let token = after.split(';').next().unwrap_or("");
                if !token.is_empty() {
                    return Some(token.to_string());
                }
            }
        }
    }
    None
}

async fn setup_test_app() -> Option<(Pool<Postgres>, axum::Router)> {
    let Ok(db_url) = env::var("TEST_DATABASE_URL") else {
        eprintln!("Skipping Rust DB integration tests: TEST_DATABASE_URL is not set");
        return None;
    };
    if db_url.trim().is_empty() {
        eprintln!("Skipping Rust DB integration tests: TEST_DATABASE_URL is empty");
        return None;
    }

    let pool = db::create_pool(&db_url)
        .await
        .expect("connect to test postgres");
    apply_flyway_sql_migrations(&pool).await;
    seed_test_fixtures(&pool).await;

    let state = AppState::new(pool.clone(), test_config(db_url)).expect("build AppState");
    Some((pool, build_router(state)))
}

#[tokio::test]
async fn phase1_end_to_end_auth_2fa_and_companies() {
    let Some((_pool, app)) = setup_test_app().await else {
        return;
    };

    // 1. Health endpoint + security headers
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/actuator/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, headers, body) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "UP");
    assert_eq!(headers.get("x-frame-options").unwrap(), "DENY");
    assert_eq!(headers.get("x-content-type-options").unwrap(), "nosniff");

    // 2. Signin without captcha fails with 400
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/signin")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "username": "rust_admin", "password": "Password123!" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, _) = read_json(res).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // 3. Signin with wrong password fails with 400
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/signin")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "username": "rust_admin",
                        "password": "WrongPassword",
                        "captchaToken": "mocked-test-captcha-token"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, body) = read_json(res).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["message"], "Bad Credentials!");

    // 4. Signin success sets HttpOnly jwt cookie
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/signin")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "username": "rust_admin",
                        "password": "Password123!",
                        "captchaToken": "mocked-test-captcha-token"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, headers, body) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["username"], "rust_admin");
    assert_eq!(body["requiresTwoFactor"], false);
    let admin_jwt = extract_jwt_cookie(&headers).expect("jwt cookie should be set");

    let set_cookie_hdr = headers.get(header::SET_COOKIE).unwrap().to_str().unwrap();
    assert!(set_cookie_hdr.contains("HttpOnly"));
    assert!(set_cookie_hdr.contains("SameSite=Lax"));
    assert!(set_cookie_hdr.contains("Path=/"));

    // 5. Public companies sanitizes geofencing for anonymous, keeps full fields for ADMIN
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/companies")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, anon_companies) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert!(anon_companies.as_array().unwrap().len() >= 4);
    assert!(anon_companies[0]["latitude"].is_null());

    // 6. Bearer access to protected route GET /api/v1/companies/1
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/companies/1")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, company1) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert!(company1["latitude"].is_number());
    assert_eq!(company1["radiusMeters"], 150);

    // 7. Logout blacklists token & deactivates session -> subsequent access returns 401
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/logout")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, headers, body) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["message"], "Log out successful!");
    let cleared_cookie = headers.get(header::SET_COOKIE).unwrap().to_str().unwrap();
    assert!(cleared_cookie.contains("Max-Age=0"));

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/companies/1")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/auth/validate")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, valid_body) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(valid_body, json!(false));

    // 8. 2FA user signin returns MFA challenge with NO jwt cookie; mfaToken cannot access protected routes
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/signin")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "username": "rust_2fa",
                        "password": "Password123!",
                        "captchaToken": "mocked-test-captcha-token"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, headers, body) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["requiresTwoFactor"], true);
    assert!(extract_jwt_cookie(&headers).is_none());
    let mfa_token = body["mfaToken"].as_str().unwrap().to_string();

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/companies/1")
                .header(header::AUTHORIZATION, format!("Bearer {mfa_token}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);

    // 9. verify-2fa rejects wrong TOTP code, succeeds with valid TOTP, and blocks mfaToken replay
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/verify-2fa")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "username": "rust_2fa",
                        "code": "000000",
                        "mfaToken": mfa_token
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);

    let secret_bytes = Secret::Encoded("JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP".to_string())
        .to_bytes()
        .unwrap();
    let totp = TOTP::new_unchecked(Algorithm::SHA1, 6, 1, 30, secret_bytes);
    let current_code = totp.generate_current().unwrap();

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/verify-2fa")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "username": "rust_2fa",
                        "code": current_code,
                        "mfaToken": mfa_token
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, headers, body) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["username"], "rust_2fa");
    let user_jwt = extract_jwt_cookie(&headers).expect("2FA verify should set jwt cookie");

    // EMPLOYEE role cannot access admin-only /api/v1/companies/1 (403 Forbidden), but validate returns true
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/auth/validate")
                .header(header::AUTHORIZATION, format!("Bearer {user_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, valid_body) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(valid_body, json!(true));

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/companies/1")
                .header(header::AUTHORIZATION, format!("Bearer {user_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    // Replay of consumed mfaToken must fail
    let res = app
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/verify-2fa")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "username": "rust_2fa",
                        "code": current_code,
                        "mfaToken": mfa_token
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
}
