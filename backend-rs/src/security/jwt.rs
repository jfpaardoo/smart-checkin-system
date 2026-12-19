use chrono::Utc;
use jsonwebtoken::{decode, encode, Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Mutex;
use uuid::Uuid;

pub const CLAIM_PURPOSE_MFA_PENDING: &str = "mfa_pending";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JwtClaims {
    pub sub: String,
    pub iat: i64,
    pub exp: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authorities: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub purpose: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jti: Option<String>,
}

impl JwtClaims {
    pub fn roles(&self) -> Vec<String> {
        match &self.authorities {
            Some(Value::Array(items)) => items
                .iter()
                .filter_map(|v| v.as_str().map(ToString::to_string))
                .collect(),
            Some(Value::String(single)) => vec![single.clone()],
            _ => Vec::new(),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum JwtError {
    #[error("JWT secret must be at least 32 bytes")]
    SecretTooShort,
    #[error("Invalid or expired JWT token")]
    InvalidToken,
    #[error("MFA challenge token cannot be used as standard access token")]
    MfaTokenNotAllowed,
    #[error("MFA challenge token has already been consumed")]
    MfaTokenReplayed,
    #[error("Failed to sign JWT token")]
    SigningError,
}

#[derive(Debug)]
pub struct JwtService {
    secret: Vec<u8>,
    algorithm: Algorithm,
    expiration_ms: i64,
    consumed_mfa_tokens: Mutex<HashMap<String, i64>>,
}

impl JwtService {
    pub fn new(secret: &str, expiration_ms: i64) -> Result<Self, JwtError> {
        let bytes = secret.as_bytes();
        let algorithm = select_hmac_algorithm(bytes)?;
        Ok(Self {
            secret: bytes.to_vec(),
            algorithm,
            expiration_ms,
            consumed_mfa_tokens: Mutex::new(HashMap::new()),
        })
    }

    pub fn algorithm(&self) -> Algorithm {
        self.algorithm
    }

    pub fn generate_access_token(
        &self,
        username: &str,
        roles: &[String],
    ) -> Result<String, JwtError> {
        let now = Utc::now().timestamp();
        let exp = now + (self.expiration_ms / 1000).max(1);
        let authorities = if roles.len() == 1 {
            Value::Array(vec![Value::String(roles[0].clone())])
        } else {
            Value::Array(roles.iter().cloned().map(Value::String).collect())
        };
        let claims = JwtClaims {
            sub: username.to_string(),
            iat: now,
            exp,
            authorities: Some(authorities),
            purpose: None,
            jti: None,
        };
        encode(
            &Header::new(self.algorithm),
            &claims,
            &EncodingKey::from_secret(&self.secret),
        )
        .map_err(|_| JwtError::SigningError)
    }

    pub fn generate_mfa_challenge_token(&self, username: &str) -> Result<String, JwtError> {
        let now = Utc::now().timestamp();
        let exp = now + 300;
        let claims = JwtClaims {
            sub: username.to_string(),
            iat: now,
            exp,
            authorities: None,
            purpose: Some(CLAIM_PURPOSE_MFA_PENDING.to_string()),
            jti: Some(Uuid::new_v4().to_string()),
        };
        encode(
            &Header::new(self.algorithm),
            &claims,
            &EncodingKey::from_secret(&self.secret),
        )
        .map_err(|_| JwtError::SigningError)
    }

    pub fn validate_access_token(&self, token: &str) -> Result<JwtClaims, JwtError> {
        let claims = self.decode_claims(token)?;
        if claims.purpose.as_deref() == Some(CLAIM_PURPOSE_MFA_PENDING) {
            return Err(JwtError::MfaTokenNotAllowed);
        }
        Ok(claims)
    }

    pub fn validate_mfa_challenge_token(&self, token: &str) -> Result<JwtClaims, JwtError> {
        let claims = self.decode_claims(token)?;
        if claims.purpose.as_deref() != Some(CLAIM_PURPOSE_MFA_PENDING) {
            return Err(JwtError::InvalidToken);
        }

        let now = Utc::now().timestamp();
        let key = claims.jti.clone().unwrap_or_else(|| token.to_string());
        let mut guard = self
            .consumed_mfa_tokens
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        guard.retain(|_, exp| *exp > now);
        if guard.contains_key(&key) {
            return Err(JwtError::MfaTokenReplayed);
        }
        Ok(claims)
    }

    pub fn consume_mfa_challenge_token(&self, token: &str) -> Result<JwtClaims, JwtError> {
        let claims = self.decode_claims(token)?;
        if claims.purpose.as_deref() != Some(CLAIM_PURPOSE_MFA_PENDING) {
            return Err(JwtError::InvalidToken);
        }

        let now = Utc::now().timestamp();
        let key = claims.jti.clone().unwrap_or_else(|| token.to_string());
        let mut guard = self
            .consumed_mfa_tokens
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        guard.retain(|_, exp| *exp > now);
        if guard.contains_key(&key) {
            return Err(JwtError::MfaTokenReplayed);
        }
        guard.insert(key, claims.exp);
        Ok(claims)
    }

    pub fn decode_unvalidated_exp(&self, token: &str) -> Option<i64> {
        let mut validation = Validation::new(self.algorithm);
        validation.validate_exp = false;
        decode::<JwtClaims>(token, &DecodingKey::from_secret(&self.secret), &validation)
            .ok()
            .map(|data| data.claims.exp)
    }

    fn decode_claims(&self, token: &str) -> Result<JwtClaims, JwtError> {
        let mut validation = Validation::new(self.algorithm);
        validation.validate_exp = true;
        validation.leeway = 0;
        decode::<JwtClaims>(token, &DecodingKey::from_secret(&self.secret), &validation)
            .map(|data| data.claims)
            .map_err(|_| JwtError::InvalidToken)
    }
}

/// Mirrors jjwt `Keys.hmacShaKeyFor` + `.signWith(SecretKey)` algorithm selection by key length.
pub fn select_hmac_algorithm(secret_bytes: &[u8]) -> Result<Algorithm, JwtError> {
    if secret_bytes.len() < 32 {
        return Err(JwtError::SecretTooShort);
    }
    if secret_bytes.len() < 48 {
        Ok(Algorithm::HS256)
    } else if secret_bytes.len() < 64 {
        Ok(Algorithm::HS384)
    } else {
        Ok(Algorithm::HS512)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn algorithm_selection_matches_jjwt() {
        assert_eq!(
            select_hmac_algorithm(&[b'a'; 31]).unwrap_err().to_string(),
            "JWT secret must be at least 32 bytes"
        );
        assert_eq!(
            select_hmac_algorithm(&[b'a'; 32]).unwrap(),
            Algorithm::HS256
        );
        assert_eq!(
            select_hmac_algorithm(&[b'a'; 47]).unwrap(),
            Algorithm::HS256
        );
        assert_eq!(
            select_hmac_algorithm(&[b'a'; 48]).unwrap(),
            Algorithm::HS384
        );
        assert_eq!(
            select_hmac_algorithm(&[b'a'; 63]).unwrap(),
            Algorithm::HS384
        );
        assert_eq!(
            select_hmac_algorithm(&[b'a'; 64]).unwrap(),
            Algorithm::HS512
        );
    }

    #[test]
    fn access_token_round_trip_and_mfa_isolation() {
        let svc = JwtService::new("unSecretoFalsoParaTestMuyLargo123456789", 86_400_000).unwrap();
        let token = svc
            .generate_access_token("alice", &["EMPLOYEE".to_string()])
            .unwrap();
        let claims = svc.validate_access_token(&token).unwrap();
        assert_eq!(claims.sub, "alice");
        assert_eq!(claims.roles(), vec!["EMPLOYEE".to_string()]);

        let mfa = svc.generate_mfa_challenge_token("alice").unwrap();
        assert!(matches!(
            svc.validate_access_token(&mfa),
            Err(JwtError::MfaTokenNotAllowed)
        ));
        let consumed = svc.consume_mfa_challenge_token(&mfa).unwrap();
        assert_eq!(consumed.sub, "alice");
        assert!(matches!(
            svc.consume_mfa_challenge_token(&mfa),
            Err(JwtError::MfaTokenReplayed)
        ));
    }

    #[test]
    fn verifies_java_hmac_jwt_vector() {
        let svc = JwtService::new("unSecretoFalsoParaTestMuyLargo123456789", 86_400_000).unwrap();
        let header = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9";
        let payload = "eyJzdWIiOiJhZG1pbjEiLCJhdXRob3JpdGllcyI6WyJBRE1JTiJdLCJpYXQiOjE3MDAwMDAwMDAsImV4cCI6NDEwMjQ0NDgwMH0";
        let sig = "QZolnOo8wgTuirc_r-IsBQDELpIHqjV-tBOX3h-xv8s";
        let java_jwt = [header, payload, sig].join(".");
        let claims = svc.validate_access_token(&java_jwt).unwrap();
        assert_eq!(claims.sub, "admin1");
        assert_eq!(claims.roles(), vec!["ADMIN".to_string()]);
    }
}
