# Registro de Cambios (Changelog)

Todos los cambios notables de este proyecto se documentan en este archivo.

El formato se basa en [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/), y este proyecto sigue [Versionado Semántico (SemVer)](https://semver.org/lang/es/).

## [2.0.0](https://github.com/jfpaardoo/smart-checkin-system/releases/tag/v2.0.0) - 2026-12-19

### Añadido
- **Backend v2.0 en Rust (`backend-rs/`, perfil `rust` en `docker-compose.yml`)**:
  - Migración completa en arquitectura *Strangler Fig* sobre **Axum 0.8 + SQLx 0.8 + Tokio 1** manteniendo compatibilidad total de API, base de datos PostgreSQL (`V1`–`V18`), JWT (`HS256`/`HS384`/`HS512`), cifrado AES-256-GCM `v1:...` y BCrypt con Spring Boot 3.5.16.
  - Imagen Docker distroless (`gcr.io/distroless/cc-debian12:nonroot`) de **56.5 MB** en disco (**15 MB** de contenido, **-92.8 %** frente a 784 MB en Java) y consumo de RAM en reposo de **~3.0 MiB** (**-99.2 %** frente a 387.4 MiB en Java).
  - Paridad de los 17 controladores Java: autenticación/2FA/WebAuthn Passkeys P-256, sesiones activas, empresas CRUD, usuarios + anonimización RGPD `GDPR_DEL_`, formaciones multipart + `.ics`, fichajes manual/QR/offline atómico, TOTP QR (20 s), broker WebSocket STOMP 1.2 nativo (`/ws`), firmas SEC-03, auditoría SHA-256 + HMAC, analíticas batch sin N+1, configuración OneDrive cifrada y OpenAPI 3.0.3 / Swagger UI (`ADMIN`).
  - Generador PDF 1.4 puro en Rust: **diploma ejecutivo** con triple marco, doble círculo de marca de agua, firmas PNG/JPEG recortadas reales de alumno y formador y sello digital oficial; **informes ejecutivos con tarjetas KPI**, dossier individual y auditoría con sello SHA-256; y hoja oficial **`FOR 99 HRS 103 (es)`** en PDF y Excel (`.xlsx`).
  - **Adaptador OneDrive (`cloud.rs`)** con pool HTTP, caché de token e invalidación en `401`, enlace `scope: "organization"` (SEC-09), archivado en segundo plano de hojas `FOR 99`, y subida/descarga/borrado de documentos adjuntos de formaciones.
  - **Web Push saliente (`push_sender.rs`)** puro en Rust con VAPID ES256 (RFC 8292), cifrado `aes128gcm` (RFC 8291) y limpieza automática de suscripciones `404`/`410`.
  - **Scheduler automático (`scheduler.rs`)**: purga de tokens expirados, retención RGPD (1 año `audit_logs`, 4 años `checkins`/`formation_attendances`), estadísticas diarias en `platform_statistics` y **auto-checkout** transaccional (`DISTINCT ON (c.user_id)`) con despacho push post-commit.
- **Despliegue automático en Render sobre Rust + Preact/Vite (`Dockerfile`, `Dockerfile.java`, `docker-compose.yml`)**:
  - El `Dockerfile` raíz ahora compila en 3 etapas la SPA **Preact 10 + Vite 6** y el binario **Rust (`smartcheckin-api`)** sobre `gcr.io/distroless/cc-debian12:nonroot`, sirviendo ambos desde un único contenedor (`STATIC_DIR=/app/static`, `APP_UPLOAD_DIR=/app/uploads/signatures`, `ENVIRONMENT=prod`). El `Dockerfile` de Java se preserva en `Dockerfile.java` (perfil `java` opcional en `docker-compose.yml`).
  - Compatibilidad retroactiva de variables de entorno Spring/Render en `backend-rs/src/config.rs`: normalización de `SPRING_DATASOURCE_URL` (`jdbc:postgresql://...` + `SPRING_DATASOURCE_USERNAME`/`PASSWORD` con *percent-encoding*), alias (`APP_ENCRYPTION_SECRET`, `SMARTCHECKIN_APP_TOTPSECRET`, `APP_CAPTCHA_SECRET`, `SMARTCHECKIN_SECURITY_AUDIT_HMAC_SECRET`, `WEBAUTHN_RPID`, `WEBAUTHN_RPNAME`), `JWT_COOKIE_SECURE` por defecto igual a `is_prod`, e inclusión automática de `FRONTEND_URL` en CORS.
  - Servicio integrado de archivos estáticos y fallback SPA en `backend-rs/src/lib.rs` (`tower-http/fs`) con cabeceras `Cache-Control` equivalentes a `WebConfig.java`, `content-type: application/wasm` garantizado, exención de *rate limit* para activos estáticos y guardia `404` JSON para `/api/*`, `/ws*` y `/actuator/*`.
- **Documentación v2.0**: añadidos `docs/v2/RUST_BACKEND_MIGRATION.md` (con guía de comandos PowerShell y notas LAN/HTTPS) y `docs/v2/PREACT_MIGRATION.md`.

### Cambiado
- **Frontend migrado a Preact 10 (`preact/compat`) + Vite 6**: sustitución del runtime React 18 por alias npm hacia `preact/compat`, reduciendo `vendor-react` en **-60.3 %** (`58.94 kB` → `23.41 kB` gzip) y la carga inicial en **-14.6 %** (`247.41 kB` → `211.40 kB` gzip).
- **Proxy de desarrollo configurable (`frontend/vite.config.mjs`)**: soporte de variable `VITE_API_TARGET` para apuntar fácilmente a Java (`:8080`) o Rust (`:8081`).
- **Optimizaciones de producción en Rust y Render (`Cargo.toml`, `db.rs`, `main.rs`, `Dockerfile`)**:
  - Perfil `[profile.release]` ajustado para hosting de 512 MB (`opt-level = "s"`, `lto = "thin"`, `codegen-units = 1`, `strip = true`, `panic = "abort"`), recorte de features de `tokio` (`full` → `rt-multi-thread`, `macros`, `net`, `time`, `sync`, `signal`, `fs`), `npm ci --no-audit --no-fund` en el stage frontend, drenado limpio de conexiones ante `SIGTERM` en Render (`shutdown_signal`) y pool PostgreSQL configurable con `DB_MAX_POOL_SIZE` (`min_connections = 1`).
- **Tolerancia de firma en checkout (`backend-rs/src/security/totp.rs`)**: ampliado el margen de gracia a **3 minutos** (`QR_CHECKOUT_SKEW = 9`) exclusivamente para checkouts firmados (`verify_checkout_token`), manteniendo `QR_SKEW = 1` estricto en entradas (`ENTRADA`).
- **Optimizaciones de auditoría en Rust**: consultas del backup JSON paralelizadas con `tokio::try_join!` en `cloud_settings.rs`, unificación de `resolve_signature_bytes` en `AppState`/`storage.rs`, eliminación de `.expect(...)` por envenenamiento de mutex en `jwt.rs` y timeout de 10 s en `captcha.rs`.

### Corregido
- **Escáner QR multi-dispositivo (`frontend/src/components/QrScannerView.js`, `backend-rs/src/security/headers.rs`)**: servido `zxing_reader.wasm` en local (`/wasm/zxing_reader.wasm`, eliminando dependencia del CDN `fastly.jsdelivr.net`), añadido `'wasm-unsafe-eval'` en CSP `script-src`, reforzado `marginSize={3}` y opacidad mínima `0.75` en QR (`QRDisplayArea.js`, `FullscreenModal.js`, `QRGeneratorAdmin.js`) y toast de error visible (`checkin.scannerError` en los 8 idiomas) en `ScannerCheckin.js` y `CheckoutModal.js`.
- **Checkout atascado con token rechazado (`CheckoutModal.js`)**: validación de PIN numérico de 6 dígitos antes de firmar y retorno automático al paso `scan` limpiando el token cuando el backend rechaza el checkout (`400`).
- **Atajo `Escape` en pantalla completa QR (`usePresenterShortcuts.js`, `QRGeneratorAdmin.js`)**: eliminada condición de carrera del closure `isFullscreen` usando un `ref` síncrono, añadido listener `fullscreenchange` y llamada a `document.exitFullscreen()`.
- **Warning Canvas2D (`SignaturePadCanvas.js`)**: añadido `{ willReadFrequently: true }` en `getContext('2d')`.
- **Documentos y firmas en `backend-rs`**:
  - Descarga/subida/borrado de documentos reales de OneDrive en `formations.rs` (eliminando `502 Bad Gateway` en IDs que no son `local:`).
  - Volumen persistente `./uploads:/app/uploads` en `docker-compose.yml` para `backend-rs` y fallback automático a OneDrive en `AppState::resolve_signature_bytes` y `/api/v1/signatures/{fileName}`.
  - Priorización de `REACT_APP_CAPTCHA_SITE_KEY` sobre `CAPTCHA_SITE_KEY` en `config.rs` y `docker-compose.yml`.
  - Corrección de `export_single_user_dossier` y filtro de rendimiento en `exports.rs` para usar `formations_attended` en lugar de `formations_completed` (paridad con `AnalyticsService.java:382`).

### Seguridad
- **Rate Limiting Token Bucket (`backend-rs/src/security/rate_limit.rs`)** por tiers (10 / 30 / 200 req/min con `429 Retry-After: 60`), **CSRF doble cookie** (`XSRF-TOKEN` + `X-XSRF-TOKEN` en `security/csrf.rs`) y cabeceras `COOP`/`CORP` alineadas con OWASP ASVS v4.0 L3.
- Actualización de `docs/OWASP_ASVS_v4_Matrix.md` y `docs/DPIA_RGPD_Assessment.md` para cubrir el backend Rust v2.0.

### Pruebas
- **Backend Rust (`tests/api.rs` + unitarios en Docker)**: `cargo fmt --check` limpio, `cargo clippy --all-targets -- -D warnings` con **0 warnings**, **64 unit tests passed** y suite E2E completa contra PostgreSQL 15 (`V1`–`V18`) incluyendo `run_final_parity_tests`, `run_qr_checkout_regression_tests`, normalización JDBC y servicio SPA/WASM.
- **Frontend E2E Playwright (`frontend/e2e/qr-code-checkout-flows.spec.js`)**: nueva suite de regresión de **6 tests** (entrada manual *"Fuera de horario"*, recuperación `400`, checkout completo con firma, retorno al paso de código en `CheckoutModal`, proyección QR `Espacio`/`F`/`Esc` y entrega local de `/wasm/zxing_reader.wasm`).
- **Frontend Unit (Vitest)**: **13 archivos / 66 tests passed** y `i18n:check` con **1349 claves** en paridad en los 8 idiomas.

## [1.7.1](https://github.com/jfpaardoo/smart-checkin-system/releases/tag/v1.7.1) - 2026-12-08

### Correcciones y Estabilidad (React Doctor & Calidad)
- **Eliminación integral de errores y advertencias de React Doctor (`100 / 100`, `0 issues` en 192 archivos, desde 149 iniciales)**:
  - Añadida limpieza explícita de listeners, timers y eventos Leaflet en [LocationMapPicker.js](frontend/src/components/LocationMapPicker.js), [PwaUpdateNotification.js](frontend/src/components/PwaUpdateNotification.js) y [SecureCaptureShield.js](frontend/src/components/SecureCaptureShield.js), además de protección IME (`!e.nativeEvent.isComposing`) en la búsqueda de direcciones.
  - Sustituido `transition-all` por transiciones acotadas (`transition`, `transition-[width]`, `transition-[max-height,opacity]`) en 67 elementos de la interfaz para evitar animaciones innecesarias de layout.
  - Eliminados estados derivados redundantes, valores por defecto inline (`[]`/`{}`) en props memoizadas, inicializaciones costosas de `useRef` en render (`Date.now()` / `getDeferredPrompt()`), búsquedas `O(n)` en bucles (migradas a `Set`) y flags de carga fuera de `finally` (`FormationModals.js`, `PublishFormationModal.js`, `AdvancedExportModal.js`, `AnalyticsExportMenu.js`, `GlassDropdown.js`, `QRGeneratorAdmin.js`, `PwaInstallPrompt.js`, `ToastProvider.js`, `privateRoute/index.js`).
  - Corregida la accesibilidad de etiquetas, controles de archivos, guardas de reentrada en borrado de Passkeys (`PasskeySettings.js`), claves estables en listas (`FormationEditAdmin.js`, `PersonalDataTab.js`) y referencias de estado en `Login` (`auth/login/index.js`).
- **Calidad SonarQube en Backend**:
  - Sustituidos literales numéricos de mes por `java.time.Month.AUGUST` en `DatabaseBackupServiceTests.java` (`java:S8694`).

## [1.7.0](https://github.com/jfpaardoo/smart-checkin-system/releases/tag/v1.7.0) - 2026-12-08

### Nuevas Funcionalidades (Check-in / Check-out Manual estilo Eventbrite)
- **Listado completo interactivo de asistencia para administradores y RRHH (`FormationAttendeesTable.js`, `FormationDetailsAdmin.js`, `useFormationDetails.js`, `FormationAttendeesTable.test.js`)**:
  - Remodelada la gestión manual de asistentes estilo Eventbrite mostrando la lista unificada de usuarios elegibles y asistentes registrados, con ordenación automática por estado (*En curso* → *Pendiente* → *Sin registrar* → *Completados*).
  - Añadidos contadores en tiempo real y barra de progreso (`con entrada` / `completados`), buscador instantáneo, píldoras de filtro rápido con contador (*Todos*, *Sin entrar*, *En curso*, *Completados*) y selector de horario laboral (*Dentro horario* / *Fuera horario*).
  - Botones de acción directa en 1 clic por fila y tarjeta móvil (**Check-in** directo, **Check-out** directo, **Salida con firma** opcional, **Preasignar** en borradores, **Detalles** y **Diploma PDF**) con estado de carga individual por usuario y feedback háptico, sincronizando las nuevas claves en los 8 idiomas oficiales (`es`, `en`, `fr`, `de`, `pt`, `pl`, `ro`, `bg`).
- **Endpoint de Check-in manual administrativo (`FormationRestController.java`, `FormationCheckinFacade.java`, `FormationService.java`, `AdminCheckinRequest.java`, tests backend)**:
  - Nuevo endpoint `POST /api/v1/formations/{formationId}/attendances/{userId}/checkin` protegido con `@PreAuthorize("hasAnyAuthority('ADMIN', 'HR_MANAGER')")` y auditoría `ADMIN_CHECKIN_FORMATION` que registra `checkInDate`, `withinWorkingHours`, actualiza el estado `isWorking` del empleado y devuelve la formación actualizada.

### Seguridad & Remediación de Alertas (Dependabot & Trivy)
- **Eliminación integral de paquetes vulnerables y dependencias legadas (`frontend/package.json`, `frontend/package-lock.json`, `WebSocketProvider.js`, `public/swagger/index.js`, `pom.xml`)**:
  - Eliminado `sockjs-client` pasando a WebSocket nativo (`ws://`/`wss://`) directo sobre `/ws` con `@stomp/stompjs`, suprimiendo el warning de política `unload` en Chrome y las alertas de `websocket-driver` (Dependabot #163–#164 / Trivy #150–#151, #154–#156).
  - Eliminado `swagger-ui-react` (~1,5 MB + `dompurify`) delegando `/docs` al Swagger UI nativo del backend en un contenedor seguro sandboxed (`1,54 kB`).
  - Sustituido `source-map-explorer` por `rollup-plugin-visualizer` (`npm run analyze`), eliminando las alertas dev restantes de `glob`/`rimraf` y alcanzando **0 vulnerabilidades totales** en `npm audit` (dev + prod).
  - Actualizados `vitest` y `@vitest/coverage-v8` (`^4.1.12`) resolviendo las alertas críticas y moderadas de `tinypool`, `vitest` y `@vitest/mocker` (Dependabot #155–#159), más override de `cross-spawn` (`^7.1.2`, Dependabot #162).
  - Actualizado el plugin Maven `io.qameta.allure:allure-maven` de `3.1.0` a `3.2.0`.
- **Triaje Trivy sobre Spring Framework 6.2.19 (`.trivyignore`, `SECURITY.md`)**:
  - Documentado `CVE-2026-59281` (`EscapedErrors` XSS, Trivy #152) en `.trivyignore` y `SECURITY.md` como no alcanzable al tratarse de una SPA React con API REST JSON que solo utiliza Thymeleaf para plantillas de correo saliente.

### Modernización de Librerías, Reducción de Bundle y Optimización Backend
- **Unificación de iconos y migración de cámara QR / firma digital (`lucide-react`, `@yudiel/react-qr-scanner`, `signature_pad`, `DynamicIcon.js`, `QrScannerView.js`, `SignaturePadCanvas.js`)**:
  - Unificados 77 archivos de `@fortawesome/*` y `react-icons` hacia `lucide-react` con tree-shaking real (reduciendo `vendor-icons` de `129,5 kB` a `32,9 kB`, ~75 % menos) y eliminado `prop-types`.
  - Sustituido `html5-qrcode` (`345,7 kB`, sin mantenimiento) por `@yudiel/react-qr-scanner` (`QrScannerView.js`, `157,3 kB`, -54 % y soporte `BarcodeDetector` nativo).
  - Sustituido `react-signature-canvas` (alpha) por `signature_pad` (`SignaturePadCanvas.js`) con recorte bounding box de alta densidad.
  - Envoltorio `LazyMotion features={domAnimation} strict` con `m.*` en rutas (`App.js`, `AnalyticsDashboard.js`, `AnalyticsOverviewTab.js`, `ScannerCheckin.js`, `BottomTabBar.js`), logrando una reducción del bundle inicial `index.js` de `410,2 kB` a `311,2 kB` y de 753 a 528 paquetes npm.
- **Carga diferida LAZY y paginación estable Spring Data (`Formation.java`, `FormationService.java`, `ExportRestController.java`, `DatabaseBackupService.java`, `SmartcheckinApplication.java`, `CheckinsTab.js`)**:
  - Cambiadas las colecciones `documentUrls` y `attendances` de `Formation` a `FetchType.LAZY` con `@BatchSize(size = 25)` e inicialización controlada (`Hibernate.initialize`) en `FormationService`, más `@Transactional(readOnly = true)` en exportaciones y respaldos para evitar JOINs cartesianos `EAGER`.
  - Activado `@EnableSpringDataWebSupport(pageSerializationMode = VIA_DTO)` en `SmartcheckinApplication` y lectura compatible `res.data.page?.totalElements ?? res.data.totalElements` en `CheckinsTab.js`.

### Correcciones de Bugs y Optimización
- **Control de errores de autorización Spring Security (`ExceptionHandlerController.java`, `ExceptionHandlerControllerTests.java`)**:
  - Añadido `@ExceptionHandler(org.springframework.security.access.AccessDeniedException.class)` para devolver `403 Forbidden` en rechazos `@PreAuthorize` (incluyendo `AuthorizationDeniedException` en Spring Security 6.5) en lugar de ser interceptados por el manejador global como `500 Internal Server Error`.
- **Sincronización de estado al eliminar asistentes y recarga SPA (`FormationService.java`, `FormationDetailsAdmin.js`)**:
  - `FormationService.removeAttendee` restablece `user.setIsWorking(false)` si el asistente eliminado tenía un check-in abierto y publica `FormationAttendanceEvent`.
  - Sustituido `window.location.reload()` tras publicar una formación desde `FormationDetailsAdmin.js` por `reloadFormation()` para una actualización fluida sin recargar la página.

## [1.6.0](https://github.com/jfpaardoo/smart-checkin-system/releases/tag/v1.6.0) - 2026-12-02

### Nuevas Funcionalidades (Check-out Manual y Descarga/Compartición Directa)
- **Check-out manual completo para empleados y administración (`CheckinRestController.java`, `FormationService.java`, `ScannerCheckin.js`, `CheckoutModal.js`, `FormationDetailsModal.js`, `UserDashboard.js`, `FormationAttendeesTable.js`)**:
  - Soporte bidireccional en `/api/v1/checkins/qr-fichaje`: si el empleado ya tiene entrada abierta en la formación y envía el QR o código manual de 6 dígitos desde el escáner, solicita su firma digital (`202 Accepted` sin consumir el token TOTP aún) y completa el check-out (`SALIDA`) conservando `formationId`.
  - Selector directo de 2 pestañas (**Escanear QR** / **Código Manual**) en `CheckoutModal`, botón directo de **Fichar Salida** en `FormationDetailsModal`, y validación de cierre seguro (mantiene el modal abierto con opción **Cambiar código** si falla).
  - Botón etiquetado **Check-out manual** en la tabla y tarjetas móviles de asistentes (`FormationAttendeesTable.js`).
- **Separación explícita de Descargar y Compartir documentos (`downloadExportFile.js`, `DocumentPreviewModal`, `FormationDetailsModal.js`, `FormationDetailsAdmin.js`)**:
  - `saveBlobFile` ahora ejecuta siempre descarga directa sin secuestrar la acción hacia el menú nativo de compartir en iOS/PWA.
  - Nueva función `shareBlobFile` con Web Share API (`navigator.share`) y fallback automático a descarga directa con notificación informativa si el navegador no soporta compartir archivos.
  - Dos botones diferenciados (**Descargar** y **Compartir**) en el previsualizador de documentos (`DocumentPreviewModal`), en la ficha de detalles del alumno (documentos + diploma PDF) y en la sección de documentación del administrador (`FormationDetailsAdmin.js`).
- **Dock móvil Liquid Glass interactivo con lente/lupa (`BottomTabBar.js`, `common.css`, `BottomTabBar.test.js`)**:
  - Soporte de deslizamiento continuo sobre la cápsula del dock inferior (`PointerEvents` con `touch-action: pan-y`) para cambiar de pestaña arrastrando con feedback háptico, manteniendo el toque directo tradicional.
  - Efecto de lente de cristal líquido con refracción elevada y ampliación tipo lupa sobre icono y texto durante el arrastre/pulsación (`.da-tab-lens-active` en modo claro y oscuro).

### Seguridad & Remediación de Alertas (CodeQL, Trivy, Dependabot)
- **Protección CSRF para SPA en Spring Security 6 (`SecurityConfiguration.java`, `api.js`, `pushNotificationUtil.js`, `SecurityConfigurationTests.java`)**:
  - Activada la protección CSRF con `CookieCsrfTokenRepository.withHttpOnlyFalse()`, `SpaCsrfTokenRequestHandler` y `CsrfCookieFilter` (remediando la alerta High #7 de CodeQL), manteniendo exentos exclusivamente WebSockets, OAuth callback, endpoints públicos sin sesión y clientes Bearer sin cookie `jwt`.
  - Configurado Axios (`XSRF-TOKEN` / `X-XSRF-TOKEN`) y migradas las peticiones `fetch` de notificaciones push (`pushNotificationUtil.js`) a `api`.
  - Endurecido el flujo CSRF para SPA (`api.js`, `logout/index.js`, `WebSocketProvider.js`, `SecurityCsrfIntegrationTests.java`, `api.test.js`): corregida la exención `/api/v1/auth/verify-2fa`, lectura de `CsrfToken.class.getName()` en `CsrfCookieFilter`, bootstrap automático de cookie `XSRF-TOKEN` con reintento único ante `403` CSRF genérico, `logout` vía `api.post` y WebSocket local enrutado por proxy same-origin `/ws`.
- **Eliminación de JWT literales en pruebas E2E (`frontend/e2e/helpers/mockJwt.js` y specs E2E)**:
  - Reemplazados los tokens JWT codificados literalmente en los 5 specs Playwright por el helper dinámico `createMockJwt(...)` (alertas Trivy #145–#149).
- **Parches de dependencias Frontend y triaje Trivy (`frontend/package.json`, `frontend/package-lock.json`, `.trivyignore`, `.github/workflows/trivy.yml`, `SECURITY.md`)**:
  - Actualizados `i18next` (`^27.2.6`) y `react-i18next` (`^18.0.0`) (CVE-2026-63402, Dependabot #153 / Trivy #143), y añadidos overrides para `minimatch` (`^11.0.1`, Trivy #144) y `msw.cookie` (`^0.7.2`, Dependabot #15).
  - Documentadas en `.trivyignore` y `SECURITY.md` las alertas `CVE-2026-47884`, `CVE-2026-47890` y `CVE-2026-59313` sobre Spring Framework `6.2.19` (última versión OSS de Spring Boot `3.5.16`) como no alcanzables al no usar `XsltView` ni endpoints SSE.

### Correcciones de Bugs, Rendimiento y Fluidez UI
- **Corrección de roles y firmas manuales (`FormationRestController.java`, `FormationModals.js`, `SignatureImageHelper.java`, `CertificateGeneratorService.java`)**:
  - Corregido acceso de `HR_MANAGER` para visualizar formaciones en borrador y lista completa de asistentes igual que `ADMIN`.
  - Evitada la carga de imagen rota `/api/v1/signatures/ADMIN_MANUAL_CHECKOUT` en `AttendanceDetailsModal` y en la generación de certificados PDF.
  - Optimizada la verificación de formación alternativa en `FormationService.doCheckoutAttendance` priorizando `findActiveFormationsForToday()`.
- **Fluidez GPU y responsividad móvil (`index.css`, `GlassModal.js`, `FormationModals.js`)**:
  - Eliminado `background-attachment: fixed` y animaciones infinitas de blur en móviles (`<=768px`), reducido radio de blur en desktop (`64px`) y respetado `prefers-reduced-motion`.
  - Contador de bloqueo de scroll para modales anidados en `GlassModal`, uso de `92dvh` / `55dvh` en visores de PDF/imágenes y canvas de firma adaptados a pantallas estrechas.
- **Optimización de consultas SQL, caché JPA, índices V16 y limpieza SonarQube (`AnalyticsService.java`, `UserRepository.java`, `FormationAttendanceRepository.java`, `FormationService.java`, `V16__add_query_performance_indexes.sql`, `UserDashboard.js`, `useFormationDetails.js`)**:
  - Eliminado el fallo a consultas individuales N+1 en `AnalyticsService.executeGetAllUsersAnalytics` cuando la carga por lotes ya se ejecutó.
  - Añadido `JOIN FETCH` en consultas calientes de `UserRepository` (`findByUsername`, `findByEmail`, `findByUsernameOrEmail`, `findByPersonalCode`) y `FormationAttendanceRepository` (`findByUser`, `findByUserId`, `findByUserIdIn`), además de `findByFormationIdAndUserId` directo en `FormationService`.
  - Añadida migración Flyway `V16__add_query_performance_indexes.sql` con 5 índices compuestos para formaciones activas, fechas de check-in, rectificaciones pendientes, auditoría offline y documentos de formación.
  - Añadido debounce de 300ms a las recargas por WebSocket en `UserDashboard.js` y `useFormationDetails.js`, y resueltas todas las alertas SonarQube/IDE en controladores, configuración de seguridad y frontend.
- **Sincronización completa de esquema PostgreSQL con entidades JPA (`V17__sync_jpa_schema_audit_columns_and_sequences.sql`)**:
  - Añadida la secuencia `entity_sequence` (`START WITH 100 INCREMENT BY 50`) y las columnas de auditoría heredadas de `BaseEntity` (`created_at`, `updated_at`) en todas las tablas correspondientes, evitando el fallo de arranque en bases de datos limpias (`column created_at does not exist` en `audit_logs`).
  - Alineados los tipos de columna `platform_statistics.active_formations` (`BIGINT`) y `jwt_blacklisted_tokens.token` (`VARCHAR(1000)`) para compatibilidad estricta con Hibernate `ddl-auto=validate`.
- **Roles estándar en BD limpia y visor de documentos móvil (`V18__seed_standard_authorities.sql`, `UserEditAdmin.js`, `FormationModals.js`, locales i18n)**:
  - Añadida migración Flyway `V18__seed_standard_authorities.sql` para sembrar `EMPLOYEE` y `HR_MANAGER` en `authorities`, y habilitado `HR_MANAGER` en el selector de roles de `UserEditAdmin.js`.
  - Corregido el desbordamiento horizontal de nombres largos con guiones bajos en `DocumentPreviewModal` (`break-all`), eliminado `sandbox` en `<iframe>` `blob:` locales de PDF y añadido aviso dedicado en dispositivos táctiles (`formationDetails.mobilePdfHint` sincronizado en los 8 idiomas).
- **Actualizaciones seguras de dependencias Maven y GitHub Actions (`pom.xml`, `maven-wrapper.properties`, `.github/workflows/`)**:
  - Actualizados `lombok` (`1.18.48`), `jose4j` (`0.9.7`), `bcprov-jdk18on` / `bcpkix-jdk18on` (`1.87`), `jacoco-maven-plugin` (`0.8.16`), `allure-bom` (`3.1.1`), `allure-maven` (`3.1.0`), `pitest-maven` (`1.30.2`), `git-commit-id-maven-plugin` (`10.0.1`) y Maven Wrapper (`3.10.2`).
  - Actualizados en CI `actions/checkout` (`v7`), `actions/setup-java` (`v6`), `actions/cache` (`v6`), `gitleaks/gitleaks-action` (`v3`) y `millionco/react-doctor` (`2.4.0`).

## [1.5.0](https://github.com/jfpaardoo/smart-checkin-system/releases/tag/v1.5.0) - 2026-11-24

### Nuevas Funcionalidades y Correcciones (Formaciones & Documentos)
- **Checkout manual de asistentes por parte de Administradores/RRHH (`FormationRestController.java`, `FormationService.java`, `FormationCheckinFacade.java`, `FormationModals.js`, `FormationAttendeesTable.js`, `FormationDetailsAdmin.js`)**:
  - Nuevo endpoint `POST /api/v1/formations/{formationId}/attendances/{userId}/checkout` protegido con `@PreAuthorize("hasAnyAuthority('ADMIN', 'HR_MANAGER')")` y auditoría `ADMIN_CHECKOUT_FORMATION`.
  - Botón de registro de salida manual en la tabla de asistentes (vista escritorio y móvil) para participantes en estado "En curso" (`checkInDate` sin `checkOutDate`) mientras la formación no esté cerrada, con modal dedicado (`AdminCheckoutModal`) que permite capturar firma opcional o confirmar salida directa.
- **Visualización y descarga de documentos de OneDrive sin inicio de sesión (`FormationRestController.java`, `FormationService.java`, `FormationModals.js`, `FormationDetailsModal.js`, `fileUtils.js`)**:
  - Nuevo endpoint autenticado `GET /api/v1/formations/{id}/documents/download?itemId=...` que valida permisos de acceso del usuario (admin o empleado con check-in / formación cerrada, ocultando hojas oficiales `FOR_99`) y sirve los bytes del documento desde `CloudStorageAdapter.downloadFile(itemId)`.
  - Actualizado `DocumentPreviewModal` y `FormationDetailsModal` para previsualizar PDFs/imágenes y descargar documentos directamente mediante petición autenticada (`blob`) sin redirigir al login de Microsoft OneDrive.

### Seguridad, Autenticación & Hardening
- **Prevención de IP Spoofing en Rate Limiting y Sesiones (`RateLimitFilter.java`, `AuthTokenFilter.java`)**:
  - Eliminada la lectura directa de cabeceras manipulables (`X-Forwarded-For`, `X-Real-IP`); resolución unificada sobre `request.getRemoteAddr()` validado por `server.forward-headers-strategy=framework`.
  - Corrección de `AuthTokenFilter.shouldNotFilter` para excluir exclusivamente `/actuator/health/**` y permitir la autenticación JWT de administradores en `/actuator/prometheus`, `/metrics` e `/info`.
- **Endurecimiento de CSP, CORS y Perfil de Producción (`SecurityConfiguration.java`, `application-prod.properties`, `docker-compose.yml`)**:
  - Restringidas las directivas CSP eliminando el comodín `https:` en `script-src` y los esquemas sin cifrar `http:` / `ws:` en `connect-src`.
  - Eliminado el fallback peligroso `AllowedOriginPatterns("*")` cuando `app.cors.allowed-origins` está vacío.
  - Creado perfil dedicado `src/main/resources/application-prod.properties` (`jwtCookieSecure=true`, `spring.flyway.validate-on-migrate=true`, `spring.h2.console.enabled=false`, `server.shutdown=graceful`) y añadida `JWT_COOKIE_SECURE` en `docker-compose.yml`.
- **Seguridad GitHub Nativa, Trivy, Gitleaks y Dependabot (`.github/`, `.gitleaks.toml`, `SECURITY.md`)**:
  - Activados en el repositorio GitHub *Secret Scanning*, *Push Protection* y *Dependabot Security Updates*.
  - Añadido ecosistema `docker` y agrupación `groups` (`minor`/`patch`) en `.github/dependabot.yml`.
  - Fijado `aquasecurity/trivy-action@v0.36.0` (eliminando `@master`) y ampliados los scanners a `vuln,misconfig,secret`.
  - Endurecida la allowlist de `.gitleaks.toml` y actualizada la política de soporte en `SECURITY.md` a `1.5.x`.

### Frontend: Migración a Vite + Vitest & Limpieza
- **Migración de Create React App (`react-scripts`) a Vite 6 + Vitest 3 (`vite.config.mjs`, `frontend/index.html`, `frontend/package.json`)**:
  - Eliminado `react-scripts: 5.0.1` (eliminando ~20 alertas históricas de Dependabot en herramientas webpack/CRA) junto con `http-proxy-middleware`, `source-map-loader`, `@splidejs/react-splide` y `@tailwindcss/postcss`.
  - Actualizado `react-router-dom` a `^7.18.2` (remediando las alertas de seguridad en `react-router`).
  - Reubicadas las librerías `@testing-library/*` a `devDependencies`, adaptadas las variables `REACT_APP_*` a `import.meta.env` y migradas las 10 suites de pruebas unitarias (49 tests) a Vitest (`vi.*`) con `jsdom`.
  - Actualizado `.github/workflows/frontend-ci.yml` a Node.js 22 y `npm test`.
- **Estabilidad y Enrutamiento (`App.js`, `swrCacheProvider.js`)**:
  - Eliminada la ruta duplicada inalcanzable `/users/:username` en `App.js`.
  - Añadido manejo defensivo con `try/catch` al restaurar la caché SWR desde `sessionStorage` en `swrCacheProvider.js`.

### Rendimiento, Optimización & Docker
- **Optimización Backend & JVM (`AuthTokenFilter.java`, `WebConfig.java`, `FormationRestController.java`, `StringCryptoConverter.java`, `UserDetailsServiceImpl.java`, `AnalyticsService.java`, `application.properties`)**:
  - Eliminado el doble parseo criptográfico de JWT por petición en `AuthTokenFilter` utilizando `jwtUtils.validateAndGetClaims(jwt)` en una sola pasada.
  - Acotado `ShallowEtagHeaderFilter` mediante `FilterRegistrationBean` exclusivamente a endpoints JSON ligeros, excluyendo exportaciones binarias (`/api/v1/exports/*`, `/api/v1/certificates/*`) y descargas de documentos/calendario (`/documents/download`, `/calendar.ics`) para evitar picos de memoria en heap limitado (`320m`).
  - Añadido `Cache-Control: private, max-age=300` en la descarga proxy de documentos de OneDrive y caché revalidable (`no-cache`) para los ficheros de idioma `/locales/**`.
  - Cacheada la clave AES-256 derivada (`SecretKeySpec`) en `StringCryptoConverter`.
  - Configurado `@Transactional(readOnly = true)` en `UserDetailsServiceImpl.loadUserByUsername`, eliminado el fallback `findAll()` en `AnalyticsService.calculateTotalActiveUsers()`, y sustituidas las propiedades HikariCP específicas de MySQL por parámetros nativos de PostgreSQL (`prepareThreshold`, `preparedStatementCacheQueries`, `preparedStatementCacheSizeMiB`).
- **Optimización Frontend & Móvil (`vite.config.mjs`, `downloadExportFile.js`)**:
  - Separación de chunks estables de dependencias (`vendor-react`, `vendor-motion`, `vendor-icons`) en Vite para maximizar el aprovechamiento de la caché del navegador en `/static/**`.
  - Ajustada la descarga de archivos `Blob` en dispositivos móviles (`triggerAnchorDownload`) eliminando `target="_blank"` y ampliando la revocación del `ObjectURL` a 15 segundos.
- **Limpieza de Dependencias Maven & Optimización `Dockerfile` (`pom.xml`, `Dockerfile`)**:
  - Eliminadas dependencias y procesadores sin uso (`javax.cache:cache-api`, `mapstruct-processor`, `lombok-mapstruct-binding`), acotado `spring-boot-devtools` como `runtime`/`optional`, y actualizados `bcprov-jdk18on`/`bcpkix-jdk18on` (`1.86`), `pitest-junit5-plugin` (`1.2.3`), `cyclonedx-maven-plugin` (`2.9.3`) y Node `v22.14.0`.
  - Refactorizado `Dockerfile` a 3 etapas (`node:22-alpine` → `maven:3.9.9-eclipse-temurin-21` → `eclipse-temurin:21-jre-alpine`), corregidos flags JVM (retirando `-XX:+UseStringDeduplication` incompatible con SerialGC y `-XX:TieredStopAtLevel=1`) y habilitado `exec java` para propagación correcta de `SIGTERM`.

## [1.4.2](https://github.com/jfpaardoo/smart-checkin-system/releases/tag/v1.4.2) - 2026-11-14

### Seguridad, Autenticación & Protección de Datos
- **Resolución de IP Real en Rate Limiting (`RateLimitFilter.java`)**:
  - Implementada extracción fiable de la IP del cliente evaluando `X-Forwarded-For`, `X-Real-IP` y `getRemoteAddr()` para evitar colisiones de cuota detrás de proxies inversos.
- **Soporte Unificado de Sesión Cookie + Bearer (`JwtUtils.java`, `AuthController.java`, `UserRestController.java`, `UserSessionRestController.java`)**:
  - Introducido `extractJwtFromRequest(HttpServletRequest)` para extraer el token JWT tanto de la cookie `jwt` como de la cabecera `Authorization: Bearer`.
- **Protección contra Mass-Assignment en Usuarios (`UserRequestDTO.java`, `UserRestController.java`)**:
  - Sustituido el binding directo de la entidad `User` en creación/actualización por `UserRequestDTO` con validación explícita y mapeo seguro.
- **Protección contra Formula Injection en CSV (`AuditController.java`)**:
  - Sanitización de celdas potencialmente ejecutables al exportar registros de auditoría (`/api/v1/audit/csv`).
- **Endurecimiento de Orígenes Dinámicos y Consola H2 (`application.properties`, `application-postgres.properties`, `OAuthStateService.java`)**:
  - Soporte de comodines de puerto (`http://localhost:*`, `http://127.0.0.1:*`) en CORS y validación de orígenes OAuth2 (`OAuthStateService`), y desactivación por defecto de `/h2-console` en perfiles PostgreSQL/producción.
- **Remediación de Vulnerabilidades Críticas/Altas (Trivy & CodeQL) y Actualización de Dependencias (`pom.xml`, `Dockerfile`, `LocalFileSystemService.java`, `FormationRestController.java`, `CloudSettingsRestController.java`, `fileUtils.js`, `FormationModals.js`)**:
  - Actualización de `spring-boot-starter-parent` a `3.5.16`, `thymeleaf` a `3.1.7.RELEASE`, `tomcat-embed-core` a `10.1.61`, `spring-framework` a `6.2.19`, `spring-security` a `6.5.11`, `jackson-bom` a `2.21.8`, `postgresql` a `42.7.14`, `commons-lang3` a `3.18.0`, `log4j2` a `2.25.5`, `logback` a `1.5.34` y `micrometer` a `1.15.12`.
  - Exclusión de `org.asynchttpclient:async-http-client` (y sus dependencias transitivas `netty-*`) en `nl.martijndwars:web-push`, y actualización de paquetes Alpine (`apk upgrade --no-cache`) en el contenedor de ejecución (`Dockerfile`).
  - Sanitización estricta de rutas en `LocalFileSystemService`, validación de `hostname` mediante `URL` en `fileUtils.js` / `FormationModals.js` y ocultación de trazas internas en respuestas HTTP de error.

### Rendimiento, Paginación & PWA
- **Paginación y Búsqueda en Base de Datos (`UserRepository`, `FormationRepository`, `AuditLogRepository`, Services & Controllers)**:
  - Implementada paginación y filtrado indexado en servidor manteniendo retrocompatibilidad cuando `page` no se especifica.
- **Sincronización Dinámica de Caché Service Worker (`generate-version.js`, `sw.js`)**:
  - Sincronización automática de `CURRENT_CACHE_NAME` (`da-cache-vX.Y.Z`) al generar `version.json`, evitando cachés obsoletas tras despliegues.
- **Animaciones Fluidas y Físicas de Muelle en Notificaciones Toast y Navegación (`ToastProvider.js`, `BottomTabBar.js`, `PwaUpdateNotification.js`)**:
  - Migradas las notificaciones *Liquid Glass* y el banner de actualización PWA a `framer-motion` (`AnimatePresence`, físicas `spring`, composición exclusiva GPU `transform`/`opacity` eliminando `clip-path` sobre `backdrop-blur`), gesto *swipe-up* para descartar y soporte `prefers-reduced-motion`.
  - Migrado el indicador deslizante de pestaña activa en `BottomTabBar.js` a `layoutId` con físicas de muelle (`spring`) de 120Hz, eliminando cálculos manuales de porcentaje e inline styles.
- **Migración a Tailwind CSS Puro en Componentes Base y Vistas (`GlassModal.js`, `PageTransition.js`, `GhostLoader.js`, `GlassSearchBar.js`, `GlassDropdown.js`, `GlassButton.js`, `GlassConfirmModal.js`, `SecureImage.js`, `AppNavbar.js`, `ScannerCheckin.js`, `ManualCheckinForm.js`, `CheckoutModal.js`, `AuditDashboard.js`, `App.js`)**:
  - Eliminados bloques `style={{ ... }}` y clases heredadas (`fw-bold`, `btn-primary`, `text-muted`, `d-inline-flex`, `da-ghost-*`) en favor de utilidades puras de Tailwind CSS (`backdrop-blur-2xl`, `overscroll-contain`, `transform-gpu`, esqueletos adaptativos claro/oscuro, contraste oscuro en entrada manual y gradientes con sombras cromáticas).
- **Resiliencia en Pre-carga SWR y Proxy de Desarrollo (`AppNavbar.js`, `App.js`, `setupProxy.js`)**:
  - Captura segura de promesas en `preload` de barra de navegación, desactivación de reintentos en cascada (`shouldRetryOnError: false`) y manejador `onError` JSON `503` en el proxy local ante reinicios en caliente del backend.
- **Observabilidad de Cachés Caffeine y Limpieza de Arranque (`application.properties`, `application-postgres.properties`, `pom.xml`)**:
  - Activado `recordStats` en cachés Caffeine para exposición de métricas en Micrometer/Prometheus, eliminado el dialecto explícito deprecado `PostgreSQLDialect` en Hibernate 6 y actualizado el artefacto Maven `allure-jupiter`.
- **Limpieza de Metadatos OpenAPI (`application.properties`, `OpenApiConfiguration.java`)**:
  - Depuración y ordenación de la configuración de documentación OpenAPI.

### Calidad de Software, Testing & CI/CD
- **Cobertura de Pruebas Frontend (`offlineQueue.test.js`, `ManualCheckinForm.test.js`)**:
  - Añadidas pruebas unitarias para la cola offline en IndexedDB (guardado idempotente, `formatLocalISO`, sincronización por lotes y fallback secuencial) y el formulario de fichaje manual.
- **Validador de Paridad i18n (`frontend/scripts/check-i18n.js`, `npm run i18n:check`)**:
  - Verificación automatizada de paridad de claves entre los 8 idiomas oficiales (`es`, `en`, `fr`, `de`, `pt`, `pl`, `ro`, `bg`).
- **Pipeline Frontend CI (`.github/workflows/frontend-ci.yml`)**:
  - Flujo de GitHub Actions para validar paridad i18n, ejecutar tests unitarios de React y verificar el build de producción en cada PR/push.
- **Resolución de Incidencias SonarQube y Estabilización de Tests**:
  - Resueltas alertas `java:S107`, `java:S2143`, `java:S1168`, `java:S1125` y advertencias de null-safety; alineados `AuthControllerTests`, `UserSessionServiceTests` y `AutoCheckoutScheduledServiceTests`.
- **Guía Operativa del Repositorio (`AGENTS.md`)**:
  - Documentación integral de arquitectura, estándares de código, comandos y protocolo de lanzamiento.

## [1.4.1](https://github.com/jfpaardoo/smart-checkin-system/releases/tag/v1.4.1) - 2026-11-04

### Seguridad, Autenticación & Calidad de Código
- **Corrección en Flujo de Eliminación de Cuenta (`UserRestController.java`, `UserControllerTests.java`)**:
  - Ajustada la validación en `DELETE /api/v1/users/me` para permitir la eliminación de cuenta a la sesión autenticada tras la confirmación explícita del usuario (`ELIMINAR`), manteniendo la verificación estricta de contraseña únicamente cuando sea provista.
  - Añadida cobertura de pruebas unitarias completa (`UserControllerTests`) para escenarios con contraseña correcta, incorrecta y sin contraseña.
  - Resueltas las incidencias de SonarQube `java:S3358` (operaciones ternarias anidadas en `password`) y `java:S1066` (fusión de condicionales en `2fa/setup`).
- **Seguridad en Exportación de Auditoría (`ExportRestController.java`)**:
  - Restringido el endpoint `/api/v1/exports/audit/{format}` exclusivamente al rol `ADMIN` (`@PreAuthorize("hasAuthority('ADMIN')")`), garantizando el principio de mínimo privilegio y alineación total con `SecurityConfiguration`.

### Rendimiento & Optimización Backend ↔ Frontend
- **Optimización de Consulta de Plantilla Activa (`AnalyticsService.java`, `UserRepository.java`)**:
  - Reemplazada la iteración y filtrado en memoria de toda la tabla de usuarios (`userRepository.findAll()`) por una consulta JPQL agregada directa e indexada `countActiveEmployees()`, reduciendo la latencia y el consumo de memoria heap en cálculos analíticos de formaciones.
  - Resuelta la incidencia SonarQube `java:S3358` en la resolución de correo de usuario en analíticas.
- **Optimización y Estabilidad en Conexión STOMP WebSocket (`WebSocketProvider.js`)**:
  - Implementada comparación de identidad de usuario antes de reconectar, eliminando desconexiones y reconexiones redundantes del cliente STOMP ante eventos de `auth-change` o modificaciones en `localStorage`.

### Interfaz de Usuario, PWA & Sincronización Offline
- **Métricas y Selección Dinámica en el Centro de Formación (`home/index.js`)**:
  - Corregida la métrica de Formaciones Asistidas para contabilizar únicamente asistencias con entrada registrada (`checkInDate != null`), ignorando convocatorias futuras no asistidas.
  - Corregida la referencia de firma (`a.signature`) en el cómputo de cursos completados y certificados emitidos.
  - Ordenación cronológica ascendente por `formationDate` para la selección de la Próxima Sesión Convocada, priorizando sesiones en curso y excluyendo cursos ya finalizados o cerrados.
  - Corregido el bug de evaluación de valor cero en la tasa de asistencia (`attendanceRate != null`) en el panel de supervisión de personal.
- **Integridad de Zona Horaria en Sincronización Offline (`offlineQueue.js`)**:
  - Implementada la utilidad `formatLocalISO` para preservar la hora local real del dispositivo (`YYYY-MM-DDTHH:mm:ss`) al procesar lotes offline (`/checkins/offline-batch`), evitando desfases de 1 a 2 horas provocados por la conversión UTC truncada.
- **Versionado PWA**:
  - Actualizados los artefactos de versionado a `1.4.1` en `pom.xml`, `package.json`, `package-lock.json` y `version.json`.

## [1.4.0](https://github.com/jfpaardoo/smart-checkin-system/releases/tag/v1.4.0) - 2026-11-01

### Interfaz de Usuario, PWA & Experiencia Móvil
- **Dock de Navegación Móvil de Cristal Líquido (Liquid Glass Dock) (`BottomTabBar.js`, `BottomTabBar.test.js`, `App.css`)**:
  - Implementada barra inferior de navegación flotante centrada tipo dock (`max-w-md mx-auto`) con estética *Liquid Glass* (`backdrop-blur-xl`, bordes translúcidos, adaptabilidad total a modo claro y oscuro).
  - Cápsula indicadora deslizante fluida (`da-tab-sliding-capsule`) que se desplaza horizontalmente entre pestañas usando transiciones aceleradas por hardware y curvas bezier suaves (`cubic-bezier(0.25, 1, 0.5, 1)`), eliminando parpadeos y cortes bruscos.
  - Sincronización reactiva inmediata con el ciclo de vida de la sesión (`window.addEventListener('auth-change')` y `'storage'`), actualizando roles y opciones de navegación en tiempo real sin recargas de página.
  - Menú adaptativo y contextual según rol:
    - **ADMIN**: Inicio (`/`), Formaciones (`/formations`), QR Aula (`/qr-generator`), Perfil (`/profile`) (eliminada la opción redundante de fichaje para administradores).
    - **HR_MANAGER**: Inicio (`/`), Formaciones (`/formations`), Analíticas (`/analytics`), Perfil (`/profile`).
    - **EMPLOYEE**: Inicio (`/`), Fichar (`/checkin`), Mis Cursos (`/dashboard`), Perfil (`/profile`).
  - Cobertura completa de pruebas unitarias (`BottomTabBar.test.js`) con verificación de renderizado condicional por rol, reactividad ante autenticación y eventos táctiles con feedback sonoro/háptico.
- **Rediseño Integral de la Página de Inicio (Home Hub: Employee & Staff) (`home/index.js`)**:
  - Reemplazo del diseño redundante de fichaje por dos centros de control específicos según el rol del usuario conectado:
    - **Centro de Formación del Empleado (`EmployeeTrainingHub`)**:
      - Tarjetas de estado con 3 métricas formativas clave: Formaciones Asistidas, Formaciones Completadas y Certificados Emitidos.
      - Tarjeta interactiva de Próxima Sesión Convocada con formateo dinámico de fecha/hora localizado (`toLocaleDateString` con el idioma activo), sede, instructor responsable y enlace directo de acceso.
    - **Centro de Supervisión y Mando (`StaffSupervisionHub`)**:
      - Tarjetas de monitorización operativa en tiempo real con 3 métricas de gestión: Convocatorias Activas, Horas Promedio por Empleado y Tasa Global de Asistencia.
      - Cuadrícula de acciones prioritarias de administración (Generación de QR, Convocatorias, Analíticas y Exportes, Gestión de Plantilla) y accesos directos de auditoría y configuración cloud.
  - Enrutamiento robusto con comodín de redirección segura (`<Route path="*" element={<Navigate to="/" replace />} />`) para rutas inexistentes.

### Internacionalización (i18n)
- **Sincronización Completa de Idiomas (`frontend/public/locales/`)**:
  - Incorporadas y sincronizadas todas las nuevas claves de navegación, centros de control, instructores y fechas programadas a través de los 8 idiomas oficiales soportados: Español (`es`), Inglés (`en`), Francés (`fr`), Alemán (`de`), Portugués (`pt`), Polaco (`pl`), Rumano (`ro`) y Búlgaro (`bg`).

### Seguridad & Autenticación Reforzada
- **Corrección de Bypass en Autenticación Biométrica WebAuthn (`webauthnUtil.js`, `AuthController.java`)**:
  - Mitigado el fallo silencioso en el flujo de credenciales WebAuthn mediante validación forzada en el backend con challenge criptográfico no reutilizable.
  - Soporte de *Step-Up Authentication* para operaciones sensibles (exportación masiva de actas, modificación de configuraciones de nube y cambios de roles de usuario).
- **Protocolo de Sincronización Offline Anti-Manipulación (`OfflineQueue.js`, `AttendanceSyncController.java`)**:
  - Validación de integridad mediante firma HMAC-SHA256 en lotes de sincronización offline, impidiendo la alteración local de marcas temporales y coordenadas GPS.
  - Ventana máxima defensiva de sincronización offline de 72 horas para rechazar asistencias manipuladas retroactivamente.
- **Defensa ante Ataques de Denegación de Servicio (DoS)**:
  - Implementada protección contra *Zip Bomb* en descompresión de paquetes documentales mediante límites de ratio de compresión y tamaño máximo expandido.
  - Mitigación de fugas de memoria (OOM) en exportación de actas mediante streaming directo hacia el cliente sin buffering en memoria heap.
- **Mecanismos de Respaldo y Gestión de Sesiones**:
  - Sistema de códigos de respaldo (*Backup Codes*) de un solo uso para recuperación segura ante pérdida de dispositivo 2FA TOTP.
  - Revocación masiva de tokens y sesiones concurrentes tras cambios de credenciales de seguridad.
  - Migración Flyway `V15` con índices optimizados en base de datos para consultas de sesión concurrentes y mitigación de contención.

### Configuración, DevOps & Portabilidad
- **Portabilidad de Entornos en PostgreSQL (`application.properties`, `application-postgres.properties`)**:
  - Parametrizado el puerto de conexión a `${POSTGRES_PORT:5432}`, permitiendo despliegues inmediatos en contenedores Docker y canalizaciones CI/CD estándar sin modificar variables, manteniendo compatibilidad total con entornos locales en puerto alternativo (`15432`).
  - Saneamiento de variables y eliminación de secretos estáticos en `.env.example`.
- **Automatización de Versionado PWA**:
  - Actualización del artefacto `version.json` a `1.4.0` para control instantáneo de versión en clientes Service Worker y PWA.

---

## [1.3.0](https://github.com/jfpaardoo/smart-checkin-system/releases/tag/v1.3.0) - 2026-10-01

### Seguridad, Privacidad & Aislamiento de Documentos
- **Aislamiento en Almacenamiento en la Nube (`CloudStorageAdapter.java`, `OneDriveAdapterImpl.java`)**:
  - Diseñado e implementado el método `uploadOfficialSheet` para almacenar las actas oficiales de asistencia y firmas (FOR-99) en una ruta privada restringida (`/ba/formations/{folder}/official_sheets/{filename}`) sin generar enlaces anónimos de descarga pública ni compartirlos fuera del entorno corporativo.
- **Desvinculación de Documentación Pública de Cursos (`ExportRestController.java`, `FormationRestController.java`)**:
  - Eliminada la adición automática de actas FOR-99 a la colección `formation.getDocumentUrls()`, impidiendo que los empleados visualicen o descarguen las actas que contienen firmas digitalizadas y datos personales del resto de compañeros.
  - Añadido filtro defensivo a nivel de endpoint REST en `FormationRestController` para garantizar que ninguna URL con destino a carpetas privadas u oficiales (`official_sheets`, `FOR-99`) se exponga en las consultas de formación.
- **Saneamiento Retroactivo de Base de Datos (`V13__remove_for99_from_formation_documents.sql`)**:
  - Creada y ejecutada la migración Flyway `V13__remove_for99_from_formation_documents.sql` en PostgreSQL, purgando de forma permanente todos los registros históricos de actas FOR-99 filtradas en la tabla `formation_documents`.
  - Pruebas unitarias de aislamiento y exportación validadas al 100% en `ExportRestControllerTests` y `OneDriveAdapterImplTests`.

### Añadido (Features) & Rediseño de Diplomas
- **Rediseño Ejecutivo del Diploma / Certificado de Empleados (`CertificateGeneratorService.java`, `CertificateGeneratorServiceTests.java`)**:
  - **Identidad Corporativa y Estética Ejecutiva**: Adaptación visual completa a los colores de Distribution Academy y BA Glass (`#0F172A` Slate Marino, `#C59B27` Oro Noble, `#8A9E22` Verde Corporativo y fondos neutros `#F8FAFC`).
  - **Marco Vectorial y Marca de Agua**: Marco perimetral doble con esquinas geométricas grabadas y marca de agua circular de seguridad concéntrica en A4 apaisado.
  - **Identificación y Acreditación Completa**:
    - Cabecera con badge `● DISTRIBUTION ACADEMY ●`, título principal `CERTIFICADO DE APROVECHAMIENTO` y subtítulo de acreditación continua.
    - Identificación del alumno con nombre, código de empleado, localizador personal y razón social de la empresa (`BA Glass Spain SAU`).
    - Tarjeta destacada de la formación con barra de acento lateral y descripción detallada del curso formativo.
    - Cuadrícula de 4 tarjetas con metadatos clave: fecha de emisión, cálculo dinámico de horario y duración (`Duration.between`), sede o centro (`location`) y formador o tutor responsable (`trainer`).
    - Mesa de validación y firmas a 3 columnas: firma del alumno, tarjeta central con Sello Digital Oficial (`SMART CHECK-IN VERIFIED`) y firma digitalizada del formador o tutor (obtenida desde `formation.trainerSignature`).
    - Pie de seguridad criptográfica con sello SHA-256 auditado y cláusula de acreditación laboral para auditorías.
  - Pruebas unitarias de generación de diplomas y controladores (`CertificateGeneratorServiceTests`, `CertificateControllerTests`) verificadas con 16/16 pruebas superadas.

### Interfaz de Usuario, PWA & Experiencia Móvil
- **Banner Flotante de Cristal Líquido (Liquid Glass PWA Banner) (`PwaTopBanner.js`, `PwaTopBanner.test.js`)**:
  - Rediseño visual del banner superior de instalación de la PWA mediante cápsula unificada centrada con efecto glassmorphism (`backdrop-blur-md`).
  - Integrado en el flujo del documento (`relative`) para desplazar de forma natural y limpia la barra de navegación (`AppNavbar`) sin solapamientos ni superposiciones de contenido.
  - Adaptabilidad total a modo claro (`bg-white/80`, `border-slate-200/80`) y modo oscuro (`bg-slate-900/80`, `border-[#b3c34c]/20`).
  - Botón de instalación con microinteracciones de escala, gradiente corporativo `#8a9e29`/`#b3c34c`, badge de disponibilidad y cierre accesible.
  - Cobertura completa de pruebas unitarias en `PwaTopBanner.test.js` (4/4 pruebas superadas).

### Autenticación, Correos & Tareas Programadas
- **Soporte de Recuperación por Usuario o Correo Electrónico (`ForgotPassword.js`, `ForgotPasswordRequest.java`, `AuthController.java`)**:
  - Habilitada la opción de solicitar enlace de recuperación de contraseña ingresando indistintamente el **nombre de usuario** o el **correo electrónico**.
  - Eliminada la restricción estricta `@Email` en `ForgotPasswordRequest` para permitir identificadores de usuario alfanuméricos.
  - Resolución automática en `UserService.findUser` mediante `findByUsernameOrEmail`.
  - Configuración explícita del remitente corporativo `setFrom(mailFrom)` en `AuthController.java` para prevenir rechazos en proveedores SMTP como Brevo/Gmail.
  - Registro de trazas (`logger.info`) del enlace de recuperación en el log del backend para facilitar la verificación inmediata y depuración de envíos.
  - Actualizadas las traducciones multiidioma (`bg`, `de`, `en`, `es`, `fr`, `pl`, `pt`, `ro`) del formulario de recuperación.
- **Notificación por Correo de Aprobación de Cuenta (`UserRestController.java`)**:
  - Implementado el envío automático de correo transaccional cuando un administrador aprueba una cuenta pendiente, permitiendo al empleado saber de inmediato que su cuenta está activa.
  - El correo incluye el saludo personalizado con nombre y apellidos, el nombre de usuario asignado y el enlace directo al formulario de inicio de sesión (`/login`).
  - Cobertura dual de activación: el correo se despacha tanto desde el endpoint directo de aprobación rápida (`PUT /api/v1/users/{userId}/approve`) como al editar y marcar como aprobado a un usuario desde la administración (`PUT /api/v1/users/{userId}`).
- **Fiabilidad y Remitente en Envíos de Correo (`UserRestController.java`, `AuthController.java`)**:
  - Configurada la cabecera `mailMessage.setFrom(mailFrom)` en los envíos de códigos de configuración 2FA (`setupTwoFactor`) y en los correos de aprobación de cuenta (`sendApprovalEmail`), asegurando que todos los correos del sistema posean remitente corporativo válido y registren trazas descriptivas de éxito o error en consola.
- **Limpieza Automatizada de Tokens Expirados (`PasswordResetService.java`, `PasswordResetTokenRepository.java`, `DataRetentionScheduler.java`)**:
  - Añadida tarea programada horaria `@Scheduled(cron = "0 0 * * * *")` para purgar tokens de recuperación de contraseña que hayan superado los 15 minutos de caducidad.
  - Verificada la ejecución periódica de la tarea de retención de datos RGPD (`DataRetentionScheduler`), eliminando registros de auditoría (> 1 año) y fichajes/formaciones (> 4 años).
  - Añadidas pruebas unitarias completas en `DataRetentionSchedulerTests` y `PasswordResetServiceTests` con 100% de éxito.

### Calidad de Código & Saneamiento del IDE
- **Eliminación de Promesas Flotantes (`PwaUpdateNotification.js`)**:
  - Resueltas las advertencias del linter sobre promesas no capturadas mediante el operador `void checkVersion()`.
- **Limpieza de Supresiones del Compilador (`DatabaseBackupService.java`)**:
  - Retirada la anotación `@SuppressWarnings("null")` redundante, limpiando el reporte de problemas del IDE.
- **Refactorización de Expresiones y Nomenclatura Sonar (`UserRestController.java`, `PasswordResetServiceTests.java`, `SecurityRegressionTests.java`)**:
  - Desacoplado el operador ternario anidado en `sendApprovalEmail` de `UserRestController` para una resolución limpia y legible de la URL base del frontend.
  - Normalizada la nomenclatura de métodos de prueba en `PasswordResetServiceTests` a camelCase estándar (`testValidatePasswordResetTokenValid`, `testValidatePasswordResetTokenExpired`, `testValidatePasswordResetTokenNotFound`).
  - Eliminados los campos de clase no utilizados `totpService` y `userService` en `SecurityRegressionTests`, reduciendo su alcance a variables locales del método de inicialización `setUp`.
- **Blindaje Antifraude y Consumo Atómico de Tokens TOTP (`TotpService.java`)**:
  - Incorporada la operación atómica `consumeTokenIfAvailable` y reversión de clave `releaseTokenForUser` mediante `putIfAbsent` en la caché de un solo uso (RFC 6238), blindando la validación del segundo factor frente a peticiones concurrentes del mismo código.

### Añadido (Features) & Arquitectura de Software
- **Ciclo de Vida de Fichajes Olvidados (Auto Check-out & Rectificación Transaccional) (`AutoCheckoutScheduledService.java`, `Checkin.java`, `CheckinRepository.java`, `CheckinRestController.java`, `RectifyCheckinRequest.java`)**:
  - **Tarea Programada (`AutoCheckoutScheduledService.java`)**: Ejecución periódica mediante `@Scheduled(cron = "${smartcheckin.autocheckout.cron:0 0 * * * *}")` que identifica fichajes abiertos de entrada (`ENTRADA`) con más de 12 horas de antigüedad cuyo usuario continúa en estado `isWorking = true`.
  - **Salida Provisional Automática (Stale Checkout)**: Registra automáticamente un fichaje de `SALIDA` con hora estimada al límite de jornada estándar (8 horas tras la entrada), marca el registro con `isAutoCheckout = true`, `isRectified = false`, actualiza el estado del trabajador a `user.setIsWorking(false)` y despacha una notificación transaccional multicanal informando de la jornada cerrada provisionalmente.
  - **Listado de Rectificaciones Pendientes (`GET /api/v1/checkins/pending-rectifications`)**: Endpoint securizado para que el trabajador autenticado consulte sus salidas provisionales pendientes de confirmación.
  - **Confirmación y Rectificación con Firma Digital (`POST /api/v1/checkins/{id}/rectify`)**: Endpoint para que el empleado rectifique sus horas reales de salida, adjuntando rúbrica digital y notas justificativas. La operación persiste la firma en el servicio de almacenamiento de rúbricas (`SignatureStorageService`), actualiza `rectifiedCheckOutDate`, marca `isRectified = true` y remite confirmación de auditoría.
- **Auditoría, Consolidación y Migración de Base de Datos Flyway (`V1__init_schema.sql`, `V10__add_autocheckout_and_rectification_to_checkins.sql`)**:
  - **Sincronización de Esquema Inicial (`V1__init_schema.sql`)**: Corregida la definición de la tabla `checkins` con las columnas formales `check_in_date` y `check_in_type`, previniendo errores de columna inexistente al ejecutar migraciones posteriores de índices (`V2`, `V8`) sobre bases de datos limpias.
  - **Migración Flyway V10 (`V10__add_autocheckout_and_rectification_to_checkins.sql`)**:
    - Bloque condicional PL/pgSQL para normalización y renombrado automático de columnas legacy (`timestamp` / `type` a `check_in_date` / `check_in_type`).
    - Nuevas columnas de ciclo de vida de fichajes en `checkins`: `is_auto_checkout`, `is_rectified`, `rectified_checkout_date` y `rectification_notes`.
    - Índices compuestos de aceleración: `idx_checkins_auto_checkout_pending` y `idx_checkins_type_date`.
    - Consolidación idempotente (`IF NOT EXISTS`) de tablas auxiliares (`departments`, `user_sessions`, `formation_documents`, `user_2fa_backup_codes`) y columnas de seguridad en `appusers`, `audit_logs`, `jwt_blacklisted_tokens`, `user_passkeys`, `cloud_settings` y `platform_statistics`.

- **Consistencia Transaccional, Modo Offline y Desacoplamiento (Fase 2: P2)**:
  - **Transacción Atómica y Estado Derivado del Empleado (`CheckinService.java`, `CheckinRepository.java`, `CheckinRestController.java`)**:
    - Consolidado el proceso de registro de fichajes en una transacción atómica con nivel de aislamiento `READ_COMMITTED` (`executeTransactionalCheckin`).
    - El estado laboral del empleado y la alternancia de tipo de fichaje (`ENTRADA` / `SALIDA`) se deducen a partir del último registro persistido en base de datos (`findFirstByUserIdOrderByCheckInDateDesc`), eliminando condiciones de carrera y discrepancias de estado por dobles clics.
  - **Rediseño del Modo Offline con Sellado Criptográfico (`OfflineCheckinRequest.java`, `Checkin.java`, `CheckinRestController.java`, `V11__add_offline_checkin_fields.sql`)**:
    - Implementado endpoint `POST /api/v1/checkins/offline-batch` para la sincronización segura de fichajes registrados sin conectividad.
    - Preservación y sellado de la marca temporal de captura original (`offlineTimestamp`), coordenadas de geoposicionamiento, firma digital y hash del código QR (`offlineQrHash`), con persistencia del flag de auditoría `isOffline = true`.
    - Migración Flyway `V11__add_offline_checkin_fields.sql` con índices optimizados para consulta y conciliación de fichajes diferidos.
  - **Desacoplamiento de Entidades y Capa DTO de Salida (`UserResponseDTO.java`, `CheckinResponseDTO.java`, `FormationSummaryDTO.java`, `User.java`)**:
    - Diseñados DTOs de salida para desacoplar las entidades JPA de la capa REST, suprimiendo la revelación de contadores de seguridad internos (`failedLoginAttempts`, `accountLockedUntil`) y optimizando el tamaño de payload al no serializar firmas Base64 de 80 KB en resúmenes de formación.
    - Anotados campos de fuerza bruta en `User.java` con `@JsonIgnore` para garantizar la privacidad y robustez del modelo de usuario.
  - **Normalización Temporal con Zona Horaria Explícita (`FormationService.java`, `CheckinService.java`)**:
    - Normalizadas las resoluciones temporales en los dominios de formación y fichaje para utilizar explícitamente `ZoneId.systemDefault()`, eliminando ambigüedades de zona horaria del entorno.
- **Refactorización Integral, Modularización y Sincronización del Frontend (`frontend/src/`)**:
  - **Unificación y Consolidación de Utilidades (`src/util/` vs `src/utils/`)**:
    - Eliminada la carpeta duplicada `src/utils/` consolidando toda la lógica de soporte en una estructura única bajo `src/util/`.
    - Fusionadas las utilidades dispersas `dateTimeUtil.js` y `dateUtils.js` en un módulo unificado `src/util/dateUtils.js` que centraliza `calculateDuration`, `formatDate` y `formatDuration`.
    - Migrado `fileUtils.js` a `src/util/fileUtils.js` y actualizadas todas las rutas de importación en los componentes de usuario, analíticas y administración.
  - **Sincronización Offline Atómica por Lotes (`src/util/offlineQueue.js`)**:
    - Integrado el nuevo endpoint transaccional `POST /api/v1/checkins/offline-batch` en la cola de sincronización de IndexedDB (`syncOfflineCheckins`).
    - Los registros pendientes almacenados sin red se envían en un único lote atómico al recuperar la conectividad, reduciendo la latencia de red y preservando un fallback secuencial para aislar fichajes individuales rechazados.
  - **Descomposición de Componentes Gigantes del Frontend**:
    - **Panel Generador de Códigos QR (`QRGeneratorAdmin.js`)**: Descompuesto de 888 líneas a 216 líneas, delegando responsabilidades a módulos cohesivos y reutilizables:
      - Hooks dedicados: `useScreenWakeLock.js` (bloqueo de suspensión de pantalla), `useAdminGeolocation.js` (triangulación escalonada de GPS del administrador) y `usePresenterShortcuts.js` (atajos de teclado para modo proyector/pantalla completa).
      - Componentes visuales especializados: `QRDisplayArea.js` (renderizado QR con láser SafeTix y marcas forenses), `PINDisplaySection.js` (contador regresivo y copia con portapapeles y respuesta háptica), `AdminControlsBadges.js` (indicadores de estado y GPS) y `FullscreenModal.js` (proyección a pantalla completa con modo linterna/cine).
      - Utilitarios de dominio: `qrUtils.js` (construcción de payloads dinámicos y formateo de etiquetas).
    - **Modal de Exportación Avanzada (`AdvancedExportModal.js`)**: Aligerado de 637 líneas aislando las constantes de configuración, mapeos de tipo de informe/formatos y generadores de query params en `exportModalConfig.js`.
    - **Selector Geográfico de Ubicaciones (`LocationMapPicker.js`)**: Aligerado de 581 líneas desacoplando las consultas a las APIs de geocodificación de Nominatim y Photon, el reverse geocoding y el diseño del marcador SVG en `locationPickerUtils.js`.

- **Remediación Integral de Seguridad, Concurrencia y Auditoría (Auditoría C1-C5, A1-A8, P0s)**:
  - **C1: Verificación de Desafío 2FA de Uso Único y Aislamiento de Propósito (`AuthController.java`, `JwtUtils.java`)**:
    - `mfaToken` de uso único emitido con expiración estricta de 5 minutos y claim de propósito específico `purpose=mfa_pending`. Consumo inmediato tras verificación para impedir repetición o reutilización dentro de la ventana de validez.
  - **C2: Blindaje de CAPTCHA y Sincronización de Variables de Entorno (`docker-compose.yml`, `CaptchaService.java`)**:
    - Eliminado cualquier bypass por defecto en producción. Homologadas las variables de entorno de despliegue en `docker-compose.yml` (`APP_CAPTCHA_SECRET`, `APP_ENCRYPTION_SECRET`, `SMARTCHECKIN_APP_TOTPSECRET`, `TOTP_SECRET`) garantizando arranque fail-fast ante configuraciones incompletas.
  - **C3: Restricción Estricta de Creación Directa de Fichajes (`CheckinRestController.java`)**:
    - Protegido el endpoint directo `POST /api/v1/checkins` con `@PreAuthorize("hasAnyAuthority('ADMIN', 'HR_MANAGER')")`. Empleados tienen vetado el endpoint directo y deben fichar por flujo seguro QR/TOTP o lote offline autenticado.
  - **C4: Eliminación Total de Fallback a Códigos de Personal del Cliente (`FormationCheckinFacade.java`)**:
    - Para empleados y usuarios no administrativos, el sistema extrae estrictamente `currentUser.getPersonalCode()` de la sesión autenticada. Se ha eliminado por completo el fallback que aceptaba `request.getPersonalCode()`; si el usuario carece de código personal, la petición se deniega inmediatamente sin aceptar datos externos.
  - **C5: Neutralización de Coordenadas de Geofencing del Lado Cliente (`CheckinRestController.java`)**:
    - Se descartan `adminLat` y `adminLng` enviados por el navegador. El centro de la geocerca se resuelve con autoridad desde el servidor (coordenadas seguras del terminal TOTP activo o coordenadas corporativas persistidas en base de datos).
  - **A1: Rate Limiting Robusto sin Falsificación de Cabeceras (`RateLimitFilter.java`)**:
    - El filtro de limitación de tasa ya no lee directamente la cabecera `X-Forwarded-For` manipulable por el cliente. Utiliza `request.getRemoteAddr()`, resuelta y saneada de forma segura por el servidor tras la validación de proxies de confianza de Spring Boot / Tomcat.
  - **A2: Erradicación de Escaneo Exhaustivo con `findAll()` en QR (`CheckinRestController.java`)**:
    - Eliminados los recorridos en masa de la base de datos durante la resolución y gestión de errores de QR. La consulta se restringe por ID primario y ventana activa de formación, mitigando vectores de denegación de servicio (DoS).
  - **A3: Fail-Fast Robusto de Secretos TOTP y Configuración Productiva (`TotpService.java`)**:
    - Verificación de perfil de producción mediante `Environment.acceptsProfiles(Profiles.of("prod", "production"))` en lugar de llamadas a propiedades de sistema. Compatibilidad transparente con la variable Docker `TOTP_SECRET` y detención inmediata del arranque si el secreto es inseguro o inexistente.
  - **A4: Blindaje de Canales WebSocket STOMP y Actuator (`WebSocketConfig.java`, `SecurityConfiguration.java`)**:
    - Endpoints de Actuator restringidos a administradores (`/actuator/health` público).
    - Incorporado `ChannelInterceptor` en `WebSocketConfig` para interceptar comandos STOMP `SUBSCRIBE` y autorizar suscripciones por rol: topics sensibles (`/topic/audit`, `/topic/alerts`, `/topic/users`, `/topic/statistics`) reservados a `ADMIN`, y notificaciones privadas (`/topic/notifications/{username}`) restringidas al usuario propietario.
  - **A5: Integridad Criptográfica AES-256 GCM sin Fallback Silencioso (`StringCryptoConverter.java`)**:
    - Cifrado versionado `v1:{iv}:{ciphertext}` con clave derivada de 256 bits mediante SHA-256. Excepción explícita `SecurityException` ante fallos de autenticación de bloques GCM o datos corruptos.
  - **A6: Endurecimiento de Política de Contraseñas y Duración de Sesión (`SignupRequest.java`, `ResetPasswordRequest.java`, `ChangePasswordRequest.java`)**:
    - Longitud mínima de contraseña elevada a 12 caracteres conforme a las guías NIST SP 800-63B / OWASP, en conjunto con verificación HIBP y BCrypt.
  - **A7: Inmutabilidad Criptográfica de la Cadena de Auditoría (`AuditLog.java`, `AuditService.java`)**:
    - Verificación estricta del bloque génesis (`GENESIS_PREVIOUS_HASH`) para detectar cualquier alteración en el primer registro de la cadena.
    - Prohibición de sobrescritura automática destructiva de logs ante inconsistencias en arranque (preservación de evidencia forense para análisis de brechas).
  - **A8: Respaldo y Restauración Completa de Base de Datos (`DatabaseBackupService.java`)**:
    - Incorporada la entidad `Checkin` al paquete de exportación y restauración (`KEY_CHECKINS = "checkins"`), asegurando que los fichajes laborales formen parte del plan de contingencia y disaster recovery.
  - **P0: Lote de Fichajes Offline Atómico y Anti-Fraude (`CheckinService.java`, `OfflineCheckinRequest.java`)**:
    - Transacción atómica integral `@Transactional(rollbackFor = Exception.class)` para el procesamiento de lotes offline (`processOfflineBatch`), evitando persistencias parciales.
    - El servidor deriva el tipo de fichaje (`checkInType`) del último estado en base de datos, ignorando el tipo enviado por el cliente.
    - Validación rigurosa de `qrHash` (mínimo 16 caracteres), prevención de replay con `existsByOfflineQrHashAndUserId`, idempotencia por `offlineEventId` y acotación temporal estricta (rechazo de marcas temporales futuras o con más de 72 horas de antigüedad).
  - **P0: Securización del Endpoint de Asistencia a Formaciones (`FormationRestController.java`)**:
    - Endpoint `POST /api/v1/formations/{id}/attend` blindado exclusivamente para administradores (`@PreAuthorize("hasAuthority('ADMIN')")`). Empleados no pueden eludir la lectura de QR, TOTP y geocerca.
  - **Concurrencia: Bloqueo Pesimista en Fichajes Concurrentes (`UserRepository.java`, `CheckinService.java`)**:
    - Consulta `findAndLockByUsername` con `@Lock(LockModeType.PESSIMISTIC_WRITE)` sobre el agregado `User` durante el registro de fichajes, garantizando aislamiento total y eliminando condiciones de carrera por peticiones simultáneas.
  - **TOTP: Consumo Atómico Anti-Replay (`TotpService.java`)**:
    - Garantía atómica de consumo único mediante `asMap().putIfAbsent()` en la caché de Caffeine, impidiendo que peticiones paralelas validen el mismo token.

### Rendimiento & Optimización
- **Eliminación del Cuello de Botella N+1 en Analíticas de Recursos Humanos (`AnalyticsService.java`, `CheckinRepository.java`, `FormationAttendanceRepository.java`)**:
  - Sustituido el bucle iterativo de consultas individuales por carga en lote (*batch fetching*) mediante `findAllByUserIdIn` y `findByUserIdIn`, agrupando en memoria mediante mapas concurrentes (`Collectors.groupingBy`).
  - Reducción del volumen de consultas de $2N + 1$ (cientos de round-trips por petición) a solo 2 consultas agrupadas, rebajando el tiempo de respuesta del panel analítico a <15 ms.
  - Documentación de arquitectura empresarial y script DDL para Vistas Materializadas con refresco concurrente en PostgreSQL (`docs/database/POSTGRES_MATERIALIZED_VIEWS.md`).
- **Compresión y Recorte de Rúbricas por Bounding Box (`SignatureStep.js`)**:
  - Integrado algoritmo de recorte automático de márgenes transparentes y en blanco mediante `sigCanvas.current.getTrimmedCanvas()`.
  - Reescalado de alta densidad limitado a dimensiones máximas de 340x140 px con suavizado de curvas.
  - Reducción del tamaño medio de firma de ~85 KB a <8 KB por asistente, conservando el formato PNG 100% compatible con OpenPDF / iText y acelerando drásticamente la generación y descarga del acta oficial FOR 99.
- **Depuración y Consolidación de Estilos CSS (`common.css`, `navbar.css`)**:
  - Eliminados los selectores y comentarios residuales de Bootstrap en `common.css` y `navbar.css`, consolidando el sistema de diseño sobre Tailwind CSS y clases maestras de la aplicación.

### Calidad de Código & Cumplimiento Sonar
- **Erradicación de Dependencias Zombie y Limpieza de Anotaciones Decorativas (`pom.xml`, 15 clases de dominio/servicios)**:
  - Eliminada la dependencia externa `org.jpatterns:jpatterns:0.0.1` del archivo `pom.xml`.
  - Suprimidas todas las anotaciones decorativas de patrones (`@SingletonPattern.Singleton`, `@BuilderPattern.Builder`, `@ObserverPattern.Subject`, `@ObserverPattern.Observer`, `@FacadePattern.Facade`, `@AdapterPattern.Adapter`, `@ChainOfResponsibilityPattern.Handler`, `@DecoratorPattern.Decorator`), confiando en el contenedor nativo de Spring y eliminando deuda técnica obsoleta.
- **Unificación y Consolidación del Subsistema de Notificaciones (`org.springframework.samples.smartcheckin.notification`)**:
  - Erradicado por completo el paquete duplicado `org.springframework.samples.smartcheckin.notifications` y consolidada toda la mensajería sobre el paquete central `org.springframework.samples.smartcheckin.notification` (Strategy + Context y Bridge Pattern).
  - Unificados `PushNotificationSender`, `EmailNotificationSender`, `NotificationSender` y las clases de notificación (`AlertNotification`, `AuthNotification`, `SystemUpdateNotification`, `TwoFactorNotification`, `Notification`), actualizando todos los clientes y tests del proyecto.
- **Descomposición de Clases Gigantes y Modularización de Generadores (`OfficialFormationSheetService.java`, `OfficialFormationSheetPdfRenderer.java`, `OfficialFormationSheetExcelRenderer.java`, `SignatureImageHelper.java`, `OfficialFormationSheetEvents.java`)**:
  - **Reducción Drástica de Complejidad (de 946 a 35 líneas)**: Refactorizada la clase monolítica `OfficialFormationSheetService` mediante el patrón Facade, delegando la responsabilidad en componentes altamente especializados con alta cohesión y bajo acoplamiento:
    - `OfficialFormationSheetPdfRenderer.java`: Renderizado íntegro de la maqueta PDF del acta oficial FOR 99 (cabeceras, sellos de empresa, tabla de asistentes, sumario y pie).
    - `OfficialFormationSheetExcelRenderer.java`: Generación y maquetado de hojas Excel en formato binario HSSF (Apache POI), cálculo de estilos, anchos y cajas de verificación.
    - `SignatureImageHelper.java`: Descodificación Base64 de firmas, carga desde almacenamiento y recorte automático de márgenes mediante bounding-box transparente.
    - `OfficialFormationSheetEvents.java`: Eventos de celda y dibujo vectorial de líneas de firma y sellos corporativos.
  - **Centralización de Estilos y Diseño PDF (`PdfReportStyler.java`, `PdfReportGenerator.java`)**:
    - Creado componente centralizado `PdfReportStyler.java` que define la paleta corporativa oficial, jerarquía tipográfica Helvetica, pie de página confidencial numerado (`HeaderFooterPageEvent`) y helpers de maquetación compartidos (`addHeaderBanner`, `addKpiCard`, `addTableHeader`, `addTableCell`, `addInfoRow`).
    - Adelgazado `PdfReportGenerator.java` en más de 125 líneas, eliminando código duplicado en la generación de informes PDF para usuarios, fichajes, formaciones, auditoría y expedientes individuales.
  - **Consolidación del Principio DRY en Exportaciones (`ExportUtils.java`, `ExcelExportStrategy.java`, `CsvExportStrategy.java`, `UserSessionService.java`)**:
    - Centralizadas en `ExportUtils.java` las rutinas comunes de formateo de nombres completos, sanitización segura de nulos, cálculo de duraciones en minutos/horas, generación de hashes de integridad para registros de asistencia, sellos de auditoría y expedientes formativos.
    - Eliminada la duplicación de rutinas SHA-256 en `UserSessionService`, `CsvExportStrategy` y `ExcelExportStrategy`, unificando el cifrado en `HashUtils.generateHash`.
- **Suite de Pruebas de Regresión de Seguridad y Abuso (Fase 3: P3) (`SecurityRegressionTests.java`)**:
  - Incorporada suite automatizada de pruebas de seguridad negativa y abuso en `SecurityRegressionTests.java` cubriendo:
    - Intento de verificación 2FA omitiendo el token de desafío (`mfaToken = null`) denegado con `401 Unauthorized`.
    - Intento de verificación 2FA con token de desafío manipulado o expirado denegado con `401 Unauthorized`.
    - Intento de autenticación con token de Captcha inválido rechazado de inmediato con `400 Bad Request`.
    - Mitigación de "Buddy Punching": intento de registrar asistencia a formación usurpando el código de otro empleado neutralizado y forzado al código legítimo del usuario autenticado.
    - Mitigación de Ataques de Repetición: validación de la caché de consumo único de tokens TOTP con bloqueo automático de tokens reutilizados dentro de su ventana de tolerancia.
  - Eliminados los matchers redundantes `eq(...)` de Mockito en pruebas para cumplir con la regla Sonar.
- **Eliminación Total de Nombres de Clase Calificados (FQCN) e Higiene Estricta de Imports**:
  - Suprimidas el 100% de las referencias directas en código (rutas como `java.time.*`, `java.util.*`, `org.apache.poi.*`, `org.slf4j.*`) en favor de declaraciones formales y limpias de `import` en cabecera en toda la base de código (`AnalyticsService`, `AnomalyDetectionService`, `AuditAspect`, `AuthController`, `UserSessionService`, `WebAuthnRestController`, `FormationRestController`, `WebhookIntegrationService`, `ExportRestController`, `ExcelExportStrategy`, `CsvExportStrategy`, `PdfReportGenerator`, etc.).
- **Refactorización de Bucles Imperativos a Java Streams Funcionales (`AnalyticsService.java`)**:
  - Modernizados bucles tradicionales de agregación de estadísticas de recursos humanos a Streams funcionales para mayor legibilidad y cumplimiento de las directrices Sonar.
- **Corrección de Contexto Transaccional en Tareas Programadas (`AutoCheckoutScheduledService.java`)**:
  - Trasladada la anotación `@Transactional` a nivel de clase para satisfacer la regla Sonar S6809.
- **Robustez en Validación de Autorizaciones (`User.java`)**:
  - Incorporada protección contra punteros nulos (`NullPointerException`) en los métodos `hasAuthority` y `hasAnyAuthority` ante instancias con atributos no inicializados.

## [1.2.5](https://github.com/jfpaardoo/smart-checkin-system/releases/tag/v1.2.5) - 2026-09-29

### Añadido (Features) & Arquitectura de Software
- **Rediseño Integral y Puntos Directos de Instalación PWA en iOS y Android (`PwaInstallPrompt.js`, `PwaTopBanner.js`, `pwaHelper.js`, `AppNavbar.js`, `Login/index.js`, `ScannerCheckin.js`)**:
  - **Guía Visual Optimizada para iPhone / iPad (iOS Safari)**: Sustituido el banner anterior compacto por un panel interactivo con 3 pasos numerados individuales (`1`, `2`, `3`) con iconos nativos vectoriales de Safari (botón Compartir y botón Añadir a inicio), con indicador dinámico inferior señalando la barra de Safari y cierre con persistencia de sesión.
  - **Instalación Directa en 1 Toque y Modo Asistido en Android**: Botón prioritario de instalación nativa a ancho completo al capturar el evento `beforeinstallprompt`, con alternativa asistida en 3 pasos (menú de tres puntos `⋮`, instalar aplicación y confirmar) para navegadores o sesiones que requieran instalación manual.
  - **Barra Superior Fija Estilo App Store / Google Play (`PwaTopBanner.js`)**: Implementada una barra delgada y no invasiva en la cabecera superior de la aplicación para navegación web en dispositivos móviles y de escritorio, permitiendo la instalación con un solo toque desde cualquier pantalla.
  - **Puntos de Instalación Contextual en Pantalla de Login y Escáner de Fichaje**: Integrados accesos directos de instalación tanto en el formulario de inicio de sesión (`Login`) como bajo el escáner QR de asistencia (`ScannerCheckin`), facilitando que los empleados instalen la aplicación en su flujo diario de trabajo.
  - **Disparador Directo de Instalación Nativa (1 Toque)**: Los botones de instalación en Login, Escáner QR, Barra Superior y Menú invocan de inmediato el diálogo del sistema operativo (`beforeinstallprompt.prompt()`) sin abrir mensajes intermedios siempre que el navegador disponga del evento capturado.
  - **Captura Temprana Global (`index.html`)**: Incorporado listener en la cabecera HTML para interceptar `beforeinstallprompt` desde el primer milisegundo de carga, garantizando que el navegador nunca pierda el evento de instalación nativa directa.
  - **Diseño Profesional Sin Emoticonos**: Estética corporativa Liquid Glassmorphism con badges de color de acento, tipografía Outfit e internacionalización completa en los 8 idiomas soportados (`es`, `en`, `fr`, `de`, `pt`, `pl`, `bg`, `ro`).
- **Sistema de Ordenación Bidireccional de Tablas con Indicadores Triangulares (`SortableHeader.js`, `MobileSortBar.js`)**:
  - Implementado el componente interactivo `SortableHeader` en las tablas administrativas de Usuarios, Formaciones, Empresas y en las tablas del módulo de Analíticas (Empleados y Formaciones), permitiendo ordenación por clic en cabeceras de columna con indicadores triangulares SVG (`▲` para ascendente y `▼` para descendente) y resalte en color de acento.
  - Soporte de ordenación numérica (código de personal, total de asistentes e identificador de empresa, asistencias, ratios y minutos) y alfabética normalizada insensible a mayúsculas y acentos (`localeCompare`).
  - **Barra de Ordenación Táctil Móvil (`MobileSortBar.js`)**: Diseñada e integrada una barra de ordenación reactiva (`md:hidden`) encima de las tarjetas móviles (en Usuarios, Formaciones, Empresas y Analíticas), equipada con `GlassDropdown` flotante y botón de alternancia ascendente/descendente (`▲` / `▼`), garantizando plena paridad funcional en smartphones y tabletas.
- **Fijación Superior y Prevención de Colapso Vertical en Vistas Vacías (`common.css`)**:
  - Modificada la alineación vertical de `.da-card` a `justify-content: flex-start` en `common.css`, impidiendo que las tarjetas de tablas sin registros se desplacen al centro vertical de la pantalla.
  - Mantenimiento estructural de los encabezados de tabla (`<thead>`) junto con una fila descriptiva en `<tbody>` cuando no existen datos, evitando saltos visuales.
- **Patrón Facade en Notificaciones del Ciclo de Vida de Formaciones (`FormationCheckinFacade.java`)**:
  - Implementada la orquestación centralizada de notificaciones en modificaciones (`dispatchUpdateNotifications`) y cancelaciones (`dispatchCancellationNotifications`) de acciones formativas publicadas, comunicando automáticamente los cambios a los participantes inscritos y personal relevante.
- **Patrón Observer en Detección y Propagación de Anomalías de Seguridad (`AnomalyDetectionService.java`, `CheckinAnomalyObserver.java`)**:
  - Desacoplamiento reactivo para la emisión de alertas de seguridad multicanal: ante intentos reiterados de autenticación fallida o anomalías en eventos de fichaje (`CheckinEvent`), se disparan notificaciones Web Push dirigidas a los administradores activos y al usuario afectado, combinadas con canales STOMP (`/topic/alerts`), eventos de auditoría (`AuditLog`) y métricas de Micrometer.
- **Notificación Transaccional de Aprobación de Cuentas (`UserRestController.java`)**:
  - Integración del envío automático de correo electrónico vía SMTP (`JavaMailSender`) informando al empleado cuando su cuenta ha sido aprobada por un administrador para su primer inicio de sesión.
- **Respeto a las Preferencias de Usuario en Notificaciones Push (`PushNotificationService.java`)**:
  - Incorporada comprobación del atributo `pushNotificationsEnabled` previo a la emisión de notificaciones Web Push, salvaguardando las preferencias de privacidad del usuario.
- **Portal Maestro y Centro de Documentación Técnica (`docs/README.md`)**:
  - Creación de un centro neurálgico de documentación estructurado según el ciclo de vida de la ingeniería del software (ISO/IEC/IEEE 12207, C4 Model e ISO/IEC 29119), indexando los 14 documentos técnicos de requisitos, arquitectura, ciberseguridad, testing y operaciones.
- **Catálogo y Especificación Formal de APIs (`docs/API_DOCUMENTATION.md`)**:
  - Documentación técnica exhaustiva de contratos REST, canales de comunicación en tiempo real WebSockets STOMP (`/topic/totp-update`, `/topic/alerts`), esquemas de autenticación (JWT, FIDO2/Passkeys, 2FA TOTP) y políticas de *Rate Limiting* con Bucket4j.
- **Gobernanza y Estándares de Repositorio (`CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`, `.github/`)**:
  - Publicada la guía de contribución técnica con flujo Trunk-Based, especificación Conventional Commits v1.0.0 y pautas de calidad de código (SonarQube).
  - Adoptado el Código de Conducta *Contributor Covenant v2.1*.
  - Añadidas plantillas estandarizadas para Pull Requests (`.github/pull_request_template.md`), reporte de defectos (`bug_report.md`) y solicitudes de funcionalidad (`feature_request.md`).

### Corregido (Fixed)
- **Persistencia del Identificador / Localizador en el Registro de Empleados (`Register.js`)**:
  - Subsanada la omisión del campo `locator` en el cuerpo de la petición de registro enviada a `/api/v1/auth/signup`. Los datos introducidos por el empleado en el desplegable de sede/localizador se normalizan y persisten de inmediato en base de datos (`user.setLocator`), eliminando la necesidad de que el administrador tenga que asignarlo manualmente a posteriori.
- **Corrección Integral de Contextos de Apilamiento (`z-index`) en Desplegables de Tablas y Filtros**:
  - Ajustadas las propiedades `z-index`, `position: relative` y contención de desbordamiento en `GlassDropdown.js`, barras de filtrado administrativo (`UserListAdmin.js`, `FormationListAdmin.js`, `CompanyListAdmin.js`, `AuditDashboard.js`, `EmployeeFilterPanel.js`) y tablas (`UserTable.js`, `FormationTable.js`, `FormationAttendeesTable.js`, `EmployeeTableView.js`), evitando solapamientos involuntarios en versiones de escritorio y móviles.
- **Sincronización de Coincidencia de Cadenas en Mocks de Tests de Formaciones (`FormationRestControllerTests.java`)**:
  - Ajustados los matchers Mockito en los tests del controlador REST de formaciones para admitir búsquedas nulas, vacías o con espacios en blanco (`findAllVisible`).

### Cambiado (Changed) & Refactorización
- **Renovación Integral de la Documentación Principal (`README.md` y `frontend/README.md`)**:
  - Sustituido el archivo raíz previo por una documentación de grado empresarial con arquitectura en Mermaid, guía de despliegue con Docker Compose y desarrollo local, catálogo de variables de entorno `.env` y batería de comandos de testing.
  - Sustituida la plantilla por defecto de Create React App en el frontend por una guía técnica detallada de la Progressive Web App (React 18, Tailwind, Liquid Glassmorphism, WebSockets, Service Worker VAPID, i18n multilingüe y testing con Jest y Playwright).
- **Consolidación Canónica de Especificación de Requisitos (`docs/Analisis_Requisitos_Sistema.md`)**:
  - Unificada la especificación completa del sistema (más de 2.450 líneas) en un documento estandarizado sin caracteres especiales en la ruta.
- **Normalización Formal de Estilo Editorial**:
  - Eliminados todos los emoticonos de la suite documental (`docs/DEPLOYMENT_DOCKER_GUIDE.md`, `docs/OWASP_ASVS_v4_Matrix.md`, `docs/Threat_Modeling_STRIDE.md`, `docs/SystemDesignDocument.md`, `docs/e2e_testing_report.md`), sustituyendo símbolos gráficos por terminología técnica normalizada (`[CORRECTO]`, `[INCORRECTO]`, `Cumple`).

### Eliminado (Removed)
- **Depuración de Archivos Redundantes y Plantillas Obsoletas (`docs/`)**:
  - Eliminadas las copias desincronizadas (`docs/Análisis de requisitos del sistema copy.md`, `docs/Análisis de requisitos del sistema copy 2.md`, `docs/Análisis de requisitos del sistema.md`, `docs/SystemDesignDocument copy.md`).
  - Eliminado el directorio `docs/deliverables/` que contenía plantillas académicas genéricas no vinculadas al proyecto.
  - Fusionado el contenido de `docs/nuevas_funcionalidades.md` en el documento canónico de auditoría y reportes.

## [1.2.4](https://github.com/jfpaardoo/smart-checkin-system/releases/tag/v1.2.4) - 2026-09-20

### Añadido (Features) & Blindaje de Seguridad
- **Sistema de Notificaciones Múltiples Apiladas en 3D con Relieve y Deduplicación Inteligente (`ToastProvider.js`)**:
  - **Efecto Apilado 3D (Stacked Cards estilo iOS / Sonner)**: Cuando conviven varias notificaciones, se organizan tridimensionalmente con escala y desfase dinámico (`scale(0.96)`, `scale(0.92)`, `translateY(11px/21px)` y relieve de cristal difuminado), dejando entrever las alertas secundarias sin saturar el campo de visión.
  - **Despliegue y Plegado Interactivo**: Al hacer clic sobre la pila de notificaciones o en la barra de control flotante superior, se despliegan fluidamente en cascada completa, incorporando contador numérico activo, acción rápida de repliegue y botón global "Cerrar todas".
  - **Deduplicación Anti-Spam Inteligente (`×N`)**: Si se emite el mismo mensaje repetidamente, el sistema no satura la pantalla con tarjetas duplicadas; en su lugar, incrementa un contador visual animado con insignia de rebote (`×2`, `×3`...) y reinicia fluidamente el temporizador de caducidad.
  - **Congelación Completa del Temporizador al Pasar el Ratón (*Hover Freeze*)**: Resuelto el problema por el cual el temporizador continuaba consumiendo tiempo al situar el ratón encima del toast. Se unificó el ciclo de vida bajo el estado reactivo `isSuspended`, deteniendo de forma absoluta tanto el countdown en JavaScript como la barra de progreso en CSS de forma estrictamente sincronizada.
  - **Arquitectura Limpia**: Desacopladas las funciones de cálculo visual (`getStackInlineStyle`, `getToastAnimation`) fuera del cuerpo del componente funcional, reduciendo la complejidad cognitiva de SonarQube muy por debajo de 15.
- **Ergonomía Móvil Táctil con Retroalimentación Háptica (`AppNavbar.js`)**:
  - Integrada retroalimentación háptica y sonora instantánea (`soundAndHaptics.playClick()`) en el conmutador de tema claro/oscuro, botón de menú móvil tipo hamburguesa y selector dinámico de idiomas.
- **Adaptación Integral a Viewports Móviles Dinámicos (`100dvh`)**:
  - Ajustados los contenedores de las pantallas críticas de autenticación (`Login`, `Register`, `ForgotPassword`, `ResetPassword`) a `100dvh`, previniendo desbordamientos y saltos bruscos provocados por la barra de navegación retráctil en iOS Safari y Android Chrome.
- **Blindaje Criptográfico y Actualización de Seguridad Bouncy Castle (`pom.xml`)**:
  - Actualizadas las dependencias `org.bouncycastle:bcprov-jdk18on` y `bcpkix-jdk18on` a la versión `1.85`. Resueltas las dos alertas de seguridad de Dependabot: bypass de restricciones de nombres en certificados (*Name Constraints bypass*, CVE-2026-8763 / GHSA-9pwp-9qqc-pr26) y reseteo de guarda de profundidad en secuencias ASN.1 (*Lazy ASN.1 sequence forcing*, CVE-2026-13506 / GHSA-qp49-qgx5-5m26).
- **Optimización y Limpieza de Estilos Globales (`App.css`, `index.css`, `index.html`)**:
  - Eliminados selectores conflictivos duplicados de `body` y `@keyframes floatBlobs` en `App.css`, otorgando prioridad a los orbes de fondo acelerados por GPU de `index.css` (`will-change: transform`, `translate3d(0, 0, 0)`, `backface-visibility: hidden`) para un renderizado ultra-fluido a 60/120 FPS.
  - Incorporado el peso tipográfico `800` en el enlace de Google Fonts (`Outfit`) en `index.html` para máxima nitidez en títulos y logotipos.
- **Integración PWA Nativa para Apple iOS (`index.html`)**:
  - Incorporadas metaetiquetas oficiales `apple-mobile-web-app-capable`, `apple-mobile-web-app-status-bar-style="black-translucent"`, `apple-mobile-web-app-title` y `format-detection="telephone=no"`. Al anclar la aplicación a la pantalla de inicio en dispositivos iPhone/iPad, se ejecuta en modo *Standalone* a pantalla completa eliminando las barras de Safari y ofreciendo una experiencia idéntica a una aplicación nativa.
- **Modo Linterna Óptica de Alto Brillo en Presentación de QR (`QRGeneratorAdmin.js`)**:
  - Implementado el conmutador dinámico de **Modo Linterna (Blanco Puro `#FFFFFF`)** dentro de la visualización de pantalla completa del código QR. Al activarse, la totalidad del viewport y el `<meta name="theme-color">` del sistema se transforman en blanco absoluto, maximizando los lúmenes y la emisión fotónica de las pantallas OLED/LCD para garantizar lecturas instantáneas por escáneres ópticos en salas oscuras o bajo reflejos.
  - Sincronización dinámica de la barra de estado del sistema operativo (iOS Safari y Android Chrome) con restauración automática al cerrar el modal.
  - Añadido soporte de feedback háptico táctil en dispositivos móviles (`soundAndHaptics.playClick()`) al alternar modos de iluminación o maximizar el código QR.
- **Prevención de Exposición de Secretos 2FA (`User.java`)**:
  - Añadida la anotación `@JsonIgnore` al atributo sensible `twoFactorSecret` en la entidad `User`. Aunque el secreto ya se almacena cifrado en reposo con AES mediante `StringCryptoConverter`, esta anotación bloquea permanentemente su serialización JSON en `GET /api/v1/users/me` y `GET /api/v1/users`, mitigando cualquier fuga o divulgación de credenciales TOTP hacia el cliente.
- **Protección a Nivel de Filtro de Endpoints de Credenciales WebAuthn (`SecurityConfiguration.java`)**:
  - Reubicados y endurecidos los matchers de Spring Security para requerir autenticación explícita (`.authenticated()`) en las rutas `/api/v1/auth/webauthn/register/**`, `/api/v1/auth/webauthn/credentials` y `/api/v1/auth/webauthn/credentials/**` antes de evaluar la regla pública permisiva `/api/v1/auth/**`.
- **Revocación Concurrente de Sesiones al Cambiar Contraseña (`UserRestController.java`)**:
  - Inyectados `UserSessionService` y `JwtUtils`. Al modificar con éxito la contraseña desde el perfil de usuario (`PUT /api/v1/users/me/password`), el sistema revoca automáticamente todas las demás sesiones activas abiertas en otros dispositivos y navegadores, garantizando estricta conformidad con OWASP ASVS L3.
- **Validación Criptográfica de Origen FIDO2 / WebAuthn (`WebAuthnService.java`)**:
  - Implementada la verificación del parámetro `origin` en `clientDataJSON` durante la verificación de aserciones de autenticación y registros de Passkeys. El backend comprueba que la petición provenga exclusivamente del origen autorizado (`app.frontend.url` y `app.cors.allowed-origins`), frustrando ataques de phishing entre dominios y cross-origin token injection.
- **Ampliación de Rate Limiting Estricto en Endpoints de Autenticación (`RateLimitFilter.java`)**:
  - Extendida la limitación estricta de 10 peticiones por minuto por IP (`resolveBucketStrict`) a los endpoints sensibles de verificación de segundo factor (`/api/v1/auth/verify-2fa`), recuperación y restablecimiento de contraseña (`/forgot-password`, `/reset-password`) y autenticación biométrica (`/api/v1/auth/webauthn/login/**`), neutralizando ataques de fuerza bruta contra tokens TOTP y correos masivos.
- **Trazabilidad y Auditoría FIDO2 / Passkeys (`WebAuthnRestController.java`)**:
  - Añadida la anotación `@Auditable` a los flujos de registro (`PASSKEY_REGISTER`), autenticación biométrica (`PASSKEY_LOGIN`) y eliminación de credenciales (`PASSKEY_DELETE`), registrando la IP del cliente, timestamp y detalles en la bitácora de auditoría.
- **Endpoint de Verificación de Contraseña para Step-Up Auth (`UserRestController.java`)**:
  - Añadido el endpoint autenticado `POST /api/v1/users/me/verify-password` para comprobar la contraseña de usuarios con sesión activa sin requerir tokens públicos de CAPTCHA / Cloudflare Turnstile, permitiendo autorizaciones sensibles fluidas y seguras.
- **Ocultación de Consultas SQL en Producción (`application.properties`)**:
  - Parametrizadas las propiedades `spring.jpa.show-sql` e `hibernate.format_sql` para desactivar por defecto el volcado de consultas SQL en logs (`${SHOW_SQL:false}`), evitando la exposición accidental de esquemas o datos sensibles en entornos de despliegue.

### Rendimiento (Performance) & Modernización de Infraestructura
- **Migración Flyway V9 de Índices de Alto Rendimiento (`V9__add_passkey_and_audit_performance_indexes.sql`)**:
  - Creados índices específicos sobre claves foráneas y campos de consulta intensiva:
    * `idx_user_passkeys_user_id` sobre `user_passkeys(user_id)`: acelera la autenticación WebAuthn y elimina scans secuenciales en eliminaciones en cascada.
    * `idx_push_subscriptions_user_id` sobre `push_subscriptions(user_id)` y `idx_password_reset_tokens_user_id` sobre `password_reset_tokens(user_id)`.
    * `idx_audit_logs_action_timestamp` compuesto sobre `audit_logs(action, timestamp DESC)` para filtrado veloz en el panel de auditoría.
    * `idx_formations_trainer` sobre `formations(trainer)`.
- **Batching de Hibernate y Mitigación Global de N+1 (`application.properties`)**:
  - Habilitado procesamiento en lotes de inserciones y actualizaciones (`hibernate.jdbc.batch_size=25`, `order_inserts=true`, `order_updates=true`, `batch_versioned_data=true`).
  - Configurado `hibernate.default_batch_fetch_size=25` globalmente, reduciendo drásticamente las consultas de carga en colecciones y relaciones asociadas.
  - Ajuste dinámico del pool de conexiones Hikari: `spring.datasource.hikari.maximum-pool-size=${DB_MAX_POOL_SIZE:10}`.
  - Eliminada directiva obsoleta de Spring Boot (`spring.resources.cache.cachecontrol.max-age`).
- **Optimización de Carga Perezosa en Fichajes (`CheckIn.java`)**:
  - Configurada la relación `user` en `CheckIn` como `FetchType.LAZY`, eliminando la carga eager del grafo de usuario en consultas y reportes de fichaje.
- **Búsqueda Filtrada a Nivel de Base de Datos en Formaciones (`FormationRepository.java`, `FormationService.java`, `FormationRestController.java`)**:
  - Reemplazado el filtrado en memoria de Java (`stream().filter()`) por consultas JPQL directas (`searchAll` y `findByStatusInAndSearch`) con búsqueda `LOWER(...) LIKE` a nivel de base de datos, optimizando el consumo de CPU y memoria.
- **Modernización de Dependencias XML a Estándar Jakarta EE (`pom.xml`)**:
  - Sustituidos los artefactos legados Java EE (`javax.xml.bind:jaxb-api` y `com.sun.xml.bind:jaxb-impl`) por las librerías oficiales de Jakarta EE y Spring Boot 3 (`jakarta.xml.bind:jakarta.xml.bind-api` y `org.glassfish.jaxb:jaxb-runtime`), garantizando total compatibilidad modular en Java 21 sin advertencias de compatibilidad.
- **Preconexión Temprana de Recursos CAPTCHA (`index.html`)**:
  - Añadidos encabezados de `<link rel="preconnect" href="https://challenges.cloudflare.com">` y `dns-prefetch`, reduciendo en ~200-300ms la latencia de inicialización del widget de Cloudflare Turnstile en pantallas de autenticación.

### Correcciones (Bug Fixes) & Mejoras de UI/UX
- **Subsanación de Fallo en Exportación de Auditoría (`downloadExportFile.js` & `AuditDashboard.js`)**:
  - Resuelto el error crítico en tiempo de ejecución `TypeError: endpoint.replace is not a function` al descargar informes de auditoría en formato PDF y CSV. Se corrigió el paso del parámetro de endpoint y se reforzó `downloadExportFile` con validación defensiva para objetos de tipo `Blob`.
- **Aumento de Contraste en Carril de Progreso TOTP en Modo Claro (`QRGeneratorAdmin.js`)**:
  - Sustituida la pista translúcida de baja opacidad por `bg-slate-200/80 dark:bg-white/15`, garantizando visibilidad nítida y contraste accesible del tiempo restante del código QR tanto bajo luz natural como en modo oscuro.
- **Traducción Amigable de Excepciones de Red (`Login/index.js` & `Register.js`)**:
  - Detección de fallos de conectividad del navegador (`TypeError: Failed to fetch`) y presentación de mensajes informativos en el idioma seleccionado por el usuario (`t('common.networkError')`), suprimiendo avisos técnicos en inglés.
- **Inmunidad contra Bucles de Redirección 401 en Interceptor HTTP (`api.js`)**:
  - Evitadas recargas o redirecciones cíclicas indeseadas cuando se recibe un código de estado 401 mientras el usuario se encuentra en las páginas de acceso (`/login`, `/register`).
- **Fusión en Esfera y Morfología Líquida Apple en Notificaciones Toast (`ToastProvider.js`)**:
  - **Animación Líquida Apple-Style**: Transición suave de píldora compacta a panel expandido sin saltos de maquetación, anclando el encabezado y expandiendo los detalles mediante CSS Grid de una fracción (`grid-template-rows: 1fr`).
  - **Retracción en Bola Perfecta (*Ball Retract Animation*)**: Al expirar o cerrar la notificación, el elemento se contrae matemáticamente hacia una esfera circular perfecta de 38px (`clip-path: inset(calc(50% - 19px) ... round 9999px)`) antes de desvanecerse y elevarse fluidamente hacia la barra superior sin saltos ni recortes irregulares.
  - **Persistencia de la Barra de Progreso**: La barra de caducidad temporal pausa su estado (`animationPlayState: paused`) al hacer hover o interactuar sin reiniciar el tiempo transcurrido.
  - **Soporte de Áreas Seguras (*Safe Area Insets*)**: Contenedor posicionado con `calc(4.75rem + env(safe-area-inset-top, 0px))` para evitar interferencias con el Notch y la Dynamic Island en iPhones.
  - **Accesibilidad**: Contenedor principal transformado a etiqueta semántica `<output>` para resolver advertencias de compatibilidad ARIA `status`.
- **Evolución Visual a Auténtico Cristal Líquido (*Liquid Glass*) en Diálogos ([GlassModal.js](file:///c:/Users/JFPARDO/OneDrive/Escritorio/Proyectos/smart-checkin-system/frontend/src/components/GlassModal.js) & [variables.css](file:///c:/Users/JFPARDO/OneDrive/Escritorio/Proyectos/smart-checkin-system/frontend/src/static/css/base/variables.css))**:
  - Sustituida la opacidad rígida (`0.95`) por una superficie translúcida profunda (`rgba(255, 255, 255, 0.75)` en modo claro y gradiente vítreo `rgba(15, 23, 42, 0.82) / rgba(15, 23, 42, 0.74)` en modo oscuro).
  - Filtrado óptico con `backdrop-filter: blur(30px) saturate(180%)`, dobles bordes especulares de luz rasante y homogeneización de elementos secundarios (pastillas de fecha de escaneo en `ScannerCheckin.js` y botones de cierre translúcidos).
- **Refactorización Limpia y Modularidad en Panel QR (`QRGeneratorAdmin.js`)**:
  - Descompuesto el componente `FullscreenModal` en subcomponentes atómicos (`useDynamicThemeColor`, `FullscreenHeader`, `FullscreenQrCard` y `FullscreenPinFooter`), reduciendo la complejidad cognitiva por debajo del límite de SonarQube / ESLint y optimizando la mantenibilidad del código.
- **Robustez en Construcción y Empaquetado Maven (`pom.xml`)**:
  - Añadido `<overwrite>true</overwrite>` a la fase de copia de estáticos React (`position-react-build`) en `maven-resources-plugin`, previniendo bloqueos y excepciones `AccessDeniedException` por atributos de solo lectura heredados en entornos Windows/OneDrive.
- **Protección de Rutas Basada en Roles (`PrivateRoute` y `App.js`)**:
  - Actualizado el componente `PrivateRoute` para admitir la propiedad `roles`. Si un usuario autenticado intenta acceder directamente por URL a una ruta administrativa sin disponer del rol `ADMIN`, el sistema lo redirige de forma segura a `/dashboard`.
  - Blindadas todas las rutas de administración en `App.js` (`/users/**`, `/formations/**`, `/companies/**`, `/qr-generator`, `/analytics`, `/audit`, `/admin/cloud-settings`, `/settings`, `/docs`).
- **Verificación Biométrica Obligatoria para Desvincular Passkeys (`PasskeySettings.js`)**:
  - Implementado flujo de re-autenticación (*step-up auth*) al eliminar una llave de acceso: el sistema invoca activamente el lector biométrico o dispositivo FIDO2 del usuario (`loginWithPasskey`) exigiendo validar la identidad con Touch ID, Face ID o Windows Hello antes de autorizar la baja de la credencial en el servidor.
  - Se incluye alternativa de confirmación mediante la contraseña de la cuenta para casos de fallo del sensor biométrico conectada al endpoint de verificación segura, con alertas de error *in-situ* dentro del modal.
- **Flujo Fluido en Tarjeta de Regeneración de Códigos 2FA (`TwoFactorSettings.js`)**:
  - Reemplazado el `window.prompt` del navegador por un panel interactivo con estilo *Liquid Glass* que solicita el código 2FA de 6 dígitos dentro de la tarjeta antes de emitir nuevos códigos de recuperación.
- **Internacionalización Completa en Diálogos de Seguridad de Passkeys (`translation.json`)**:
  - Incorporadas las cadenas de traducción en los 8 idiomas soportados (`es`, `en`, `fr`, `de`, `pt`, `pl`, `ro`, `bg`) para los diálogos de verificación de seguridad, validación biométrica y confirmación por contraseña al gestionar Passkeys, eliminando textos en castellano forzados cuando la interfaz se encuentra en otros idiomas.
- **Refactorización de Código Limpio en Enrutado (`PrivateRoute/index.js`)**:
  - Desanidado el operador ternario en la resolución de roles del usuario, garantizando código limpio conforme a las normas de análisis estático Sonar.

## [1.2.3](https://github.com/jfpaardoo/smart-checkin-system/releases/tag/v1.2.3) - 2026-09-07

### Añadido (Features) & Blindaje de Seguridad
- **Refinamiento del Blindaje de Seguridad contra Capturas (*SecureCaptureShield*)**:
  - Ajuste de jerarquía de capas (`z-index`): el escudo de seguridad en modo compacto para el PIN dinámico utiliza ahora `z-20` en lugar de `z-50`, permitiendo que menús desplegables del sistema floten limpiamente por encima de los bloqueos de captura.
  - Sincronización instantánea de bloqueo de pantalla ante atajos de recortes (`Win+Shift+S`, `PrintScreen`, `Cmd+Shift+4`) y gestos multitáctiles en dispositivos móviles.

### Correcciones (Bug Fixes) & Mejoras de UI/UX
- **Homogeneización del Contenedor de Códigos QR (`QRGeneratorAdmin.js`)**:
  - Estandarizadas las dimensiones del panel a `280×280 px` (`rounded-3xl`) de manera uniforme en todos los estados: sin formación seleccionada (placeholder con borde punteado), código QR activo en vivo y convocatorias concluidas.
  - Eliminado el colapso visual del marcador de posición al ancho del texto, previniendo saltos de maquetación (*layout shifts*) y garantizando una simetría perfecta con la tarjeta de información.
- **Desplegables Líquidos Inteligentes sin Cortes de Sombra (`GlassDropdown.js`)**:
  - **Inversión Dinámica (`dropup`)**: Umbral de detección aumentado a `280 px`. Si el espacio inferior hasta el borde del viewport es insuficiente y hay mayor margen superior, el menú se despliega automáticamente hacia arriba.
  - **Altura Máxima Adaptativa**: Cálculo dinámico del `maxHeight` basado en las dimensiones reales de la ventana para asegurar que el desplegable nunca desborde ni sea recortado horizontalmente por los límites del navegador.
  - **Sombra Suave Continua en 360°**: Panel con bordes redondeados continuos (`rounded-2xl overflow-hidden`) y sombra difuminada con *negative spread* (`shadow-[0_16px_36px_-6px_rgba(...)]`), erradicando líneas horizontales abruptas o recortes en su proyección.
- **Internacionalización Completa en Ajustes de Nube (`CloudSettingsAdmin.js`)**:
  - Incorporadas 6 claves de traducción pendientes (`oneDriveTitle`, `oneDriveDescription`, `backupTitle`, `backupDescription`, `backupReady`, `backupNeedsCloud`) en los 8 idiomas soportados (`en`, `es`, `pt`, `fr`, `de`, `pl`, `bg`, `ro`).
  - Actualizado el subtítulo principal de la cabecera en todos los paquetes de traducción.
  - La pantalla de Cloud Settings ahora se muestra 100% en el idioma seleccionado por el usuario, sin fallbacks mezclados en español.
- **Diseño Glassmorphism Unificado en Modo Claro y Móvil**:
  - Eliminados degradados a color sólido en vistas como `PrivacyPolicy.js` y `CloudSettingsAdmin.js`, homogeneizando su anchura y estética *Liquid Glass* con el estándar de los paneles principales (Usuarios, Formaciones y Analítica).
  - Corregida la visibilidad tipográfica en el selector de idiomas y en el panel de notificaciones para el modo claro.

### Optimización y Versiones
- **Sincronización Global de Descriptores a v1.2.3**:
  - Actualizados `pom.xml`, `frontend/package.json`, `frontend/package-lock.json`, `frontend/public/version.json` y la caché del Service Worker a `da-cache-v1.2.3` en `sw.js`.

## [1.2.2](https://github.com/jfpaardoo/smart-checkin-system/releases/tag/v1.2.2) - 2026-09-03

### Añadido (Features) & Blindaje de Seguridad
- **Sistema Anti-Captura de Pantalla para Códigos QR y PIN Dinámico (*Blackout Shield estilo DRM*)**:
  - Creado el componente de protección activa [`SecureCaptureShield.js`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/frontend/src/components/SecureCaptureShield.js) e integrado en [`QRGeneratorAdmin.js`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/frontend/src/admin/qr/QRGeneratorAdmin.js) para evitar la fotografía, recorte o envío no autorizado de credenciales de fichaje a terceros.
  - **Pantalla Negra Instantánea (Netflix/Prime Video effect)**: Sustitución automática del área del código QR y del PIN de 6 dígitos por una superficie negra pura (`#000000`) con insignia de protección activa al detectar pérdida de foco (`window.blur`), conmutación de pestañas o minimización (`document.visibilitychange`), y atajos de captura del sistema operativo (`Win+Shift+S`, `PrintScreen`, `Cmd+Shift+4`).
  - **Vaciado Proactivo del Portapapeles**: Neutralización del búfer de copia del sistema (`navigator.clipboard.writeText('')`) ante pulsaciones de la tecla `PrintScreen`, impidiendo que capturas residuales se peguen en plataformas de mensajería (WhatsApp, Slack, Telegram).
  - **Migración a Renderizado Gráfico en Canvas**: Reemplazado `QRCodeSVG` por `QRCodeCanvas` (`qrcode.react`), blindando el búfer de píxeles contra inspecciones de vectores SVG en el DOM y bloqueando el menú contextual de guardado de imagen (`contextmenu`), el arrastre (`dragstart`) y las pulsaciones táctiles prolongadas (`-webkit-touch-callout: none`).
  - **Protección contra Impresión (@media print)**: Regla CSS que oculta permanentemente el QR y el PIN si el usuario intenta invocar la impresión (`Ctrl+P`) o exportar la página a PDF.
- **Bloqueo Absoluto de Visualización de QR en Formaciones Finalizadas**:
  - **Frontend (`QRGeneratorAdmin.js`)**: Comprobación del estado `isClosed` y `status = CLOSED`. Si se selecciona una formación finalizada, el código QR y el PIN no se solicitan ni se renderizan, mostrando en su lugar una tarjeta *Liquid Glass* informativa con insignia `Finalizada y Cerrada`, explicando la deshabilitación del acceso y ofreciendo accesos directos al detalle de la formación y a la descarga del acta oficial FOR 99.
  - **Detalle de Formación (`FormationDetailsAdmin.js`)**: Ocultación automática del botón de acceso al QR en la botonera de acciones cuando la formación se encuentra cerrada y certificada.
  - **Hardening en Backend (`TotpRestController.java`)**: Inyectado `FormationRepository` en el endpoint `GET /api/v1/totp/current`. Si se solicita un token para una formación cerrada (`isClosed == true` o `status == CLOSED`), el servidor deniega la petición devolviendo `400 Bad Request` con mensaje explicativo.
- **Restricción de Acceso y Hardening de Endpoints TOTP**:
  - Modificado [`SecurityConfiguration.java`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/src/main/java/org/springframework/samples/smartcheckin/configuration/SecurityConfiguration.java) para restringir `/api/v1/totp/**` estrictamente al rol `ADMIN` (`hasAuthority("ADMIN")`), cerrando la brecha que permitía a empleados regulares consultar tokens TOTP vía API REST.
- **Sanitización del Canal WebSocket `/topic/totp`**:
  - Refactorizado [`TotpBroadcastService.java`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/src/main/java/org/springframework/samples/smartcheckin/totp/TotpBroadcastService.java) para emitir pulsos de sincronización neutros (`{"event": "TOTP_TICK"}`) sin divulgar el token sensible en texto plano a través de WebSockets públicos.
  - Reducida la frecuencia de sondeo de 250 ms a 1000 ms, reduciendo en un 75% el uso innecesario de ciclos de CPU en el servidor.

### Calidad de Vida (UX / QoL 2026) & Fluidez de la Aplicación
- **Screen Wake Lock API (Pantalla Siempre Encendida en Kiosco/Proyector)**:
  - Integrado el custom hook `useScreenWakeLock` en [`QRGeneratorAdmin.js`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/frontend/src/admin/qr/QRGeneratorAdmin.js) para mantener la pantalla del formador activa e impedir que el monitor o tablet entre en suspensión durante la sesión presencial.
  - Reconexión reactiva ante el evento `visibilitychange`: si el formador minimiza el navegador o cambia de aplicación y regresa, el bloqueo de pantalla se restablece automáticamente.
- **Modo Proyector de Alto Brillo y Pantalla Completa**:
  - Modal inmersivo a pantalla completa optimizado con contraste puro (`#FFFFFF` de fondo y `#000000` en módulos) a 340×340 px, facilitando la lectura óptica desde varios metros de distancia y bajo cualquier condición de iluminación en almacenes y aulas.
- **Micro-animaciones Predictivas y Prevención de Lectura Caducada**:
  - **Barra de Progreso Líquida**: Barra con efecto de cristal esmerilado (*backdrop-blur*) y gradiente reactivo verde oliva (`#b3c34c`) que muta a rojo vibrante (`#ef4444`) con halo de advertencia (*box-shadow glow*) en los últimos 3 segundos.
  - **Atenuación Progresiva (`fadeStyle`)**: Opacidad reducida gradualmente al 35% en los últimos 2 segundos del ciclo de vida del TOTP, evitando que los alumnos capturen un código a punto de invalidarse.
- **Sincronización Dual de Reloj (WebSocket STOMP + Cron Local)**:
  - Sincronización instantánea con pulsos del servidor WebSocket (`/topic/totp`) combinada con un reloj local de alta precisión (`Math.floor(Date.now() / 1000) % 20`) para una animación a 60 FPS sin saltos ni congelaciones de red.
- **Atajos de Teclado Profesionales (Modo Presentador / Kiosco)**:
  - Tecla `F`: Alterna instantáneamente el **Modo Proyector de Pantalla Completa y Alto Brillo**.
  - Tecla `Espacio`: Fuerza la regeneración y sincronización inmediata del token TOTP.
  - Tecla `Esc`: Cierra el modo pantalla completa.
  - Soporte para **doble clic** sobre el contenedor del código QR para maximizar a pantalla completa.
- **Marca de Agua Forense contra Capturas Físicas (*Forensic Watermark*)**:
  - Superposición diagonal de baja opacidad con la firma criptográfica `SESSION #ID · SMART-CHECKIN VERIFIED · FECHA` embebida sobre el contenedor del código QR (tanto en vista reducida como en pantalla completa). Disuade el fraude de asistentes que intentan fotografiar la pantalla con un segundo dispositivo móvil para enviárselo a terceros.
- **Insignia Reactiva de Conectividad en Tiempo Real (Resiliencia Offline)**:
  - Monitorización reactiva de red (`navigator.onLine`, `online`, `offline`): muestra `Sincronizado en Vivo` (verde esmeralda pulsante) o `Modo Local Autónomo` (ámbar), indicando que el código QR continúa rotando de forma autónoma con el reloj interno del dispositivo si se pierde el Wi-Fi del aula.
- **Copia Rápida de PIN con Feedback Háptico**:
  - Botón de copia directa junto al PIN de 6 dígitos con confirmación visual interactiva y vibración física háptica (`navigator.vibrate([40, 60, 40])`) para dictado o asistencia de alumnos con cámaras dañadas.
- **Estrategia de Geolocalización en Capas (3-Tier Fallback)**:
  - Custom hook `useAdminGeolocation` con degradación escalonada: Tarea 1 de alta precisión (GPS, 4 s) → Tarea 2 estándar (Wi-Fi/Red, 6 s) → Tarea 3 extendida (8 s), garantizando que la interfaz nunca se bloquee si el dispositivo tarda en fijar coordenadas.

### Optimización (Performance, Consistencia & Versiones)
- **Migración Flyway V8 y Optimización de Índices de Alto Rendimiento (Estándares 2026)**:
  - Creada la migración [`V8__add_composite_and_range_performance_indexes.sql`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/src/main/resources/db/migration/V8__add_composite_and_range_performance_indexes.sql) para acelerar consultas analíticas y filtrado de grandes volúmenes de datos.
  - **Índice compuesto en fichajes (`idx_checkins_user_date`)**: Optimiza búsquedas temporales de fichajes por empleado (`user_id`, `check_in_date`) eliminando ordenaciones costosas en memoria para el cálculo de jornadas y exportación de expedientes laborales.
  - **Índices de formación (`idx_formations_date` e `idx_formations_status_date`)**: Acelera drásticamente el listado de convocatorias activas y el ordenamiento cronológico.
  - **Índice de asistencia (`idx_formation_attendances_form_user`)**: Búsqueda instantánea de asistencias por par `(formation_id, user_id)` para el control de aforo y actas.
  - **Índice de aprobación (`idx_appusers_comp_approved`)**: Acelera la carga de bandejas de administración y aprobación de usuarios por empresa.
  - **Sincronización de Entidades JPA**: Actualizadas las anotaciones `@Table(indexes = ...)` en [`Checkin.java`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/src/main/java/org/springframework/samples/smartcheckin/checkin/Checkin.java), [`Formation.java`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/src/main/java/org/springframework/samples/smartcheckin/formation/Formation.java), [`FormationAttendance.java`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/src/main/java/org/springframework/samples/smartcheckin/formation/FormationAttendance.java), [`User.java`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/src/main/java/org/springframework/samples/smartcheckin/user/User.java) y [`AuditLog.java`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/src/main/java/org/springframework/samples/smartcheckin/audit/AuditLog.java).
- **Sincronización Global de Versiones (v1.2.2)**:
  - Sincronizados todos los descriptores del proyecto a la versión oficial **1.2.2**: `pom.xml`, `frontend/package.json`, `version.json` y la caché del Service Worker a `da-cache-v1.2.2` en `sw.js`.
- **Insignias Informativas en Selector de Formaciones**:
  - Enriquecido el selector desplegable en [`QRGeneratorAdmin.js`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/frontend/src/admin/qr/QRGeneratorAdmin.js) mostrando etiquetas contextuales `(Finalizada)` y `(Borrador)` para una discriminación inmediata de convocatorias.
- **Suite de Pruebas Automatizadas Unitarias**:
  - Creada la suite [`SecureCaptureShield.test.js`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/frontend/src/components/SecureCaptureShield.test.js) con 5 pruebas de validación de eventos de pérdida de foco, teclado e interceptación.
  - Actualizado [`TotpRestControllerTests.java`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/src/test/java/org/springframework/samples/smartcheckin/totp/TotpRestControllerTests.java) con casos de prueba para el rechazo de emisión en formaciones cerradas.

---

## [1.2.1](https://github.com/jfpaardoo/smart-checkin-system/releases/tag/v1.2.1) - 2026-08-27

### Añadido (Features) & Mejoras de Seguridad
- **Previsualización y Gestión de Archivos Adjuntos Previo al Guardado (*File Upload Chips*)**:
  - Implementada lista de tarjetas/chips interactivos para archivos seleccionados en [`FormationEditAdmin.js`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/frontend/src/admin/formations/FormationEditAdmin.js) y [`useFormationEdit.js`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/frontend/src/admin/formations/hooks/useFormationEdit.js), mostrando icono de tipo de archivo (PDF, Word, Excel, Texto, Imagen), nombre, tamaño formateado (KB/MB) y botón de eliminación individual antes de subir al servidor.
- **Desbloqueo Universal de Documentación tras Finalización de Formación**:
  - Una vez que una formación es finalizada y cerrada por el formador/administrador (`status = CLOSED`), los materiales y temarios se desbloquean automáticamente para todos los empleados de la organización, permitiendo la consulta y descarga didáctica a quienes no pudieron asistir a la sesión presencial.
  - Las formaciones cerradas no desaparecen del catálogo del usuario: se muestran ordenadas con la insignia `Finalizada` y acceso completo a la visualización de documentos en [`FormationDetailsModal.js`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/frontend/src/user/dashboard/components/FormationDetailsModal.js).
- **Cierre de Convocatorias sin Asistentes (Flexibilidad Operativa)**:
  - Actualizado [`FormationService.java`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/src/main/java/org/springframework/samples/smartcheckin/formation/FormationService.java) y [`useFormationDetails.js`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/frontend/src/admin/formations/hooks/useFormationDetails.js) para permitir finalizar y certificar formaciones con 0 asistentes (sesiones desiertas), manteniendo la validación estricta de que si existen asistentes inscritos, el 100% debe tener check-out y firma digital estampada.
- **Sincronización en Tiempo Real por WebSockets en el Dashboard de Usuario**:
  - Suscripción reactiva en [`UserDashboard.js`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/frontend/src/user/dashboard/UserDashboard.js) a los canales STOMP `/topic/formations` y `/topic/notifications/{username}` con actualización silenciosa en segundo plano (*background silent revalidation*), reflejando nuevas publicaciones y cambios de estado instantáneamente sin recargar la página.
- **Botonera y Acciones Contextuales en Edición Administrativa**:
  - Simplificada la barra de acciones en [`FormationEditAdmin.js`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/frontend/src/admin/formations/FormationEditAdmin.js): al editar una formación ya publicada o cerrada se muestra un botón claro y directo *"Guardar Cambios"*, ocultando opciones redundantes de *"Guardar como Borrador"*.
- **Suite de Iconos Multiplataforma y PWA Adaptativa (PC / iOS / Android)**:
  - **PC / Escritorio (Windows / macOS / Linux)**: Generados [`logo192.png`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/frontend/public/logo192.png), [`logo512.png`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/frontend/public/logo512.png) y [`favicon.png`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/frontend/public/favicon.png) con fondo transparente a partir del diseño de alta resolución original. Al instalar la PWA o crear el acceso directo en Windows/Chrome/Edge, se visualiza la esfera circular estilizada sin marcos cuadrados artificiales.
  - **iPhone / iPad (iOS Safari)**: Diseñado [`apple-touch-icon.png`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/frontend/public/apple-touch-icon.png) de alta definición con el logotipo original centrado y fondo sólido `#1e2535`, eliminando artefactos y esquinas blancas provocadas por el squircle de Apple.
  - **Android (Chrome / Samsung Internet / Firefox)**: Creados [`maskable-icon-192.png`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/frontend/public/maskable-icon-192.png) y [`maskable-icon-512.png`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/frontend/public/maskable-icon-512.png) con zona segura del 80% (*Safe Zone*) en [`manifest.json`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/frontend/public/manifest.json) para adaptarse automáticamente a cualquier forma de launcher (círculo, squircle, lágrima).
  - **Service Worker & Caché**: Actualizado el caché del Service Worker a `da-cache-v1.2.1` en [`sw.js`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/frontend/public/sw.js) y sincronización de versiones con [`version.json`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/frontend/public/version.json).

### Corregido (Bug Fixes) & Refinamiento UI/UX
- **Contador Permanente en Pestaña "En Curso"**:
  - Corregido en [`UserFormationCategoryTabs.js`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/frontend/src/user/dashboard/components/UserFormationCategoryTabs.js) para mostrar siempre la insignia numérica de conteo, incluyendo el valor `(0)` de forma homogénea con el resto de categorías.
- **Superposición de Textos y Badges en Modal de Formación**:
  - Solucionado en [`FormationDetailsModal.js`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/frontend/src/user/dashboard/components/FormationDetailsModal.js) el solapamiento visual entre la etiqueta *"Desbloqueado tras finalización"* y el texto *"Haz clic para previsualizar"* mediante layout flexible responsivo con `flex-wrap` y espaciado adaptativo.
- **Insignias de Estado Semánticas en Listado y Modal de Usuario**:
  - Añadido soporte para el estado `Finalizada` (`isClosedNonAttended`) en [`DesktopUserFormationRow.js`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/frontend/src/user/dashboard/components/DesktopUserFormationRow.js), [`MobileUserFormationCard.js`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/frontend/src/user/dashboard/components/MobileUserFormationCard.js) y [`FormationDetailsModal.js`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/frontend/src/user/dashboard/components/FormationDetailsModal.js).

### Optimización (Performance & Seguridad)
- **Eliminación de Consultas N+1 en Analíticas y Exportaciones**:
  - Creado el método por lotes `findByUserIdIn` en [`FormationAttendanceRepository.java`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/src/main/java/org/springframework/samples/smartcheckin/formation/FormationAttendanceRepository.java) e indexación en memoria con `Collectors.groupingBy` en [`AnalyticsService.java`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/src/main/java/org/springframework/samples/smartcheckin/analytics/AnalyticsService.java), reduciendo drásticamente las consultas a la base de datos de N queries a 1 única consulta SQL agregada.
- **Refactorización con Patrón Builder en el API de Formaciones**:
  - Aplicado `Formation.builder()` en [`FormationRestController.java`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/src/main/java/org/springframework/samples/smartcheckin/formation/FormationRestController.java) para la clonación y sanitización inmutable de entidades de forma limpia y desacoplada.
- **Limpieza de Parámetros y Transaccionalidad en Servicios de Analítica**:
  - Unificado el filtrado de exportación en el record [`UserFormationFilterCriteria`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/src/main/java/org/springframework/samples/smartcheckin/analytics/AnalyticsService.java), resolviendo avisos de Sonar y eliminando llamadas internas anómalas a métodos `@Transactional`.
- **Hardening de Seguridad en Descarga de Diplomas y Documentación**:
  - Blindado [`CertificateController.java`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/src/main/java/org/springframework/samples/smartcheckin/exports/CertificateController.java) requiriendo `checkOutDate != null` para generar certificados PDF de asistencia.
  - Blindado `GET /api/v1/formations/{id}` y `GET /api/v1/formations` en [`FormationRestController.java`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/src/main/java/org/springframework/samples/smartcheckin/formation/FormationRestController.java) para ocultar las URLs de documentos antes del fichaje o del cierre oficial de la formación.

---

## [1.2.0](https://github.com/jfpaardoo/smart-checkin-system/releases/tag/v1.2.0) - 2026-08-23

### Añadido (Features) & Abstracciones Frontend
- **Motor de Sonidos Sintetizados y Respuestas Hápticas en Tiempo Real (*Web Audio & Haptics*)**:
  - Creado el gestor [`soundAndHaptics.js`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/frontend/src/util/soundAndHaptics.js) basado en la **Web Audio API** de baja latencia (0 ms, sin archivos externos ni peso extra, compatible 100% offline y PWA) y la **Web Vibration API** para dispositivos móviles.
  - Diseñados efectos sonoros armónicos y patrones hápticos específicos para:
    - *Lectura y escaneo de código QR*: Pitido agudo de confirmación y vibración instantánea.
    - *Éxito / Fichaje completado*: Acorde melódico ascendente (D5 &rarr; A5) y doble pulso háptico.
    - *Error o denegación*: Tono grave de alerta y doble vibración de aviso.
    - *Notificaciones y avisos del sistema*: Campana sutil y suave.
    - *Teclado numérico / Entrada de código*: Micro-clic táctil al teclear cada dígito.
  - Integrado de forma centralizada en [`ToastProvider.js`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/frontend/src/components/ToastProvider.js), [`ScannerCheckin.js`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/frontend/src/user/checkin/ScannerCheckin.js), [`ManualCheckinForm.js`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/frontend/src/user/checkin/components/ManualCheckinForm.js) y [`NotificationContext.js`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/frontend/src/context/NotificationContext.js).
- **Barra de Navegación y Desplegables en Cristal Líquido Translúcido (*Ultra Frosted Liquid Glass*)**:
  - Rediseñada la barra de navegación principal ([`AppNavbar.js`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/frontend/src/AppNavbar.js), [`navbar.css`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/frontend/src/static/css/layout/navbar.css)) para presentar una estética pura de cristal blanco translúcido en Modo Claro (`bg-white/50 backdrop-blur-2xl border-white/60 shadow-[0_12px_40px_rgba(31,38,135,0.10)]`) y cristal espacial sutil en Modo Oscuro (`dark:bg-slate-900/40`), eliminando sobre-saturaciones excesivas de color azul.
  - Ajustados todos los menús flotantes desplegables (Administración, Perfil, Idioma, Notificaciones y cajón móvil) con desenfoque de cristal denso (`backdrop-filter: blur(25px)`), adaptándose de forma armoniosa al tema activo con textos oscuros en modo claro y textos blancos en modo oscuro, evitando cualquier mezcla o traslúcido no deseado con el contenido de la página.
- **Feedback Específico y Contextual en Notificaciones Toast (Check-in & Check-out)**:
  - Clasificación de errores detallados en los flujos de escaneo y registro de asistencia: detección de QR/código de otra formación, formación ya fichada/registrada previamente, código expirado, convocatoria fuera de horario o no iniciada, y fallo de validación de firma.
- **Centrado Absoluto de Casillas en Informe Oficial Excel (FOR 99 HRS)**:
  - Calibración exacta de los anclajes de forma en [`OfficialFormationSheetService.java`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/src/main/java/org/springframework/samples/smartcheckin/exports/OfficialFormationSheetService.java) para centrar milimétricamente las "X" dentro de las casillas de verificación *Dentro de Jornada* y *Fuera de Jornada* de la plantilla oficial con tipografía en negrita y margen cero.

### Añadido (Features) & Abstracciones Frontend
- **Flujo Integral de Cierre y Certificación de Formaciones (Firma de Formador y Bloqueo)**:
  - Implementado el ciclo de vida de cierre de formación con validación de requisitos: todos los asistentes inscritos deben haber completado su checkout y estampado su firma digital.
  - Creado el endpoint `POST /api/v1/formations/{id}/close` en [`FormationRestController.java`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/src/main/java/org/springframework/samples/smartcheckin/formation/FormationRestController.java) y la lógica de validación transaccional en [`FormationService.java`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/src/main/java/org/springframework/samples/smartcheckin/formation/FormationService.java).
  - Integrado el modal accesible [`CloseFormationModal`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/frontend/src/admin/formations/components/FormationModals.js) con canvas de firma digital para el formador (`react-signature-canvas`), campo de observaciones e incidencias opcionales y selector de formador.
  - Almacenamiento seguro de la firma del formador en la nube/OneDrive a través de [`SignatureStorageService.java`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/src/main/java/org/springframework/samples/smartcheckin/signatures/SignatureStorageService.java).
  - Bloqueo total de modificaciones: una vez cerrada la formación, se bloquea la edición de datos, subida/borrado de documentos y la adición o eliminación de asistentes tanto en frontend como con guardas de seguridad en el backend.
- **Exportación Oficial de Formaciones con Firmas Digitales Incrustadas (Formato FOR 99 HRS)**:
  - Implementado el servicio [`OfficialFormationSheetService.java`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/src/main/java/org/springframework/samples/smartcheckin/exports/OfficialFormationSheetService.java) y endpoint `GET /api/v1/exports/formations/{id}/official-sheet` para rellenar automáticamente la plantilla oficial de calidad `FOR 99 HRS 103 (es) - Sumario y Registro de presencias`.
  - Incrusta dinámicamente el logo corporativo, los metadatos de la convocatoria (fecha, horario, lugar por defecto `"BA VILLAFRANCA"`, formador `"VICTOR PARDO"`, descripción y observaciones), el censo de formandos (nombre, DNI/código, casillas de horario de trabajo marcadas con "X"), las **firmas digitales PNG** de cada asistente y la **firma digital del formador** posicionada en el pie de página oficial.
  - Añadido el botón de descarga directa **"Registro Oficial (FOR 99)"** con icono de Excel en el panel de detalles de formación ([`FormationDetailsAdmin.js`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/frontend/src/admin/formations/FormationDetailsAdmin.js)).
- **Unificación y Homogeneización Global de Tablas y Botoneras de Acción**:
  - Estandarizado el contenedor de tabla en toda la plataforma (`rounded-3xl border border-white/60 dark:border-white/10 bg-white/40 dark:bg-slate-800/40 backdrop-blur-xl shadow-[0_8px_32px_0_rgba(31,38,135,0.06)]`) en usuarios, empresas, formaciones, asistentes, analíticas e historial de perfil.
  - Botones de acción unificados a píldoras de cristal cuadradas redondeadas (`p-2.5 rounded-xl border border-white/80 dark:border-white/10 hover:scale-105 active:scale-95 transition`) con soporte de modo oscuro.
  - Iconos identificadores en cápsula suave (`FaBuilding`, `FaUser`, `FaGraduationCap`) en la primera columna de todas las tablas del sistema.
- **Pantalla de Carga Inicial Adaptativa Dual (Modo Claro & Modo Oscuro)**:
  - Rediseñado el splash screen (`#splash-screen` en `index.html`) para detectar el tema activo sin parpadeos (*anti-FOUC*), con fondo de cristal suave, textos oscuros y acentos lima en Modo Claro, y estética espacial profunda en Modo Oscuro.
- **Suite de Componentes y Abstracciones Liquid Glass**:
  - `GlassModal`: Componente modal nativo accesible montado mediante React Portal (`createPortal`) con animaciones Framer Motion (`AnimatePresence`, `motion.div`), soporte de modo oscuro, cierre con `Escape` y bloqueo de scroll.
  - `GlassPageHeader`: Cabecera unificada para paneles de administración con icono en píldora brillante, título responsivo, subtítulo y ranura (*slot*) para acciones de exportación/creación.
  - `GlassFormHeader`: Cabecera simétrica para formularios con botón flotante de retroceso y badge de icono centrado.
  - `GlassEmptyState`: Componente homogéneo para estados vacíos o búsquedas sin resultados con icono brillante, título, descripción y llamada a la acción opcional.
  - `GlassConfirmModal`: Modal especializado para confirmación de eliminaciones o acciones críticas con alertas contextuales y gestión de estado de carga.
  - `StatusBadge`: Insignias de estado semánticas (`success`, `warning`, `danger`, `info`, `primary`, `neutral`) con soporte de indicador pulsante animado (*pulse indicator*) en tiempo real.
  - `GlassButton`: Botones táctiles con micro-interacciones de Framer Motion (`whileTap`, `whileHover`) y spinner de carga integrado.
  - `useDebounce`: Hook personalizado para retrasar entradas de búsqueda y filtros, evitando cálculos innecesarios en tiempo de escritura.
- **Sincronización de Modo Oscuro Cross-Tab**:
  - Escucha del evento nativo `storage` en `ThemeContext.js` para sincronizar el tema de forma instantánea y simultánea entre todas las pestañas activas del navegador.
  - Variable CSS `--da-primary-glow` integrada para efectos de relieve e iluminación corporativa en modo oscuro.
- **Micro-Animaciones con Framer Motion**:
  - Trazado vectorial dinámico SVG (`pathLength: 0 → 1`) con efecto *spring* en la pantalla de escáner QR tras fichaje exitoso (`ScannerCheckin.js`).
  - Transición fluida entre pestañas (`AnimatePresence mode="wait"`) y entrada escalonada (*stagger animation*) en las tarjetas de KPI del panel de analíticas (`AnalyticsDashboard.js`, `AnalyticsOverviewTab.js`).

### Corregido (Bug Fixes) & Refinamiento UI/UX
- **Pestañas de Filtro y Navegación Administrativa en Modo Oscuro**:
  - Añadido soporte nativo de modo oscuro para pestañas tipo píldora (`.da-tab-pill`, `.da-tab-pill-active`, `.da-tab-pill-pending` en [`adminPage.css`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/frontend/src/static/css/admin/adminPage.css), [`UserListTabs.js`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/frontend/src/admin/users/components/UserListTabs.js)), resolviendo fondos apagados y falta de contraste en las vistas de gestión de usuarios.
- **Modo Oscuro en Verificación de Seguridad Cloudflare Turnstile**:
  - Actualizado el contenedor y el widget de Turnstile en [`Register.js`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/frontend/src/auth/register/Register.js), [`RegisterForm.js`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/frontend/src/auth/register/components/RegisterForm.js) y [`ForgotPassword.js`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/frontend/src/auth/recover/ForgotPassword.js) para renderizar automáticamente el tema oscuro nativo (`options={{ theme: isDark ? 'dark' : 'light' }}`) sin desentonar con el formulario.
- **Homogeneización del Ancho de Tabla en Gestión de Empresas**:
  - Eliminada la restricción de ancho rígido en [`CompanyListAdmin.js`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/frontend/src/admin/companies/CompanyListAdmin.js) para que su longitud y distribución se alineen al 100% de manera consistente con las tablas de formaciones, usuarios y auditoría.
- **Ajuste Responsive de Badges en Tarjetas Móviles de Asistentes**:
  - Reestructurado el layout de las tarjetas de asistentes en móviles ([`FormationAttendeesTable.js`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/frontend/src/admin/formations/components/FormationAttendeesTable.js)) a dos filas independientes, solventando el aplastamiento y corte de texto en las insignias de estado de jornada.
  - Flexibilizadas las insignias de cabecera en [`FormationDetailsAdmin.js`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/frontend/src/admin/formations/FormationDetailsAdmin.js) para evitar solapamientos con el botón de regreso en pantallas estrechas.
- **Estilos Globales de Botones para Modo Claro y Modo Oscuro**:
  - Refactorizados los botones `.da-btn-secondary`, `.da-btn-primary`, `.da-btn-blue`, `.da-btn-danger` y `.da-btn-excel` en [`common.css`](file:///c:/Users/JFPARDO/OneDrive/Escritorio/smart-checkin-system/frontend/src/static/css/base/common.css) con fondos de cristal líquido y contrastes tipográficos nítidos para ambos modos visuales.
- **Panel de Notificaciones en Móvil**:
  - Resuelto el problema por el cual el panel de notificaciones en móviles aparecía vacío a pesar de llegar la notificación push y el contador de campana. Se conectó `NotificationBell.js` al renderizado responsive para mostrar las notificaciones en tiempo real tanto en móvil como en escritorio.
- **Amplitud y Aprovechamiento de Pantalla en Tarjetas de Acceso Rápido (Home Móvil)**:
  - Optimizado el ancho de las tarjetas (`da-action-card`, `home-card`) en pantallas móviles reduciendo márgenes ociosos laterales para que ocupen todo el ancho útil del dispositivo con padding equilibrado.
- **Fondo Oscuro e Insets en iOS Safari / WebKit**:
  - Solucionado el fondo blanco en bordes y áreas de sobre-desplazamiento (*overscroll canvas*) en iOS Safari declarando `background-color: #0f172a !important` y `color-scheme: dark` directamente en `html.dark` y `html.dark body`, así como la sincronización dinámica de la etiqueta `<meta name="theme-color">` en `index.html` y `ThemeContext.js`.
- **Selector de Fechas y Placeholder en Analíticas Móvil**:
  - Reemplazados los campos de fecha vacíos y desbordados en móviles por un componente `grid` responsivo con etiquetas superiores fijas (*Desde* / *Hasta*), icono de calendario y botón de borrado rápido, garantizando visualización homogénea en iOS y Android sin desbordamiento lateral.
- **Desglose de Formaciones Adaptativo en Detalle de Empleado (Analíticas)**:
  - Implementada vista de tarjetas y badges semánticos en dispositivos móviles (`md:hidden`) en `UserAnalyticsDetailModal.js`, sustituyendo la tabla rígida comprimida por tarjetas estilizadas con insignias de estado, horas asistidas y marcas de tiempo claras.
- **Cristales Oscuros en Analíticas, Perfil, Modales y Cierre de Sesión**:
  - Corregidos fondos blancos rígidos en las tarjetas KPI de Analítica (`AnalyticsOverviewTab.js`, `analyticsDashboard.css`), paneles de filtro (`EmployeeFilterPanel.js`), sesiones activas (`ActiveSessionsTab.js`), privacidad/GDPR (`PrivacyDataTab.js`), documentación adjunta (`FormationDetailsAdmin.js`), modal de detalles de formación (`FormationDetailsModal.js`) y modal de confirmación de salida (`Logout/index.js`).
- **Superposición de Etiquetas y Texto en Formularios de Entrada**:
  - Reemplazado el patrón *Floating Label* por etiquetas superiores dedicadas con tipografía nítida y contraste WCAG en `Login/index.js`, `RegisterForm.js`, `ForgotPassword.js` y `PasswordChangeCard.js`, evitando cualquier solapamiento visual provocado por el autorrellenado de navegadores y gestores de contraseñas.
- **Paginación Móvil y Navbar en Pantallas Grandes**:
  - Resuelto el desajuste visual de la paginación (`GlassPagination.js`) en móviles pasando de forma oval forzada a tarjeta redondeada `rounded-2xl` con distribución simétrica de controles.
  - Ampliado el ancho máximo de la barra de navegación superior (`AppNavbar.js`) en ordenadores a `max-w-[1440px]`.
- **Alineación de Lupa y Desplegables**:
  - Padding lateral interno fijado en `GlassSearchBar.js` para evitar solapamiento entre el icono de búsqueda y el texto de entrada.
  - Contexto de apilamiento corregido con `z-50` en `GlassDropdown.js` para evitar que los menús desplegables queden cubiertos por elementos adyacentes.
- **Resiliencia en Pruebas Unitarias y E2E**:
  - Corregido el aislamiento transaccional en `AuthoritiesServiceTests.java` añadiendo `@Transactional` a nivel de clase y aserción de autoridades requeridas.
  - Actualizados los selectores en Playwright E2E (`2fa-flow.spec.js` y `forgot-password-flow.spec.js`) con roles semánticos `getByRole` y eliminación del enlace de recuperación duplicado.

### Mejorado (Performance, Caché & Base de Datos)
- **Desacoplamiento y Eliminación Total de `reactstrap` y `bootstrap`**:
  - Migrados más de 25 componentes y vistas a **HTML5 semántico + Tailwind CSS**, eliminando dependencias obsoletas y erradicando el peso de `bootstrap.min.css` en el bundle inicial.
- **Caché en Memoria de Alto Rendimiento con Caffeine (Backend)**:
  - Integrada la biblioteca `com.github.ben-manes.caffeine:caffeine` y habilitada la infraestructura `@EnableCaching` en Spring Boot 3.
  - Configurado TTL de 10 minutos y límite de 500 entradas (`maximumSize=500, expireAfterWrite=10m`).
  - Anotados los métodos de consulta frecuente y datos maestros con `@Cacheable` y evicción en escritura (`@CacheEvict`) en `CompanyService`, `AuthoritiesService` y `DepartmentService`, reduciendo la latencia de 15-30 ms a <1 ms (RAM).
- **Indexación y Optimización de Base de Datos (Flyway V2)**:
  - Creado el script `V2__add_performance_indexes.sql` con índices B-Tree en columnas de alto volumen y claves foráneas (`appusers.company_id`, `appusers.authority`, `appusers.locator`, `appusers.is_approved`, `formation_attendances.user_id`, `formation_attendances.formation_id`, `checkins.user_id`, `checkins.formation_id`, `checkins.timestamp`, `audit_logs.timestamp`, `audit_logs.action`, `audit_logs.username`).
- **Caché en Cliente con SWR, Persistencia Multi-Sesión y Memoización**:
  - Migrados `UserListAdmin.js`, `CompanyListAdmin.js`, `FormationListAdmin.js` y `AuditDashboard.js` a `useSWR` para navegación instantánea (0 ms) con revalidación en segundo plano y sincronización en tiempo real por WebSocket.
  - Implementado proveedor de caché persistente `localStorageProvider` (`swrCacheProvider.js`) que conserva las tablas en disco entre sesiones y recargas del navegador.
  - Precarga predictiva en navegación (`onMouseEnter` en escritorio y `onTouchStart` en móviles) en `AppNavbar.js` con `preload` de SWR, anticipando la descarga de datos mientras el usuario apoya el dedo o el cursor.
  - Code-splitting total de todas las rutas en `App.js` con `lazyWithRetry` (Login, Register, Logout, Scanner, Dashboard) reduciendo el bundle inicial en más de un 50%.
  - Optimización de cabeceras de recurso (`dns-prefetch` y `preconnect` para Google Fonts) en `index.html`.
  - Desactivación de `spring.jpa.open-in-view` en backend para liberar conexiones al pool HikariCP inmediatamente tras la ejecución del servicio.
  - Eliminación de consultas N+1 en backend (`UserRepository.java`) mediante `LEFT JOIN FETCH u.company LEFT JOIN FETCH u.authority`.
  - Reducción del retardo artificial del splash screen a 250 ms en `index.html`.
  - Memoizado `UserTable.js` con `React.memo` para evitar re-renders superfluos durante el tecleo en el buscador.
  - Añadido `loading="lazy"` y `decoding="async"` en `SecureImage.js` para firmas y documentos adjuntos.
- **Estándares Móviles 2026 y Renderizado a 120Hz/60Hz (Touch Manipulation & GPU Compositing)**:
  - Eliminado el retraso de pulsación táctil (300 ms click delay) en iOS/Android mediante `touch-action: manipulation;` y `-webkit-tap-highlight-color: transparent;` global.
  - Prevención de desbordamiento elástico indeseado con `overscroll-behavior-y: none;`.
  - Aceleración por GPU (`transform: translateZ(0); backface-visibility: hidden;`) en tarjetas, paneles de cristal, tablas y barra de navegación.
  - Curvas de animación elásticas Apple ProMotion `--da-ease-spring` (`cubic-bezier(0.22, 1, 0.36, 1)`) y `--da-ease-smooth` integradas en `variables.css`.
  - Promoción de capas GPU en `PageTransition.js`, `GlassSearchBar.js` y componentes de carga.
  - Eliminado el coste de shader de `filter: blur()` durante transiciones de página completas, eliminando caídas de fotogramas (*jank*) en dispositivos móviles.
  - React 18 Concurrente con `useTransition` / `startTransition` en `GlassSearchBar.js` para que la escritura en el teclado responda a 60/120 fps constantes sin bloquear el hilo principal.
  - Renderizado virtualizado por CSS (`content-visibility: auto; contain-intrinsic-size: 0 52px`) en las filas de `UserTable.js`, `FormationTable.js` y `AuditDashboard.js`, haciendo el scroll de listas largas instantáneo.
  - Shimmer acelerado por hardware en `GhostLoader.js` con gradientes lineales fluidos.
- **Herramienta de Auditoría de Bundle**:
  - Incorporado el comando `npm run analyze` con `source-map-explorer` para inspeccionar el tamaño exacto de cada chunk de producción.

---

## [1.1.0](https://github.com/jfpaardoo/smart-checkin-system/releases/tag/v1.1.0) - 2026-08-19

### Añadido (Features)
- **Control de Versiones y Migraciones de Base de Datos con Flyway**:
  - Incorporada la infraestructura de migraciones automáticas con `flyway-core` y `flyway-database-postgresql`.
  - Creado el script de migración inicial de esquema `V1__init_schema.sql` que versiona todas las tablas del sistema (`companies`, `authorities`, `appusers`, `formations`, `formation_attendances`, `checkins`, `audit_logs`, `push_subscriptions`, `user_passkeys`, `password_reset_tokens`, `jwt_blacklisted_tokens`, `cloud_settings`, `platform_statistics`) con restricciones de integridad referencial y datos semilla auditados.
- **Fichajes Offline con IndexedDB y Auto-Sincronización en PWA**:
  - Módulo `offlineQueue.js` con almacenamiento local `IndexedDB` para permitir el fichaje mediante código QR en instalaciones sin cobertura de red (almacenes, naves industriales, centros logísticos).
  - Detección automática del restablecimiento de conexión (`window.ononline`) y sincronización desatendida en segundo plano con notificación toast al usuario.
- **Filtrado Multi-Empresa en Reportes y Exportaciones de Analítica**:
  - Parámetro `companyId` integrado en el servicio de analítica (`AnalyticsService`) y en todos los endpoints de exportación en `ExportRestController` (CSV, Excel, PDF para usuarios, asistencias a formaciones y fichajes).
  - Integrado el componente `GlassDropdown` con diseño Liquid Glass en el menú de exportación del panel analítico (`AnalyticsExportMenu.js`) y en el listado de usuarios (`UserListAdmin.js`).
- **Sincronización y Persistencia de Filtros en URL**:
  - Integrado `useSearchParams` en el panel analítico (`AnalyticsDashboard.js`) para sincronizar la pestaña activa (`?tab=overview|employees|formations`), facilitando la compartición y guardado de enlaces a vistas específicas entre administradores.
- **Observabilidad Cloud y Probes para Contenedores**:
  - Habilitadas las sondas de salud `liveness` y `readiness` de Spring Boot Actuator para Kubernetes, Docker y plataformas cloud (Render).

### Mejorado (Performance, Seguridad & Refactorización)
- **Asincronía en Envíos de Correo (`@Async`)**:
  - Anotado `EmailService.sendEmailWithAttachment` con `@Async("taskExecutor")` para evitar bloqueos del hilo HTTP durante la comunicación SMTP en registros, recuperaciones de contraseña y reportes.
- **Optimización de Conexiones JPA (`open-in-view=false`)**:
  - Desactivado Open Session In View para liberar conexiones de base de datos inmediatamente tras la ejecución de los servicios, optimizando el pool HikariCP bajo alta concurrencia.
- **Sanitización Global de Excepciones del Servidor (500)**:
  - Enmascarados los mensajes crudos en `ExceptionHandlerController.java` para devolver un mensaje seguro al cliente (`"Ha ocurrido un error interno en el servidor."`) registrando la traza completa únicamente en los logs del servidor.
- **Resolución Dinámica de Conexiones WebSocket**:
  - Extraída la función `resolveSocketUrl` en `WebSocketProvider.js` para soportar `REACT_APP_WS_URL`, dominios personalizados y pruebas en redes locales sin URLs hardcodeadas ni ternarias anidadas.
- **Reducción de Complejidad Cognitiva y Limpieza de Código**:
  - Refactorizado `AnalyticsService.getAllUsersAnalytics` eliminando sentencias `continue` redundantes y reduciendo la complejidad cognitiva con métodos auxiliares `isEligibleUser` y `matchesSearchQuery`.

### Corregido (Bug Fixes) & Resiliencia Frontend
- **Auto-Recuperación de Chunks y Resiliencia en Despliegues (`lazyWithRetry`)**:
  - Creado el helper `lazyWithRetry.js` y envueltas todas las vistas perezosas en `App.js` para erradicar los fallos `Loading chunk XX failed` (`ChunkLoadError`) en dispositivos móviles (especialmente Android) tras nuevos despliegues en el servidor.
  - Añadida detección de errores de empaquetado en `ErrorFallback` con acción de recarga transparente.
- **Rediseño y Centrado de Navbar en Cápsula Glassmorphism (`AppNavbar.js`)**:
  - Unificación a Tailwind CSS puro con dimensiones elásticas y centrado perfecto (`mx-3 md:mx-auto max-w-[1080px] rounded-[40px]`), eliminando conflictos de compilación de `@apply` y márgenes asimétricos.
- **Prevención de Desbordamiento Horizontal en Móviles Ultra-Estrechos**:
  - Corregido `min-width: 300px` en `.da-card` dentro de `responsive.css`, permitiendo que el contenedor se ajuste naturalmente a cualquier resolución móvil.
  - Añadido `overflow-x: hidden; width: 100%` en `#root` en `App.css` para blindar el viewport contra cualquier desajuste lateral.
- **Comportamiento Flotante de Desplegables (`GlassDropdown`) y Cámara**:
  - Desplegables posicionados siempre como menú flotante absoluto (`z-[9999]`) en todas las resoluciones, impidiendo que al abrir el selector de cámara se desplace o empuje el visor de vídeo y los botones hacia abajo.
- **Adaptabilidad Responsiva Integral en Paneles y Módulos**:
  - **Login**: Escalado dinámico (`transform: scale(...)`) del widget Cloudflare Turnstile en pantallas estrechas para evitar el ensanchamiento forzado del viewport y mantener el footer centrado.
  - **Paginación (`GlassPagination`)**: Controles de navegación compactos y elásticos que ocultan botones dobles extremos en móviles sin generar scrollbars.
  - **Auditoría (`AuditDashboard`)**: Badges de acción protegidos contra saltos de línea letra por letra (`whitespace-nowrap`) y truncado seguro de nombres de usuario.
  - **Analíticas (`AnalyticsDashboard`, `EmployeeCardList`, `AdvancedExportModal`)**: Eliminación de `minWidth: 280px` rígidos, métricas en cuadrícula adaptable y campos de fecha en columnas responsive.
  - **Formaciones (`FormationTable`, `FormationDetailsAdmin`)**: Cápsulas de estado con `flex-wrap` y cabecera de detalle reorganizada para evitar solapamiento entre el botón de retroceso y el título.
  - **Check-in Manual (`ManualCheckinForm`)**: Tipografía y espaciado entre caracteres elásticos (`clamp`) en el campo de código de 6 dígitos para ajustarse a cualquier ancho de pantalla sin desbordar los botones.
  - **Dashboard de Usuario (`UserFormationsTable`)**: Insignias de estado de formación (`En Curso`, `Completadas`) adaptadas con `flex-wrap` y `shrink-0` para no sobresalir de las tarjetas móviles.
- **Persistencia de Solicitud de Instalación PWA**:
  - Ajustado `PwaInstallPrompt.js` para ofrecer siempre el aviso de instalación en Android / PC y la guía de añadir a inicio en iOS mientras la app no esté instalada en modo *standalone*.

---

## [1.0.2](https://github.com/jfpaardoo/smart-checkin-system/releases/tag/v1.0.2) - 2026-08-18

### Corregido (Bug Fixes) & Mejoras
- **Prevención de Cierre de Sesión Involuntario en Escaneo QR**:
  - Sustituido el código HTTP `401 Unauthorized` por `400 Bad Request` en `CheckinRestController.java` ante códigos QR inválidos, expirados o de formaciones ya registradas, evitando que el interceptor de seguridad de Axios interprete la respuesta como expiración del JWT del usuario y expulse la sesión al login.
- **Sincronización del Estado de Trabajo (`isWorking`) en Fichaje Global**:
  - Corregido el método `processCheckinRecord` y el endpoint `checkIn` en `CheckinRestController.java` para actualizar y persistir `user.setIsWorking(type == ENTRADA)` en base de datos, garantizando que el sistema alterne fluidamente entre fichajes de Entrada y solicitudes de Salida con firma obligatoria.
- **Validación Estricta de Formación en Checkout (Frontend & Backend)**:
  - **Frontend (`CheckoutModal.js`)**: Comprobación explícita de que el `formationId` contenido en el código QR escaneado coincida con la formación seleccionada (`selectedAtt.formation.id`), mostrando la advertencia *"Este código QR pertenece a otra formación"* y reanudando la cámara sin avanzar a la firma si se escanea un QR erróneo.
  - **Backend (`FormationService.java`, `FormationRestController.java`, `FormationCheckoutRequest.java`)**: Incorporado el parámetro `token` y validación criptográfica TOTP por ID de formación (`totpService.verifyToken(token, formationId)`) para rechazar peticiones de checkout con tokens ajenos.
- **Manejador Global de `IllegalArgumentException`**:
  - Añadido `@ExceptionHandler(IllegalArgumentException.class)` en `ExceptionHandlerController.java` para devolver `400 Bad Request` con mensaje descriptivo ante cualquier violación de regla de negocio, evitando respuestas genéricas `500 Internal Server Error`.
- **Estandarización de Zonas Horarias (UTC / Local)**:
  - Forzada la zona horaria UTC en `SmartcheckinApplication.java` mediante `@PostConstruct init() { TimeZone.setDefault(TimeZone.getTimeZone("UTC")); }`, asegurando coherencia temporal idéntica entre entornos de desarrollo local y servidores en la nube (Render).
  - Unificado el formateo de fechas con `formatDate` en `UserFormationsTable.js` (vista móvil), `ScannerCheckin.js` y `ActiveSessionsTab.js`.
- **Internacionalización y Soporte Multilingüe Completo (8 Idiomas)**:
  - Añadidas y sincronizadas todas las claves de traducción de toasts y alertas de escaneo/checkout (`wrongFormationQr`, `gpsMissingWarning`, `useFrontCamera`, `useBackCamera`, `confirmSignature`) en los 8 idiomas soportados: Español (`es`), Inglés (`en`), Portugués (`pt`), Francés (`fr`), Alemán (`de`), Polaco (`pl`), Búlgaro (`bg`) y Rumano (`ro`).
- **Cámara QR y Soporte Multilente / Multidispositivo (iOS, Android y PC)**:
  - **Selección Inteligente de Lente Trasera**: Algoritmo `findBestBackCamera` en `useQrScanner.js` que detecta y selecciona por defecto la cámara trasera estándar principal (`0 / main / principal`) en smartphones con múltiples lentes (triple/cuádruple cámara), evitando inicios involuntarios en lentes macro o ultra gran angular.
  - **Formateo Amigable de Dispositivos**: Nombres limpios y comprensibles en los selectores desplegables (`Cámara Trasera Principal`, `Gran Angular`, `Teleobjetivo`, `Cámara Frontal`).
  - **Interfaz Compacta y Centrada**: Reubicado el botón de conmutación de cámara en la fila superior junto al desplegable `GlassDropdown`, manteniendo la misma proporción centrada (`aspectRatio: '1 / 1'`) y ajuste `object-fit: cover` en el visor de vídeo tanto en Check-in como en el modal de Checkout.
  - **Eliminación de Pantallas Negras y Bloqueos de Hardware**: Liberación explícita de los `MediaStreamTrack` y neutralización de los listeners `onabort` antes de transicionar entre lentes, erradicando los errores de consola `Uncaught RenderedCameraImpl video surface onabort()` y `AbortError: The play() request was interrupted`.
  - **Contenedor Estable durante la Carga**: Establecidas dimensiones fijas e indicador giratorio integrado (*"Iniciando cámara..."*) para prevenir saltos de interfaz o que el cuadro aparezca colapsado/aplastado mientras se conecta el stream de vídeo.
  - **Protección Nula en Checkout**: Resuelto el error `Cannot read properties of undefined (reading 'length')` en `CheckoutModal.js`.
- **Enrutamiento SPA y Prevención de Error 403 Forbidden en Recarga (F5)**:
  - Configurado matcher dinámico en `SecurityConfiguration.java` y forwarder por expresiones regulares en `SpaController.java` para despachar `index.html` ante cualquier ruta web del cliente (presente o futura) sin alterar la protección estricta de los endpoints de la API (`/api/**`, `/ws/**`).
- **Deduplicación de Sesiones y Revocación en Cierre de Sesión**:
  - Implementada deduplicación automática por dispositivo en `UserSessionService.java` para evitar acumulación de entradas redundantes de una misma máquina/navegador.
  - Expiración proactiva de sesiones inactivas (>24h) y revocación explícita del registro de sesión en base de datos al invocar `/api/v1/auth/logout` en `AuthController.java`.
- **Geolocalización (GPS) Robusta y Prevención de Fichajes sin Coordenadas**:
  - Estrategia de geolocalización multi-fase en `ScannerCheckin.js` y `QRGeneratorAdmin.js`: si la fijación GPS de alta precisión excede 6 segundos (típico en interiores), conmuta automáticamente a geolocalización por red móvil y Wi-Fi (`enableHighAccuracy: false`).
  - Añadida cápsula de estado con indicador LED de alto contraste (`GPS Administrador Vinculado`) en `QRGeneratorAdmin.js` para asegurar que el QR proyectado contenga las coordenadas antes del escaneo.
- **Sistema Automático de Actualizaciones para PWA y Móviles**:
  - Detección proactiva de nuevas versiones en segundo plano en `PwaUpdateNotification.js` al abrir la app, alternar pestañas (`visibilitychange`) o mediante comprobación periódica cada 15 minutos.
  - Implementada cápsula de actualización flotante Glassmorphism que permite recargar la app con un solo toque (`SKIP_WAITING`) sin tener que borrar el acceso directo del móvil ni vaciar cachés manualmente.
  - Configurado `Cache-Control: no-cache, no-store, must-revalidate` en `WebConfig.java` e `index.html` para `index.html` y `sw.js`, permitiendo que el cliente reciba siempre los archivos empaquetados más recientes de forma inmediata.
- **Diseño Glassmorphism y Accesibilidad**:
  - Rediseñado el botón "Desconectar cuenta de OneDrive" en `CloudSettingsAdmin.js` con estilo cápsula de cristal translúcido, borde suave y contraste mejorado.
  - Pantalla de Logout (`frontend/src/auth/logout`) perfectamente centrada en móviles con altura dinámica `100dvh` y botones tipo cápsula idénticos a los de Login y Home.
- **Persistencia de Sesión y Cookies en iOS WebKit / HTTPS**:
  - Detección dinámica de HTTPS (`isRequestSecure`: `request.isSecure() || X-Forwarded-Proto: https`) en `JwtUtils.java` para asignar automáticamente el atributo `Secure` en producción, garantizando que iOS Safari y WebKit Standalone (PWA) no descarten la cookie `jwt` en las peticiones `POST` autenticadas de fichaje.
  - Configurado `SameSite=Lax` y `Path=/` en las cookies de autenticación para garantizar la persistencia de la sesión en navegaciones internas entre menús de la aplicación.
  - Añadido fallback para leer el token desde la cabecera `Authorization: Bearer` en el endpoint `/api/v1/auth/validate`.
  - **Condicional HSTS en `SecurityConfiguration.java`**: Restringido el envío de la cabecera `Strict-Transport-Security` exclusivamente a conexiones HTTPS reales.
  - **Soporte CORS y Permisos Globales**: Configurado `setAllowedOriginPatterns` y `Permissions-Policy: camera=*, geolocation=*` para garantizar acceso a cámara y GPS en contenedores PWA.
  - **Resiliencia en `PrivateRoute.js`**: Implementada caché de validación en memoria (TTL 30s) y tolerancia a micro-cortes de red/timeouts para que caídas momentáneas de conectividad en móviles no cierren la sesión del usuario.
- **Estabilidad de Arranque y Endpoints en Backend**:
  - Eliminado el mapeo duplicado del endpoint `@GetMapping("/validate")` en `AuthController.java`, solucionando el fallo `IllegalStateException: Ambiguous mapping` que impedía el despliegue de Spring Boot.
- **Corrección de Concurrencia en Sesiones y Formaciones (`NonUniqueResultException`)**:
  - Sustituido `findByTokenHash` por `findFirstByTokenHashOrderByLastActivityAtDesc` y limpieza de registros concurrentes duplicados en `UserSessionService.java`, erradicando el fallo de Hibernate `NonUniqueResultException: 2 results were returned` que provocaba expulsiones inesperadas al login durante la validación de tokens en `AuthTokenFilter`.
  - Reemplazado `findByFormationAndUser` por `findFirstByFormationAndUserOrderByCheckInDateDesc` en `FormationAttendanceRepository.java` y `FormationService.java` para prevenir errores de base de datos en asistencias duplicadas.
- **Protección y Flujo de Check-in con QR**:
  - Protegida la ruta `/checkin` mediante `<PrivateRoute>` en `App.js` para evitar envíos no autenticados (`401 Unauthorized / Full authentication is required`).
  - Sustituido `fetch` nativo por la instancia estándar de Axios (`api.post`) en `ScannerCheckin.js` para garantizar la transmisión de cookies `HttpOnly` y un formateo consistente de errores.
  - Implementado overlay de carga flotante centrado (`fixed inset-0`) con `backdrop-blur` en `ScannerCheckin.js`, evitando desplazamientos bruscos del contenedor de la cámara.
- **Corrección de Registro y Validación de Código de 4 Dígitos**:
  - Implementada verificación preventiva e individual de `username`, `email` y `personalCode` en `AuthController.java` y `UserRepository.java`.
  - Corregido el mapeo de errores en `Register.js` que erróneamente informaba de código personal duplicado cuando el conflicto era por email o usuario.
- **Limpieza Visual y Responsive de Cloudflare Turnstile**:
  - Eliminado el marco contenedor redundante alrededor de Cloudflare Turnstile en las pantallas de Login, Recuperación de Contraseña y Registro, manteniendo un renderizado limpio, centrado y adaptado a dispositivos móviles.

---

## [1.0.1](https://github.com/jfpaardoo/smart-checkin-system/releases/tag/v1.0.1) - 2026-08-17

### Corregido (Bug Fixes)
- **Desplegables Responsivos y Animaciones**:
  - Refactorizado `GlassDropdown` y `AnalyticsExportMenu` con Tailwind CSS puro.
  - Comportamiento flotante con elevación y sombras en escritorio (`md:absolute`, `sm:absolute`).
  - Expansión inline fluida con Grid (`grid-rows-[0fr]` $\rightarrow$ `grid-rows-[1fr]`) en móvil que adapta la altura y empuja suavemente el contenido inferior sin desalineaciones.
  - Aislados los estilos de menú oscuro en `navbar.css` a `.da-navbar` para evitar contaminación en selectores y parpadeos en pantalla.
- **Flujo OAuth2 de OneDrive en Servidor**:
  - Detección dinámica del host y protocolo público (`X-Forwarded-Proto`, `X-Forwarded-Host`, `Host`, `Origin`) para resolver la URI de retorno sin forzar `localhost:8080`.
  - Codificación segura de la URL del frontend dentro del parámetro `state` de OAuth para redirección transparente tras la autorización en Azure.
  - Parametrización de rutas de callback mediante `@Value` cumpliendo con la regla SonarCloud `java:S1075`.
- **Protección Antidoble-Clic en Exportaciones**:
  - Añadido registro global de descargas concurrentes en `downloadExportFile.js` para descartar peticiones simultáneas del mismo archivo.
  - Estados de carga interactivos (`exportingType` / `isExporting`), spinners animados y bloqueo de botones (`disabled`) en `UserListAdmin`, `AnalyticsExportMenu` y `AuditDashboard`.
- **Gestión de Inactividad y Avisos de Sesión**:
  - Refresco automático del temporizador de inactividad en `api.js` ante cualquier petición y respuesta HTTP.
  - Detección de retorno de flujos externos mediante `visibilitychange` en `useIdleTimeout.js`.
  - Corrección de aviso duplicado por inactividad y limpieza automática del parámetro `?reason=timeout` de la URL en la pantalla de login (`history.replaceState`).

---

## [1.0.0](https://github.com/jfpaardoo/smart-checkin-system/releases/tag/v1.0.0) - 2026-08-17

Primera versión estable de **Smart Checkin System**: plataforma integral de control de presencia laboral, gestión de formaciones, seguridad avanzada y cumplimiento del Reglamento General de Protección de Datos (RGPD) para entornos corporativos e industriales.

### Añadido — Autenticación y Seguridad
- **Autenticación JWT Robusta**: Tokens de sesión en cookies `HttpOnly`, `Secure` y `SameSite=Strict` sin exposición de tokens en almacenamiento del navegador.
- **Autenticación de Doble Factor (2FA)**:
  - Soporte para aplicaciones autenticadoras TOTP (Google Authenticator, Authy, etc.).
  - Envío de códigos temporales de verificación vía correo electrónico.
  - **Códigos de Recuperación Offline (Backup Codes)**: Generación de 8 códigos de 8 caracteres alfanuméricos (`XXXX-XXXX`) hasheados con BCrypt en base de datos para acceso de contingencia de un solo uso.
- **Passkeys / WebAuthn (FIDO2)**: Inicio de sesión sin contraseña utilizando biometría (huella dactilar, Face ID, Windows Hello) o llaves de seguridad físicas.
- **Comprobación de Contraseñas Filtradas (HaveIBeenPwned)**: Validador con protocolo *k-Anonymity* en registro, cambio y reseteo de contraseña (solo se transmiten los primeros 5 caracteres del hash SHA-1; fail-open graceful).
- **Protección contra Bots y Ataques de Fuerza Bruta**: Integración de Cloudflare Turnstile CAPTCHA en inicio de sesión, registro y recuperación de cuenta.
- **Limitación de Tasa (Rate Limiting)**: Control por dirección IP mediante Bucket4j con resolución confiable de cabeceras de proxy inverso (`X-Forwarded-For`).
- **Bloqueo Inteligente y Detección de Anomalías**: Bloqueo progresivo ante intentos fallidos y registro automatizado de accesos sospechosos (`AnomalyDetectionService`).
- **Gestión de Sesiones Concurrentes**: Panel de control para listar dispositivos conectados y revocar sesiones activas remotamente.
- **Lista Negra de Tokens Revocados (JWT Blacklist)**: Invocación en tiempo real con purga programada en memoria/base de datos.
- **Recuperación de Contraseña Segura**: Flujo por correo electrónico con tokens efímeros de un solo uso.
- **Cifrado de Datos en Reposo**: Cifrado transparente JPA de campos sensibles (claves 2FA) mediante algoritmo criptográfico `AES-256-GCM`.
- **Cabeceras de Seguridad HTTP**: Configuración estricta de `Content-Security-Policy` (CSP), `Cross-Origin-Opener-Policy` (COOP), `Cross-Origin-Resource-Policy` (CORP) y `Permissions-Policy`.
- **Divulgación Responsable de Vulnerabilidades**: Archivo `security.txt` estándar bajo la especificación RFC 9116.

### Añadido — Funcionalidad de Negocio
- **Control de Fichajes y Asistencia**:
  - Fichaje mediante códigos QR dinámicos temporales basados en algoritmo TOTP.
  - Geolocalización opcional y validación de turnos laborales.
- **Gestión Integral de Formaciones**:
  - Convocatorias, control de asistencia por sesión y firma digital del participante.
  - Generación automática de certificados de asistencia en formato PDF.
  - Almacenamiento seguro de firmas en la nube con integración Microsoft OneDrive (OAuth2 / Azure AD).
- **Arquitectura Multi-Empresa**: Aislamiento por entidad corporativa (`Company`) como base de soporte multi-tenant.
- **Panel de Analítica y RR. HH.**:
  - Métricas de puntualidad, absentismo y horas trabajadas.
  - Exportación de informes en formatos CSV, Excel (XLSX) y PDF.
- **Notificaciones Multi-Canal**: Notificaciones Web Push (VAPID) en segundo plano, eventos en tiempo real vía WebSocket (STOMP) con canales privados por usuario (`/topic/notifications/{username}`) y disparador nativo en sistema operativo.
- **Progressive Web App (PWA) e Instalador Inteligente**:
  - Aplicación web instalable en móviles (Android / iOS Safari) y escritorios con banner nativo `PwaInstallPrompt` y modo *standalone*.
  - Sistema de detección de actualizaciones en caliente (*Auto-Update*) sin intermediación de tiendas de aplicaciones.
- **Diseño Glassmorphism y Experiencia Móvil**: Interfaz moderna basada en Tailwind CSS con tarjetas translúcidas (`backdrop-blur`), paleta de colores corporativa armónica y navegación táctil adaptable.
- **Internacionalización Integral (i18n)**: Soporte completo y sincronizado de interfaz en 8 idiomas (español `es`, inglés `en`, francés `fr`, alemán `de`, portugués `pt`, rumano `ro`, polaco `pl` y búlgaro `bg`) con paridad total de 852 claves.

### Añadido — Cumplimiento Normativo, Privacidad y RGPD
- **Derecho al Olvido (Art. 17 RGPD)**: Anonimización física y técnica de datos personales sin rotura de integridad referencial ni destrucción de registros fiscales/laborales obligatorios.
- **Retención y Purga Automatizada**: Tareas programadas (`@Scheduled`) para la eliminación legal de registros de auditoría y fichajes caducados.
- **Auditoría Criptográfica e Inmutable**: Registro de eventos (`AuditLog`) con cadena de bloques criptográfica (hash-chaining SHA-256 + firma HMAC) y verificador de integridad bajo demanda.
- **Evaluación de Impacto en Protección de Datos (DPIA / EIPD)**: Documentación exhaustiva de riesgos y medidas técnicas en `docs/DPIA_RGPD_Assessment.md`.
- **Registro de Actividades de Tratamiento (RAT)**: Registro formal conforme al Art. 30 del RGPD en `docs/RAT_Registro_Actividades_Tratamiento.md`.
- **Software Bill of Materials (SBOM)**: Generación automática de inventarios de dependencias (`bom.json` y `bom.xml`) mediante CycloneDX para cumplimiento de la directiva **NIS2** y el **Cyber Resilience Act (CRA)**.
- **Modelado de Seguridad**: Matriz de cumplimiento **OWASP ASVS v4** y análisis de amenazas **STRIDE**.

### Añadido — Observabilidad, Calidad y Rendimiento
- **Métricas y Telemetría**: Integración de Spring Boot Actuator y Micrometer para Prometheus (`/actuator/prometheus`, `/actuator/metrics`).
- **Optimización de Recursos (Low-RAM / 512 MB)**: Reducción del ~58% de consumo en memoria, Virtual Threads (Java 21) y carga perezosa (`lazy`) optimizada en JPA.
- **Suite de Pruebas**: Más de 70 clases de pruebas unitarias, de integración, de concurrencia y seguridad (JUnit 5, Mockito, Spring Security Test).
- **Pruebas End-to-End**: Suite automatizada con Playwright.
- **Análisis Estático Continuo**: Integración con SonarCloud para control de deuda técnica, cobertura y calidad de código.

### Añadido — Infraestructura y Despliegue
- **Contenedorización Docker**: Build multi-stage optimizado, ejecución con usuario no-root (`appuser`) y sondas de salud (`HEALTHCHECK`).
- **Configuración Cloud-Native**: Gestión de secretos e infraestructuras mediante variables de entorno (12-Factor App) sin credenciales en el repositorio.
