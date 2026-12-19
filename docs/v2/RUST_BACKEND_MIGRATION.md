# Migración del Backend a Rust (Axum + SQLx + Tokio) — Rama `feat/v2.0.0` (Fases 1–9: Paridad Completa de API)

Este documento describe la arquitectura, el alcance implementado en las **Fases 1–9** (**100 % de paridad** de los 17 `*Controller.java` + Actuator + STOMP WebSocket) y la lista de comprobación previa al corte en producción desde Spring Boot 3.5 / Java 21 hacia **Rust (Axum 0.8 + SQLx 0.8 + Tokio 1)** en [backend-rs/](../../backend-rs/).

---

## 1. Arquitectura *Strangler Fig* y Propiedad del Esquema

- **Convivencia segura sin romper producción:** el backend Java en `src/main/java` permanece intacto y sigue siendo el servicio principal de producción. El nuevo binario Rust (`smartcheckin-api`, puerto por defecto `8081`) convive bajo el perfil opcional `profiles: ["rust"]` en [docker-compose.yml](../../docker-compose.yml).
- **Base de datos compartida y migraciones Flyway:** PostgreSQL es compartido entre ambos backends. La propiedad exclusiva de los scripts DDL (`V1`–`V18` en [src/main/resources/db/migration](../../src/main/resources/db/migration)) continúa en Spring Boot / Flyway para evitar divergencias de esquema.
- **Compatibilidad criptográfica y de sesión *wire-compatible*:**
  - **JWT (`security/jwt.rs`):** misma selección de algoritmo HMAC que `jjwt` (`Keys.hmacShaKeyFor` + `.signWith(key)`): `HS256` (<48 bytes), `HS384` (48–63 bytes) o `HS512` (≥64 bytes), sujeto (`sub`), `authorities` y tokens de desafío `purpose="mfa_pending"` de un solo uso con bloqueo anti-replay por `jti`.
  - **Cifrado en reposo (`security/crypto.rs`):** algoritmo compatible byte a byte con `StringCryptoConverter.java` (`v1:<base64(iv_12B)>:<base64(ciphertext||tag_16B)>` usando AES-256-GCM con clave `SHA-256(ENCRYPTION_SECRET)`, además de lectura legacy `v0` AES-128-GCM).
  - **Contraseñas (`security/password.rs`):** verificación BCrypt (`$2a$` / `$2b$`) idéntica a `BCryptPasswordEncoder`.
  - **Captcha Turnstile (`security/captcha.rs`):** réplica estricta de `CaptchaService.java` (obligatorio en `signin`; verificación contra Cloudflare Turnstile `siteverify`; bypass de pruebas prohibido si el perfil es `prod`/`production`).
  - **Sesiones y Revocación (`security/auth.rs`):** extracción cookie `jwt` → cabecera `Authorization: Bearer`, comprobación en `jwt_blacklisted_tokens` y `user_sessions` (hash SHA-256 hexadecimal compatible con `HashUtils`), y jerarquía `ADMIN > HR_MANAGER > EMPLOYEE`.
- **SQL en tiempo de ejecución:** se utiliza `sqlx::query_as` / `sqlx::query_scalar` (sin macros `query!` de compilación) para compilar sin requerir base de datos en tiempo de build.

---

## 2. Mediciones reales: Rust vs Java (Docker)

Mediciones tomadas en el entorno local tras ejecutar `docker compose --profile rust up -d --build`:

| Métrica | Java (`smart-checkin-app`) | Rust (`smart-checkin-backend-rs`) | Reducción |
|---|---:|---:|---:|
| **Imagen Docker (`docker images`)** | **784 MB** (`eclipse-temurin:21-jre-alpine` + JAR + frontend) | **56.5 MB** (`15 MB` contenido, `distroless/cc-debian12:nonroot`, paridad completa incl. PDF/PNG/Excel, OneDrive, Push RFC 8291/8292, OpenAPI) | **-92.8% (~13.9× menor)** |
| **RAM en reposo (`docker stats --no-stream`)** | **387.4 MiB** (CPU 0.28% tras arrancar) | **3.031 MiB** (CPU 0.00%) | **-99.2% (~128× menos)** |
| **Healthcheck (`/actuator/health`)** | `200 OK` | `200 OK` (`{"status":"UP"}`) | Paridad completa |

> *Nota metodológica:* `smart-checkin-app` incluye también los activos estáticos compilados del frontend en su JAR (~7 MB); el grueso de los 784 MB y los 387.4 MiB corresponden al runtime JRE 21 + Spring/Hibernate.

---

## 3. Verificación y Tests Ejecutados (Docker)

Ejecutado en contenedor `rust:1-bookworm` conectado a `postgres:15` con todas las migraciones `V1`–`V18` aplicadas:

- `cargo fmt --check`: **0 diffs**.
- `cargo clippy --all-targets -- -D warnings`: **0 warnings** (`0.74s`).
- **Tests unitarios + vectores Java (`jshell`):** **57 passed, 0 failed** (`9.83s`):
  - Descifrado en Rust de un vector AES-256-GCM `v1:...` cifrado directamente en Java 21 (`jshell`).
  - Validación en Rust de un JWT `HS256` firmado manualmente con `javax.crypto.Mac` en Java 21 (`jshell`) + selección automática de algoritmo por longitud de clave.
  - Verificación en Rust del hash BCrypt semilla `$2a$10$...` de `admin1` en `V1__init_schema.sql` / `data-postgres.sql`.
  - Jerarquía de roles, anti-tampering AES-GCM, aislamiento de tokens `mfa_pending` y prevención de replay.
  - HIBP k-anonimato SHA-1 (`hibp.rs`), generación Base32 sin padding, códigos de respaldo BCrypt, derivación/rotación `QrTotpService`, caché GPS de administrador y anti-replay por usuario (`totp.rs`).
  - Validación de firmas PNG/JPEG (*magic bytes*, límite de tamaño), guardado/lectura segura de firmas y adjuntos y bloqueo de *path traversal* (`storage.rs`).
  - Distancia Haversine (`routes::checkins`), tickets WebSocket de un solo uso, parser de tramas STOMP 1.2 y matriz SEC-07 por canal (`ws.rs`).
  - Generador PDF 1.4 puro multipágina y diploma ejecutivo + hashes SHA-256 compatibles con `ExportUtils` (`pdf.rs`), sanitización SEC-10 contra inyección de fórmulas CSV y libros Excel `.xlsx` con `rust_xlsxwriter` (`routes::exports`).
  - Formato de timestamps Java `LocalDateTime`, cálculo SHA-256 en cadena + firma HMAC-SHA256, detección de manipulación y escape CSV CWE-1236 (`audit.rs`, `routes::audit`).
  - Detección de configuración/placeholders para correo transaccional HTTPS vía Brevo (`mail.rs`).
  - Estado OAuth2 de un solo uso con protección *open-redirect* (SEC-04), escritura PKZIP con CRC-32 y cifrado `urlencoding` (`routes::cloud_settings`).
  - Verificación criptográfica WebAuthn FIDO2/Passkey con `p256` (claves SPKI DER, SEC1 y COSE_Key CBOR, hashes RP ID, flags UP/UV, firmas DER y P1363 IEEE y desafíos de un solo uso) (`routes::webauthn`).
  - Agregaciones de jornada con rectificación de salida y redondeo/acotación de tasas de asistencia (`routes::analytics`).
  - *Rate limiting* Token Bucket por tiers (10 / 30 / 200 req/min), protección CSRF doble cookie `XSRF-TOKEN` con comparación en tiempo constante y cabeceras COOP/CORP (`security::rate_limit`, `security::csrf`, `security::headers`).
  - Diploma ejecutivo PDF con firmas PNG/JPEG recortadas incrustadas y sello digital (`pdf.rs`), informes ejecutivos con tarjetas KPI/dossier/sello SHA-256 (`pdf.rs`), hoja oficial `FOR 99 HRS 103 (es)` (`pdf.rs`), adaptador OneDrive + validación segura de `itemId` (`cloud.rs`), margen de gracia de 3 min para checkout firmado (`totp.rs`), cifrado RFC 8291 `aes128gcm` + JWT ES256 VAPID (`push_sender.rs`) y especificación OpenAPI 3.0.3 válida (`routes::openapi`).
- **Tests de integración (`tests/api.rs` contra PostgreSQL 15):** **1 suite E2E passed, 0 failed** (`40.39s`; cubriendo Fases 1–9 + endurecimiento pre-corte + paridad final + regresión QR/checkout: `/actuator/health` con CSP `'wasm-unsafe-eval'`, `signin`/`signup`/`logout`/`verify-2fa`/`validate`/`captcha-config`/`forgot-password`/`reset-password`, `/companies` CRUD completo, `/users/me`, `/users/me/formations`, sesiones activas `/users/me/sessions*`, ciclo completo `2fa/*`, CRUD + paginación/aprobación de `/users*`, anonimización RGPD `GDPR_DEL_`, CRUD multipart `/formations*`, publicación, check-in, checkout QR + firma PNG, descargas `FOR_99`, cierre, `calendar.ics`, `/totp/{current,regenerate}`, `/checkins/**`, `/ws/ticket`, `/signatures/{fileName}`, `/certificates/attendance/{id}` con firmas PNG reales y sello digital, `/exports/**` con tarjetas KPI/dossier/sello SHA-256, `/audit/{,verify-integrity,csv}`, `/push/{vapid-key,subscribe,unsubscribe}`, `/cloud-settings/**` con cifrado AES-GCM v1 + enmascarado + estado OAuth de un solo uso + verificación del snapshot `build_backup_json` contra PostgreSQL 15, `/auth/webauthn/**` con registro/login criptográfico real ECDSA P-256 + anti-clonado `signCount`, `/analytics/**`, `/v3/api-docs` y `/swagger-ui` (RBAC `ADMIN`), validación viva de cabeceras V14, rechazo CSRF `403`/`200`, bloqueo *rate limit* `429 Retry-After: 60`, auto-checkout `process_auto_checkouts` + rectificaciones pendientes, `run_qr_checkout_regression_tests` y ejecución del *scheduler* de retención RGPD y estadísticas diarias).

---

## 4. Matriz de Paridad de Endpoints (17 `*Controller.java` + Actuator)

Nota: De los **17** archivos `*Controller.java` existentes en Spring Boot, [ExceptionHandlerController.java](../../src/main/java/org/springframework/samples/smartcheckin/exceptions/ExceptionHandlerController.java) actúa mediante `@RestControllerAdvice` mapeando excepciones a JSON (`MessageResponse`) — comportamiento cubierto en Rust mediante [error.rs](../../backend-rs/src/error.rs). Los 16 controladores REST restantes suman los siguientes endpoints:

| Dominio / Controlador Java | Endpoint | Estado en `backend-rs` | Notas |
|---|---|---|---|
| **Actuator** | `GET /actuator/health` | **Portado** | Ping PostgreSQL (`SELECT 1`), `200`/`503` |
| **Auth** (`AuthController`) | `POST /api/v1/auth/signin` | **Portado** | Turnstile Captcha, lockout, BCrypt, desafío MFA/Passkey, cookie `jwt` |
| **Auth** (`AuthController`) | `POST /api/v1/auth/logout` | **Portado** | Blacklist PostgreSQL, revocación de sesión y limpieza cookie |
| **Auth** (`AuthController`) | `POST /api/v1/auth/verify-2fa` | **Portado** | TOTP (`totp-rs`) + códigos de respaldo BCrypt + anti-replay `jti` |
| **Auth** (`AuthController`) | `GET /api/v1/auth/validate` | **Portado** | Devuelve booleano validando firma, blacklist y sesión |
| **Auth** (`AuthController`) | `POST /api/v1/auth/signup` | **Portado** | Registro pendiente aprobación, HIBP, WebSocket `/topic/users` y auditoría |
| **Auth** (`AuthController`) | `GET /api/v1/auth/captcha-config` | **Portado** | Site key pública de Turnstile (`CAPTCHA_SITE_KEY`) |
| **Auth** (`AuthController`) | `POST /api/v1/auth/forgot-password`, `/reset-password` | **Portado** | Token un solo uso (15m), anti-enumeración, Brevo HTTPS (`mail.rs`) y revocación sesiones |
| **WebAuthn** (`WebAuthnRestController`) | `POST /api/v1/auth/webauthn/{register,login}/{options,verify}`, `GET/DELETE /credentials` | **Portado** | Desafíos un solo uso (SEC-12), firma ECDSA P-256 (`p256`), anti-clonado `signCount`, sesión + cookie `jwt` |
| **Sessions** (`UserSessionRestController`) | `GET /api/v1/users/me/sessions`, `DELETE /{id}`, `/others` | **Portado** | Auto-expiración >24h y flag `isCurrent` |
| **Companies** (`CompanyRestController`) | `GET /api/v1/companies` | **Portado** | Público; oculta geofencing si el usuario no es `ADMIN` |
| **Companies** (`CompanyRestController`) | `GET /api/v1/companies/{id}` | **Portado** | Solo `ADMIN` (`AuthUser::require_role`) |
| **Companies** (`CompanyRestController`) | `POST`, `PUT /{id}`, `DELETE /{id}` | **Portado** | CRUD completo `ADMIN` (`201` `Location`, `200`, `204`) + registro en `audit_logs` |
| **Users** (`UserRestController`) | `GET/PUT/DELETE /api/v1/users/me`, `PUT /me/password`, `POST /me/verify-password` | **Portado** | Preferencias, cambio contraseña + HIBP + derecho al olvido `GDPR_DEL_` |
| **Users** (`UserRestController`) | `POST /api/v1/users/2fa/{setup,enable,backup-codes/regenerate,disable}` | **Portado** | Secreto cifrado AES-GCM v1 + 8 códigos respaldo BCrypt |
| **Users** (`UserRestController`) | `GET/POST /api/v1/users`, `GET /authorities`, `GET /pending`, `PUT /{id}/approve`, `GET/PUT/DELETE /{id}` | **Portado** | Rol `ADMIN`/`HR_MANAGER`, paginación Spring `Page` y anonimización RGPD |
| **Users** (`UserRestController`) | `GET /api/v1/users/me/formations` | **Portado** | Ocultación de documentos y hojas `FOR_99` antes de check-in o cierre |
| **Formations** (`FormationRestController`) | 14 endpoints bajo `/api/v1/formations/**` (CRUD multipart, `/publish`, `/attend`, `/checkout`, `/attendances/**`, documentos, `.ics`, `/close`) | **Portado** | `QrTotpService` (20s), `StorageService` PNG/JPEG + adjuntos locales y bloqueo `CLOSED` |
| **Check-ins** (`CheckinRestController`) | 6 endpoints bajo `/api/v1/checkins/**` (`/my-history`, `/`, `/qr-fichaje`, `/offline-batch`, `/pending-rectifications`, `/{id}/rectify`) | **Portado** | Geofencing Haversine C5, estado derivado en servidor, idempotencia `offlineEventId` y rectificaciones |
| **TOTP QR** (`TotpRestController`) | `GET /api/v1/totp/current`, `POST /api/v1/totp/regenerate` | **Portado** | Bloqueo `CLOSED`, cache de coordenadas admin y rotación QR 20s |
| **WebSocket** (`WebSocketTicketRestController` + STOMP `/ws/**`) | `POST /api/v1/ws/ticket`, `GET /ws` STOMP 1.2 y `TOTP_TICK` (`/topic/totp`, `/topic/formations`) | **Portado** | Tickets de un solo uso (TTL 60s), autenticación ticket/JWT y ACL SEC-07 por canal |
| **Exports & Certificates** (`ExportRestController`, `CertificateController`) | 8 endpoints `/api/v1/exports/**` + `/api/v1/certificates/attendance/{attendanceId}` | **Portado** | Diploma PDF ejecutivo con firmas recortadas y sello digital, informes KPI/dossier/auditoría con SHA-256, hoja oficial `FOR 99 HRS 103 (es)` PDF/XLSX con archivado en segundo plano a OneDrive, CSV con BOM + SEC-10 y JSON RGPD `/me/export` |
| **Signatures** (`SignatureRestController`) | `GET /api/v1/signatures/{fileName}` | **Portado** | Control SEC-03 (dueño/formador/admin), detección PNG/JPEG y `nosniff` |
| **Audit** (`AuditController`) | `GET /api/v1/audit`, `/verify-integrity`, `/csv` | **Portado** | Cadena SHA-256 + HMAC (`AUDIT_HMAC_SECRET`), `pg_advisory_xact_lock`, difusión WS y escape CSV CWE-1236 |
| **Push** (`PushNotificationController` + `PushNotificationService`) | `GET /api/v1/push/vapid-key`, `POST /subscribe`, `/unsubscribe` + envío saliente VAPID | **Portado** | Clave pública VAPID, deduplicación por `endpoint`, cifrado puro Rust RFC 8291 (`aes128gcm`) + RFC 8292 (ES256) y limpieza automática de suscripciones `404`/`410` |
| **Cloud Settings** (`CloudSettingsRestController` + `OneDriveAdapterImpl`) | 6 endpoints `/api/v1/cloud-settings/**` + archivado `FOR 99` | **Portado** | Adaptador HTTP con pool y caché de token (`cloud.rs`), invalidación en `401`, cifrado AES-GCM v1, enmascarado `********`/`CONNECTED`, estado OAuth un solo uso SEC-04 y backup ZIP con enlaces `scope: "organization"` |
| **Analytics** (`AnalyticsRestController`) | 4 endpoints `/api/v1/analytics/**` (`/`, `/users`, `/users/{userId}`, `/formations`) | **Portado** | Estadísticas diarias (últimos 30 días + síntesis de hoy), métricas batch de usuarios sin N+1, detalles de asistencia y tasas de formación |
| **OpenAPI / Swagger UI** | `GET /v3/api-docs`, `GET /swagger-ui` | **Portado** | Especificación OpenAPI 3.0.3 y visor Swagger UI restringidos a rol `ADMIN` (`routes/openapi.rs`) |

---

## 5. Estado OWASP ASVS v4.0 L3 y RGPD (Re-justificado en Fases 1–9 + Endurecimiento)

Controles verificados en `smartcheckin-api` y documentados formalmente en [OWASP_ASVS_v4_Matrix.md](../OWASP_ASVS_v4_Matrix.md) y [DPIA_RGPD_Assessment.md](../DPIA_RGPD_Assessment.md):

- **V2 / V3 Autenticación y Gestión de Sesiones:** WebAuthn FIDO2/Passkeys con verificación ECDSA P-256, listado/revocación remota de sesiones, verificación HaveIBeenPwned (k-anonimato SHA-1) y protección CSRF doble cookie (`XSRF-TOKEN` + `X-XSRF-TOKEN` en `security/csrf.rs`).
- **V4 / V13 Control de Acceso y Rate Limiting:** jerarquía `ADMIN > HR_MANAGER > EMPLOYEE`, ACL por canal WS SEC-07 y *rate limiter* Token Bucket por IP/usuario en `security/rate_limit.rs` (10 req/min estricto en auth, 30 req/min por usuario en `/qr-fichaje`, 200 req/min global; bloqueado `RATE_LIMIT_ENABLED=false` en perfil `prod`).
- **V8 / RGPD Privacidad, Retención y Derecho al Olvido:** anonimización `GDPR_DEL_` (`DELETE /api/v1/users/me`), exportación portable RGPD (`GET /api/v1/exports/me/export`), y planificador automático de retención/purga y cierre de sesiones inactivas en [scheduler.rs](../../backend-rs/src/scheduler.rs) (tokens expirados, 1 año en `audit_logs`, 4 años en `checkins`/`formation_attendances`, y estadísticas diarias `platform_statistics`).
- **V10 / Trazabilidad Criptográfica:** cadena de hashes SHA-256 + firma HMAC-SHA256 en `audit_logs` con bloqueo transaccional (`pg_advisory_xact_lock`) y separación estricta de dominios `AUDIT_HMAC_SECRET != JWT_SECRET`.
- **V14 Aislamiento y Cabeceras HTTP:** `Content-Security-Policy`, `X-Frame-Options: DENY`, `X-Content-Type-Options: nosniff`, `Referrer-Policy`, `Permissions-Policy`, `Cross-Origin-Opener-Policy`, `Cross-Origin-Resource-Policy`, `Strict-Transport-Security` condicional y cookies `HttpOnly` + `SameSite=Lax`.

---

## 6. Hoja de Ruta por Fases

1. **Fase 1 (Completada):** Scaffold Axum/SQLx/Tokio + Seguridad base (`JwtService`, `StringCryptoConverter`, BCrypt, Turnstile, Headers) + `/actuator/health`, `/api/v1/auth/{signin,logout,verify-2fa,validate}` y lectura de `/api/v1/companies`.
2. **Fase 2 — Users (Completada salvo WebAuthn):** `/api/v1/users/**` (perfil, `/me/formations`, CRUD/paginación/aprobación, cambio contraseña con HIBP, ciclo completo `2fa/*` y anonimización `GDPR_DEL_`) y `/api/v1/users/me/sessions*`. WebAuthn FIDO2 queda separado en su propia subfase.
3. **Fase 3 — Formations (Completada):** CRUD multipart de formaciones, subida y descarga segura de documentos, asistencia preasignada/manual, checkout QR + firma PNG/JPEG, cierre con firma del formador, bloqueo de borrado y exportación `.ics`.
4. **Fase 4 — Check-ins + TOTP + WebSocket (Completada):** fichaje manual y QR efímero (geofencing Haversine C5, firma en salida `202` → `201`), sincronización atómica `offline-batch` (idempotencia, ventana 72h, tipo derivado), rectificaciones de auto-checkout, `/totp/{current,regenerate}` y broker STOMP 1.2 `/ws` con tickets `/api/v1/ws/ticket` y difusión periódica `TOTP_TICK`.
5. **Fase 5 — Exports & Certificates (Completada):** generación pura en Rust de PDF 1.4 (diplomas y reportes tabulares), libros Excel `.xlsx` (`rust_xlsxwriter`), CSV saneado contra inyección de fórmulas (SEC-10), portabilidad JSON RGPD `/me/export`, hojas oficiales FOR 99 y acceso seguro SEC-03 a firmas digitalizadas.
6. **Fase 6 — Audit (Completada):** cadena criptográfica `audit_logs` (SHA-256 + HMAC-SHA256 compatible con Java), `GET /api/v1/audit` (listado/paginado/filtros), `/verify-integrity`, `/csv` (CWE-1236), difusión WS en `/topic/audit` y ganchos transversales en `auth`, `users`, `formations` y `checkins`.
7. **Fase 7 — Push, Auth completo & Companies CRUD (Completada):** `/api/v1/push/{vapid-key,subscribe,unsubscribe}`, registro `/signup` con aprobación y HIBP, `/captcha-config`, recuperación `/forgot-password` + `/reset-password` vía Brevo HTTPS (`mail.rs`) y CRUD completo de `/api/v1/companies/**`.
8. **Fase 8 — Cloud Settings & WebAuthn Passkeys (Completada):** configuración OneDrive con cifrado AES-GCM v1 y enmascarado, flujo OAuth2 SEC-04, backups ZIP a OneDrive, y autenticación biométrica WebAuthn/Passkeys FIDO2 con verificación criptográfica P-256 y anti-clonado `signCount`.
9. **Fase 9 + Endurecimiento Pre-Corte (Completada):** los 4 endpoints de `/api/v1/analytics/**`, corrección del esquema de respaldo JSON en `cloud_settings`, paridad completa de variables de entorno en [docker-compose.yml](../../docker-compose.yml), *rate limiting* Token Bucket (`security/rate_limit.rs`), CSRF doble cookie (`security/csrf.rs`), cabeceras COOP/CORP, planificador automático de retención RGPD y estadísticas diarias (`scheduler.rs`), y actualización de [OWASP_ASVS_v4_Matrix.md](../OWASP_ASVS_v4_Matrix.md) y [DPIA_RGPD_Assessment.md](../DPIA_RGPD_Assessment.md).
10. **Paridad Final, Auditoría de Bugs y Optimizaciones (Completada):**
    - **Diploma PDF ejecutivo** (`pdf.rs`, `routes/certificates.rs`): triple marco, ornamentos dorados en esquinas, doble círculo de marca de agua, firmas recortadas reales de alumno y formador (`resolve_signature_bytes`), sello digital oficial (`AUDIT ID: VERIFIED & COMPLIANT`) y fechas/horarios en español.
    - **Informes KPI y dossier de empleado** (`pdf.rs`, `routes/exports.rs`): banner corporativo `#0F172A` con franja dorada `#C59B27`, tarjetas KPI, cabecera repetida multipágina, pie `"Pagina X de Y"` y sello SHA-256 en auditoría.
    - **Auto-checkout programado** (`scheduler.rs`): `process_auto_checkouts` (`DISTINCT ON (c.user_id)` transaccional) con envío de notificaciones push post-commit.
    - **Adaptador OneDrive (`cloud.rs`):** cliente `reqwest::Client` con pool, caché de token e invalidación en `401`, enlace `organization` (SEC-09) y archivado en segundo plano de hojas `FOR 99`.
    - **Web Push saliente (`push_sender.rs`):** VAPID ES256 (RFC 8292) y cifrado `aes128gcm` (RFC 8291) puro en Rust con limpieza automática de suscripciones `404`/`410`.
    - **OpenAPI 3.0.3 / Swagger UI** (`routes/openapi.rs`): `/v3/api-docs` y `/swagger-ui` solo `ADMIN` (JSON estático de cero asignaciones por petición).
    - **Correcciones de bugs y optimizaciones detectadas en auditoría:**
      - `routes/exports.rs`: corregido `export_single_user_dossier` y filtro de rendimiento en `query_users_analytics_rows` para usar `formations_attended` en lugar de `formations_completed` (paridad con `AnalyticsService.java:382` y `routes/analytics.rs`).
      - `routes/cloud_settings.rs`: paralelizadas con `tokio::try_join!` las 6 consultas del backup JSON, reutilizado `state.onedrive` y eliminados helpers duplicados (`form_urlencode` / `build_form_body`).
      - `storage.rs`: unificada la carga de firmas en `resolve_signature_bytes` (compartida entre `certificates.rs` y `exports.rs`).
      - `security/jwt.rs`: eliminado `.expect(...)` por envenenamiento de mutex (`unwrap_or_else(|e| e.into_inner())`).
      - `security/captcha.rs`: añadido timeout de 10 s en `reqwest::Client`.
      - **Estabilización QR / Checkout / OneDrive / Firmas (commits `28b93b6`, `0f636f2`, `f9ce1e3`, `e48b1fe`, `ceb8a5b`):**
        - CSP con `'wasm-unsafe-eval'` (`security/headers.rs`) para compilar `/wasm/zxing_reader.wasm` servido en local.
        - Margen de gracia de **3 min** (`QR_CHECKOUT_SKEW = 9`) para checkouts firmados en `security/totp.rs`, `routes/formations.rs` y `routes/checkins.rs`.
        - Descarga/subida/borrado real de documentos OneDrive en `cloud.rs` (`is_valid_item_id`, reintento en `401`) y `routes/formations.rs`.
        - Volumen persistente `./uploads:/app/uploads` en `docker-compose.yml` y fallback automático a OneDrive en `AppState::resolve_signature_bytes` y `/api/v1/signatures/{fileName}`.
        - Nueva suite E2E `run_qr_checkout_regression_tests` en `tests/api.rs` (+ suite Playwright `e2e/qr-code-checkout-flows.spec.js`).
      - Listo para conmutar el *upstream* de Nginx a `:8081`.

---

## 7. Guía Rápida de Comandos (Ejecución y Pruebas)

Todos los comandos están pensados para **Windows PowerShell 5.1** desde la raíz del repositorio (`c:\Proyectos\smart-checkin-system`).

### 7.1 Arrancar PostgreSQL y Backend Rust (`:8081`)
```powershell
docker compose --profile rust up -d --build db backend-rs
Invoke-RestMethod -Uri http://127.0.0.1:8081/actuator/health
```

### 7.2 Arrancar Frontend (Vite + Preact) apuntando a Rust
```powershell
$env:VITE_API_TARGET = "http://127.0.0.1:8081"
cd frontend
npm start
```

### 7.3 Verificación completa del Backend Rust en Docker (`fmt`, `clippy`, unit tests y E2E)
```powershell
docker network create sc-rs 2>$null
docker rm -f sc-rs-pg 2>$null
docker run -d --rm --name sc-rs-pg --network sc-rs -e POSTGRES_PASSWORD=test -e POSTGRES_DB=smartcheckin postgres:15
if ($LASTEXITCODE -eq 0) {
  for ($i = 0; $i -lt 30; $i++) {
    docker exec sc-rs-pg pg_isready -U postgres 2>$null
    if ($LASTEXITCODE -eq 0) { break }
    Start-Sleep -Seconds 1
  }
  docker run --rm --network sc-rs `
    -e TEST_DATABASE_URL=postgres://postgres:test@sc-rs-pg:5432/smartcheckin `
    -v "${PWD}\backend-rs:/app" `
    -v "${PWD}\src\main\resources\db\migration:/migrations:ro" `
    -v sc-cargo-registry:/usr/local/cargo/registry `
    -v sc-rs-target:/app/target `
    -w /app rust:1-bookworm `
    sh -c "rustup component add clippy rustfmt >/dev/null && cargo fmt && cargo fmt --check && cargo clippy --all-targets -- -D warnings && cargo test -- --nocapture"
}
docker stop sc-rs-pg 2>$null | Out-Null
```

### 7.4 Pruebas, i18n y build del Frontend
```powershell
cd frontend
npm test
npm run i18n:check
npm run build
npm run test:e2e
```

### 7.5 Detener servicios
```powershell
docker compose --profile rust down
```

### 7.6 Notas sobre escaneo QR multi-dispositivo (tablet + móviles)
- El decodificador QR (`@yudiel/react-qr-scanner` / `zxing-wasm`) se sirve en local desde [`frontend/public/wasm/zxing_reader.wasm`](../../frontend/public/wasm/zxing_reader.wasm) (sin depender de `fastly.jsdelivr.net`), y la cabecera CSP del backend Rust incluye `'wasm-unsafe-eval'` en `script-src` ([`headers.rs`](../../backend-rs/src/security/headers.rs)).
- El área de silencio (`marginSize={3}`) y la opacidad mínima del QR (`0.75`) se reforzaron en [`QRDisplayArea.js`](../../frontend/src/admin/qr/components/QRDisplayArea.js), [`FullscreenModal.js`](../../frontend/src/admin/qr/components/FullscreenModal.js) y [`QRGeneratorAdmin.js`](../../frontend/src/admin/qr/QRGeneratorAdmin.js).
- **Importante para pruebas por red local (LAN):** los navegadores móviles (iOS Safari / Android Chrome) **bloquean el acceso a la cámara (`getUserMedia`) sobre HTTP no-`localhost`**. Para probar entre tablet y móviles reales debes servir la app por **HTTPS** (reverse proxy TLS o túnel seguro).
- **Si sigues usando el backend Java en producción:** recuerda añadir igualmente `'wasm-unsafe-eval'` en el `script-src` de `contentSecurityPolicy` en [`SecurityConfiguration.java`](../../src/main/java/org/springframework/samples/smartcheckin/configuration/SecurityConfiguration.java).
