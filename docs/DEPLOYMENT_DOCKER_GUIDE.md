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
# Stack principal (Java / Spring Boot en :8080 + PostgreSQL)
docker compose up -d --build

# Perfil v2.0 (Backend Rust en :8081 + PostgreSQL)
docker compose --profile rust up -d --build db backend-rs
```

### 4. Verificar el estado de los contenedores
```bash
docker compose ps
```

---

## Perfil v2.0: Backend Rust (`backend-rs`, puerto `8081`)

El servicio `backend-rs` (`distroless/cc-debian12:nonroot`, **56.5 MB** en disco / **~3 MiB** RAM en reposo) convive con el backend Java sobre el mismo PostgreSQL (propiedad de migraciones Flyway `V1`–`V18` en Spring Boot).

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
- **Interfaz Web Principal (Java):** `http://<ip-o-dominio-servidor>:8080`
- **API Backend Rust v2.0:** `http://127.0.0.1:8081/actuator/health`
- **Consola Swagger UI (Rol ADMIN):** `http://<ip-o-dominio-servidor>:8080/swagger-ui/index.html` (o `http://127.0.0.1:8081/swagger-ui` en Rust)
- **Comprobación de Salud (Actuator Health):** `http://<ip-o-dominio-servidor>:8080/actuator/health`
