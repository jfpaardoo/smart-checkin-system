# Guía de Despliegue en Servidor con Docker

Esta guía describe el procedimiento para desplegar el sistema **Distribution Academy (Smart Check-in System)** en servidores Linux (Ubuntu/Debian, AWS EC2, GCP Compute Engine, DigitalOcean, etc.) utilizando Docker y Docker Compose.

---

## Requisitos Previos del Servidor

- **Docker Engine** (v20.10 o superior)
- **Docker Compose** (v2.0 o superior)
- Acceso con privilegios de superusuario (`sudo`)
- Puertos abiertos en el cortafuegos (firewall): `80`, `443`, `8080` (según configuración)

---

## Procedimiento de Despliegue

### 1. Clonar el repositorio en el servidor
```bash
git clone https://github.com/jfpaardoo/smart-checkin-system.git
cd smart-checkin-system
```

### 2. Configurar variables de entorno
```bash
cp .env.example .env
# Editar las credenciales de producción
nano .env
```

### 3. Levantar la aplicación con Docker Compose
```bash
# Stack principal v2.0 (Rust + Preact/Vite en :8080 + PostgreSQL)
docker compose up -d --build

# Solo API Rust en :8081 (para desarrollo con Vite hot-reload en :3000)
docker compose --profile rust up -d --build db backend-rs

# Stack legado opcional (Java / Spring Boot con Dockerfile.java)
docker compose --profile java up -d --build db app-java
```

### 4. Verificar el estado de los contenedores
```bash
docker compose ps
```

---

## Despliegue Automático en Render (Rust + Preact/Vite)

El [Dockerfile](../Dockerfile) raíz construye en 3 etapas la SPA de **Preact 10 + Vite 6** y el binario **Rust (`smartcheckin-api`)** sobre `gcr.io/distroless/cc-debian12:nonroot`, sirviendo ambos desde el mismo proceso.

Al hacer `push` a la rama desplegada en Render, el servicio Docker detecta automáticamente el `Dockerfile` raíz y arranca en Rust **sin necesidad de reescribir las variables de entorno existentes**:
- `PORT`: Render inyecta el puerto automáticamente (p. ej. `10000`) y `backend-rs` lo lee de `AppConfig::from_env()`.
- `DATABASE_URL` / `SPRING_DATASOURCE_URL`: si está definido `SPRING_DATASOURCE_URL=jdbc:postgresql://...` sin credenciales embebidas, `backend-rs` elimina el prefijo `jdbc:` e inyecta `SPRING_DATASOURCE_USERNAME` / `SPRING_DATASOURCE_PASSWORD` con *percent-encoding*.
- Alias soportados: `APP_ENCRYPTION_SECRET`, `SMARTCHECKIN_APP_TOTPSECRET`, `APP_CAPTCHA_SECRET`, `SMARTCHECKIN_SECURITY_AUDIT_HMAC_SECRET`, `WEBAUTHN_RPID`, `WEBAUTHN_RPNAME`.
- `STATIC_DIR=/app/static` y `APP_UPLOAD_DIR=/app/uploads/signatures` vienen preconfigurados en el `Dockerfile`.
- `JWT_COOKIE_SECURE` toma `true` por defecto cuando `ENVIRONMENT=prod` (o `SPRING_PROFILES_ACTIVE=prod`).
- Las rutas SPA (`/`, `/dashboard`, `/checkin`, ...) devuelven `index.html` con `no-store, must-revalidate`, `/static/*` usa caché inmutable de 1 año, `/locales/*` usa `no-cache`, y `/api/*`, `/ws*`, `/actuator/*` no coincidentes devuelven `404` JSON.
- El servicio Java se conserva temporalmente como respaldo en `Dockerfile.java` (perfil `java` de `docker-compose.yml`).

> [!IMPORTANT]
> **Migraciones de esquema PostgreSQL:** mientras las migraciones Flyway `V1`–`V18` sigan gestionadas por Spring Boot, cualquier futura migración SQL nueva debe aplicarse contra la base de datos de producción antes del despliegue del binario Rust.

---

## Perfil de Desarrollo: Backend Rust solo API (`backend-rs`, puerto `8081`)

El servicio `backend-rs` (`distroless/cc-debian12:nonroot`, **56.5 MB** en disco / **~3 MiB** RAM en reposo) expone la API sin `STATIC_DIR` para trabajar con Vite hot-reload en `:3000`.

- **Volumen persistente de firmas y documentos locales:** `./uploads:/app/uploads` (evita perder firmas locales `*.png` al reconstruir el contenedor; las firmas/adjuntos en OneDrive se descargan vía `OneDriveClient`).
- **CSP y escáner QR:** incluye `'wasm-unsafe-eval'` en `script-src` para compilar `/wasm/zxing_reader.wasm` servido localmente desde el frontend.
- **Pruebas multi-dispositivo (tablet y móviles por LAN):** los navegadores móviles (iOS Safari / Android Chrome) bloquean `getUserMedia` sobre HTTP no-`localhost`. En despliegues o pruebas reales con dispositivos móviles debe servirse siempre bajo **HTTPS** (proxy inverso TLS o túnel seguro).
- **Frontend conectado a Rust en desarrollo:**
  ```powershell
  $env:VITE_API_TARGET = "http://127.0.0.1:8081"
  cd frontend
  npm start
  ```

---

## Comandos de Operación y Mantenimiento

- **Inspección de registros (logs) en tiempo real:**
  ```bash
  docker compose logs -f app
  docker compose logs -f backend-rs
  ```

- **Detención de los servicios:**
  ```bash
  docker compose --profile rust down
  ```

- **Reinicio del servicio backend:**
  ```bash
  docker compose restart app
  docker compose restart backend-rs
  ```

- **Actualización a la última versión del código:**
  ```bash
  git pull origin main
  docker compose up -d --build
  ```

---

## Acceso y Verificación

Una vez inicializados los contenedores, los servicios estarán disponibles en:
- **Interfaz Web Principal (Rust + Preact/Vite):** `http://<ip-o-dominio-servidor>:8080`
- **API Backend Rust solo API (perfil `rust`):** `http://127.0.0.1:8081/actuator/health`
- **Consola Swagger UI (Rol ADMIN):** `http://<ip-o-dominio-servidor>:8080/swagger-ui`
- **Comprobación de Salud (Actuator Health):** `http://<ip-o-dominio-servidor>:8080/actuator/health`
