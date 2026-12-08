use serde_json::json;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct MailService {
    client: reqwest::Client,
    brevo_api_key: String,
    mail_from: String,
}

impl MailService {
    pub fn new(brevo_api_key: String, mail_from: String) -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self {
            client,
            brevo_api_key: brevo_api_key.trim().to_string(),
            mail_from: mail_from.trim().to_string(),
        }
    }

    pub fn is_configured(&self) -> bool {
        if self.brevo_api_key.is_empty() || self.mail_from.is_empty() {
            return false;
        }
        !is_placeholder(&self.brevo_api_key) && !is_placeholder(&self.mail_from)
    }

    pub async fn send_password_reset(&self, to_email: &str, first_name: &str, reset_link: &str) {
        if !self.is_configured() {
            tracing::warn!(
                "Correo transaccional Brevo no configurado; se omite envío de recuperación."
            );
            return;
        }

        let payload = json!({
            "sender": { "email": self.mail_from },
            "to": [{ "email": to_email }],
            "subject": "Recuperación de Contraseña - Smart Checkin",
            "textContent": format!(
                "Hola {first_name},\n\nHas solicitado restablecer tu contraseña. Haz clic en el siguiente enlace (válido por 15 minutos):\n\n{reset_link}\n\nSi no has sido tú, ignora este correo."
            )
        });

        match self
            .client
            .post("https://api.brevo.com/v3/smtp/email")
            .header("api-key", &self.brevo_api_key)
            .json(&payload)
            .send()
            .await
        {
            Ok(resp) if resp.status().is_success() => {
                tracing::info!("Correo de recuperación enviado vía Brevo API.");
            }
            Ok(resp) => {
                tracing::warn!(
                    status = %resp.status(),
                    "Brevo API devolvió estado no exitoso al enviar recuperación."
                );
            }
            Err(err) => {
                tracing::error!(error = %err, "Error de red enviando correo mediante Brevo API.");
            }
        }
    }
}

fn is_placeholder(val: &str) -> bool {
    let lower = val.trim().to_ascii_lowercase();
    lower.contains("ejemplo")
        || lower.contains("example.com")
        || lower.contains("placeholder")
        || lower.contains("fake")
        || lower.contains("falsa")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_empty_and_placeholder_mail_config() {
        assert!(!MailService::new(String::new(), String::new()).is_configured());
        assert!(
            !MailService::new("xkeysib-real".into(), "noreply@example.com".into()).is_configured()
        );
        assert!(
            !MailService::new("fake-key".into(), "noreply@smartcheckin.local".into())
                .is_configured()
        );
        assert!(
            MailService::new("xkeysib-123456".into(), "noreply@smartcheckin.local".into())
                .is_configured()
        );
    }
}
