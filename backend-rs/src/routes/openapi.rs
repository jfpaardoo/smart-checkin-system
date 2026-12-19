use axum::{
    http::{header, StatusCode},
    response::{Html, IntoResponse, Response},
    routing::get,
    Router,
};

use crate::{error::AppError, security::auth::AuthUser, AppState};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/v3/api-docs", get(api_docs))
        .route("/swagger-ui", get(swagger_ui))
        .route("/swagger-ui/", get(swagger_ui))
        .route("/swagger-ui/index.html", get(swagger_ui))
}

const OPENAPI_SPEC_JSON: &str = r#"{
  "openapi": "3.0.3",
  "info": {
    "title": "Distribution Academy — Smart Check-in System API",
    "version": "2.0.0",
    "description": "Backend Rust (Axum 0.8 + SQLx 0.8 + Tokio 1) con paridad completa respecto a Spring Boot 3.5."
  },
  "servers": [{ "url": "/" }],
  "components": {
    "securitySchemes": {
      "bearerAuth": { "type": "http", "scheme": "bearer", "bearerFormat": "JWT" },
      "cookieAuth": { "type": "apiKey", "in": "cookie", "name": "jwt" }
    }
  },
  "paths": {
    "/actuator/health": { "get": { "tags": ["Actuator"], "summary": "Estado de salud PostgreSQL" } },
    "/api/v1/auth/signin": { "post": { "tags": ["Auth"], "summary": "Inicio de sesión (Turnstile + BCrypt + MFA/Passkey)" } },
    "/api/v1/auth/signup": { "post": { "tags": ["Auth"], "summary": "Registro de usuario pendiente de aprobación" } },
    "/api/v1/auth/logout": { "post": { "tags": ["Auth"], "summary": "Cierre de sesión y revocación JWT" } },
    "/api/v1/auth/verify-2fa": { "post": { "tags": ["Auth"], "summary": "Verificación TOTP o código de respaldo" } },
    "/api/v1/auth/validate": { "get": { "tags": ["Auth"], "summary": "Valida token de sesión activo" } },
    "/api/v1/auth/captcha-config": { "get": { "tags": ["Auth"], "summary": "Clave pública Turnstile" } },
    "/api/v1/auth/forgot-password": { "post": { "tags": ["Auth"], "summary": "Solicita enlace de recuperación (Brevo)" } },
    "/api/v1/auth/reset-password": { "post": { "tags": ["Auth"], "summary": "Restablece contraseña con token único" } },
    "/api/v1/auth/webauthn/register/options": { "post": { "tags": ["WebAuthn"], "summary": "Opciones de registro Passkey FIDO2" } },
    "/api/v1/auth/webauthn/register/verify": { "post": { "tags": ["WebAuthn"], "summary": "Verifica y guarda Passkey P-256" } },
    "/api/v1/auth/webauthn/login/options": { "post": { "tags": ["WebAuthn"], "summary": "Opciones de autenticación Passkey" } },
    "/api/v1/auth/webauthn/login/verify": { "post": { "tags": ["WebAuthn"], "summary": "Verifica aserción ECDSA P-256 y emite JWT" } },
    "/api/v1/auth/webauthn/credentials": { "get": { "tags": ["WebAuthn"], "summary": "Lista Passkeys del usuario" } },
    "/api/v1/auth/webauthn/credentials/{id}": { "delete": { "tags": ["WebAuthn"], "summary": "Elimina Passkey propia" } },
    "/api/v1/companies": { "get": { "tags": ["Companies"], "summary": "Lista empresas" }, "post": { "tags": ["Companies"], "summary": "Crea empresa (ADMIN)" } },
    "/api/v1/companies/{id}": { "get": { "tags": ["Companies"], "summary": "Detalle empresa" }, "put": { "tags": ["Companies"], "summary": "Actualiza empresa" }, "delete": { "tags": ["Companies"], "summary": "Elimina empresa" } },
    "/api/v1/users/me": { "get": { "tags": ["Users"], "summary": "Perfil actual" }, "put": { "tags": ["Users"], "summary": "Actualiza preferencias" }, "delete": { "tags": ["Users"], "summary": "Anonimización RGPD GDPR_DEL_" } },
    "/api/v1/users/me/sessions": { "get": { "tags": ["Sessions"], "summary": "Lista sesiones activas" } },
    "/api/v1/users/me/formations": { "get": { "tags": ["Users"], "summary": "Formaciones del usuario" } },
    "/api/v1/users": { "get": { "tags": ["Users"], "summary": "Lista paginada usuarios" }, "post": { "tags": ["Users"], "summary": "Crea usuario (ADMIN)" } },
    "/api/v1/formations": { "get": { "tags": ["Formations"], "summary": "Lista formaciones" }, "post": { "tags": ["Formations"], "summary": "Crea formación multipart" } },
    "/api/v1/checkins/qr-fichaje": { "post": { "tags": ["Checkins"], "summary": "Fichaje QR efímero + geofencing" } },
    "/api/v1/checkins/offline-batch": { "post": { "tags": ["Checkins"], "summary": "Sincronización atómica offline" } },
    "/api/v1/checkins/pending-rectifications": { "get": { "tags": ["Checkins"], "summary": "Salidas automáticas pendientes de rectificar" } },
    "/api/v1/totp/current": { "get": { "tags": ["TOTP"], "summary": "Token QR actual" } },
    "/api/v1/ws/ticket": { "post": { "tags": ["WebSocket"], "summary": "Emite ticket único STOMP 1.2" } },
    "/api/v1/signatures/{fileName}": { "get": { "tags": ["Signatures"], "summary": "Descarga firma con control SEC-03" } },
    "/api/v1/certificates/attendance/{attendanceId}": { "get": { "tags": ["Certificates"], "summary": "Diploma PDF ejecutivo con firmas y sello" } },
    "/api/v1/exports/formations/{id}/official-sheet": { "get": { "tags": ["Exports"], "summary": "Hoja oficial FOR 99 HRS 103 (es) PDF/XLSX" } },
    "/api/v1/exports/user-formations/{format}": { "get": { "tags": ["Exports"], "summary": "Exportación matricial CSV/XLSX/PDF" } },
    "/api/v1/exports/user/{userId}/{format}": { "get": { "tags": ["Exports"], "summary": "Expediente formativo individual" } },
    "/api/v1/exports/users/{format}": { "get": { "tags": ["Exports"], "summary": "Exportación de usuarios con KPIs" } },
    "/api/v1/exports/checkins/{format}": { "get": { "tags": ["Exports"], "summary": "Exportación de fichajes con KPIs" } },
    "/api/v1/exports/formations/{format}": { "get": { "tags": ["Exports"], "summary": "Exportación de formaciones con KPIs" } },
    "/api/v1/exports/audit/{format}": { "get": { "tags": ["Exports"], "summary": "Exportación de auditoría con sello SHA-256" } },
    "/api/v1/exports/me/export": { "get": { "tags": ["Exports"], "summary": "Portabilidad RGPD JSON (Art. 20)" } },
    "/api/v1/audit": { "get": { "tags": ["Audit"], "summary": "Logs de auditoría paginados" } },
    "/api/v1/audit/verify-integrity": { "get": { "tags": ["Audit"], "summary": "Verificación cadena SHA-256 + HMAC" } },
    "/api/v1/audit/csv": { "get": { "tags": ["Audit"], "summary": "Descarga CSV saneado CWE-1236" } },
    "/api/v1/push/vapid-key": { "get": { "tags": ["Push"], "summary": "Clave pública VAPID" } },
    "/api/v1/push/subscribe": { "post": { "tags": ["Push"], "summary": "Registra suscripción Web Push" } },
    "/api/v1/push/unsubscribe": { "post": { "tags": ["Push"], "summary": "Elimina suscripción Web Push" } },
    "/api/v1/cloud-settings": { "get": { "tags": ["Cloud"], "summary": "Configuración OneDrive enmascarada" }, "post": { "tags": ["Cloud"], "summary": "Guarda configuración cifrada AES-GCM" } },
    "/api/v1/cloud-settings/backup": { "post": { "tags": ["Cloud"], "summary": "Genera backup ZIP y sube a OneDrive" } },
    "/api/v1/cloud-settings/oauth/authorize-url": { "get": { "tags": ["Cloud"], "summary": "URL OAuth2 Microsoft con state SEC-04" } },
    "/api/v1/cloud-settings/oauth/callback": { "get": { "tags": ["Cloud"], "summary": "Callback OAuth2 Microsoft" } },
    "/api/v1/cloud-settings/disconnect": { "delete": { "tags": ["Cloud"], "summary": "Desconecta OneDrive" } },
    "/api/v1/analytics": { "get": { "tags": ["Analytics"], "summary": "Histórico diario de métricas" } },
    "/api/v1/analytics/users": { "get": { "tags": ["Analytics"], "summary": "Métricas batch de empleados" } },
    "/api/v1/analytics/users/{userId}": { "get": { "tags": ["Analytics"], "summary": "Detalle analítico de empleado" } },
    "/api/v1/analytics/formations": { "get": { "tags": ["Analytics"], "summary": "Tasas de asistencia por formación" } }
  }
}"#;

async fn api_docs(user: AuthUser) -> Result<Response, AppError> {
    user.require_role("ADMIN")?;
    Ok((
        StatusCode::OK,
        [(header::CONTENT_TYPE, "application/json")],
        OPENAPI_SPEC_JSON,
    )
        .into_response())
}

async fn swagger_ui(user: AuthUser) -> Result<Html<&'static str>, AppError> {
    user.require_role("ADMIN")?;
    Ok(Html(
        r#"<!DOCTYPE html>
<html lang="es">
<head>
  <meta charset="UTF-8" />
  <title>Distribution Academy API — Swagger UI</title>
  <link rel="stylesheet" href="https://unpkg.com/swagger-ui-dist@5/swagger-ui.css" />
</head>
<body>
  <div id="swagger-ui"></div>
  <script src="https://unpkg.com/swagger-ui-dist@5/swagger-ui-bundle.js"></script>
  <script>
    window.ui = SwaggerUIBundle({ url: '/v3/api-docs', dom_id: '#swagger-ui' });
  </script>
</body>
</html>"#,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn openapi_spec_is_valid_json() {
        let parsed: serde_json::Value = serde_json::from_str(OPENAPI_SPEC_JSON).unwrap();
        assert_eq!(parsed["openapi"], "3.0.3");
        assert!(parsed["paths"].as_object().unwrap().len() >= 40);
    }
}
