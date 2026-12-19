<div align="center">

# Distribution Academy — Smart Check-in System

### Sistema Empresarial de Control de Asistencia, Fichaje Seguro con QR Dinámico (TOTP) y Gestión de Formaciones

[![Java](https://img.shields.io/badge/Java-21-ED8B00?style=flat-square&logo=openjdk&logoColor=white)](https://openjdk.org/)
[![Spring Boot](https://img.shields.io/badge/Spring_Boot-3.5.16-6DB33F?style=flat-square&logo=springboot&logoColor=white)](https://spring.io/projects/spring-boot)
[![Rust](https://img.shields.io/badge/Rust-Axum_0.8_+_SQLx_0.8-000000?style=flat-square&logo=rust&logoColor=white)](docs/v2/RUST_BACKEND_MIGRATION.md)
[![Preact](https://img.shields.io/badge/Preact-10_(preact%2Fcompat)-673AB8?style=flat-square&logo=preact&logoColor=white)](docs/v2/PREACT_MIGRATION.md)
[![PostgreSQL](https://img.shields.io/badge/PostgreSQL-15%2F16-316192?style=flat-square&logo=postgresql&logoColor=white)](https://www.postgresql.org/)
[![Docker](https://img.shields.io/badge/Docker-24.0+-2496ED?style=flat-square&logo=docker&logoColor=white)](https://www.docker.com/)
[![Playwright](https://img.shields.io/badge/Playwright-E2E-2EAD33?style=flat-square&logo=playwright&logoColor=white)](https://playwright.dev/)
[![Security](https://img.shields.io/badge/Security-OWASP_ASVS_L3-red?style=flat-square&logo=shield)](docs/OWASP_ASVS_v4_Matrix.md)
[![License](https://img.shields.io/badge/License-MIT-blue.svg?style=flat-square)](LICENSE)

<br/>

<p align="center">
  <b>Plataforma integral diseñada para entornos industriales y corporativos de alta concurrencia.</b><br/>
  Previene el fraude presencial (<i>buddy punching</i>) mediante códigos QR de un solo uso basados en algoritmos criptográficos TOTP, digitaliza el ciclo formativo corporativo y ofrece trazabilidad forense de registros laborales cumpliendo con el RGPD y normativas internacionales de auditoría.
</p>

[Portal de Documentación](docs/README.md) • [Migración Rust v2.0](docs/v2/RUST_BACKEND_MIGRATION.md) • [Migración Preact v2.0](docs/v2/PREACT_MIGRATION.md) • [Catálogo de APIs](docs/API_DOCUMENTATION.md) • [Guía de Despliegue](docs/DEPLOYMENT_DOCKER_GUIDE.md) • [Política de Seguridad](SECURITY.md)

</div>

---

## Tabla de Contenidos

- [Visión General y Propuesta de Valor](#visión-general-y-propuesta-de-valor)
- [Arquitectura del Sistema](#arquitectura-del-sistema)
- [Características Principales](#características-principales)
- [Stack Tecnológico](#stack-tecnológico)
- [Requisitos Previos](#requisitos-previos)
- [Puesta en Marcha](#puesta-en-marcha)
  - [Opción 1: Despliegue con Docker Compose (Recomendado)](#opción-1-despliegue-con-docker-compose-recomendado)
  - [Opción 2: Desarrollo Local Nativo](#opción-2-desarrollo-local-nativo)
- [Variables de Entorno](#variables-de-entorno)
- [Estrategia de Pruebas y Calidad](#estrategia-de-pruebas-y-calidad)
- [Ciberseguridad y Cumplimiento Normativo](#ciberseguridad-y-cumplimiento-normativo)
- [Estructura del Proyecto](#estructura-del-proyecto)
- [Gobernanza y Contribución](#gobernanza-y-contribución)
- [Licencia y Autor](#licencia-y-autor)

---

## Visión General y Propuesta de Valor

En centros de producción, plataformas logísticas y organizaciones con turnos rotativos, los sistemas manuales o de tarjetas de proximidad presentan vulnerabilidades operativas de suplantación (*buddy punching*), generan cuellos de botella en los accesos y carecen de validez probatoria frente a inspecciones y auditorías.

**Distribution Academy (Smart Check-in System)** solventa esta problemática mediante:
1. **Códigos QR Dinámicos Efímeros (TOTP):** Generados y validados criptográficamente en el servidor, caducan cada 15–30 segundos impidiendo el uso de capturas de pantalla compartidas.
2. **PWA para Planta:** Experiencia de usuario ágil con soporte offline, modo de alto contraste para lectura óptica y retroalimentación táctil háptica.
3. **Conformidad Legal y Trazabilidad:** Firma digital en canvas HTML5 para confirmación de horas y exportación de auditorías firmadas criptográficamente con función hash SHA-256.

---

## Arquitectura del Sistema

El sistema implementa una arquitectura desacoplada en tres capas principales con soporte para escalado horizontal y despliegue híbrido:

```mermaid
graph TB
    subgraph Cliente ["Capa de Presentación (PWA)"]
        UI["Preact 10 (preact/compat) + Vite 6"]
        SW["Service Worker (Web Push / Cache)"]
        Scanner["Lector QR (@yudiel/react-qr-scanner + WASM local)"]
        Canvas["Firma Digital (signature_pad)"]
    end

    subgraph Perimetro ["Seguridad Perimetral"]
        CF["Cloudflare Turnstile (Anti-Bot)"]
        RL["Rate Limiting (Token Bucket / Bucket4j)"]
        CSP["Content Security Policy ('wasm-unsafe-eval')"]
    end

    subgraph BackendApp ["Backend Dual (Strangler Fig v2.0)"]
        AuthModule["Seguridad: JWT + Passkeys (FIDO2) + 2FA + CSRF"]
        TotpEngine["Motor Criptográfico TOTP (RFC 6238)"]
        WsBroker["Broker STOMP 1.2 WebSocket nativo (/ws)"]
        BatchEngine["Scheduler RGPD + Auto-Checkout + Push VAPID"]
        ReportGen["PDF / Excel (FOR 99, Diploma, KPIs SHA-256)"]
    end

    subgraph Persistencia ["Capa de Datos y Almacenamiento"]
        DB[(PostgreSQL 15/16)]
        OneDrive["Microsoft Graph API (OneDrive Docs & Backup)"]
        Mail["Brevo HTTPS / SMTP (Alertas & Recuperación)"]
    end

    UI --> CF --> RL --> CSP --> AuthModule
    UI --> WsBroker
    AuthModule --> TotpEngine
    TotpEngine --> DB
    BatchEngine --> ReportGen --> Mail
    BatchEngine --> OneDrive
    WsBroker --> UI
```

---

## Características Principales

* **Fichaje Seguro Anti-Fraude:** Validación de tokens TOTP con tolerancia temporal de ventana deslizante calculada exclusivamente en servidor.
* **PWA Nativa con Soporte Web Push (VAPID):** Notificaciones nativas al sistema operativo incluso con el navegador cerrado mediante criptografía de curva elíptica `prime256v1`.
* **Autenticación Multi-Factor y Passkeys:** Soporte para contraseñas seguras con cifrado BCrypt, segundo factor TOTP (Google Authenticator) y autenticación biométrica sin contraseñas (FIDO2 / WebAuthn).
* **Firma Digital:** Captura de rúbrica en pantalla táctil con sellado temporal para registros de salida.
* **Analítica en Tiempo Real:** Panel interactivo con Recharts para seguimiento de horas trabajadas, ausentismo y distribución de personal.
* **Reportes Automatizados con Firma de Integridad:** Tareas programadas de Spring Batch que ensamblan informes ejecutivos periódicos en PDF y los despachan por correo electrónico.
* **Internacionalización Completa:** Soporte multilingüe en 8 idiomas europeos (Español, Inglés, Portugués, Francés, Alemán, Polaco, Búlgaro y Rumano).
* **Copia de Seguridad en la Nube:** Integración con Microsoft Azure AD y OneDrive para custodia de volcados de base de datos.

---

## Stack Tecnológico

| Capa / Componente | Tecnología | Versión | Propósito |
|---|---|---|---|
| **Backend v2.0 (perfil `rust`)** | Rust (Axum + SQLx + Tokio) | 0.8 / 0.8 / 1 | Backend nativo de bajo consumo (**56.5 MB** imagen, **~3 MiB** RAM) |
| **Backend Principal (JVM)** | Java OpenJDK + Spring Boot | 21 LTS / 3.5.16 | Backend empresarial, migraciones Flyway (`V1`–`V18`) |
| **Seguridad Backend** | Spring Security / Axum MW | 6.5.11 / ASVS L3 | RBAC, JWT, WebAuthn P-256, CSRF doble cookie, Rate Limiting |
| **Base de Datos** | PostgreSQL | 15 / 16 | Persistencia relacional transaccional ACID |
| **Frontend Runtime & Bundler** | Preact (`preact/compat`) + Vite | 10.29 / 6.4 | Interfaz reactiva con bundle reducido (`-60.3 %` núcleo) |
| **Estilos & Iconos** | TailwindCSS + Framer Motion + Lucide | 3.4 / 13.x / 1.89 | Diseño adaptativo *Liquid Glassmorphism* con tree-shaking |
| **QR & Firma Digital** | `@yudiel/react-qr-scanner` + `signature_pad` | 2.6 / 5.1 | Escáner con `zxing_reader.wasm` local y firma recortada |
| **WebSockets** | STOMP 1.2 WebSocket nativo | 7.3 (`/ws`) | Distribución en tiempo real de tokens QR, auditoría y alertas |
| **Testing Backend** | JUnit 5 + Mockito / Cargo test | 5.10 / Rust | Suites unitarias, integración, mutación y E2E PostgreSQL 15 |
| **Testing Frontend** | Vitest + Testing Library + Playwright | 4.1 / 1.62 | Pruebas unitarias, de componentes y E2E en navegador |
| **Pruebas de Carga** | Grafana k6 | Latest | Simulación de concurrencia en cambios de turno |
| **Contenedores** | Docker & Docker Compose | 24.0+ | Empaquetado reproducible y orquestación local/servidor |

---

## Requisitos Previos

Antes de comenzar, asegúrate de contar con el siguiente software instalado en tu entorno de desarrollo:

- **Git** (v2.30 o superior)
- **Java Development Kit (JDK)**: Versión **21 LTS** ([Eclipse Temurin u OpenJDK](https://adoptium.net/))
- **Node.js**: Versión **18 LTS** o **20 LTS** ([Node.js](https://nodejs.org/)) con **npm** (v9+)
- **Docker Engine** (v24.0+) y **Docker Compose** (v2.0+) *(opcional para ejecución nativa, obligatorio para despliegue en contenedor)*

---

## Puesta en Marcha

### Opción 1: Despliegue con Docker Compose (Recomendado)

Levanta la arquitectura completa (Base de datos PostgreSQL + Backend Spring Boot + Frontend React compilado) mediante Docker Compose:

```bash
# 1. Clonar el repositorio
git clone https://github.com/jfpaardoo/smart-checkin-system.git
cd smart-checkin-system

# 2. Configurar las variables de entorno
cp .env.example .env

# 3. Construir y levantar el stack Java + PostgreSQL
docker compose up -d --build

# Alternativa v2.0: levantar PostgreSQL + Backend Rust (puerto 8081)
docker compose --profile rust up -d --build db backend-rs

# 4. Verificar el estado de los servicios
docker compose ps
```

* **Aplicación Web (Java):** `http://localhost:8080`
* **API Backend Rust v2.0:** `http://127.0.0.1:8081/actuator/health`
* **Consola Swagger UI (Admin):** `http://localhost:8080/swagger-ui/index.html` (o `:8081/swagger-ui`)

---

### Opción 2: Desarrollo Local Nativo

Si deseas trabajar sobre el código fuente con recarga en caliente (*hot-reloading*):

#### Paso 1: Iniciar la Base de Datos PostgreSQL
```bash
docker compose up -d db
```

#### Paso 2: Iniciar el Backend (Java o Rust)
En una terminal:
```bash
# Opción A: Spring Boot (puerto 8080)
.\mvnw.cmd spring-boot:run   # Windows
./mvnw spring-boot:run       # Linux / macOS

# Opción B: Rust v2.0 en Docker (puerto 8081)
docker compose --profile rust up -d --build backend-rs
```

#### Paso 3: Iniciar el Frontend (Preact + Vite PWA)
En una segunda terminal:
```bash
cd frontend
npm install

# Apuntando a Java (:8080)
npm start

# Apuntando a Rust (:8081) en PowerShell
$env:VITE_API_TARGET = "http://127.0.0.1:8081"
npm start
```
La interfaz de desarrollo se abrirá en `http://localhost:3000` con proxy configurado hacia el backend seleccionado.

---

## Variables de Entorno

Copia el archivo de plantilla `.env.example` como `.env` en la raíz del proyecto y ajusta los parámetros de seguridad:

```bash
# Credenciales del Administrador del Sistema
ADMIN_USERNAME=admin
ADMIN_PASSWORD=change_this_admin_password

# Seguridad Criptográfica (Mínimo 32 caracteres para HS256)
JWT_SECRET=your_super_secret_jwt_key_that_is_at_least_32_chars_long
TOTP_SECRET=JBSWY3DPEHPK3PXP
ENCRYPTION_SECRET=your_super_secret_encryption_key_at_least_16_chars

# Notificaciones Web Push (VAPID)
VAPID_PUBLIC_KEY=your_vapid_public_key
VAPID_PRIVATE_KEY=your_vapid_private_key

# Configuración de Base de Datos PostgreSQL
POSTGRES_DB=smartcheckin
POSTGRES_USER=checkin_user
POSTGRES_PASSWORD=your_secure_postgres_password

# Servidor SMTP (Informes y Restablecimiento de Claves)
MAIL_HOST=smtp.gmail.com
MAIL_PORT=587
MAIL_USERNAME=your_email@example.com
MAIL_PASSWORD=your_app_password
```

Consulta el archivo [`.env.example`](.env.example) para el listado completo de configuraciones de Azure AD y Cloudflare Turnstile.

---

## Estrategia de Pruebas y Calidad

El proyecto dispone de una batería automatizada con **más de 330 casos de prueba** distribuidos en todos los niveles de la pirámide de testing:

### 1. Pruebas de Backend (Java y Rust v2.0)
```bash
# Suite Java (unitarias, integración y concurrencia)
./mvnw clean test

# Prueba específica Java (ej. concurrencia de fichajes)
./mvnw test -Dtest=ConcurrentCheckinConcurrencyTests
```
> Para ejecutar las pruebas del backend Rust en Docker (`fmt`, `clippy -D warnings`, **57 unit tests** y E2E contra PostgreSQL 15), consulta la sección **7.3** de [RUST_BACKEND_MIGRATION.md](docs/v2/RUST_BACKEND_MIGRATION.md).

### 2. Pruebas Unitarias del Frontend (Vitest)
```bash
cd frontend
npm test
npm run i18n:check
```

### 3. Pruebas End-to-End (E2E) con Playwright
```bash
cd frontend
npm run test:e2e

# Ejecutar solo la suite de regresión QR, código manual y checkout con firma
npx playwright test e2e/qr-code-checkout-flows.spec.js --reporter=list
```

### 4. Pruebas de Carga y Concurrencia (k6)
```bash
k6 run k6/load-test.js
```

Para consultar la matriz completa de cobertura y resultados, dirígete al [Plan de Pruebas](docs/plan_de_pruebas.md) y al [Informe de Pruebas E2E](docs/e2e_testing_report.md).

---

## Ciberseguridad y Cumplimiento Normativo

La plataforma ha sido auditada bajo los estándares de la industria:
- **OWASP ASVS v4.0 (Nivel L3):** Protección de cookies con `HttpOnly`, `SameSite=Strict`, prevención de inyección SQL mediante consultas parametrizadas JPA, y rate limiting por IP.
- **Modelado de Amenazas STRIDE:** Mitigación documentada de vectores de suplantación (*spoofing*), manipulación (*tampering*) y denegación de servicio (*DoS*).
- **Conformidad RGPD:** Análisis formal de impacto (DPIA/EIPD) y Registro de Actividades de Tratamiento (RAT) según el Art. 30 del RGPD.
- **Inmutabilidad Forense:** Los registros de auditoría y reportes se firman criptográficamente mediante funciones hash **SHA-256**.

Consulta la documentación técnica de ciberseguridad en:
* [Threat Modeling STRIDE](docs/Threat_Modeling_STRIDE.md)
* [Matriz OWASP ASVS v4.0](docs/OWASP_ASVS_v4_Matrix.md)
* [Evaluación de Impacto RGPD (DPIA)](docs/DPIA_RGPD_Assessment.md)

---

## Estructura del Proyecto

```text
smart-checkin-system/
├── .github/                 # Workflows de CI/CD (CodeQL, SonarCloud, Trivy, Gitleaks) y plantillas
├── backend-rs/              # Backend v2.0 en Rust (Axum 0.8 + SQLx 0.8 + Tokio 1, perfil Docker `rust`)
├── docs/                    # Centro de documentación técnica (incluye docs/v2/)
├── frontend/                # Aplicación Web Progresiva (Preact 10, Vite 6, TailwindCSS, Vitest, Playwright)
│   ├── e2e/                 # Suites de pruebas End-to-End con Playwright
│   ├── public/              # Manifiesto PWA, locales i18n, WASM local (zxing_reader.wasm) y Service Worker
│   └── src/                 # Componentes, vistas, hooks, contextos y servicios
├── k6/                      # Escenarios de pruebas de carga y estrés con Grafana k6
├── src/                     # Backend monolítico modular (Spring Boot 3.5.16 / Java 21)
│   ├── main/java/...        # Controladores, servicios, repositorios, entidades y seguridad
│   ├── main/resources/      # Perfiles application.properties y migraciones Flyway (V1–V18)
│   └── test/java/...        # Pruebas unitarias, de integración, metamórficas y de concurrencia
├── docker-compose.yml       # Orquestación de contenedores (app Java, backend-rs, PostgreSQL)
├── Dockerfile               # Construcción multicapa optimizada para producción (Java)
└── pom.xml                  # Definición de dependencias Maven y plugins de empaquetado
```

---

## Gobernanza y Contribución

Se aceptan contribuciones orientadas a mejorar la plataforma. Antes de enviar un Pull Request, revisa las siguientes directrices:
- [Guía de Contribución (CONTRIBUTING.md)](CONTRIBUTING.md)
- [Código de Conducta (CODE_OF_CONDUCT.md)](CODE_OF_CONDUCT.md)
- [Historial de Cambios (CHANGELOG.md)](CHANGELOG.md)

---

## Licencia y Autor

* **Autor:** Juan Felipe Pardo Carrillo
* **Licencia:** Este proyecto se distribuye bajo los términos de la Licencia MIT. Consulta el archivo [LICENSE](LICENSE) para más detalles.
