const { test, expect } = require('@playwright/test');
const { createMockJwt } = require('./helpers/mockJwt');

async function seedSession(page, role = 'EMPLOYEE', username = 'emp_e2e') {
  const jwt = createMockJwt({ sub: username, authorities: [role] });
  await page.route('**/api/v1/auth/validate**', async (route) => {
    await route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify(true),
    });
  });
  await page.route('**/api/v1/ws/ticket**', async (route) => {
    await route.fulfill({
      status: 200,
      contentType: 'application/json',
      body: JSON.stringify({ ticket: 'mock-ws-ticket' }),
    });
  });
  await page.addInitScript(({ token, userRole, userName }) => {
    window.__PLAYWRIGHT__ = true;
    window.localStorage.setItem('jwt', JSON.stringify(token));
    window.localStorage.setItem('user', JSON.stringify({
      username: userName,
      roles: [userRole],
      authority: { authority: userRole },
    }));
  }, { token: jwt, userRole: role, userName: username });
}

async function drawSignature(page) {
  const canvas = page.locator('canvas.sigCanvas');
  await expect(canvas).toBeVisible({ timeout: 10000 });
  await canvas.scrollIntoViewIfNeeded();
  const box = await canvas.boundingBox();
  expect(box).not.toBeNull();
  await page.mouse.move(box.x + box.width * 0.25, box.y + box.height * 0.5);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width * 0.75, box.y + box.height * 0.4, { steps: 15 });
  await page.mouse.move(box.x + box.width * 0.55, box.y + box.height * 0.75, { steps: 15 });
  await page.mouse.up();
}

test.describe('Regresión E2E: QR, Código Manual, Checkout con Firma y WASM', () => {
  test('1. Entrada manual por código de 6 dígitos con selector "Fuera de horario"', async ({ page }) => {
    let capturedPayload = null;
    await seedSession(page, 'EMPLOYEE', 'emp_e2e');
    await page.route('**/api/v1/checkins/qr-fichaje**', async (route) => {
      capturedPayload = JSON.parse(route.request().postData() || '{}');
      await route.fulfill({
        status: 201,
        contentType: 'application/json',
        body: JSON.stringify({
          formationName: 'Formación PRL Nivel 2',
          checkin: { type: 'ENTRADA' },
        }),
      });
    });

    await page.goto('/checkin');
    await page.click('button:has-text("Fuera de horario"), button:has-text("Outside working hours")');
    await page.click('button:has-text("Ingresar código manualmente"), button:has-text("Enter code manually")');

    await page.fill('input[placeholder="000000"]', '123456');
    const submitBtn = page.locator('button:has-text("Validar Código"), button:has-text("Validate Code")');
    await expect(submitBtn).toBeEnabled();
    await submitBtn.click();

    await expect(page.locator('text=Formación PRL Nivel 2')).toBeVisible({ timeout: 10000 });
    await expect(page.locator('text=/Entrada registrada con éxito|Check-in recorded/i')).toBeVisible();
    expect(capturedPayload?.token).toBe('123456');
    expect(capturedPayload?.withinWorkingHours).toBe(false);
  });

  test('2. Recuperación ante código expirado/inválido (400) en /checkin', async ({ page }) => {
    await seedSession(page, 'EMPLOYEE', 'emp_e2e');
    await page.route('**/api/v1/checkins/qr-fichaje**', async (route) => {
      const body = JSON.parse(route.request().postData() || '{}');
      if (body.token === '000000') {
        await route.fulfill({
          status: 400,
          contentType: 'application/json',
          body: JSON.stringify({
            message: 'El código o QR de formación ha expirado o no es válido.',
          }),
        });
        return;
      }
      await route.fulfill({
        status: 201,
        contentType: 'application/json',
        body: JSON.stringify({
          formationName: 'Seguridad Vial',
          checkin: { type: 'ENTRADA' },
        }),
      });
    });

    await page.goto('/checkin');
    await page.click('button:has-text("Ingresar código manualmente"), button:has-text("Enter code manually")');

    await page.fill('input[placeholder="000000"]', '000000');
    await page.click('button:has-text("Validar Código"), button:has-text("Validate Code")');
    await expect(page.locator('text=/expirado o no es válido/i').first()).toBeVisible({ timeout: 10000 });

    await page.fill('input[placeholder="000000"]', '777888');
    await page.click('button:has-text("Validar Código"), button:has-text("Validate Code")');
    await expect(page.locator('text=Seguridad Vial')).toBeVisible({ timeout: 10000 });
  });

  test('3. Checkout completo desde /dashboard (CheckoutModal) con código manual y firma digital', async ({ page }) => {
    let capturedCheckout = null;
    await seedSession(page, 'EMPLOYEE', 'emp_e2e');
    await page.route('**/api/v1/users/me/formations**', async (route) => {
      await route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: JSON.stringify([
          {
            id: 501,
            checkInDate: '2026-12-19T10:00:00',
            checkOutDate: null,
            formation: {
              id: 42,
              name: 'Prevención Incendios',
              status: 'PUBLISHED',
              isClosed: false,
              formationDate: '2026-12-19T10:00:00',
            },
          },
        ]),
      });
    });
    await page.route('**/api/v1/formations', async (route) => {
      await route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: JSON.stringify([]),
      });
    });
    await page.route('**/api/v1/formations/42/checkout**', async (route) => {
      capturedCheckout = JSON.parse(route.request().postData() || '{}');
      await route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: JSON.stringify({}),
      });
    });

    await page.goto('/dashboard');
    await page.click('button:has-text("Fichar Salida"), button:has-text("Hacer Checkout"), button:has-text("Check Out"), button:has-text("Checkout")');
    await page.click('button:has-text("Código Manual"), button:has-text("Manual Code")');

    await page.fill('input[placeholder="000000"]', '654321');
    await page.click('button:has-text("Validar Código"), button:has-text("Validate Code")');

    await drawSignature(page);
    await page.click('button:has-text("Confirmar Checkout"), button:has-text("Confirm Check-Out"), button:has-text("Confirm Checkout")');

    await expect(page.locator('text=/Checkout completado con éxito|Checkout completed/i').first()).toBeVisible({ timeout: 10000 });
    expect(capturedCheckout?.token).toBe('654321');
    expect(capturedCheckout?.signature).toMatch(/^data:image\/png;base64,/);
  });

  test('4. Regresión de token rechazado (400) en CheckoutModal: vuelve al paso de código y permite reintentar', async ({ page }) => {
    const receivedTokens = [];
    await seedSession(page, 'EMPLOYEE', 'emp_e2e');
    await page.route('**/api/v1/users/me/formations**', async (route) => {
      await route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: JSON.stringify([
          {
            id: 501,
            checkInDate: '2026-12-19T10:00:00',
            checkOutDate: null,
            formation: {
              id: 42,
              name: 'Prevención Incendios',
              status: 'PUBLISHED',
              isClosed: false,
              formationDate: '2026-12-19T10:00:00',
            },
          },
        ]),
      });
    });
    await page.route('**/api/v1/formations', async (route) => {
      await route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: JSON.stringify([]),
      });
    });
    await page.route('**/api/v1/formations/42/checkout**', async (route) => {
      const body = JSON.parse(route.request().postData() || '{}');
      receivedTokens.push(body.token);
      if (receivedTokens.length === 1) {
        await route.fulfill({
          status: 400,
          contentType: 'application/json',
          body: JSON.stringify({
            message: 'El código o QR de formación ha expirado o no es válido.',
          }),
        });
        return;
      }
      await route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: JSON.stringify({}),
      });
    });

    await page.goto('/dashboard');
    await page.click('button:has-text("Fichar Salida"), button:has-text("Hacer Checkout"), button:has-text("Check Out"), button:has-text("Checkout")');
    await page.click('button:has-text("Código Manual"), button:has-text("Manual Code")');

    await page.fill('input[placeholder="000000"]', '111222');
    await page.click('button:has-text("Validar Código"), button:has-text("Validate Code")');
    await drawSignature(page);
    await page.click('button:has-text("Confirmar Checkout"), button:has-text("Confirm Check-Out"), button:has-text("Confirm Checkout")');

    await expect(page.locator('text=/expirado o no es válido/i').first()).toBeVisible({ timeout: 10000 });
    await expect(page.locator('canvas.sigCanvas')).toBeHidden({ timeout: 10000 });
    const manualTabBtn = page.getByRole('button', { name: /^(Código Manual|Manual Code)$/ });
    await expect(manualTabBtn).toBeVisible();

    await manualTabBtn.click();
    await page.fill('input[placeholder="000000"]', '999888');
    await page.click('button:has-text("Validar Código"), button:has-text("Validate Code")');
    await drawSignature(page);
    await page.click('button:has-text("Confirmar Checkout"), button:has-text("Confirm Check-Out"), button:has-text("Confirm Checkout")');

    await expect(page.locator('text=/Checkout completado con éxito|Checkout completed/i').first()).toBeVisible({ timeout: 10000 });
    expect(receivedTokens).toEqual(['111222', '999888']);
  });

  test('5. Proyección QR (QRGeneratorAdmin): canvas, PIN, regeneración con Espacio y pantalla completa (F/Esc)', async ({ page }) => {
    let sawForceRegenerate = false;
    let currentMockToken = '849201';
    await seedSession(page, 'ADMIN', 'admin1');
    await page.route('**/api/v1/formations**', async (route) => {
      await route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: JSON.stringify([
          { id: 42, name: 'Prevención Incendios', status: 'PUBLISHED', isClosed: false },
        ]),
      });
    });
    await page.route('**/api/v1/totp/current**', async (route) => {
      if (route.request().url().includes('force=true')) {
        sawForceRegenerate = true;
        currentMockToken = '314159';
      }
      await route.fulfill({
        status: 200,
        contentType: 'application/json',
        body: JSON.stringify({ token: currentMockToken }),
      });
    });

    await page.goto('/qr-generator?formationId=42');
    await expect(page.locator('canvas').first()).toBeVisible({ timeout: 10000 });
    await expect(page.locator('text=/8\\s*4\\s*9\\s*2\\s*0\\s*1/').first()).toBeVisible();

    await page.keyboard.press('Space');
    await expect.poll(() => sawForceRegenerate, { timeout: 10000 }).toBe(true);
    await expect(page.locator('text=/3\\s*1\\s*4\\s*1\\s*5\\s*9/').first()).toBeVisible();

    await page.keyboard.press('f');
    const modeBtn = page.locator('button:has-text("Luz Máx"), button:has-text("Cine")');
    await expect(modeBtn).toBeVisible({ timeout: 5000 });

    await page.keyboard.press('Escape');
    await expect(modeBtn).toBeHidden({ timeout: 5000 });
  });

  test('6. El decodificador WASM local (/wasm/zxing_reader.wasm) se sirve correctamente', async ({ page }) => {
    const res = await page.request.get('/wasm/zxing_reader.wasm');
    expect(res.status()).toBe(200);
    const body = await res.body();
    expect(body.length).toBeGreaterThan(100000);
  });
});
