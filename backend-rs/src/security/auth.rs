use axum::{
    extract::FromRequestParts,
    http::{header::AUTHORIZATION, request::Parts},
};
use axum_extra::extract::cookie::CookieJar;

use crate::{error::AppError, AppState};

#[derive(Debug, Clone)]
pub struct AuthUser {
    pub username: String,
    pub roles: Vec<String>,
    pub token: String,
}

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

        let claims = state
            .jwt
            .validate_access_token(&token)
            .map_err(|_| AppError::Unauthorized("Token inválido o expirado".to_string()))?;

        Ok(Self {
            username: claims.sub.clone(),
            roles: claims.roles(),
            token,
        })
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
}
