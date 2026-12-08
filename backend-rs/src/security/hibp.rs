use sha1::{Digest, Sha1};
use std::time::Duration;

const HIBP_API_URL: &str = "https://api.pwnedpasswords.com/range/";

#[derive(Debug, Clone)]
pub struct HibpService {
    enabled: bool,
    client: reqwest::Client,
}

impl HibpService {
    pub fn new(enabled: bool) -> Self {
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_millis(1500))
            .timeout(Duration::from_millis(1500))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self { enabled, client }
    }

    /// Checks whether a password appears in known breaches using k-anonymity (fail-open).
    pub async fn is_password_pwned(&self, raw_password: &str) -> bool {
        if !self.enabled || raw_password.trim().is_empty() {
            return false;
        }

        let Some((prefix, suffix)) = sha1_prefix_suffix(raw_password) else {
            return false;
        };

        let url = format!("{HIBP_API_URL}{prefix}");
        let resp = self
            .client
            .get(&url)
            .header(
                "User-Agent",
                "SmartCheckin-Enterprise/1.0 (k-anonymity verification)",
            )
            .header("Add-Padding", "true")
            .send()
            .await;

        match resp {
            Ok(r) if r.status().is_success() => match r.text().await {
                Ok(body) => contains_pwned_suffix(&body, &suffix),
                Err(err) => {
                    tracing::warn!(error = %err, "HIBP response read failed gracefully");
                    false
                }
            },
            Ok(r) => {
                tracing::warn!(status = %r.status(), "HIBP API returned non-2xx status");
                false
            }
            Err(err) => {
                tracing::warn!(error = %err, "HIBP check failed gracefully due to network/API error");
                false
            }
        }
    }
}

pub fn sha1_prefix_suffix(raw_password: &str) -> Option<(String, String)> {
    let mut hasher = Sha1::new();
    hasher.update(raw_password.as_bytes());
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(40);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02X}");
    }
    if hex.len() != 40 {
        return None;
    }
    Some((hex[..5].to_string(), hex[5..].to_string()))
}

pub fn contains_pwned_suffix(response_body: &str, suffix: &str) -> bool {
    response_body.lines().any(|line| {
        line.split_once(':')
            .map(|(hash_suffix, _)| hash_suffix.trim().eq_ignore_ascii_case(suffix))
            .unwrap_or(false)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha1_prefix_and_suffix_splitting() {
        // SHA-1("password") = 5BAA61E4C9B93F3F0682250B6CF8331B7EE68FD8
        let (prefix, suffix) = sha1_prefix_suffix("password").unwrap();
        assert_eq!(prefix, "5BAA6");
        assert_eq!(suffix, "1E4C9B93F3F0682250B6CF8331B7EE68FD8");
    }

    #[test]
    fn contains_pwned_suffix_matches_case_insensitively() {
        let body = "003D68EB55068C33ACE09247EE4C639306B:3\r\n1e4c9b93f3f0682250b6cf8331b7ee68fd8:3861493\r\n";
        assert!(contains_pwned_suffix(
            body,
            "1E4C9B93F3F0682250B6CF8331B7EE68FD8"
        ));
        assert!(!contains_pwned_suffix(
            body,
            "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"
        ));
    }

    #[tokio::test]
    async fn disabled_hibp_returns_false() {
        let svc = HibpService::new(false);
        assert!(!svc.is_password_pwned("password").await);
    }
}
