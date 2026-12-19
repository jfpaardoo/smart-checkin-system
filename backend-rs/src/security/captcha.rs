use serde::Deserialize;

use crate::config::DEFAULT_TEST_CAPTCHA_SECRET;

const VERIFY_URL: &str = "https://challenges.cloudflare.com/turnstile/v0/siteverify";
const TEST_TOKEN: &str = "1x00000000000000000000AA";
const MOCKED_TOKEN: &str = "mocked-test-captcha-token";

#[derive(Debug, Deserialize)]
struct TurnstileResponse {
    success: bool,
}

#[derive(Debug, Clone)]
pub struct CaptchaService {
    secret: String,
    bypass_enabled: bool,
    client: reqwest::Client,
}

impl CaptchaService {
    pub fn new(secret: String, bypass_enabled: bool) -> Self {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            secret,
            bypass_enabled,
            client,
        }
    }

    pub async fn validate(&self, captcha_response: &str) -> bool {
        let trimmed = captcha_response.trim();
        if trimmed.is_empty() {
            return false;
        }

        if self.bypass_enabled
            && (trimmed == TEST_TOKEN
                || trimmed == MOCKED_TOKEN
                || self.secret == DEFAULT_TEST_CAPTCHA_SECRET)
        {
            return true;
        }

        let params = [("secret", self.secret.as_str()), ("response", trimmed)];
        match self.client.post(VERIFY_URL).form(&params).send().await {
            Ok(resp) => match resp.json::<TurnstileResponse>().await {
                Ok(parsed) => parsed.success,
                Err(err) => {
                    tracing::error!(error = %err, "Failed parsing Cloudflare Turnstile response");
                    false
                }
            },
            Err(err) => {
                tracing::error!(error = %err, "Cloudflare Turnstile verification request failed");
                false
            }
        }
    }
}
