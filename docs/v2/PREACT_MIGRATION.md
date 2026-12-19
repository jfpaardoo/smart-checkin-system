# Migración de Frontend a Preact (`preact/compat`) — Rama `feat/v2.0.0`

Este documento recoge la migración experimental/v2.0 del runtime del frontend desde **React 18.2** hacia **Preact 10 (`preact/compat`)**, manteniendo intacto el código fuente JSX/Hooks de los componentes.

---

## 1. Comparativa de tamaños de bundle (`build/static`)

Medición generada con [bundle-size-report.js](../../frontend/scripts/bundle-size-report.js) (`zlib.gzipSync`, nivel 9) sobre el build de producción de Vite 6 (`vite build --configLoader native`):

| Métrica | Baseline React (`bundle-baseline-react.json`) | Con Preact (`bundle-after-preact.json`) | Diferencia |
|---|---:|---:|---:|
| **`vendor-react` (gzip)** | 58.94 kB (60 358 B) | **23.41 kB** (23 974 B) | **-35.53 kB (-60.3%)** |
| **Carga inicial (`Initial Load`, gzip)** | 247.41 kB (253 348 B) | **211.40 kB** (216 469 B) | **-36.01 kB (-14.6%)** |
| **Total JS (gzip)** | 657.72 kB (673 506 B) | **618.81 kB** (633 664 B) | **-38.91 kB (-5.9%)** |
| **Total CSS (gzip)** | 35.16 kB (36 007 B) | 35.16 kB (36 007 B) | 0 kB (0%) |
| **Total JS + CSS (raw)** | 2 393.34 kB | **2 241.06 kB** | -152.28 kB (-6.4%) |

> **Nota:** En `Initial Load` se contabilizan los chunks `index-*.js`, `vendor-react-*.js`, `vendor-motion-*.js`, `vendor-icons-*.js` y el CSS referenciado en `build/index.html`. La reducción principal se concentra en el núcleo React (`vendor-react` pasa de 179.24 kB raw a 63.21 kB raw). El chunk más pesado de la aplicación sigue siendo el gráfico de analíticas (`es6-*.js`, `recharts`, ~182.15 kB gzip, cargado bajo demanda).

---

## 2. Cambios realizados

1. **Dependencias en [frontend/package.json](../../frontend/package.json):**
   - Añadido `preact@^10.29.8` (se eligió la serie 10.x frente a 11.x para máxima compatibilidad con `@preact/compat`, `framer-motion` 13, `recharts` y `react-router-dom` 7).
   - Sustituidos `"react"` y `"react-dom"` por alias npm hacia `"npm:@preact/compat@^18.3.1"` para que todas las dependencias en `node_modules` (incluidas `swr`, `framer-motion`, `lucide-react` y `react-router`) compartan `preact/compat` sin cargar React real.
   - Añadido `@preact/preset-vite` y `@testing-library/preact@^3` en `devDependencies`, eliminando `@vitejs/plugin-react`.

2. **Configuración de Vite y Vitest en [frontend/vite.config.mjs](../../frontend/vite.config.mjs):**
   - Reemplazado `react()` por `preact({ reactAliasesEnabled: !isTest })`.
   - Añadida agrupación explícita `/preact/` dentro de `manualChunks` (`vendor-react`).
   - En modo `test` (Vitest + `jsdom`):
     - Añadido `resolve.dedupe` para `preact` y sus subrutas.
     - Configurado `resolve.conditions: ['import', 'module', 'default']` (omitiendo `'browser'` para evitar la carga simultánea de `preact.module.js` y `preact.mjs` en Vitest).
     - Aliases de test: `@testing-library/react` → `@testing-library/preact`, y `use-sync-external-store/shim` → `preact/compat`.
     - Inlining selectivo en `test.server.deps.inline: [/swr/, /use-sync-external-store/]` para que `swr` utilice la misma instancia ESM de `preact/compat` que el resto de pruebas.

3. **Ajustes mínimos exclusivos de tests:**
   - [ManualCheckinForm.test.js](../../frontend/src/user/checkin/components/ManualCheckinForm.test.js): uso de `fireEvent.input` en lugar de `fireEvent.change` para inputs de texto (`preact/compat` enlaza `onChange` en `<input>` al evento nativo `input`; compatible tanto con React como con Preact).
   - [BottomTabBar.test.js](../../frontend/src/components/BottomTabBar.test.js): helper `dispatchPointer` para propagar `clientX`/`pointerId` en eventos `PointerEvent` bajo `jsdom` tanto con nombres minúsculos como `Pointer*` de Preact 10 cuando `onpointer*` no existe en el prototipo de `jsdom`.

---

## 3. Verificación realizada

- **Vitest (`npm.cmd test -- --run`):** **13** archivos de test aprobados, **66** tests aprobados (`0` fallos).
- **Build de producción (`npm.cmd run build`):** compilado sin errores en `11.76s` (`3339` módulos).
- **React Doctor (`npx.cmd --yes react-doctor@latest .`):** **`100 / 100 Great`**, `0` issues (`193` archivos analizados).
- **Smoke test en navegador (`vite preview` + Microsoft Edge headless vía Playwright):** carga correcta de `/login`, `/register` y `/terms-and-conditions`, envío de formulario y comprobación de `errs: []` (0 errores de runtime JS o hooks).
- **Playwright E2E (`frontend/e2e/qr-code-checkout-flows.spec.js`):** **6** tests E2E aprobados (`25.6s`) sobre Preact 10 + Vite 6 (entrada manual *"Fuera de horario"*, recuperación `400`, checkout completo con firma, retorno al paso de código en `CheckoutModal`, proyección QR `Espacio`/`F`/`Esc` y entrega local de `/wasm/zxing_reader.wasm`).

---

## 4. Consideraciones conocidas y Rollback

- **Consideraciones:**
  - En pruebas unitarias bajo `jsdom`, `preact/compat` enlaza los `<input type="text">` mediante `input`, por lo que futuros tests de inputs de texto deben usar `userEvent` o `fireEvent.input`.
  - Los elementos sin propiedad nativa `onpointer*` en `jsdom` escuchan eventos `PointerDown`/`PointerMove`/`PointerUp` en Preact 10 (en navegador real Preact usa minúsculas estándar).
- **Rollback rápido (volver a React 18):**
  ```bash
  git checkout <commit-base> -- frontend/package.json frontend/package-lock.json frontend/vite.config.mjs
  cd frontend
  npm install
  ```
