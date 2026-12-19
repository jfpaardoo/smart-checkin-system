# Informe Comparativo: Java + Render vs Rust + Render (`v2.0.0`)

Fecha de medición: **2026-12-19** · Rama: `feat/v2.0.0` · Imagen optimizada: `smart-checkin-system:v2-rust` (`Dockerfile` raíz en 3 etapas).

Este informe compara el despliegue de producción **antes** (**v1.7.1**: Java 21 + Spring Boot 3.5.16 + React 18) frente al despliegue **después** (**v2.0.0**: Rust Axum 0.8 + SQLx 0.8 + Tokio 1 + Preact 10 / Vite 6) sobre un contenedor único compatible con **Render (plan 512 MB)**.

---

## 1. Resumen Ejecutivo de Métricas Medidas

| Métrica | Antes (`v1.7.1`: Java 21 + React 18) | Ahora (`v2.0.0`: Rust + Preact 10) | Mejora Real |
|---|---:|---:|---:|
| **Imagen Docker unificada (app + SPA)** | **784 MB** (`eclipse-temurin:21-jre-alpine` + JAR + frontend) | **56.5 MB** (`distroless/cc-debian12:nonroot` + binario + SPA + WASM + 8 locales) | **-92.8 % (~13.9× menor)** |
| **Artefacto backend compilado** | Fat JAR Spring Boot (~100+ MB + JRE 21) | **8.24 MB** binario `strip` (`opt-level="s"`, `lto="thin"`, `panic="abort"`) | **Mínimo impacto** |
| **SPA compilada (`frontend/build`)** | React 18 + Vite 6 | **5.22 MB** en disco (incluye `zxing_reader.wasm` 946 KB y 8 idiomas) | Autocontenida |
| **RAM en reposo (`docker stats`)** | **387.4 MiB** (CPU `0.28 %` tras arrancar) | **4.648 MiB** (CPU `0.01 %`) | **-98.8 % (~83× menos)** |
| **RAM tras atender tráfico SPA + WASM + Health** | > 387.4 MiB (crecimiento con heap `-Xmx320m` + metaspace + buffers) | **5.02 MiB** (CPU `0.02 %`) | **-98.7 %** |
| **Margen libre en Render (512 MB)** | **~125 MiB** (riesgo real de `OOMKill` en picos PDF/Excel) | **~507 MiB libres** | **+382 MiB de margen** |
| **Cold-start (arranque → `/actuator/health` `200 UP`)** | ~12–18 s típicos en JVM Spring Boot (start-period `40s` en Dockerfile) | **453 ms** (medido desde `docker run` hasta `200 {"status":"UP"}` con PostgreSQL) | **~26–40× más rápido** |
| **Bundle frontend `vendor-react` (gzip)** | 58.94 kB | **23.41 kB** | **-60.3 %** |
| **Carga inicial frontend (gzip)** | 247.41 kB | **211.40 kB** | **-14.6 %** |
| **Total JS frontend (gzip)** | 657.72 kB | **618.81 kB** | **-5.9 %** |
| **Build Docker completo (3 etapas)** | Maven + Node | **106.1 s** (`1m46s`, bajó desde `124 s` antes de `npm ci --no-audit --no-fund`) | Predecible en CI |

> *Metodología:* las cifras de `v2.0.0` fueron medidas en vivo sobre la imagen `smart-checkin-system:v2-rust` recién compilada (`docker images`, `docker history`, cronómetro hasta `GET /actuator/health` `200 OK` usando `SPRING_DATASOURCE_URL=jdbc:postgresql://db:5432/...` y `docker stats --no-stream`). Las cifras de Java (`784 MB` y `387.4 MiB`) proceden de la medición base registrada en [RUST_BACKEND_MIGRATION.md](RUST_BACKEND_MIGRATION.md).

---

## 2. Impacto Real en Render (512 MB Free / Starter)

### Antes: Java + Spring Boot (`Dockerfile.java`)
- **Riesgo de OOMKill:** en un contenedor de 512 MB, Spring Boot + Hibernate + Tomcat ocupaban ~387 MiB ya en reposo (`-Xms128m -Xmx320m -XX:+UseSerialGC`). Al generar informes PDF/Excel o atender varias subidas multipart concurrentes, el margen (~125 MiB) se agotaba con facilidad.
- **Spin-down lento:** en el plan gratuito de Render (suspensión por inactividad), despertar la JVM implicaba ~12–18 s (o más con CPU compartida) antes de responder la primera petición.
- **Despliegues pesados:** imagen de 784 MB con mayor tiempo de *pull* y despliegue.

### Ahora: Rust + Preact/Vite (`Dockerfile` raíz)
- **Estabilidad de memoria radical:** el proceso unificado (API + WebSocket STOMP + scheduler + estáticos SPA/WASM) arranca en **4.65 MiB** y tras servir HTML, fallback SPA, `zxing_reader.wasm` (946 KB) y `/actuator/health` apenas alcanza **5.02 MiB** — dejando **> 99 % del contenedor libre** para picos reales.
- **Despertar casi instantáneo:** **453 ms** en frío desde `docker run` hasta `200 {"status":"UP"}` conectado a PostgreSQL, haciendo prácticamente imperceptible el *spin-down* de Render.
- **Cero reconfiguración de variables en Render:**
  - Lee `PORT` dinámicamente.
  - Acepta `DATABASE_URL` y `SPRING_DATASOURCE_URL=jdbc:postgresql://...` (elimina `jdbc:` e inyecta `SPRING_DATASOURCE_USERNAME` / `PASSWORD` con *percent-encoding*).
  - Mantiene alias Spring/Render (`APP_ENCRYPTION_SECRET`, `SMARTCHECKIN_APP_TOTPSECRET`, `APP_CAPTCHA_SECRET`, `SMARTCHECKIN_SECURITY_AUDIT_HMAC_SECRET`, `WEBAUTHN_RPID`, `WEBAUTHN_RPNAME`).
  - `JWT_COOKIE_SECURE` toma `true` automáticamente cuando `ENVIRONMENT=prod`.
- **Redeploys sin cortes:** manejo nativo de señal Unix **`SIGTERM`** (`shutdown_signal()` en `main.rs`) para drenar conexiones activas durante los despliegues *zero-downtime* de Render.
- **Pool PostgreSQL eficiente:** configurable mediante `DB_MAX_POOL_SIZE` (defecto `10`, `min_connections = 1`) para respetar los límites de conexiones en planes gratuitos de Render Postgres / Neon.

---

## 3. Optimizaciones Finales Aplicadas en `v2.0.0`

1. **Perfil de compilación `[profile.release]` (`backend-rs/Cargo.toml`):** `opt-level = "s"`, `lto = "thin"`, `codegen-units = 1`, `strip = true`, `panic = "abort"`. Redujo la imagen final unificada (Rust + Preact + WASM + 8 locales) de **64.7 MB** a **56.5 MB** (-12.7 % adicional).
2. **Recorte de features de `tokio`:** de `["full"]` a únicamente `["rt-multi-thread", "macros", "net", "time", "sync", "signal", "fs"]`, reduciendo superficie de compilación y código enlazado.
3. **Señal `SIGTERM` en Unix (`backend-rs/src/main.rs`):** drenado limpio en Render además de `SIGINT` (`Ctrl+C`).
4. **Pool PostgreSQL configurable (`DB_MAX_POOL_SIZE` + `min_connections = 1`):** evita mantener conexiones ociosas innecesarias.
5. **Stage frontend más rápido (`Dockerfile`):** `npm ci --no-audit --no-fund`.

---

## 4. Calidad, Seguridad y Verificación (`v2.0.0`)

- **Rust (`backend-rs/`):** `cargo fmt --check` limpio, `cargo clippy --all-targets -- -D warnings` con **0 warnings**, **64/64 unit tests passed** (`9.53s`) y suite E2E **`tests/api.rs` passed** (`39.64s`) contra PostgreSQL 15 (`V1`–`V18`).
- **Frontend (`frontend/`):** `i18n:check` (**1349 claves**, 8 idiomas), Vitest (**13 archivos / 66 tests passed**), React Doctor **`100 / 100`**, y Playwright `qr-code-checkout-flows.spec.js` (**6/6 passed**, `25.6s`).
- **Superficie de ataque reducida:** runtime `gcr.io/distroless/cc-debian12:nonroot` sin shell, sin gestor de paquetes y sin JVM; cabeceras ASVS L3 (`CSP` con `'wasm-unsafe-eval'`, `COOP`, `CORP`, `HSTS`), CSRF doble cookie y rate limiting Token Bucket por tiers.

---

## 5. Compromisos y Consideraciones Honestas

- **Tiempo de compilación inicial en Render:** la etapa Rust en frío tarda ~**1m46s** (`106.1 s` en Docker local), algo mayor que una build Maven cacheada, aunque compensado en cada despliegue por el *pull* de **56.5 MB** frente a **784 MB**.
- **Migraciones Flyway externalizadas:** Rust no ejecuta Flyway al arrancar. Las migraciones `V1`–`V18` ya están aplicadas; cualquier futura migración SQL nueva debe ejecutarse sobre PostgreSQL antes de desplegar la nueva versión del binario Rust.
- **Respaldo disponible:** el `Dockerfile` original de Java permanece intacto en [Dockerfile.java](../../Dockerfile.java) (perfil `java` en [docker-compose.yml](../../docker-compose.yml)) para comparaciones o *rollback* temporal.
- **Checklist antes de desplegar en Render (`ENVIRONMENT=prod`):** confirmar `AUDIT_HMAC_SECRET` (≥ 32 chars y distinta de `JWT_SECRET`), `TOTP_SECRET` y `CAPTCHA_SECRET` reales; Rust aborta el arranque en producción si detecta valores por defecto.
