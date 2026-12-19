# Frontend — Distribution Academy (Preact 10 + Vite 6 PWA)

Cliente web progresivo (PWA) de **Distribution Academy**, impulsado por **Preact 10 (`preact/compat`)** y **Vite 6**, diseñado para proporcionar una experiencia rápida, ligera y resiliente tanto en quioscos táctiles industriales como en dispositivos móviles personales de operarios.

---

## Principios de Diseño y Experiencia de Usuario (UX)

1. **Arquitectura Liquid Glassmorphism:**
   Estética visual con orbes difuminados en segundo plano acelerados por hardware (`GPU 3D transform`), modo oscuro/claro con conmutación dinámica y superficies translúcidas con efecto cristal (`backdrop-filter: blur()`).
2. **Ergonomía Táctil y Retroalimentación Háptica:**
   Integración de respuestas sonoras y hápticas (`soundAndHaptics.js`) al interactuar con botones de acción clave, escáneres, conmutadores de idioma y notificaciones.
3. **Modo Linterna Óptica de Alto Brillo:**
   En la proyección de códigos QR en pantalla completa (`QRGeneratorAdmin.js`), el sistema permite activar un fondo blanco puro (`#FFFFFF`) y sincronizar el `<meta name="theme-color">` del sistema operativo, forzando la máxima emisión lumínica en pantallas OLED/LCD para lecturas instantáneas por lectores ópticos en entornos industriales oscuros o con reflejos.
4. **Sistema de Notificaciones 3D Apiladas (`ToastProvider.js`):**
   Alertas emergentes con relieve en capas, deduplicación interactiva (`xN`), congelación del temporizador al pasar el cursor (*Hover Freeze*) y despliegue/plegado interactivo.

---

## Estructura del Proyecto

```text
frontend/
├── e2e/                                # Especificaciones E2E con Playwright
│   ├── 2fa-flow.spec.js                # Configuración y verificación TOTP / 2FA
│   ├── admin-approval.spec.js          # Aprobación de usuarios por administrador
│   ├── admin-formations-flow.spec.js   # Gestión de formaciones
│   ├── auth-registration.spec.js       # Autorregistro y validaciones
│   ├── checkin-signature-flow.spec.js  # Fichaje manual y firma digital
│   ├── forgot-password-flow.spec.js    # Recuperación de contraseña
│   ├── gdpr-deletion-flow.spec.js      # Derecho al olvido RGPD
│   ├── qr-code-checkout-flows.spec.js  # Regresión QR, código manual, checkout y WASM
│   └── qr-generator-flow.spec.js       # Proyección de QR dinámico
├── public/
│   ├── locales/             # Traducciones i18n (es, en, pt, fr, de, pl, bg, ro)
│   ├── wasm/                # zxing_reader.wasm servido en local (sin depender de CDN)
│   ├── manifest.json        # Manifiesto de aplicación PWA (instalabilidad)
│   └── sw.js                # Service Worker para caché offline y Web Push
├── scripts/
│   ├── bundle-size-report.js # Reporte de tamaño gzip de chunks de build
│   ├── check-i18n.js         # Validación de paridad de claves en los 8 idiomas
│   └── generate-version.js   # Script prebuild para version.json
├── vite.config.mjs          # Configuración Vite 6 + Vitest 4 + proxy VITE_API_TARGET
└── src/
    ├── components/          # Componentes reutilizables (BottomTabBar, QrScannerView, SignaturePadCanvas, Toast)
    ├── context/             # Contextos (AuthContext, ThemeContext, WebSocketProvider)
    ├── hooks/               # Custom hooks (useQrScanner, useSubscription)
    ├── services/            # Clientes HTTP Axios y utilidades de cola offline
    ├── util/                # Utilidades de fecha, offlineQueue, audio/hápticos, PWA
    ├── App.js               # Enrutador principal (React Router 7) y LazyMotion
    └── index.js             # Punto de entrada (preact/compat)
```

---

## Tecnologías Clave

* **Núcleo y Bundler:** [Preact 10](https://preactjs.com/) (`preact/compat`) + [Vite 6](https://vite.dev/) + [React Router 7](https://reactrouter.com/)
* **Estilos, Iconos y Animación:** [TailwindCSS 3.4](https://tailwindcss.com/) + [Framer Motion 13](https://www.framer.com/motion/) (`LazyMotion`) + [Lucide React](https://lucide.dev/)
* **Internacionalización:** [i18next 27](https://www.i18next.com/) + `react-i18next 18` con 8 idiomas europeos y carga diferida (*lazy loading*).
* **Escaneo y Códigos QR:** [`@yudiel/react-qr-scanner`](https://github.com/yudiel/react-qr-scanner) (`zxing_reader.wasm` servido en `/wasm/zxing_reader.wasm`) + [qrcode.react](https://github.com/zpao/qrcode.react)
* **Firma Digital:** [signature_pad](https://github.com/szimek/signature_pad) (recorte automático de bounding box)
* **Comunicación en Tiempo Real:** [@stomp/stompjs](https://stomp-js.github.io/) sobre WebSocket nativo (`ws://`/`wss://` en `/ws`)
* **Gestión de Datos y Caché:** [SWR 2.3](https://swr.vercel.app/)
* **Gráficos Estadísticos:** [Recharts 3.10](https://recharts.org/)
* **Protección Anti-Bot:** [@marsidev/react-turnstile](https://github.com/marsidev/react-turnstile) (Cloudflare Turnstile)
* **Pruebas:** [Vitest 4](https://vitest.dev/) + `@testing-library/preact` + [Playwright](https://playwright.dev/) + [MSW](https://mswjs.io/)

---

## Scripts Disponibles

En el directorio `frontend/`, puedes ejecutar los siguientes comandos:

### Desarrollo Local
```bash
# Contra backend Java (:8080)
npm start

# Contra backend Rust v2.0 (:8081) en PowerShell
$env:VITE_API_TARGET = "http://127.0.0.1:8081"
npm start
```
Inicia la aplicación en modo desarrollo en `http://localhost:3000` con proxy automático de Vite (`/api`, `/ws`, `/swagger-ui`, `/v3`) apuntando a `VITE_API_TARGET`.

### Compilación para Producción
```bash
npm run build
```
Compila y optimiza la aplicación para producción en la carpeta `build/`. Minimiza el código JavaScript y CSS, genera nombres con hashes para invalidación de caché y deja los archivos listos para servir desde un CDN o contenedor Nginx.

### Pruebas Unitarias y de Componentes (Vitest)
```bash
# Ejecutar tests unitarios una sola vez (CI)
npm test

# Comprobar paridad de claves en los 8 idiomas
npm run i18n:check

# Generar informe de cobertura de código
npm run coverage
```

### Pruebas End-to-End (E2E) con Playwright
```bash
# Ejecutar todas las suites E2E en modo headless
npm run test:e2e

# Ejecutar con interfaz gráfica interactiva (UI Mode)
npx playwright test --ui

# Ver reporte visual de la última ejecución E2E
npx playwright show-report
```

### Análisis de Rendimiento y Paquetes
```bash
# Analizar el tamaño del bundle generado
npm run analyze

# Diagnóstico de buenas prácticas y salud del código
npm run doctor
```

---

## Configuración de Proxy y Variables de Entorno

El proxy de desarrollo se configura en `vite.config.mjs` mediante la variable `VITE_API_TARGET` (por defecto `http://localhost:8080`). Adicionalmente, se pueden configurar variables en `.env` / `.env.local` (prefijos `VITE_` o `REACT_APP_`):

| Variable | Descripción | Valor por Defecto |
|---|---|---|
| `VITE_API_TARGET` | Backend destino del proxy Vite (`/api`, `/ws`, `/v3`, `/swagger-ui`) | `http://localhost:8080` |
| `REACT_APP_CAPTCHA_SITE_KEY` | Clave pública del widget Cloudflare Turnstile | Clave de test pública |
| `REACT_APP_ENABLE_HAPTICS` | Habilitar/deshabilitar vibración háptica | `true` |
