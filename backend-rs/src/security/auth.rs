use axum::{
    extract::FromRequestParts,
    http::{header::AUTHORIZATION, request::Parts},
};
use axum_extra::extract::cookie::CookieJar;
use sha2::{Digest, Sha256};
use sqlx::PgPool;

use crate::{error::AppError, AppState};

#[derive(Debug, Clone)]
pub struct AuthUser {
    pub username: String,
    pub roles: Vec<String>,
    pub token: String,
}

#[derive(Debug, Clone)]
pub struct OptionalAuthUser(pub Option<AuthUser>);

impl AuthUser {
    /// Mirrors `SecurityConfiguration.roleHierarchy()`: ADMIN > HR_MANAGER > EMPLOYEE.
    pub fn has_role(&self, required: &str) -> bool {
        self.roles.iter().any(|role| match required {
            "ADMIN" => role == "ADMIN",
            "HR_MANAGER" => role == "ADMIN" || role == "HR_MANAGER",
            "EMPLOYEE" => role == "ADMIN" || role == "HR_MANAGER" || role == "EMPLOYEE",
            other => role == other,
        })
    }

    pub fn require_role(&self, required: &str) -> Result<(), AppError> {
        if self.has_role(required) {
            Ok(())
        } else {
            Err(AppError::Forbidden("Acceso denegado".to_string()))
        }
    }
}

/// SHA-256 hex digest matching `HashUtils.generateHash(token)` used by `UserSessionService`.
pub fn hash_token_sha256(token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(token.as_bytes());
    let bytes = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

pub fn extract_token_from_parts(parts: &Parts, jar: &CookieJar) -> Option<String> {
    if let Some(cookie) = jar.get("jwt") {
        let val = cookie.value().trim();
        if !val.is_empty() {
            return Some(val.to_string());
        }
    }
    if let Some(auth_val) = parts
        .headers
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
    {
        if let Some(bearer) = auth_val.strip_prefix("Bearer ") {
            let trimmed = bearer.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

pub async fn authenticate_token(state: &AppState, token: &str) -> Result<AuthUser, AppError> {
    let claims = state
        .jwt
        .validate_access_token(token)
        .map_err(|_| AppError::Unauthorized("Token inválido o expirado".to_string()))?;

    let is_blacklisted = sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM jwt_blacklisted_tokens WHERE token = $1)",
    )
    .bind(token)
    .fetch_one(&state.pool)
    .await?;

    if is_blacklisted {
        return Err(AppError::Unauthorized(
            "Sesión invalidada (token revocado)".to_string(),
        ));
    }

    let token_hash = hash_token_sha256(token);
    let session_active: Option<bool> = sqlx::query_scalar(
        "SELECT is_active FROM user_sessions WHERE token_hash = $1 ORDER BY last_activity_at DESC NULLS LAST LIMIT 1",
    )
    .bind(&token_hash)
    .fetch_optional(&state.pool)
    .await?;

    // Matches `UserSessionService.isSessionActive`: missing record defaults to true, explicit false rejects.
    if session_active == Some(false) {
        return Err(AppError::Unauthorized(
            "Sesión revocada o inactiva".to_string(),
        ));
    }

    let roles = load_user_roles(&state.pool, &claims.sub).await?;
    let effective_roles = if roles.is_empty() {
        claims.roles()
    } else {
        roles
    };

    Ok(AuthUser {
        username: claims.sub,
        roles: effective_roles,
        token: token.to_string(),
    })
}

async fn load_user_roles(pool: &PgPool, username: &str) -> Result<Vec<String>, sqlx::Error> {
    let authority: Option<String> = sqlx::query_scalar(
        "SELECT a.authority FROM appusers u JOIN authorities a ON u.authority = a.id WHERE u.username = $1",
    )
    .bind(username)
    .fetch_optional(pool)
    .await?;

    Ok(authority.into_iter().collect())
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let jar = CookieJar::from_request_parts(parts, state)
            .await
            .map_err(|_| AppError::Unauthorized("No autenticado".to_string()))?;

        let token = extract_token_from_parts(parts, &jar)
            .ok_or_else(|| AppError::Unauthorized("Token ausente".to_string()))?;

        authenticate_token(state, &token).await
    }
}

impl FromRequestParts<AppState> for OptionalAuthUser {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let Ok(jar) = CookieJar::from_request_parts(parts, state).await;
        let Some(token) = extract_token_from_parts(parts, &jar) else {
            return Ok(Self(None));
        };
        match authenticate_token(state, &token).await {
            Ok(user) => Ok(Self(Some(user))),
            Err(_) => Ok(Self(None)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn role_hierarchy_matches_spring() {
        let admin = AuthUser {
            username: "a".into(),
            roles: vec!["ADMIN".into()],
            token: String::new(),
        };
        assert!(admin.has_role("ADMIN"));
        assert!(admin.has_role("HR_MANAGER"));
        assert!(admin.has_role("EMPLOYEE"));

        let hr = AuthUser {
            username: "h".into(),
            roles: vec!["HR_MANAGER".into()],
            token: String::new(),
        };
        assert!(!hr.has_role("ADMIN"));
        assert!(hr.has_role("HR_MANAGER"));
        assert!(hr.has_role("EMPLOYEE"));

        let emp = AuthUser {
            username: "e".into(),
            roles: vec!["EMPLOYEE".into()],
            token: String::new(),
        };
        assert!(!emp.has_role("ADMIN"));
        assert!(!emp.has_role("HR_MANAGER"));
        assert!(emp.has_role("EMPLOYEE"));
    }

    #[test]
    fn token_sha256_hex_is_64_lowercase_chars() {
        let digest = hash_token_sha256("hello-jwt");
        assert_eq!(digest.len(), 64);
        assert!(digest
            .chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
    }
}
