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
| **Imagen Docker (`docker images`)** | **784 MB** (`eclipse-temurin:21-jre-alpine` + JAR + frontend) | **55.3 MB** (`14.7 MB` contenido, `distroless/cc-debian12:nonroot`, API completa Fases 1–9) | **-92.9% (~14.2× menor)** |
| **RAM en reposo (`docker stats --no-stream`)** | **387.4 MiB** (CPU 0.28% tras arrancar) | **3.031 MiB** (CPU 0.00%) | **-99.2% (~128× menos)** |
| **Healthcheck (`/actuator/health`)** | `200 OK` | `200 OK` (`{"status":"UP"}`) | Paridad completa |

> *Nota metodológica:* `smart-checkin-app` incluye también los activos estáticos compilados del frontend en su JAR (~7 MB); el grueso de los 784 MB y los 387.4 MiB corresponden al runtime JRE 21 + Spring/Hibernate.

---

## 3. Verificación y Tests Ejecutados (Docker)

Ejecutado en contenedor `rust:1-bookworm` conectado a `postgres:15` con todas las migraciones `V1`–`V18` aplicadas:

- `cargo fmt --check`: **0 diffs**.
- `cargo clippy --all-targets -- -D warnings`: **0 warnings**.
- **Tests unitarios + vectores Java (`jshell`):** **48 passed, 0 failed**:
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
- **Tests de integración (`tests/api.rs` contra PostgreSQL 15):** **1 suite E2E passed, 0 failed** (34.86s; cubriendo Fases 1–9 + endurecimiento pre-corte: `/actuator/health`, `signin`/`signup`/`logout`/`verify-2fa`/`validate`/`captcha-config`/`forgot-password`/`reset-password`, `/companies` CRUD completo, `/users/me`, `/users/me/formations`, sesiones activas `/users/me/sessions*`, ciclo completo `2fa/*`, CRUD + paginación/aprobación de `/users*`, anonimización RGPD `GDPR_DEL_`, CRUD multipart `/formations*`, publicación, check-in, checkout QR + firma PNG, descargas `FOR_99`, cierre, `calendar.ics`, `/totp/{current,regenerate}`, `/checkins/**`, `/ws/ticket`, `/signatures/{fileName}`, `/certificates/attendance/{id}`, `/exports/**`, `/audit/{,verify-integrity,csv}`, `/push/{vapid-key,subscribe,unsubscribe}`, `/cloud-settings/**` con cifrado AES-GCM v1 + enmascarado + estado OAuth de un solo uso + verificación del snapshot `build_backup_json` contra PostgreSQL 15, `/auth/webauthn/**` con registro/login criptográfico real ECDSA P-256 + anti-clonado `signCount`, `/analytics/**`, validación viva de cabeceras V14, rechazo CSRF `403`/`200`, bloqueo *rate limit* `429 Retry-After: 60` y ejecución del *scheduler* de retención RGPD y estadísticas diarias).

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
| **Exports & Certificates** (`ExportRestController`, `CertificateController`) | 8 endpoints `/api/v1/exports/**` + `/api/v1/certificates/attendance/{attendanceId}` | **Portado** | PDF 1.4 puro, Excel `.xlsx` (`rust_xlsxwriter`), CSV con BOM + SEC-10 y JSON RGPD `/me/export` |
| **Signatures** (`SignatureRestController`) | `GET /api/v1/signatures/{fileName}` | **Portado** | Control SEC-03 (dueño/formador/admin), detección PNG/JPEG y `nosniff` |
| **Audit** (`AuditController`) | `GET /api/v1/audit`, `/verify-integrity`, `/csv` | **Portado** | Cadena SHA-256 + HMAC (`AUDIT_HMAC_SECRET`), `pg_advisory_xact_lock`, difusión WS y escape CSV CWE-1236 |
| **Push** (`PushNotificationController`) | `GET /api/v1/push/vapid-key`, `POST /subscribe`, `/unsubscribe` | **Portado** | Clave pública VAPID, transferencia y deduplicación por `endpoint` |
| **Cloud Settings** (`CloudSettingsRestController`) | 6 endpoints `/api/v1/cloud-settings/**` (`GET`/`POST`, `/backup`, `/oauth/authorize-url`, `/oauth/callback`, `/disconnect`) | **Portado** | Cifrado AES-GCM v1 en secretos/tokens, enmascarado `********`/`CONNECTED`, estado OAuth un solo uso SEC-04 y backup ZIP hacia OneDrive |
| **Analytics** (`AnalyticsRestController`) | 4 endpoints `/api/v1/analytics/**` (`/`, `/users`, `/users/{userId}`, `/formations`) | **Portado** | Estadísticas diarias (últimos 30 días + síntesis de hoy), métricas batch de usuarios sin N+1, detalles de asistencia y tasas de formación |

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
9. **Fase 9 + Endurecimiento Pre-Corte (Completada):** los 4 endpoints de `/api/v1/analytics/**`, corrección del esquema de respaldo JSON en `cloud_settings`, paridad completa de variables de entorno en [docker-compose.yml](../../docker-compose.yml), *rate limiting* Token Bucket (`security/rate_limit.rs`), CSRF doble cookie (`security/csrf.rs`), cabeceras COOP/CORP, planificador automático de retención RGPD y estadísticas diarias (`scheduler.rs`), y actualización de [OWASP_ASVS_v4_Matrix.md](../OWASP_ASVS_v4_Matrix.md) y [DPIA_RGPD_Assessment.md](../DPIA_RGPD_Assessment.md). Listo para conmutar el *upstream* de Nginx a `:8081`.
