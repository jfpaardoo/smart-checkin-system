use axum::{
    body::Body,
    http::{header, Method, Request, StatusCode},
};
use base64::{
    engine::general_purpose::{STANDARD as BASE64, URL_SAFE_NO_PAD},
    Engine as _,
};
use http_body_util::BodyExt;
use p256::{
    ecdsa::{signature::Signer, Signature, SigningKey},
    pkcs8::EncodePublicKey,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use smartcheckin_api::{
    build_router,
    config::{
        AppConfig, DEFAULT_AUDIT_HMAC_SECRET, DEFAULT_TEST_CAPTCHA_SECRET, DEFAULT_TOTP_SECRET,
    },
    db,
    security::{crypto, password},
    AppState,
};
use sqlx::PgPool;
use std::{env, fs, path::PathBuf};
use totp_rs::{Algorithm, Secret, TOTP};
use tower::ServiceExt;
use uuid::Uuid;

const TEST_JWT_SECRET: &str = "unSecretoFalsoParaTestMuyLargo123456789";
const TEST_ENC_SECRET: &str = "SuperSecretTestKeyFalsa1234567890";

fn test_config(database_url: String) -> AppConfig {
    let upload_dir = env::temp_dir()
        .join(format!("sc_api_uploads_{}", Uuid::new_v4()))
        .to_string_lossy()
        .to_string();
    AppConfig {
        port: 8081,
        database_url,
        db_max_pool_size: 10,
        jwt_secret: TEST_JWT_SECRET.to_string(),
        jwt_expiration_ms: 86_400_000,
        jwt_cookie_secure: false,
        encryption_secret: TEST_ENC_SECRET.to_string(),
        cors_allowed_origins: vec!["http://localhost:3000".to_string()],
        captcha_secret: DEFAULT_TEST_CAPTCHA_SECRET.to_string(),
        captcha_bypass_enabled: true,
        hibp_enabled: false,
        totp_secret: DEFAULT_TOTP_SECRET.to_string(),
        upload_dir,
        static_dir: None,
        audit_hmac_secret: DEFAULT_AUDIT_HMAC_SECRET.to_string(),
        vapid_public_key: "BTestVapidPublicKeyForRustUnitAndE2E".to_string(),
        vapid_private_key: String::new(),
        vapid_subject: "mailto:admin@example.com".to_string(),
        auto_checkout_stale_hours: 12,
        auto_checkout_shift_hours: 8,
        captcha_site_key: "1x00000000000000000000AA".to_string(),
        frontend_url: "http://localhost:3000".to_string(),
        brevo_api_key: String::new(),
        mail_from: String::new(),
        azure_client_id: "test-azure-client-id".to_string(),
        azure_client_secret: "test-azure-client-secret".to_string(),
        backend_url: "http://localhost:8080".to_string(),
        oauth_callback_path: "/api/v1/cloud-settings/oauth/callback".to_string(),
        oauth_frontend_settings_path: "/admin/cloud-settings".to_string(),
        webauthn_rp_name: "Distribution Academy".to_string(),
        webauthn_rp_id: "localhost".to_string(),
        rate_limit_enabled: false,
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

async fn setup_test_app() -> Option<(AppState, axum::Router)> {
    let Ok(db_url) = env::var("TEST_DATABASE_URL") else {
        eprintln!("Skipping Rust DB integration tests: TEST_DATABASE_URL is not set");
        return None;
    };
    if db_url.trim().is_empty() {
        eprintln!("Skipping Rust DB integration tests: TEST_DATABASE_URL is empty");
        return None;
    }

    let pool = db::create_pool(&db_url, 10)
        .await
        .expect("connect to test postgres");
    apply_flyway_sql_migrations(&pool).await;
    seed_test_fixtures(&pool).await;

    let state = AppState::new(pool, test_config(db_url)).expect("build AppState");
    let router = build_router(state.clone());
    Some((state, router))
}

#[tokio::test]
async fn phase1_end_to_end_auth_2fa_and_companies() {
    let Some((state, app)) = setup_test_app().await else {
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
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);

    run_phase3_tests(&state, &app).await;
    run_phase4_tests(&state, &app).await;
    run_phase5_tests(&state, &app).await;
    run_phase6_tests(&state, &app).await;
    run_phase7_tests(&state, &app).await;
    run_phase8_tests(&state, &app).await;
    run_phase9_tests(&state, &app).await;
    run_hardening_tests(&state, &app).await;
    run_final_parity_tests(&state, &app).await;
    run_qr_checkout_regression_tests(&state, &app).await;
    run_phase2_tests(app).await;
    run_hibernate_id_default_tests(&state).await;
    let _ = fs::remove_dir_all(&state.config.upload_dir);
}

async fn signin_bearer(app: &axum::Router, username: &str, pw: &str) -> String {
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/signin")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "username": username,
                        "password": pw,
                        "captchaToken": "mocked-test-captcha-token"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, headers, _) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    extract_jwt_cookie(&headers).expect("signin should return jwt cookie")
}

async fn run_phase2_tests(app: axum::Router) {
    // 1. Fresh admin login & GET/PUT /api/v1/users/me
    let admin_jwt = signin_bearer(&app, "rust_admin", "Password123!").await;

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/users/me")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, me) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(me["username"], "rust_admin");
    assert!(me.get("password").is_none());

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri("/api/v1/users/me")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "emailNotificationsEnabled": false, "pushNotificationsEnabled": true })
                        .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, updated_me) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated_me["emailNotificationsEnabled"], false);

    // 2. Admin creates an unapproved user (actually POST sets is_approved=true) + creates employee + tests paged search & authorities
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/users/authorities")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, auths) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert!(auths
        .as_array()
        .unwrap()
        .iter()
        .any(|a| a["authority"] == "EMPLOYEE"));

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/users")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "username": "p2_emp",
                        "email": "p2_emp@test.local",
                        "password": "Password123456!",
                        "firstName": "Phase",
                        "lastName": "Two",
                        "personalCode": "9102",
                        "authority": { "authority": "EMPLOYEE" },
                        "company": { "id": 1 }
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, created_emp) = read_json(res).await;
    assert_eq!(status, StatusCode::CREATED);
    let emp_id = created_emp["id"].as_i64().unwrap();
    assert_eq!(created_emp["authority"]["authority"], "EMPLOYEE");

    // Create another employee to approve/update/delete
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/users")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "username": "p2_target",
                        "email": "p2_target@test.local",
                        "password": "Password123456!",
                        "firstName": "Target",
                        "lastName": "User",
                        "personalCode": "9103"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, target_user) = read_json(res).await;
    assert_eq!(status, StatusCode::CREATED);
    let target_id = target_user["id"].as_i64().unwrap();

    // Update target to unapproved then approve via /{id}/approve
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri(format!("/api/v1/users/{target_id}"))
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "username": "p2_target",
                        "email": "p2_target@test.local",
                        "firstName": "Target",
                        "lastName": "Updated",
                        "personalCode": "9103",
                        "isApproved": false
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/users/pending")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, pending) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert!(pending
        .as_array()
        .unwrap()
        .iter()
        .any(|u| u["id"] == target_id));

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri(format!("/api/v1/users/{target_id}/approve"))
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // Paged search
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/users?page=0&size=5&search=p2_emp")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, page_body) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page_body["totalElements"], 1);
    assert_eq!(page_body["content"][0]["username"], "p2_emp");

    // 3. Employee signs in twice -> active sessions list, delete specific & delete others
    let emp_jwt_1 = signin_bearer(&app, "p2_emp", "Password123456!").await;
    // Wait 1.1s so jwt iat differs from emp_jwt_1
    tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
    let emp_jwt_2 = signin_bearer(&app, "p2_emp", "Password123456!").await;

    // Employee forbidden from admin user endpoints
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/users")
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt_2}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/users/me/sessions")
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt_2}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, sessions) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    let sess_arr = sessions.as_array().unwrap();
    assert!(sess_arr.len() >= 2);
    assert_eq!(
        sess_arr.iter().filter(|s| s["isCurrent"] == true).count(),
        1
    );
    let other_id = sess_arr.iter().find(|s| s["isCurrent"] == false).unwrap()["id"]
        .as_i64()
        .unwrap();

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri(format!("/api/v1/users/me/sessions/{other_id}"))
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt_2}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // Revoked session 1 is now unauthorized
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/users/me")
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt_1}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);

    // 4. Verify password & change password (revokes other active sessions too)
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/users/me/verify-password")
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt_2}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "password": "Password123456!" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri("/api/v1/users/me/password")
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt_2}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "currentPassword": "Password123456!",
                        "newPassword": "NewStrongPass2026!",
                        "confirmPassword": "NewStrongPass2026!"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // 5. Full 2FA lifecycle on p2_emp: setup -> enable -> backup code login -> regenerate -> disable
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/users/2fa/setup?type=APP")
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt_2}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, setup_body) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    let b32_secret = setup_body["secret"].as_str().unwrap().to_string();
    assert!(setup_body["qrUri"].as_str().unwrap().contains(&b32_secret));

    let secret_bytes = Secret::Encoded(b32_secret).to_bytes().unwrap();
    let totp = TOTP::new_unchecked(Algorithm::SHA1, 6, 1, 30, secret_bytes);
    let code = totp.generate_current().unwrap();

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/users/2fa/enable")
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt_2}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "code": code, "type": "APP" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, enable_body) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    let backup_codes = enable_body["backupCodes"].as_array().unwrap();
    assert_eq!(backup_codes.len(), 8);
    let first_backup = backup_codes[0].as_str().unwrap().to_string();

    // Signin with new password triggers MFA challenge, complete with backup code
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/signin")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "username": "p2_emp",
                        "password": "NewStrongPass2026!",
                        "captchaToken": "mocked-test-captcha-token"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, challenge) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(challenge["requiresTwoFactor"], true);
    let p2_mfa_token = challenge["mfaToken"].as_str().unwrap().to_string();

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/verify-2fa")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "username": "p2_emp",
                        "code": first_backup,
                        "mfaToken": p2_mfa_token
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/users/2fa/backup-codes/regenerate")
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt_2}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, regen_body) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(regen_body["backupCodes"].as_array().unwrap().len(), 8);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/users/2fa/disable")
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt_2}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "code": totp.generate_current().unwrap() }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // 6. Admin cannot self-delete (403); admin GDPR-deletes p2_target (200); p2_emp self-deletes (403 wrong pw -> 204 valid pw)
    let admin_id = me["id"].as_i64().unwrap();
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri(format!("/api/v1/users/{admin_id}"))
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri(format!("/api/v1/users/{target_id}"))
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // Wrong password on /users/me returns 403
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri("/api/v1/users/me")
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt_2}"))
                .header("X-Confirm-Password", "WrongPass!")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri("/api/v1/users/me")
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt_2}"))
                .header("X-Confirm-Password", "NewStrongPass2026!")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);

    // After GDPR self-delete, sessions are revoked -> /users/me is 401 and user is absent from /users
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/users/me")
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt_2}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);

    let res = app
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/users/{emp_id}"))
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, anon_emp) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert!(anon_emp["username"]
        .as_str()
        .unwrap()
        .starts_with("GDPR_DEL_"));
    assert_eq!(anon_emp["isApproved"], false);
}

fn build_formation_multipart(
    formation_json: &Value,
    files: &[(&str, &str, &[u8])],
) -> (String, Vec<u8>) {
    let boundary = "----SmartCheckinRustTestBoundary7357";
    let mut body = Vec::new();

    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(
        b"Content-Disposition: form-data; name=\"formation\"\r\nContent-Type: application/json\r\n\r\n",
    );
    body.extend_from_slice(formation_json.to_string().as_bytes());
    body.extend_from_slice(b"\r\n");

    for (filename, content_type, data) in files {
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        body.extend_from_slice(
            format!(
                "Content-Disposition: form-data; name=\"files\"; filename=\"{filename}\"\r\nContent-Type: {content_type}\r\n\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(data);
        body.extend_from_slice(b"\r\n");
    }

    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), body)
}

fn tiny_png_data_url() -> String {
    let mut png = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
    png.extend_from_slice(&[0x00; 12]);
    format!("data:image/png;base64,{}", BASE64.encode(png))
}

async fn run_phase3_tests(state: &AppState, app: &axum::Router) {
    let admin_jwt = signin_bearer(app, "rust_admin", "Password123!").await;

    // Sign in rust_2fa (with 2FA code)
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
    let (status, _, challenge) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    let mfa_token = challenge["mfaToken"].as_str().unwrap().to_string();

    let secret_bytes = Secret::Encoded("JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP".to_string())
        .to_bytes()
        .unwrap();
    let totp = TOTP::new_unchecked(Algorithm::SHA1, 6, 1, 30, secret_bytes);
    let code = totp.generate_current().unwrap();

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
                        "code": code,
                        "mfaToken": mfa_token
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, emp_headers, emp_login) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    let emp_id = emp_login["id"].as_i64().unwrap() as i32;
    let emp_jwt = extract_jwt_cookie(&emp_headers).expect("2FA verify should set jwt cookie");

    // 1. EMPLOYEE cannot create formation (403)
    let (ctype, mp_body) = build_formation_multipart(
        &json!({
            "name": "Unauthorized Course",
            "description": "desc",
            "formationDate": "2026-12-10T09:00:00",
            "location": "Sede Central",
            "trainer": "Trainer A"
        }),
        &[],
    );
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/formations")
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .header(header::CONTENT_TYPE, &ctype)
                .body(Body::from(mp_body))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    // 2. Admin creates DRAFT formation with 2 PDF attachments (one normal, one official FOR_99)
    let (ctype, mp_body) = build_formation_multipart(
        &json!({
            "name": "Seguridad Logística Rust",
            "description": "Curso piloto Axum",
            "formationDate": "2026-12-15T10:00:00",
            "location": "BA VILLAFRANCA",
            "trainer": "VICTOR PARDO",
            "publishImmediately": false
        }),
        &[
            ("guia.pdf", "application/pdf", b"%PDF-1.4\nguia"),
            ("for_99_acta.pdf", "application/pdf", b"%PDF-1.4\nacta"),
        ],
    );
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/formations")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .header(header::CONTENT_TYPE, &ctype)
                .body(Body::from(mp_body))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, created) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    let form_id = created["id"].as_i64().unwrap() as i32;
    assert_eq!(created["status"], "DRAFT");
    assert_eq!(created["documentUrls"].as_array().unwrap().len(), 2);

    let docs = created["documentUrls"].as_array().unwrap();
    let guia_doc = docs[0].as_str().unwrap().to_string();
    let acta_doc = docs[1].as_str().unwrap().to_string();
    let guia_item_id = guia_doc.split("||").nth(2).unwrap().to_string();
    let acta_item_id = acta_doc.split("||").nth(2).unwrap().to_string();

    // 3. DRAFT is hidden from EMPLOYEE (404), visible to ADMIN
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/formations/{form_id}"))
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/formations?search=Rust&page=0&size=5")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, page_res) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert!(page_res["totalElements"].as_i64().unwrap() >= 1);

    // 4. PUT multipart update preserving both documents
    let (ctype, mp_body) = build_formation_multipart(
        &json!({
            "name": "Seguridad Logística Rust v2",
            "description": "Curso piloto Axum actualizado",
            "formationDate": "2026-12-15T10:30:00",
            "location": "BA VILLAFRANCA",
            "trainer": "VICTOR PARDO",
            "existingDocumentUrls": [guia_doc, acta_doc]
        }),
        &[],
    );
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri(format!("/api/v1/formations/{form_id}"))
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .header(header::CONTENT_TYPE, &ctype)
                .body(Body::from(mp_body))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, updated) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["name"], "Seguridad Logística Rust v2");

    // 5. Temporary formation -> calendar.ics + delete
    let (ctype, mp_tmp) = build_formation_multipart(
        &json!({
            "name": "Temp ICS Course",
            "description": "Line1\nLine2",
            "formationDate": "2026-12-20T08:00:00",
            "location": "Sala A",
            "trainer": "Trainer B"
        }),
        &[],
    );
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/formations")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .header(header::CONTENT_TYPE, &ctype)
                .body(Body::from(mp_tmp))
                .unwrap(),
        )
        .await
        .unwrap();
    let (_, _, tmp_f) = read_json(res).await;
    let tmp_id = tmp_f["id"].as_i64().unwrap() as i32;

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/formations/{tmp_id}/calendar.ics"))
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert!(res
        .headers()
        .get(header::CONTENT_TYPE)
        .unwrap()
        .to_str()
        .unwrap()
        .contains("text/calendar"));
    let ics_bytes = res.into_body().collect().await.unwrap().to_bytes();
    let ics_text = String::from_utf8_lossy(&ics_bytes);
    assert!(ics_text.contains("BEGIN:VCALENDAR"));
    assert!(ics_text.contains("DTSTART:20261220T080000Z"));
    assert!(ics_text.contains("DTEND:20261220T100000Z"));
    assert!(ics_text.contains("SUMMARY:Temp ICS Course"));

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri(format!("/api/v1/formations/{tmp_id}"))
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // 6. Publish + pre-assign attendee + delete guard
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/v1/formations/{form_id}/publish"))
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "notifyAll": false, "targetUserIds": [emp_id] }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, published) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(published["status"], "PUBLISHED");

    // Delete fails while attendance exists
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri(format!("/api/v1/formations/{form_id}"))
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    // Before check-in: /users/me/formations hides documents, /documents/download returns 403
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/users/me/formations")
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, my_forms) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    let my_entry = my_forms
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["formation"]["id"] == form_id)
        .unwrap();
    assert!(my_entry["formation"]["documentUrls"]
        .as_array()
        .unwrap()
        .is_empty());

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/api/v1/formations/{form_id}/documents/download?itemId={guia_item_id}"
                ))
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    // 7. Admin check-in attendee -> EMPLOYEE now sees guia.pdf (not for_99), can download guia.pdf
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!(
                    "/api/v1/formations/{form_id}/attendances/{emp_id}/checkin"
                ))
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "withinWorkingHours": true }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, checked_in_f) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert!(checked_in_f["attendances"][0]["checkInDate"].is_string());

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/formations/{form_id}"))
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, emp_view) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert!(emp_view["attendances"].as_array().unwrap().is_empty());
    assert_eq!(emp_view["documentUrls"].as_array().unwrap().len(), 1);
    assert!(emp_view["documentUrls"][0]
        .as_str()
        .unwrap()
        .starts_with("guia.pdf"));

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/api/v1/formations/{form_id}/documents/download?itemId={guia_item_id}"
                ))
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let doc_bytes = res.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(doc_bytes.as_ref(), b"%PDF-1.4\nguia");

    // Official sheet FOR_99 returns 404 for EMPLOYEE, 200 for ADMIN
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/api/v1/formations/{form_id}/documents/download?itemId={acta_item_id}"
                ))
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/api/v1/formations/{form_id}/documents/download?itemId={acta_item_id}"
                ))
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // 8. Close rejected before attendee checkout; invalid QR rejected; valid QR + PNG checkout succeeds; close succeeds & locks
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/v1/formations/{form_id}/close"))
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/v1/formations/{form_id}/checkout"))
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "signature": tiny_png_data_url(), "token": "000000" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    let qr_token = state.qr_totp.current_token(Some(form_id)).unwrap();
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/v1/formations/{form_id}/checkout"))
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "signature": tiny_png_data_url(), "token": qr_token }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, checked_out) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    let sig_file = checked_out["attendances"][0]["signature"].as_str().unwrap();
    assert!(sig_file.ends_with(".png"));

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/v1/formations/{form_id}/close"))
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "signature": tiny_png_data_url(),
                        "observations": "Cerrada correctamente"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, closed) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(closed["isClosed"], true);
    assert_eq!(closed["status"], "CLOSED");
    assert!(closed["trainerSignature"]
        .as_str()
        .unwrap()
        .ends_with(".png"));

    // Closed formation rejects attendee additions & modifications
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/v1/formations/{form_id}/attendances"))
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({ "userId": emp_id }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    // Clean up formation & attendance from test DB so subsequent runs stay clean
    sqlx::query("DELETE FROM formation_attendances WHERE formation_id = $1")
        .bind(form_id)
        .execute(&state.pool)
        .await
        .unwrap();
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri(format!("/api/v1/formations/{form_id}"))
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

async fn signin_rust_2fa_cookie(app: &axum::Router) -> (i32, String) {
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
    let (status, _, challenge) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    let mfa_token = challenge["mfaToken"].as_str().unwrap().to_string();

    let secret_bytes = Secret::Encoded("JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP".to_string())
        .to_bytes()
        .unwrap();
    let totp = TOTP::new_unchecked(Algorithm::SHA1, 6, 1, 30, secret_bytes);
    let code = totp.generate_current().unwrap();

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
                        "code": code,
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
    let uid = body["id"].as_i64().unwrap() as i32;
    let jwt = extract_jwt_cookie(&headers).expect("verify-2fa should set jwt cookie");
    (uid, jwt)
}

async fn run_phase4_tests(state: &AppState, app: &axum::Router) {
    let admin_jwt = signin_bearer(app, "rust_admin", "Password123!").await;
    let (emp_id, emp_jwt) = signin_rust_2fa_cookie(app).await;

    // Ensure clean working status before check-in tests
    sqlx::query("UPDATE appusers SET is_working = FALSE WHERE id = $1")
        .bind(emp_id)
        .execute(&state.pool)
        .await
        .unwrap();

    // 1. Manual check-in role check + execution + my-history (list & paged)
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/checkins")
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({ "checkInType": "ENTRADA" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/checkins")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({ "checkInType": "ENTRADA" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, manual_ci) = read_json(res).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(manual_ci["checkInType"], "ENTRADA");

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/checkins/my-history?page=0&size=5")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, hist_page) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert!(hist_page["totalElements"].as_i64().unwrap() >= 1);

    // 2. TOTP current + regenerate + GPS cache + general qr-fichaje (missing GPS -> far GPS -> ENTRADA -> replay -> 202 sig -> SALIDA)
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/totp/current?lat=37.3891&lng=-5.9845")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, totp_res) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    let global_token = totp_res["token"].as_str().unwrap().to_string();
    assert_eq!(global_token.len(), 6);

    // Missing GPS returns 403
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/checkins/qr-fichaje")
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({ "token": global_token }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    // Out-of-radius GPS returns 403
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/checkins/qr-fichaje")
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "token": global_token, "userLat": 40.4168, "userLng": -3.7038 })
                        .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    // Valid general QR ENTRADA -> 201 Created
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/checkins/qr-fichaje")
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "token": global_token, "userLat": 37.3892, "userLng": -5.9845 })
                        .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, ci_in) = read_json(res).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(ci_in["checkin"]["checkInType"], "ENTRADA");

    // Replaying same token returns 400
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/checkins/qr-fichaje")
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "token": global_token, "userLat": 37.3892, "userLng": -5.9845 })
                        .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    // Regenerate global token for SALIDA: missing signature -> 202, then with PNG signature -> 201
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/totp/regenerate?lat=37.3891&lng=-5.9845")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, regen_res) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    let global_token_2 = regen_res["token"].as_str().unwrap().to_string();

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/checkins/qr-fichaje")
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "token": global_token_2, "userLat": 37.3892, "userLng": -5.9845 })
                        .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, pending_sig) = read_json(res).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(pending_sig["needsSignature"], true);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/checkins/qr-fichaje")
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "token": global_token_2,
                        "userLat": 37.3892,
                        "userLng": -5.9845,
                        "signature": tiny_png_data_url()
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, ci_out) = read_json(res).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(ci_out["checkin"]["checkInType"], "SALIDA");
    assert!(ci_out["checkin"]["signature"]
        .as_str()
        .unwrap()
        .ends_with(".png"));

    // 3. Formation QR flow + closed-formation TOTP block
    let (ctype, mp_body) = build_formation_multipart(
        &json!({
            "name": "Phase 4 QR Course",
            "description": "Live QR",
            "formationDate": "2026-12-18T09:00:00",
            "location": "BA VILLAFRANCA",
            "trainer": "VICTOR PARDO",
            "publishImmediately": true
        }),
        &[],
    );
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/formations")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .header(header::CONTENT_TYPE, &ctype)
                .body(Body::from(mp_body))
                .unwrap(),
        )
        .await
        .unwrap();
    let (_, _, f4) = read_json(res).await;
    let f4_id = f4["id"].as_i64().unwrap() as i32;

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/api/v1/totp/current?formationId={f4_id}&lat=37.3891&lng=-5.9845"
                ))
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, f4_totp) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    let f4_tok1 = f4_totp["token"].as_str().unwrap().to_string();

    // Formation QR check-in -> 201 ENTRADA
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/checkins/qr-fichaje")
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "token": f4_tok1,
                        "formationId": f4_id,
                        "userLat": 37.3891,
                        "userLng": -5.9845
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, f4_in) = read_json(res).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(f4_in["checkin"]["type"], "ENTRADA");

    // Regenerate -> formation QR checkout -> 202 then 201 SALIDA
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!(
                    "/api/v1/totp/regenerate?formationId={f4_id}&lat=37.3891&lng=-5.9845"
                ))
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (_, _, f4_totp2) = read_json(res).await;
    let f4_tok2 = f4_totp2["token"].as_str().unwrap().to_string();

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/checkins/qr-fichaje")
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "token": f4_tok2,
                        "formationId": f4_id,
                        "userLat": 37.3891,
                        "userLng": -5.9845
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::ACCEPTED);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/checkins/qr-fichaje")
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "token": f4_tok2,
                        "formationId": f4_id,
                        "userLat": 37.3891,
                        "userLng": -5.9845,
                        "signature": tiny_png_data_url()
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, f4_out) = read_json(res).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(f4_out["checkin"]["type"], "SALIDA");

    // Close formation -> /api/v1/totp/current must return 400
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/v1/formations/{f4_id}/close"))
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/totp/current?formationId={f4_id}"))
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    // Clean up formation 4
    sqlx::query("DELETE FROM formation_attendances WHERE formation_id = $1")
        .bind(f4_id)
        .execute(&state.pool)
        .await
        .unwrap();
    let _ = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri(format!("/api/v1/formations/{f4_id}"))
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    // 4. Offline batch: empty/range validation, chronological sorting & server-derived types, idempotency
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/checkins/offline-batch")
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from("[]"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    let now = chrono::Utc::now().naive_utc();
    let ts_future = (now + chrono::Duration::hours(1))
        .format("%Y-%m-%dT%H:%M:%S")
        .to_string();
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/checkins/offline-batch")
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!([{
                        "userLat": 37.3891,
                        "userLng": -5.9845,
                        "offlineTimestamp": ts_future,
                        "qrHash": "future_hash_01"
                    }])
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    let ts_old = (now - chrono::Duration::hours(80))
        .format("%Y-%m-%dT%H:%M:%S")
        .to_string();
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/checkins/offline-batch")
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!([{
                        "userLat": 37.3891,
                        "userLng": -5.9845,
                        "offlineTimestamp": ts_old,
                        "qrHash": "old_hash_01"
                    }])
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    let ts_earlier = (now - chrono::Duration::minutes(20))
        .format("%Y-%m-%dT%H:%M:%S")
        .to_string();
    let ts_later = (now - chrono::Duration::minutes(10))
        .format("%Y-%m-%dT%H:%M:%S")
        .to_string();
    let qr_a = format!("hash_a_{}", Uuid::new_v4().simple());
    let qr_b = format!("hash_b_{}", Uuid::new_v4().simple());
    let evt_a = format!("evt_a_{}", Uuid::new_v4().simple());
    let evt_b = format!("evt_b_{}", Uuid::new_v4().simple());

    // Submit later event first and claim SALIDA on both -> server must sort & derive ENTRADA then SALIDA
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/checkins/offline-batch")
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!([
                        {
                            "userLat": 37.3891,
                            "userLng": -5.9845,
                            "offlineTimestamp": ts_later,
                            "qrHash": qr_b,
                            "offlineEventId": evt_b,
                            "checkInType": "SALIDA",
                            "signature": tiny_png_data_url()
                        },
                        {
                            "userLat": 37.3891,
                            "userLng": -5.9845,
                            "offlineTimestamp": ts_earlier,
                            "qrHash": qr_a,
                            "offlineEventId": evt_a,
                            "checkInType": "SALIDA"
                        }
                    ])
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, batch_res) = read_json(res).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(batch_res["count"], 2);
    assert_eq!(batch_res["checkins"][0]["checkInType"], "ENTRADA");
    assert_eq!(batch_res["checkins"][1]["checkInType"], "SALIDA");
    assert_eq!(batch_res["checkins"][1]["hasSignature"], true);

    // Idempotent retry on offlineEventId
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/checkins/offline-batch")
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!([{
                        "userLat": 37.3891,
                        "userLng": -5.9845,
                        "offlineTimestamp": ts_earlier,
                        "qrHash": format!("fresh_{}", Uuid::new_v4().simple()),
                        "offlineEventId": evt_a
                    }])
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, idem_res) = read_json(res).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(idem_res["count"], 0);

    // Duplicate qrHash returns 400
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/checkins/offline-batch")
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!([{
                        "userLat": 37.3891,
                        "userLng": -5.9845,
                        "offlineTimestamp": ts_earlier,
                        "qrHash": qr_a
                    }])
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    // 5. Pending rectifications + rectify (authz, future-date guard, success, replay guard)
    let admin_id: i32 = sqlx::query_scalar("SELECT id FROM appusers WHERE username = 'rust_admin'")
        .fetch_one(&state.pool)
        .await
        .unwrap();
    let emp_auto_id: i32 = sqlx::query_scalar(
        "INSERT INTO checkins (user_id, check_in_date, check_in_type, is_auto_checkout, is_rectified) VALUES ($1, NOW(), 'SALIDA', TRUE, FALSE) RETURNING id",
    )
    .bind(emp_id)
    .fetch_one(&state.pool)
    .await
    .unwrap();
    let admin_auto_id: i32 = sqlx::query_scalar(
        "INSERT INTO checkins (user_id, check_in_date, check_in_type, is_auto_checkout, is_rectified) VALUES ($1, NOW(), 'SALIDA', TRUE, FALSE) RETURNING id",
    )
    .bind(admin_id)
    .fetch_one(&state.pool)
    .await
    .unwrap();

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/checkins/pending-rectifications")
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, pending_list) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert!(pending_list
        .as_array()
        .unwrap()
        .iter()
        .any(|c| c["id"] == emp_auto_id));

    // Employee cannot rectify admin's checkin (403)
    let valid_rect_date = (now - chrono::Duration::minutes(5))
        .format("%Y-%m-%dT%H:%M:%S")
        .to_string();
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/v1/checkins/{admin_auto_id}/rectify"))
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "rectifiedDate": valid_rect_date }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    // Future rectified date -> 400
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/v1/checkins/{emp_auto_id}/rectify"))
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "rectifiedDate": ts_future }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    // Valid rectification with PNG signature -> 200 OK
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/v1/checkins/{emp_auto_id}/rectify"))
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "rectifiedDate": valid_rect_date,
                        "signature": tiny_png_data_url(),
                        "notes": "Olvidé fichar"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, rect_ok) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(rect_ok["isRectified"], true);
    assert_eq!(rect_ok["hasSignature"], true);

    // Replay rectification -> 400
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/v1/checkins/{emp_auto_id}/rectify"))
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "rectifiedDate": valid_rect_date }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    // 6. WebSocket ticket issuance + single-use consumption
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/ws/ticket")
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, ws_res) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ws_res["expiresIn"], 60);
    let ticket = ws_res["ticket"].as_str().unwrap();
    assert_eq!(
        state.ws.validate_and_consume_ticket(ticket).as_deref(),
        Some("rust_2fa")
    );
    assert!(state.ws.validate_and_consume_ticket(ticket).is_none());

    // Clean checkins & restore is_working=false for remaining tests
    sqlx::query("DELETE FROM checkins WHERE user_id IN ($1, $2)")
        .bind(emp_id)
        .bind(admin_id)
        .execute(&state.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE appusers SET is_working = FALSE WHERE id IN ($1, $2)")
        .bind(emp_id)
        .bind(admin_id)
        .execute(&state.pool)
        .await
        .unwrap();
}

async fn run_phase5_tests(state: &AppState, app: &axum::Router) {
    let admin_jwt = signin_bearer(app, "rust_admin", "Password123!").await;
    let (emp_id, emp_jwt) = signin_rust_2fa_cookie(app).await;

    // Provision temporary HR_MANAGER and second EMPLOYEE for cross-user & role checks
    let suffix = &Uuid::new_v4().simple().to_string()[..6];
    let p5_hr_user = format!("p5_hr_{suffix}");
    let p5_other_user = format!("p5_other_{suffix}");
    let code_hr = format!("7{}", &suffix[..3]);
    let code_other = format!("8{}", &suffix[..3]);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/users")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "username": p5_hr_user,
                        "email": format!("{p5_hr_user}@test.local"),
                        "password": "Password123!",
                        "firstName": "HR",
                        "lastName": "Manager",
                        "personalCode": code_hr,
                        "isApproved": true,
                        "authority": { "authority": "HR_MANAGER" },
                        "company": { "id": 1 }
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, hr_created) = read_json(res).await;
    assert_eq!(status, StatusCode::CREATED);
    let hr_id = hr_created["id"].as_i64().unwrap() as i32;

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/users")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "username": p5_other_user,
                        "email": format!("{p5_other_user}@test.local"),
                        "password": "Password123!",
                        "firstName": "Other",
                        "lastName": "Employee",
                        "personalCode": code_other,
                        "isApproved": true,
                        "authority": { "authority": "EMPLOYEE" },
                        "company": { "id": 1 }
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, other_created) = read_json(res).await;
    assert_eq!(status, StatusCode::CREATED);
    let other_id = other_created["id"].as_i64().unwrap() as i32;

    let hr_jwt = signin_bearer(app, &p5_hr_user, "Password123!").await;
    let other_jwt = signin_bearer(app, &p5_other_user, "Password123!").await;

    // Create published formation with 1 complete signed attendance (rust_2fa) + 1 incomplete attendance (other)
    let (ctype, mp_body) = build_formation_multipart(
        &json!({
            "name": "Phase 5 Exports & Certs",
            "description": "Curso certificado PDF/Excel",
            "formationDate": "2026-12-19T09:00:00",
            "location": "BA VILLAFRANCA",
            "trainer": "VICTOR PARDO",
            "publishImmediately": true
        }),
        &[],
    );
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/formations")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .header(header::CONTENT_TYPE, &ctype)
                .body(Body::from(mp_body))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, f5) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    let f5_id = f5["id"].as_i64().unwrap() as i32;

    // Check-in + checkout rust_2fa
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!(
                    "/api/v1/formations/{f5_id}/attendances/{emp_id}/checkin"
                ))
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "withinWorkingHours": true }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/v1/formations/{f5_id}/checkout"))
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "signature": tiny_png_data_url() }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, f5_checked_out) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    let att_id = f5_checked_out["attendances"][0]["id"].as_i64().unwrap() as i32;
    let sig_file = f5_checked_out["attendances"][0]["signature"]
        .as_str()
        .unwrap()
        .to_string();

    // Check-in (only) for other_id -> incomplete attendance (no checkout)
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!(
                    "/api/v1/formations/{f5_id}/attendances/{other_id}/checkin"
                ))
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({ "withinWorkingHours": true }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, f5_both) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    let incomplete_att_id = f5_both["attendances"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["user"]["id"] == other_id)
        .unwrap()["id"]
        .as_i64()
        .unwrap() as i32;

    // 1. Signatures SEC-03 tests
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/signatures/{sig_file}"))
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(
        res.headers().get(header::CONTENT_TYPE).unwrap(),
        "image/png"
    );
    assert_eq!(
        res.headers().get("x-content-type-options").unwrap(),
        "nosniff"
    );
    let sig_bytes = res.into_body().collect().await.unwrap().to_bytes();
    assert!(sig_bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47]));

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/signatures/{sig_file}"))
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/signatures/{sig_file}"))
                .header(header::AUTHORIZATION, format!("Bearer {other_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/signatures/does_not_exist.png")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);

    // 2. Certificates tests
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/certificates/attendance/{att_id}"))
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(
        res.headers().get(header::CONTENT_TYPE).unwrap(),
        "application/pdf"
    );
    let cert_bytes = res.into_body().collect().await.unwrap().to_bytes();
    assert!(cert_bytes.starts_with(b"%PDF-1.4"));

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/certificates/attendance/{att_id}"))
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/certificates/attendance/{att_id}"))
                .header(header::AUTHORIZATION, format!("Bearer {other_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/api/v1/certificates/attendance/{incomplete_att_id}"
                ))
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);

    // 3. Exports: RGPD /me/export, official-sheet, csv/excel/pdf + authz + invalid format
    sqlx::query("INSERT INTO audit_logs (action, username, details, ip_address) VALUES ('LOGIN_SUCCESS', 'rust_2fa', 'Phase 5 test audit', '127.0.0.1')")
        .execute(&state.pool)
        .await
        .unwrap();

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/exports/me/export")
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, me_export) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(me_export["_metadata"]["schemaVersion"], "2.0.0");
    assert_eq!(me_export["userProfile"]["username"], "rust_2fa");
    assert!(
        me_export["formationsHistory"]["totalAttendancesCount"]
            .as_i64()
            .unwrap()
            >= 1
    );
    assert!(
        me_export["formationsHistory"]["attendances"][0]["digitalVerificationHash"]
            .as_str()
            .unwrap()
            .starts_with("SHA256:")
    );
    assert!(!me_export["personalAuditLogs"]
        .as_array()
        .unwrap()
        .is_empty());

    // Official sheet Excel & PDF
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/api/v1/exports/formations/{f5_id}/official-sheet?format=excel"
                ))
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let xlsx_bytes = res.into_body().collect().await.unwrap().to_bytes();
    assert!(xlsx_bytes.starts_with(b"PK\x03\x04"));

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/api/v1/exports/formations/{f5_id}/official-sheet?format=pdf"
                ))
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let pdf_sheet = res.into_body().collect().await.unwrap().to_bytes();
    assert!(pdf_sheet.starts_with(b"%PDF-1.4"));
    let pdf_sheet_ascii = String::from_utf8_lossy(&pdf_sheet);
    assert!(pdf_sheet_ascii.contains("Sumario y Registro de presencias"));
    assert!(pdf_sheet_ascii.contains("FOR 99 HRS 103 \\(es\\)"));
    assert!(pdf_sheet_ascii.contains("Nombre del formando"));

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/exports/formations/{f5_id}/official-sheet"))
                .header(header::AUTHORIZATION, format!("Bearer {other_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    // Tabular exports across formats by HR_MANAGER
    for uri in [
        "/api/v1/exports/checkins/csv",
        "/api/v1/exports/user-formations/csv",
    ] {
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(uri)
                    .header(header::AUTHORIZATION, format!("Bearer {hr_jwt}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let csv_bytes = res.into_body().collect().await.unwrap().to_bytes();
        assert!(csv_bytes.starts_with(&[0xEF, 0xBB, 0xBF]));
    }

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/exports/user/{emp_id}/csv"))
                .header(header::AUTHORIZATION, format!("Bearer {hr_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let dossier_bytes = res.into_body().collect().await.unwrap().to_bytes();
    assert!(String::from_utf8_lossy(&dossier_bytes[3..]).contains("EMPLOYEE DOSSIER SUMMARY"));

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/exports/formations/pdf")
                .header(header::AUTHORIZATION, format!("Bearer {hr_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert!(res
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes()
        .starts_with(b"%PDF-1.4"));

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/exports/users/excel")
                .header(header::AUTHORIZATION, format!("Bearer {hr_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert!(res
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes()
        .starts_with(b"PK\x03\x04"));

    // HR_MANAGER forbidden on /exports/audit/csv, ADMIN allowed; EMPLOYEE forbidden; invalid format -> 400
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/exports/audit/csv")
                .header(header::AUTHORIZATION, format!("Bearer {hr_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/exports/audit/csv")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert!(res
        .into_body()
        .collect()
        .await
        .unwrap()
        .to_bytes()
        .starts_with(&[0xEF, 0xBB, 0xBF]));

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/exports/checkins/csv")
                .header(header::AUTHORIZATION, format!("Bearer {other_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/exports/checkins/xml")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    // Cleanup Phase 5 test fixtures
    sqlx::query("DELETE FROM formation_attendances WHERE formation_id = $1")
        .bind(f5_id)
        .execute(&state.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM formations WHERE id = $1")
        .bind(f5_id)
        .execute(&state.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM audit_logs WHERE details = 'Phase 5 test audit'")
        .execute(&state.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM user_sessions WHERE username IN ($1, $2)")
        .bind(&p5_hr_user)
        .bind(&p5_other_user)
        .execute(&state.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM appusers WHERE id IN ($1, $2)")
        .bind(hr_id)
        .bind(other_id)
        .execute(&state.pool)
        .await
        .unwrap();
    sqlx::query("UPDATE appusers SET is_working = FALSE WHERE id = $1")
        .bind(emp_id)
        .execute(&state.pool)
        .await
        .unwrap();
}

async fn run_phase6_tests(state: &AppState, app: &axum::Router) {
    // Reset audit_logs cleanly to verify unbroken genesis SHA-256 + HMAC chain
    sqlx::query("DELETE FROM audit_logs")
        .execute(&state.pool)
        .await
        .unwrap();

    // Create fresh chained audit records via real login failure + real login success + explicit formula entry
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
                        "password": "WrongPassword99!",
                        "captchaToken": "mocked-test-captcha-token"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    let admin_jwt = signin_bearer(app, "rust_admin", "Password123!").await;
    let (_, emp_jwt) = signin_rust_2fa_cookie(app).await;

    let formula_entry = state
        .audit
        .record(
            &state.pool,
            &state.ws,
            "CUSTOM_ACTION",
            "rust_admin",
            Some("=SUM(A1),\"quote\""),
            Some("10.0.0.1"),
        )
        .await
        .unwrap();

    // 1. EMPLOYEE cannot access /api/v1/audit (403)
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/audit")
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    // 2. Provision HR_MANAGER to verify HR_MANAGER is also forbidden (ADMIN only)
    let suffix = &Uuid::new_v4().simple().to_string()[..6];
    let hr_name = format!("p6_hr_{suffix}");
    let hr_code = format!("6{}", &suffix[..3]);
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/users")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "username": hr_name,
                        "email": format!("{hr_name}@test.local"),
                        "password": "Password123!",
                        "firstName": "HR6",
                        "lastName": "Audit",
                        "personalCode": hr_code,
                        "isApproved": true,
                        "authority": { "authority": "HR_MANAGER" },
                        "company": { "id": 1 }
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let (_, _, hr_dto) = read_json(res).await;
    let hr_id = hr_dto["id"].as_i64().unwrap() as i32;
    let hr_jwt = signin_bearer(app, &hr_name, "Password123!").await;

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/audit/verify-integrity")
                .header(header::AUTHORIZATION, format!("Bearer {hr_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    // 3. ADMIN can query /api/v1/audit list, paged, and filtered
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/audit")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, logs_list) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert!(logs_list.as_array().unwrap().len() >= 3);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/audit?page=0&size=2&action=LOGIN_FAILED&username=rust_admin")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, logs_page) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(logs_page["content"][0]["action"], "LOGIN_FAILED");

    // 4. Verify integrity succeeds on intact chain
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/audit/verify-integrity")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, integrity) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(integrity["valid"], true);
    assert!(integrity["totalLogsVerified"].as_i64().unwrap() >= 3);

    // 5. GDPR_DEL_ anonymized username keeps chain valid
    let login_fail_id: i32 = sqlx::query_scalar(
        "SELECT id FROM audit_logs WHERE action = 'LOGIN_FAILED' ORDER BY id ASC LIMIT 1",
    )
    .fetch_one(&state.pool)
    .await
    .unwrap();
    sqlx::query("UPDATE audit_logs SET username = 'GDPR_DEL_12345678' WHERE id = $1")
        .bind(login_fail_id)
        .execute(&state.pool)
        .await
        .unwrap();

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/audit/verify-integrity")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, gdpr_ok) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(gdpr_ok["valid"], true);

    // 6. Data tampering detected on non-GDPR log -> restore passes again
    let orig_details = formula_entry.details.clone().unwrap();
    sqlx::query("UPDATE audit_logs SET details = 'TAMPERED' WHERE id = $1")
        .bind(formula_entry.id)
        .execute(&state.pool)
        .await
        .unwrap();

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/audit/verify-integrity")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (_, _, tamper_res) = read_json(res).await;
    assert_eq!(tamper_res["valid"], false);
    assert_eq!(tamper_res["tamperedLogId"], formula_entry.id);
    assert!(tamper_res["message"]
        .as_str()
        .unwrap()
        .contains("Tampering detected"));

    sqlx::query("UPDATE audit_logs SET details = $1 WHERE id = $2")
        .bind(&orig_details)
        .bind(formula_entry.id)
        .execute(&state.pool)
        .await
        .unwrap();

    // 7. HMAC tampering detected -> restore passes again
    let orig_hmac = formula_entry.signature_hmac.clone().unwrap();
    sqlx::query("UPDATE audit_logs SET signature_hmac = $1 WHERE id = $2")
        .bind("f".repeat(64))
        .bind(formula_entry.id)
        .execute(&state.pool)
        .await
        .unwrap();

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/audit/verify-integrity")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (_, _, hmac_res) = read_json(res).await;
    assert_eq!(hmac_res["valid"], false);
    assert!(hmac_res["message"]
        .as_str()
        .unwrap()
        .contains("HMAC signature mismatch"));

    sqlx::query("UPDATE audit_logs SET signature_hmac = $1 WHERE id = $2")
        .bind(&orig_hmac)
        .bind(formula_entry.id)
        .execute(&state.pool)
        .await
        .unwrap();

    // 8. CSV export with CWE-1236 formula protection
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/audit/csv")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert!(res
        .headers()
        .get(header::CONTENT_TYPE)
        .unwrap()
        .to_str()
        .unwrap()
        .contains("text/csv"));
    let csv_bytes = res.into_body().collect().await.unwrap().to_bytes();
    let csv_str = String::from_utf8_lossy(&csv_bytes);
    assert!(csv_str.starts_with("ID,Timestamp,Action,Username,Details,IP Address\n"));
    assert!(csv_str.contains("\"'=SUM(A1),\"\"quote\"\"\""));

    // Cleanup temporary user & audit rows
    sqlx::query("DELETE FROM user_sessions WHERE username = $1")
        .bind(&hr_name)
        .execute(&state.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM appusers WHERE id = $1")
        .bind(hr_id)
        .execute(&state.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM audit_logs")
        .execute(&state.pool)
        .await
        .unwrap();
}

async fn run_phase7_tests(state: &AppState, app: &axum::Router) {
    let admin_jwt = signin_bearer(app, "rust_admin", "Password123!").await;
    let (emp_id, emp_jwt) = signin_rust_2fa_cookie(app).await;

    // 1. Push VAPID public key + subscribe + transfer endpoint ownership + unsubscribe
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/push/vapid-key")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, vapid_body) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        vapid_body["publicKey"],
        "BTestVapidPublicKeyForRustUnitAndE2E"
    );

    let sub_endpoint = format!("https://push.test.local/sub/{}", Uuid::new_v4());
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/push/subscribe")
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "endpoint": sub_endpoint,
                        "keys": { "p256dh": "test-p256dh-key", "auth": "test-auth-key" }
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // Same browser endpoint signed in as admin transfers ownership cleanly
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/push/subscribe")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "endpoint": sub_endpoint,
                        "keys": { "p256dh": "test-p256dh-key", "auth": "test-auth-key" }
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let admin_id: i32 = sqlx::query_scalar("SELECT id FROM appusers WHERE username = 'rust_admin'")
        .fetch_one(&state.pool)
        .await
        .unwrap();
    let owner_after: Option<i32> =
        sqlx::query_scalar("SELECT user_id FROM push_subscriptions WHERE endpoint = $1")
            .bind(&sub_endpoint)
            .fetch_one(&state.pool)
            .await
            .unwrap();
    assert_eq!(owner_after, Some(admin_id));

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/push/unsubscribe")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({ "endpoint": sub_endpoint }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let remaining: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM push_subscriptions WHERE endpoint = $1")
            .bind(&sub_endpoint)
            .fetch_one(&state.pool)
            .await
            .unwrap();
    assert_eq!(remaining, 0);

    // 2. Auth captcha-config, signup, approval -> forgot-password -> reset-password
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/auth/captcha-config")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, cap_body) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cap_body["siteKey"], "1x00000000000000000000AA");

    let suffix = &Uuid::new_v4().simple().to_string()[..6];
    let signup_user = format!("p7_u_{suffix}");
    let signup_email = format!("{signup_user}@test.local");
    let signup_code = format!("5{}", &suffix[..3]);

    // Password < 12 chars rejected with 400
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/signup")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "username": signup_user,
                        "email": signup_email,
                        "password": "short",
                        "personalCode": signup_code,
                        "firstName": "Signup",
                        "lastName": "Tester",
                        "captchaToken": "mocked"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    // Valid signup succeeds (isApproved = false)
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/signup")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "username": signup_user,
                        "email": signup_email,
                        "password": "StrongSignup2026!",
                        "personalCode": signup_code,
                        "firstName": "Signup",
                        "lastName": "Tester",
                        "captchaToken": "mocked",
                        "companyId": 1,
                        "locator": "loc-09"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // Pending account cannot sign in (403)
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/signin")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "username": signup_user,
                        "password": "StrongSignup2026!",
                        "captchaToken": "mocked"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    let signup_uid: i32 = sqlx::query_scalar("SELECT id FROM appusers WHERE username = $1")
        .bind(&signup_user)
        .fetch_one(&state.pool)
        .await
        .unwrap();

    // Admin approves -> user signs in -> forgot-password -> reset-password
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri(format!("/api/v1/users/{signup_uid}/approve"))
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let old_jwt = signin_bearer(app, &signup_user, "StrongSignup2026!").await;

    // Anti-enumeration: unknown email still returns 200 OK
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/forgot-password")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "email": "nobody@nonexistent.local",
                        "captchaToken": "mocked"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // Approved user forgot-password inserts token in DB
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/forgot-password")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "email": signup_email,
                        "captchaToken": "mocked"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let reset_token: String =
        sqlx::query_scalar("SELECT token FROM password_reset_tokens WHERE user_id = $1")
            .bind(signup_uid)
            .fetch_one(&state.pool)
            .await
            .unwrap();

    // Mismatched confirmation returns 400
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/reset-password")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "token": reset_token,
                        "newPassword": "ResetStrong2026!",
                        "confirmPassword": "DifferentPassword!"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    // Valid reset succeeds, invalidates old sessions & consumes token
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/reset-password")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "token": reset_token,
                        "newPassword": "ResetStrong2026!",
                        "confirmPassword": "ResetStrong2026!"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // Replaying consumed token returns 400
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/reset-password")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "token": reset_token,
                        "newPassword": "ResetStrong2026!",
                        "confirmPassword": "ResetStrong2026!"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    // Old session invalidated; new password signs in
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/users/me")
                .header(header::AUTHORIZATION, format!("Bearer {old_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    let _new_jwt = signin_bearer(app, &signup_user, "ResetStrong2026!").await;

    // 3. Companies CRUD (EMPLOYEE -> 403; ADMIN -> 201 + Location -> 200 PUT -> 204 DELETE -> 404)
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/companies")
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({ "name": "Blocked" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/companies")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "name": "Planta Sur Rust",
                        "description": "Sede logística",
                        "address": "Polígono Industrial 9",
                        "latitude": 37.4,
                        "longitude": -5.9,
                        "radiusMeters": 120
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, comp_headers, comp_created) = read_json(res).await;
    assert_eq!(status, StatusCode::CREATED);
    let comp_id = comp_created["id"].as_i64().unwrap() as i32;
    assert_eq!(
        comp_headers.get(header::LOCATION).unwrap(),
        &format!("/api/v1/companies/{comp_id}")
    );

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri(format!("/api/v1/companies/{comp_id}"))
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "name": "Planta Sur v2",
                        "description": "Actualizada",
                        "address": "Polígono Industrial 10",
                        "latitude": 37.5,
                        "longitude": -5.8,
                        "radiusMeters": 200
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, comp_updated) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(comp_updated["name"], "Planta Sur v2");

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri(format!("/api/v1/companies/{comp_id}"))
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/companies/{comp_id}"))
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);

    // Cleanup signup user & audit entries
    sqlx::query("DELETE FROM user_sessions WHERE username = $1")
        .bind(&signup_user)
        .execute(&state.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM appusers WHERE id = $1")
        .bind(signup_uid)
        .execute(&state.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM audit_logs")
        .execute(&state.pool)
        .await
        .unwrap();
    let _ = emp_id;
}

async fn run_phase8_tests(state: &AppState, app: &axum::Router) {
    let admin_jwt = signin_bearer(app, "rust_admin", "Password123!").await;
    let (_emp_id, emp_jwt) = signin_rust_2fa_cookie(app).await;

    // 1. Cloud Settings RBAC: EMPLOYEE forbidden on all admin endpoints
    for (method, uri) in [
        (Method::GET, "/api/v1/cloud-settings"),
        (Method::POST, "/api/v1/cloud-settings/backup"),
        (Method::GET, "/api/v1/cloud-settings/oauth/authorize-url"),
        (Method::DELETE, "/api/v1/cloud-settings/disconnect"),
    ] {
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri(uri)
                    .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::FORBIDDEN);
    }

    // 2. ADMIN GET default empty cloud settings
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/cloud-settings")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, initial_cs) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(initial_cs["provider"], "ONEDRIVE");

    // 3. ADMIN POST saves secrets encrypted (v1:...) and returns masked DTO
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/cloud-settings")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "provider": "ONEDRIVE",
                        "oneDriveClientId": "azure-client-123",
                        "oneDriveClientSecret": "super-secret-value-xyz",
                        "oneDriveTenantId": "consumers",
                        "oneDriveRefreshToken": "refresh-token-abc"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, saved_cs) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(saved_cs["oneDriveClientId"], "azure-client-123");
    assert_eq!(saved_cs["oneDriveClientSecret"], "********");
    assert_eq!(saved_cs["oneDriveRefreshToken"], "CONNECTED");

    let db_secret_1: (String, String) = sqlx::query_as(
        "SELECT onedrive_client_secret, onedrive_refresh_token FROM cloud_settings ORDER BY id ASC LIMIT 1",
    )
    .fetch_one(&state.pool)
    .await
    .unwrap();
    assert!(db_secret_1.0.starts_with("v1:"));
    assert!(db_secret_1.1.starts_with("v1:"));
    assert_eq!(
        crypto::decrypt_string(&db_secret_1.0, &state.config.encryption_secret).unwrap(),
        "super-secret-value-xyz"
    );
    assert_eq!(
        crypto::decrypt_string(&db_secret_1.1, &state.config.encryption_secret).unwrap(),
        "refresh-token-abc"
    );

    // 4. Subsequent POST sending masked sentinels preserves existing encrypted values verbatim
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/cloud-settings")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "provider": "ONEDRIVE",
                        "oneDriveClientId": "azure-client-updated",
                        "oneDriveClientSecret": "********",
                        "oneDriveTenantId": "consumers",
                        "oneDriveRefreshToken": "CONNECTED"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, preserved_cs) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(preserved_cs["oneDriveClientId"], "azure-client-updated");
    assert_eq!(preserved_cs["oneDriveClientSecret"], "********");
    assert_eq!(preserved_cs["oneDriveRefreshToken"], "CONNECTED");

    let db_secret_2: (String, String) = sqlx::query_as(
        "SELECT onedrive_client_secret, onedrive_refresh_token FROM cloud_settings ORDER BY id ASC LIMIT 1",
    )
    .fetch_one(&state.pool)
    .await
    .unwrap();
    assert_eq!(db_secret_2, db_secret_1);

    // 5. OAuth authorize-url + SEC-04 single-use state validation on callback
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/cloud-settings/oauth/authorize-url")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .header("Origin", "http://localhost:3000")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, auth_url_json) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    let authorize_url = auth_url_json["url"].as_str().unwrap();
    assert!(authorize_url
        .starts_with("https://login.microsoftonline.com/consumers/oauth2/v2.0/authorize?"));
    let oauth_state = authorize_url.split("state=").nth(1).unwrap().to_string();

    // Invalid state redirects to ?onedrive=invalid_state
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/cloud-settings/oauth/callback?code=abc&state=nonexistent-state")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert!(res.status().is_redirection());
    assert_eq!(
        res.headers().get(header::LOCATION).unwrap(),
        "http://localhost:3000/admin/cloud-settings?onedrive=invalid_state"
    );

    // Valid state is consumed on first callback (empty code avoids external HTTP call -> ?onedrive=error)
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/api/v1/cloud-settings/oauth/callback?code=&state={oauth_state}"
                ))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert!(res.status().is_redirection());
    assert_eq!(
        res.headers().get(header::LOCATION).unwrap(),
        "http://localhost:3000/admin/cloud-settings?onedrive=error"
    );

    // Replay of consumed state redirects to ?onedrive=invalid_state
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/api/v1/cloud-settings/oauth/callback?code=&state={oauth_state}"
                ))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert!(res.status().is_redirection());
    assert_eq!(
        res.headers().get(header::LOCATION).unwrap(),
        "http://localhost:3000/admin/cloud-settings?onedrive=invalid_state"
    );

    // 6. Disconnect clears stored OneDrive fields & subsequent backup returns 400
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri("/api/v1/cloud-settings/disconnect")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/cloud-settings/backup")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    let backup_err =
        String::from_utf8(res.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert_eq!(backup_err, "Error forcing database backup");

    // 7. WebAuthn / Passkeys E2E with real P-256 cryptography
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/webauthn/register/options")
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
                .method(Method::POST)
                .uri("/api/v1/auth/webauthn/register/options")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, reg_opts) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(reg_opts["rp"]["name"], "Distribution Academy");
    let reg_challenge = reg_opts["challenge"].as_str().unwrap().to_string();

    // Generate deterministic P-256 keypair and register credential
    let sk = SigningKey::from_slice(&[0x5au8; 32]).unwrap();
    let vk = sk.verifying_key();
    let spki_der = vk.to_public_key_der().unwrap();
    let spki_b64 = URL_SAFE_NO_PAD.encode(spki_der.as_bytes());
    let cred_id = format!("passkey-cred-{}", Uuid::new_v4());

    let reg_client_data = URL_SAFE_NO_PAD.encode(
        json!({
            "type": "webauthn.create",
            "challenge": reg_challenge,
            "origin": "http://localhost:3000"
        })
        .to_string()
        .as_bytes(),
    );

    let reg_payload = json!({
        "id": cred_id,
        "rawId": cred_id,
        "type": "public-key",
        "nickname": "YubiKey E2E",
        "deviceType": "USB Security Key",
        "response": {
            "clientDataJSON": reg_client_data,
            "publicKey": spki_b64
        }
    });

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/webauthn/register/verify")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(reg_payload.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, created_pk) = read_json(res).await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(created_pk["credentialId"], cred_id);
    assert_eq!(created_pk["nickname"], "YubiKey E2E");
    let pk_db_id = created_pk["id"].as_i64().unwrap() as i32;

    // Replay of registration challenge rejected (400)
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/webauthn/register/verify")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(reg_payload.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    // List credentials for admin
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/auth/webauthn/credentials")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, pk_list) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert!(pk_list
        .as_array()
        .unwrap()
        .iter()
        .any(|p| p["id"] == pk_db_id));

    // Login options for rust_admin returns allowCredentials containing cred_id
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/webauthn/login/options")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({ "username": "rust_admin" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, login_opts) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert!(login_opts["allowCredentials"]
        .as_array()
        .unwrap()
        .iter()
        .any(|c| c["id"] == cred_id));
    let login_challenge = login_opts["challenge"].as_str().unwrap().to_string();

    // Sign real WebAuthn assertion (signCount = 1)
    let login_client_bytes = json!({
        "type": "webauthn.get",
        "challenge": login_challenge,
        "origin": "http://localhost:3000"
    })
    .to_string()
    .into_bytes();

    let mut auth_data = Vec::new();
    auth_data.extend_from_slice(&Sha256::digest(b"localhost"));
    auth_data.push(0x01); // UP bit
    auth_data.extend_from_slice(&1u32.to_be_bytes());

    let mut signed_payload = auth_data.clone();
    signed_payload.extend_from_slice(&Sha256::digest(&login_client_bytes));
    let sig: Signature = sk.sign(&signed_payload);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/webauthn/login/verify")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "id": cred_id,
                        "rawId": cred_id,
                        "type": "public-key",
                        "response": {
                            "clientDataJSON": URL_SAFE_NO_PAD.encode(&login_client_bytes),
                            "authenticatorData": URL_SAFE_NO_PAD.encode(&auth_data),
                            "signature": URL_SAFE_NO_PAD.encode(sig.to_der().as_bytes())
                        }
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, login_headers, login_body) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(login_body["username"], "rust_admin");
    assert_eq!(login_body["hasPasskeys"], true);
    let passkey_jwt =
        extract_jwt_cookie(&login_headers).expect("passkey login must issue HttpOnly jwt cookie");

    // Verify sign_count persisted as 1
    let persisted_count: i64 =
        sqlx::query_scalar("SELECT sign_count FROM user_passkeys WHERE id = $1")
            .bind(pk_db_id)
            .fetch_one(&state.pool)
            .await
            .unwrap();
    assert_eq!(persisted_count, 1);

    // Replay/cloned signCount = 1 rejected on second login attempt
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/webauthn/login/options")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, login_opts_2) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    let login_challenge_2 = login_opts_2["challenge"].as_str().unwrap().to_string();
    let login_client_2 = json!({
        "type": "webauthn.get",
        "challenge": login_challenge_2,
        "origin": "http://localhost:3000"
    })
    .to_string()
    .into_bytes();
    let mut signed_2 = auth_data.clone();
    signed_2.extend_from_slice(&Sha256::digest(&login_client_2));
    let sig_2: Signature = sk.sign(&signed_2);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/webauthn/login/verify")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "id": cred_id,
                        "rawId": cred_id,
                        "type": "public-key",
                        "response": {
                            "clientDataJSON": URL_SAFE_NO_PAD.encode(&login_client_2),
                            "authenticatorData": URL_SAFE_NO_PAD.encode(&auth_data),
                            "signature": URL_SAFE_NO_PAD.encode(sig_2.to_der().as_bytes())
                        }
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    // Another user cannot delete rust_admin's passkey (404)
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri(format!("/api/v1/auth/webauthn/credentials/{pk_db_id}"))
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);

    // rust_admin deletes own passkey via passkey-issued JWT
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri(format!("/api/v1/auth/webauthn/credentials/{pk_db_id}"))
                .header(header::AUTHORIZATION, format!("Bearer {passkey_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // Verify full audit chain integrity across Phase 8 actions
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/audit/verify-integrity")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, integrity) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(integrity["valid"], true);

    // Clean up Phase 8 DB fixtures before Phase 2 tests run
    sqlx::query("DELETE FROM cloud_settings")
        .execute(&state.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM user_passkeys")
        .execute(&state.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM audit_logs")
        .execute(&state.pool)
        .await
        .unwrap();
}

async fn run_phase9_tests(state: &AppState, app: &axum::Router) {
    let admin_jwt = signin_bearer(app, "rust_admin", "Password123!").await;
    let (_emp2fa_id, emp_jwt) = signin_rust_2fa_cookie(app).await;

    // 1. RBAC: EMPLOYEE cannot access any /api/v1/analytics endpoint
    for uri in [
        "/api/v1/analytics",
        "/api/v1/analytics/users",
        "/api/v1/analytics/users/1",
        "/api/v1/analytics/formations",
    ] {
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(uri)
                    .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::FORBIDDEN);
    }

    // 2. GET /api/v1/analytics (default + historical date range + today synthesized + invalid date 400)
    let today = chrono::Utc::now().date_naive();
    let d1 = today - chrono::Duration::days(5);
    let d2 = today - chrono::Duration::days(2);
    sqlx::query("DELETE FROM platform_statistics WHERE date IN ($1, $2)")
        .bind(d1)
        .bind(d2)
        .execute(&state.pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO platform_statistics (date, total_users, total_checkins, active_formations, average_hours_per_employee, formation_attendance_rate) VALUES ($1, 10, 42, 3, 7.5, 85.0), ($2, 12, 55, 4, 8.0, 92.5)",
    )
    .bind(d1)
    .bind(d2)
    .execute(&state.pool)
    .await
    .unwrap();

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/analytics")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, default_stats) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    let default_arr = default_stats.as_array().unwrap();
    assert!(!default_arr.is_empty());
    assert_eq!(default_arr[0]["date"], today.to_string());
    assert_eq!(default_arr[0]["activeFormations"], 4);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/analytics?startDate={d1}&endDate={d2}"))
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, range_stats) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    let range_arr = range_stats.as_array().unwrap();
    assert_eq!(range_arr.len(), 3);
    assert_eq!(range_arr[1]["date"], d1.to_string());
    assert_eq!(range_arr[1]["totalCheckins"], 42);
    assert_eq!(range_arr[2]["date"], d2.to_string());
    assert_eq!(range_arr[2]["totalCheckins"], 55);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/analytics?startDate=not-a-date&endDate=2026-01-01")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    // 3. GET /api/v1/analytics/users, /users/{id}, and /formations
    let emp_auth_id: i32 =
        sqlx::query_scalar("SELECT id FROM authorities WHERE authority = 'EMPLOYEE'")
            .fetch_one(&state.pool)
            .await
            .unwrap();
    let comp_id: i32 = sqlx::query_scalar("SELECT id FROM companies ORDER BY id ASC LIMIT 1")
        .fetch_one(&state.pool)
        .await
        .unwrap();

    let pw_hash = password::hash_password("Password123!").unwrap();
    let p9_user = format!("phase9_emp_{}", Uuid::new_v4().simple());
    let p9_email = format!("{p9_user}@test.local");
    let p9_uid: i32 = sqlx::query_scalar(
        "INSERT INTO appusers (username, email, password, authority, personal_code, first_name, last_name, is_working, is_approved, failed_login_attempts, company_id, locator) VALUES ($1, $2, $3, $4, '9909', 'Carlos', 'Analytics', TRUE, TRUE, 0, $5, 'ALMACEN_SUR') RETURNING id",
    )
    .bind(&p9_user)
    .bind(&p9_email)
    .bind(&pw_hash)
    .bind(emp_auth_id)
    .bind(comp_id)
    .fetch_one(&state.pool)
    .await
    .unwrap();

    let dt_in = chrono::NaiveDate::from_ymd_opt(2026, 6, 1)
        .unwrap()
        .and_hms_opt(8, 0, 0)
        .unwrap();
    let dt_out_orig = chrono::NaiveDate::from_ymd_opt(2026, 6, 1)
        .unwrap()
        .and_hms_opt(12, 0, 0)
        .unwrap();
    let dt_out_rect = chrono::NaiveDate::from_ymd_opt(2026, 6, 1)
        .unwrap()
        .and_hms_opt(12, 30, 0)
        .unwrap();

    sqlx::query(
        "INSERT INTO checkins (user_id, check_in_date, check_in_type, is_auto_checkout, is_rectified) VALUES ($1, $2, 'ENTRADA', FALSE, FALSE)",
    )
    .bind(p9_uid)
    .bind(dt_in)
    .execute(&state.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO checkins (user_id, check_in_date, check_in_type, is_auto_checkout, is_rectified, rectified_checkout_date) VALUES ($1, $2, 'SALIDA', TRUE, TRUE, $3)",
    )
    .bind(p9_uid)
    .bind(dt_out_orig)
    .bind(dt_out_rect)
    .execute(&state.pool)
    .await
    .unwrap();

    let f1_id: i32 = sqlx::query_scalar(
        "INSERT INTO formations (name, description, formation_date, trainer, status, is_closed, created_at, updated_at) VALUES ('Seguridad PRL 9', 'Desc 1', $1, 'Trainer A', 'ACTIVE', FALSE, NOW(), NOW()) RETURNING id",
    )
    .bind(dt_in)
    .fetch_one(&state.pool)
    .await
    .unwrap();
    let f2_id: i32 = sqlx::query_scalar(
        "INSERT INTO formations (name, description, formation_date, trainer, status, is_closed, created_at, updated_at) VALUES ('Calidad ISO 9', 'Desc 2', $1, 'Trainer B', 'ACTIVE', FALSE, NOW(), NOW()) RETURNING id",
    )
    .bind(dt_out_orig)
    .fetch_one(&state.pool)
    .await
    .unwrap();

    let f1_out = chrono::NaiveDate::from_ymd_opt(2026, 6, 1)
        .unwrap()
        .and_hms_opt(9, 30, 0)
        .unwrap();
    sqlx::query(
        "INSERT INTO formation_attendances (formation_id, user_id, check_in_date, check_out_date, signature, within_working_hours) VALUES ($1, $2, $3, $4, 'sig_p9.png', TRUE)",
    )
    .bind(f1_id)
    .bind(p9_uid)
    .bind(dt_in)
    .bind(f1_out)
    .execute(&state.pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO formation_attendances (formation_id, user_id, check_in_date, within_working_hours) VALUES ($1, $2, $3, TRUE)",
    )
    .bind(f2_id)
    .bind(p9_uid)
    .bind(dt_in)
    .execute(&state.pool)
    .await
    .unwrap();

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/api/v1/analytics/users?search={p9_user}&companyId={comp_id}"
                ))
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, users_analytics) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    let ua_arr = users_analytics.as_array().unwrap();
    assert_eq!(ua_arr.len(), 1);
    assert_eq!(ua_arr[0]["userId"], p9_uid);
    assert_eq!(ua_arr[0]["totalCheckins"], 2);
    assert_eq!(ua_arr[0]["totalWorkMinutes"], 270);
    assert_eq!(ua_arr[0]["formationsAssigned"], 2);
    assert_eq!(ua_arr[0]["formationsAttended"], 2);
    assert_eq!(ua_arr[0]["formationsCompleted"], 1);
    assert_eq!(ua_arr[0]["attendancePercentage"], 100.0);
    assert_eq!(ua_arr[0]["totalFormationMinutes"], 90);

    // Verify ADMIN is excluded from /analytics/users
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/analytics/users?search=rust_admin")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, admin_excluded) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert!(admin_excluded.as_array().unwrap().is_empty());

    // Single user detail + 404 check
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/analytics/users/{p9_uid}"))
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, user_detail) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(user_detail["totalWorkMinutes"], 270);
    let details = user_detail["formationDetails"].as_array().unwrap();
    assert_eq!(details.len(), 2);
    assert!(details.iter().any(|d| d["formationId"] == f1_id
        && d["status"] == "COMPLETED"
        && d["durationMinutes"] == 90
        && d["hasSignature"] == true));
    assert!(details.iter().any(|d| d["formationId"] == f2_id
        && d["status"] == "IN_PROGRESS"
        && d["hasSignature"] == false));

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/analytics/users/999999")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);

    // Formation analytics endpoint
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/analytics/formations")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let (status, _, form_analytics) = read_json(res).await;
    assert_eq!(status, StatusCode::OK);
    let f_arr = form_analytics.as_array().unwrap();
    let f1_entry = f_arr.iter().find(|f| f["formationId"] == f1_id).unwrap();
    assert_eq!(f1_entry["totalAttended"], 1);
    assert!(f1_entry["totalExpected"].as_i64().unwrap() >= 1);
    assert!(f1_entry["attendancePercentage"].as_f64().unwrap() <= 100.0);

    // 4. Verify cloud_settings::build_backup_json executes cleanly against PostgreSQL 15
    let backup_str = smartcheckin_api::routes::cloud_settings::build_backup_json(&state.pool)
        .await
        .expect("build_backup_json should query live schema cleanly");
    let backup_val: Value = serde_json::from_str(&backup_str).unwrap();
    assert!(backup_val["companies"].is_array());
    assert!(backup_val["users"].is_array());
    assert!(backup_val["formations"].is_array());
    assert!(backup_val["attendances"].is_array());
    assert!(backup_val["auditLogs"].is_array());
    assert!(backup_val["checkins"].is_array());

    // Cleanup Phase 9 fixtures before Phase 2 tests run
    sqlx::query("DELETE FROM formation_attendances WHERE formation_id IN ($1, $2)")
        .bind(f1_id)
        .bind(f2_id)
        .execute(&state.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM formations WHERE id IN ($1, $2)")
        .bind(f1_id)
        .bind(f2_id)
        .execute(&state.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM checkins WHERE user_id = $1")
        .bind(p9_uid)
        .execute(&state.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM appusers WHERE id = $1")
        .bind(p9_uid)
        .execute(&state.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM platform_statistics WHERE date IN ($1, $2)")
        .bind(d1)
        .bind(d2)
        .execute(&state.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM audit_logs")
        .execute(&state.pool)
        .await
        .unwrap();
}

async fn run_hardening_tests(state: &AppState, app: &axum::Router) {
    // 1. ASVS V14 browser isolation headers & XSRF-TOKEN issuance on safe GET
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
    assert_eq!(res.status(), StatusCode::OK);
    let headers = res.headers();
    assert_eq!(
        headers.get("cross-origin-opener-policy").unwrap(),
        "same-origin-allow-popups"
    );
    assert_eq!(
        headers.get("cross-origin-resource-policy").unwrap(),
        "same-site"
    );
    assert_eq!(headers.get("x-frame-options").unwrap(), "DENY");
    assert_eq!(headers.get("x-content-type-options").unwrap(), "nosniff");
    let xsrf_issued = headers
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .any(|c| c.starts_with("XSRF-TOKEN=") && c.contains("SameSite=Lax"));
    assert!(
        xsrf_issued,
        "safe GET without XSRF-TOKEN must issue XSRF-TOKEN cookie"
    );

    // 2. Double-submit CSRF cookie enforcement on cookie-authenticated mutations
    let admin_jwt = signin_bearer(app, "rust_admin", "Password123!").await;
    let body_put = json!({ "emailNotificationsEnabled": true, "pushNotificationsEnabled": true });

    // Missing X-XSRF-TOKEN rejected with 403
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri("/api/v1/users/me")
                .header(header::COOKIE, format!("jwt={admin_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body_put.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    // Mismatched X-XSRF-TOKEN rejected with 403
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri("/api/v1/users/me")
                .header(
                    header::COOKIE,
                    format!("jwt={admin_jwt}; XSRF-TOKEN=token-one"),
                )
                .header("X-XSRF-TOKEN", "token-two")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body_put.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    // Matching double-submit XSRF-TOKEN succeeds with 200
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri("/api/v1/users/me")
                .header(
                    header::COOKIE,
                    format!("jwt={admin_jwt}; XSRF-TOKEN=valid-csrf-tok"),
                )
                .header("X-XSRF-TOKEN", "valid-csrf-tok")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body_put.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // 3. Live Token Bucket rate limiting (strict tier 10 req/min -> 11th returns 429)
    let mut rl_cfg = test_config(state.config.database_url.clone());
    rl_cfg.rate_limit_enabled = true;
    let rl_state = AppState::new(state.pool.clone(), rl_cfg).unwrap();
    let rl_app = build_router(rl_state);

    for i in 0..10 {
        let res = rl_app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/v1/auth/forgot-password")
                    .header("X-Forwarded-For", "198.51.100.77")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        json!({
                            "email": "nobody-rl@test.local",
                            "captchaToken": "mocked"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_ne!(
            res.status(),
            StatusCode::TOO_MANY_REQUESTS,
            "request {i} should pass strict bucket"
        );
    }

    let blocked = rl_app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/auth/forgot-password")
                .header("X-Forwarded-For", "198.51.100.77")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "email": "nobody-rl@test.local",
                        "captchaToken": "mocked"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(blocked.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(blocked.headers().get(header::RETRY_AFTER).unwrap(), "60");

    // 4. Background RGPD & token maintenance scheduler tick
    let expired_tok = format!("expired.jwt.{}", Uuid::new_v4());
    sqlx::query(
        "INSERT INTO jwt_blacklisted_tokens (token, expires_at) VALUES ($1, NOW() - INTERVAL '1 hour')",
    )
    .bind(&expired_tok)
    .execute(&state.pool)
    .await
    .unwrap();

    let summary = smartcheckin_api::scheduler::run_maintenance_tick(&state.pool)
        .await
        .expect("maintenance tick should succeed");
    assert!(summary.expired_blacklist_tokens >= 1);

    let today_stat_exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM platform_statistics WHERE date = CURRENT_DATE)",
    )
    .fetch_one(&state.pool)
    .await
    .unwrap();
    assert!(today_stat_exists);

    // Cleanup today's synthesized platform_statistics row & audit logs before Phase 2
    sqlx::query("DELETE FROM platform_statistics WHERE date = CURRENT_DATE")
        .execute(&state.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM audit_logs")
        .execute(&state.pool)
        .await
        .unwrap();
}

async fn run_final_parity_tests(state: &AppState, app: &axum::Router) {
    let admin_jwt = signin_bearer(app, "rust_admin", "Password123!").await;

    // Seed an isolated employee for auto-checkout, diploma PDF, dossier PDF, and OpenAPI RBAC checks
    let emp_role_id: i32 =
        sqlx::query_scalar("SELECT id FROM authorities WHERE authority = 'EMPLOYEE'")
            .fetch_one(&state.pool)
            .await
            .unwrap();
    let pw_hash = password::hash_password("Password123!").unwrap();
    let emp_id: i32 = sqlx::query_scalar(
        r"
        INSERT INTO appusers (
            username, password, email, first_name, last_name, personal_code,
            authority, company_id, is_approved, is_working,
            email_notifications_enabled, push_notifications_enabled
        )
        VALUES ('parity_emp', $1, 'parity_emp@test.local', 'Lucia', 'Vega', '9911', $2, 1, TRUE, TRUE, TRUE, TRUE)
        RETURNING id
        ",
    )
    .bind(&pw_hash)
    .bind(emp_role_id)
    .fetch_one(&state.pool)
    .await
    .unwrap();
    let emp_jwt = signin_bearer(app, "parity_emp", "Password123!").await;

    // 1. Auto-checkout scheduler: stale ENTRADA (14h ago) -> provisional SALIDA + is_working = FALSE
    sqlx::query(
        r"
        INSERT INTO checkins (user_id, check_in_date, check_in_type, is_auto_checkout, is_rectified)
        VALUES ($1, NOW() - INTERVAL '14 hours', 'ENTRADA', FALSE, FALSE)
        ",
    )
    .bind(emp_id)
    .execute(&state.pool)
    .await
    .unwrap();

    let targets = smartcheckin_api::scheduler::process_auto_checkouts(&state.pool, 12, 8)
        .await
        .expect("process_auto_checkouts should succeed");
    assert!(targets.iter().any(|t| t.user_id == emp_id));

    let is_working_after: bool =
        sqlx::query_scalar("SELECT is_working FROM appusers WHERE id = $1")
            .bind(emp_id)
            .fetch_one(&state.pool)
            .await
            .unwrap();
    assert!(!is_working_after);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/checkins/pending-rectifications")
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let pending_json: Value =
        serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert!(
        pending_json.as_array().is_some_and(|arr| !arr.is_empty()),
        "pending rectifications should include the provisional SALIDA"
    );

    // 2. Executive Certificate PDF with real embedded PNG signatures
    let tiny_png_b64 = "iVBORw0KGgoAAAANSUhEUgAAAAgAAAAECAYAAACzzX7wAAAAAXNSR0IArs4c6QAAAARnQU1BAACxjwv8YQUAAAAJcEhZcwAADsMAAA7DAcdvqGQAAAAUSURBVBhXY2CgGuAX1/qPjU0QAAB/LgKfX54wzwAAAABJRU5ErkJggg==";
    let sig_data_uri = format!("data:image/png;base64,{tiny_png_b64}");

    let f_id: i32 = sqlx::query_scalar(
        r"
        INSERT INTO formations (name, description, formation_date, location, trainer, trainer_signature, status, is_closed)
        VALUES ('Parity Diploma Course', 'Curso con firmas reales', NOW() - INTERVAL '2 hours', 'BA VILLAFRANCA', 'VICTOR PARDO', $1, 'ACTIVE', FALSE)
        RETURNING id
        ",
    )
    .bind(&sig_data_uri)
    .fetch_one(&state.pool)
    .await
    .unwrap();

    let att_id: i32 = sqlx::query_scalar(
        r"
        INSERT INTO formation_attendances (formation_id, user_id, check_in_date, check_out_date, signature, within_working_hours)
        VALUES ($1, $2, NOW() - INTERVAL '2 hours', NOW() - INTERVAL '1 hour', $3, TRUE)
        RETURNING id
        ",
    )
    .bind(f_id)
    .bind(emp_id)
    .bind(&sig_data_uri)
    .fetch_one(&state.pool)
    .await
    .unwrap();

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/certificates/attendance/{att_id}"))
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let cert_bytes = res.into_body().collect().await.unwrap().to_bytes();
    assert!(cert_bytes.starts_with(b"%PDF-1.4"));
    let cert_ascii = String::from_utf8_lossy(&cert_bytes);
    assert!(cert_ascii.contains("SELLO DIGITAL DE CERTIFICACION"));
    assert!(cert_ascii.contains("/Subtype /Image"));

    // 3. Executive KPI PDF reports (users, audit, single-user dossier)
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/exports/users/pdf")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let users_pdf =
        String::from_utf8_lossy(&res.into_body().collect().await.unwrap().to_bytes()).into_owned();
    assert!(users_pdf.starts_with("%PDF-1.4"));
    assert!(users_pdf.contains("Total Empleados"));
    assert!(users_pdf.contains("Pagina 1 de"));

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/exports/audit/pdf")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let audit_pdf =
        String::from_utf8_lossy(&res.into_body().collect().await.unwrap().to_bytes()).into_owned();
    assert!(audit_pdf.starts_with("%PDF-1.4"));
    assert!(audit_pdf.contains("Sello de Integridad del Documento \\(SHA-256\\)"));
    assert!(audit_pdf.contains("Pagina 1 de"));

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/exports/user/{emp_id}/pdf"))
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let dossier_pdf =
        String::from_utf8_lossy(&res.into_body().collect().await.unwrap().to_bytes()).into_owned();
    assert!(dossier_pdf.starts_with("%PDF-1.4"));
    assert!(dossier_pdf.contains("Cursos Asistidos"));
    assert!(dossier_pdf.contains("Tasa Asistencia"));
    assert!(dossier_pdf.contains("Pagina 1 de 1"));

    // 4. OpenAPI 3.0.3 JSON & Swagger UI (ADMIN only)
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/v3/api-docs")
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/v3/api-docs")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let spec: Value =
        serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(spec["openapi"], "3.0.3");

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/swagger-ui")
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let html =
        String::from_utf8_lossy(&res.into_body().collect().await.unwrap().to_bytes()).into_owned();
    assert!(html.to_ascii_lowercase().contains("<html"));

    // Cleanup fixtures before run_phase2_tests
    sqlx::query("DELETE FROM formation_attendances WHERE formation_id = $1")
        .bind(f_id)
        .execute(&state.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM formations WHERE id = $1")
        .bind(f_id)
        .execute(&state.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM checkins WHERE user_id = $1")
        .bind(emp_id)
        .execute(&state.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM user_sessions WHERE username = 'parity_emp'")
        .execute(&state.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM appusers WHERE id = $1")
        .bind(emp_id)
        .execute(&state.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM audit_logs")
        .execute(&state.pool)
        .await
        .unwrap();
}

async fn run_qr_checkout_regression_tests(state: &AppState, app: &axum::Router) {
    // 1. Verify CSP allows WASM compilation for local zxing_reader.wasm QR decoder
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
    assert_eq!(res.status(), StatusCode::OK);
    let csp = res
        .headers()
        .get("content-security-policy")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    assert!(
        csp.contains("'wasm-unsafe-eval'"),
        "CSP must include 'wasm-unsafe-eval' for QR WASM decoder, got: {csp}"
    );

    let admin_jwt = signin_bearer(app, "rust_admin", "Password123!").await;
    let emp_role_id: i32 =
        sqlx::query_scalar("SELECT id FROM authorities WHERE authority = 'EMPLOYEE'")
            .fetch_one(&state.pool)
            .await
            .unwrap();
    let pw_hash = password::hash_password("Password123!").unwrap();
    let emp_id: i32 = sqlx::query_scalar(
        r"
        INSERT INTO appusers (
            username, password, email, first_name, last_name, personal_code,
            authority, company_id, is_approved, is_working,
            email_notifications_enabled, push_notifications_enabled
        )
        VALUES ('qr_reg_emp', $1, 'qr_reg_emp@test.local', 'Mario', 'Soto', '9922', $2, 1, TRUE, FALSE, TRUE, TRUE)
        RETURNING id
        ",
    )
    .bind(&pw_hash)
    .bind(emp_role_id)
    .fetch_one(&state.pool)
    .await
    .unwrap();
    let emp_jwt = signin_bearer(app, "qr_reg_emp", "Password123!").await;

    let f_a: i32 = sqlx::query_scalar(
        r"
        INSERT INTO formations (name, description, formation_date, location, trainer, status, is_closed)
        VALUES ('QR Regression A', 'Formacion A', NOW(), 'BA VILLAFRANCA', 'VICTOR PARDO', 'PUBLISHED', FALSE)
        RETURNING id
        ",
    )
    .fetch_one(&state.pool)
    .await
    .unwrap();
    let f_b: i32 = sqlx::query_scalar(
        r"
        INSERT INTO formations (name, description, formation_date, location, trainer, status, is_closed)
        VALUES ('QR Regression B', 'Formacion B', NOW(), 'BA VILLAFRANCA', 'VICTOR PARDO', 'PUBLISHED', FALSE)
        RETURNING id
        ",
    )
    .fetch_one(&state.pool)
    .await
    .unwrap();

    // 2. Get real 6-digit TOTP token for formation A
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/api/v1/totp/current?formationId={f_a}&lat=37.3891&lng=-5.9845"
                ))
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let totp_in_json: Value =
        serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let tok_in = totp_in_json["token"].as_str().unwrap().to_string();
    assert_eq!(tok_in.len(), 6);
    assert!(tok_in.bytes().all(|b| b.is_ascii_digit()));

    // 3. Employee checks in with withinWorkingHours = false -> 201 Created
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/checkins/qr-fichaje")
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "token": tok_in,
                        "formationId": f_a,
                        "userLat": 37.3891,
                        "userLng": -5.9845,
                        "withinWorkingHours": false
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);

    let within_hours_db: bool = sqlx::query_scalar(
        "SELECT within_working_hours FROM formation_attendances WHERE formation_id = $1 AND user_id = $2",
    )
    .bind(f_a)
    .bind(emp_id)
    .fetch_one(&state.pool)
    .await
    .unwrap();
    assert!(!within_hours_db);

    // 4. Replay of tok_in by same employee -> 400 Bad Request
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/checkins/qr-fichaje")
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "token": tok_in,
                        "formationId": f_a,
                        "userLat": 37.3891,
                        "userLng": -5.9845,
                        "withinWorkingHours": false
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    // 5. Regenerate token for formation A -> tok_out
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/v1/totp/regenerate?formationId={f_a}"))
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let totp_out_json: Value =
        serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    let tok_out = totp_out_json["token"].as_str().unwrap().to_string();
    assert_eq!(tok_out.len(), 6);

    // 6. Checkout without signature via qr-fichaje -> 202 needsSignature = true
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/checkins/qr-fichaje")
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "token": tok_out,
                        "formationId": f_a,
                        "userLat": 37.3891,
                        "userLng": -5.9845
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::ACCEPTED);
    let needs_sig_json: Value =
        serde_json::from_slice(&res.into_body().collect().await.unwrap().to_bytes()).unwrap();
    assert_eq!(needs_sig_json["needsSignature"], true);

    // 7. Wrong-formation token submitted to /formations/{f_a}/checkout -> 400 with clear message
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/totp/current?formationId={f_b}"))
                .header(header::AUTHORIZATION, format!("Bearer {admin_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let wrong_tok =
        serde_json::from_slice::<Value>(&res.into_body().collect().await.unwrap().to_bytes())
            .unwrap()["token"]
            .as_str()
            .unwrap()
            .to_string();

    let valid_png_b64 = "iVBORw0KGgoAAAANSUhEUgAAAAgAAAAECAYAAACzzX7wAAAAAXNSR0IArs4c6QAAAARnQU1BAACxjwv8YQUAAAAJcEhZcwAADsMAAA7DAcdvqGQAAAAUSURBVBhXY2CgGuAX1/qPjU0QAAB/LgKfX54wzwAAAABJRU5ErkJggg==";
    let sig_data_uri = format!("data:image/png;base64,{valid_png_b64}");

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/v1/formations/{f_a}/checkout"))
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "token": wrong_tok,
                        "signature": sig_data_uri
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    let err_text =
        String::from_utf8_lossy(&res.into_body().collect().await.unwrap().to_bytes()).into_owned();
    assert!(
        err_text.contains("pertenece a otra formación diferente"),
        "Expected wrong-formation error, got: {err_text}"
    );

    // 8. Valid tok_out + PNG signature -> 200 OK and signature downloadable via /api/v1/signatures/{file}
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/v1/formations/{f_a}/checkout"))
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "token": tok_out,
                        "signature": sig_data_uri
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let sig_file: String = sqlx::query_scalar(
        "SELECT signature FROM formation_attendances WHERE formation_id = $1 AND user_id = $2",
    )
    .bind(f_a)
    .bind(emp_id)
    .fetch_one(&state.pool)
    .await
    .unwrap();
    assert!(sig_file.ends_with(".png"));

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/signatures/{sig_file}"))
                .header(header::AUTHORIZATION, format!("Bearer {emp_jwt}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(
        res.headers().get(header::CONTENT_TYPE).unwrap(),
        "image/png"
    );
    let sig_bytes = res.into_body().collect().await.unwrap().to_bytes();
    assert!(sig_bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47]));

    // 9. Cleanup fixtures before run_phase2_tests
    sqlx::query("DELETE FROM formation_attendances WHERE formation_id IN ($1, $2)")
        .bind(f_a)
        .bind(f_b)
        .execute(&state.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM formations WHERE id IN ($1, $2)")
        .bind(f_a)
        .bind(f_b)
        .execute(&state.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM user_sessions WHERE username = 'qr_reg_emp'")
        .execute(&state.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM appusers WHERE id = $1")
        .bind(emp_id)
        .execute(&state.pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM audit_logs")
        .execute(&state.pool)
        .await
        .unwrap();
}

async fn run_hibernate_id_default_tests(state: &AppState) {
    let max_before: i64 =
        sqlx::query_scalar("SELECT COALESCE(MAX(id)::BIGINT, 0) FROM user_sessions")
            .fetch_one(&state.pool)
            .await
            .unwrap();

    // Simulate a Hibernate-managed table whose id column has no PostgreSQL DEFAULT
    sqlx::query("ALTER TABLE user_sessions ALTER COLUMN id DROP DEFAULT")
        .execute(&state.pool)
        .await
        .unwrap();

    let patched = smartcheckin_api::db::ensure_hibernate_id_defaults(&state.pool)
        .await
        .unwrap();
    assert!(
        patched >= 1,
        "Expected user_sessions id default to be patched"
    );

    let inserted_id: i32 = sqlx::query_scalar(
        "INSERT INTO user_sessions (username, token_hash, last_activity_at, is_active) \
         VALUES ('hib_seq_test', 'hib_hash_test', NOW(), TRUE) RETURNING id",
    )
    .fetch_one(&state.pool)
    .await
    .unwrap();
    assert!(
        i64::from(inserted_id) > max_before,
        "Expected inserted id ({inserted_id}) > max_before ({max_before})"
    );

    // Second run must be a fast idempotent no-op
    let patched_again = smartcheckin_api::db::ensure_hibernate_id_defaults(&state.pool)
        .await
        .unwrap();
    assert_eq!(patched_again, 0);

    sqlx::query("DELETE FROM user_sessions WHERE token_hash = 'hib_hash_test'")
        .execute(&state.pool)
        .await
        .unwrap();
}
