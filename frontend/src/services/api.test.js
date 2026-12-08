import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import api, { getCookieValue, isLikelyCsrfError } from './api';

function clearCookies() {
  if (typeof document === 'undefined' || !document.cookie) return;
  for (const part of document.cookie.split(';')) {
    const eqIdx = part.indexOf('=');
    const name = (eqIdx > -1 ? part.slice(0, eqIdx) : part).trim();
    if (name) {
      document.cookie = `${name}=; expires=Thu, 01 Jan 1970 00:00:00 GMT; path=/`;
    }
  }
}

describe('api service & SPA CSRF hardening', () => {
  let originalAdapter;

  beforeEach(() => {
    originalAdapter = api.defaults.adapter;
    clearCookies();
  });

  afterEach(() => {
    api.defaults.adapter = originalAdapter;
    clearCookies();
    vi.restoreAllMocks();
  });

  describe('getCookieValue', () => {
    it('returns decoded cookie value when present and null when absent', () => {
      document.cookie = 'XSRF-TOKEN=abc%20123; path=/';
      expect(getCookieValue('XSRF-TOKEN')).toBe('abc 123');
      expect(getCookieValue('MISSING')).toBeNull();
    });
  });

  describe('isLikelyCsrfError', () => {
    it('returns true for generic Spring Security 403 on mutating requests', () => {
      expect(isLikelyCsrfError({
        config: { method: 'post', url: '/auth/webauthn/register/verify' },
        response: { status: 403, data: { error: 'Forbidden', message: 'Forbidden' } },
      })).toBe(true);

      expect(isLikelyCsrfError({
        config: { method: 'delete', url: '/formations/1' },
        response: { status: 403, data: 'Forbidden' },
      })).toBe(true);

      expect(isLikelyCsrfError({
        config: { method: 'post', url: '/ws/ticket' },
        response: { status: 403, data: { status: 403, error: 'Forbidden', path: '/api/v1/ws/ticket' } },
      })).toBe(true);
    });

    it('returns false for domain-level 403, non-mutating requests, or already retried requests', () => {
      expect(isLikelyCsrfError({
        config: { method: 'post', url: '/formations' },
        response: { status: 403, data: { message: 'Tu cuenta está pendiente de aprobación.' } },
      })).toBe(false);

      expect(isLikelyCsrfError({
        config: { method: 'get', url: '/users' },
        response: { status: 403, data: { error: 'Forbidden', message: 'Forbidden' } },
      })).toBe(false);

      expect(isLikelyCsrfError({
        config: { method: 'post', url: '/auth/logout', _csrfRetry: true },
        response: { status: 403, data: { error: 'Forbidden', message: 'Forbidden' } },
      })).toBe(false);

      expect(isLikelyCsrfError({
        config: { method: 'post', url: '/auth/signin' },
        response: { status: 403, data: { error: 'Forbidden', message: 'Forbidden' } },
      })).toBe(false);
    });
  });

  it('attaches X-XSRF-TOKEN directly from cookie on mutating requests', async () => {
    document.cookie = 'XSRF-TOKEN=cookie-token-123; path=/';

    const mockAdapter = vi.fn(async (config) => ({
      data: { ok: true },
      status: 200,
      statusText: 'OK',
      headers: {},
      config,
    }));
    api.defaults.adapter = mockAdapter;

    const res = await api.post('/auth/webauthn/register/verify', { id: 'cred-1' });

    expect(res.status).toBe(200);
    expect(mockAdapter).toHaveBeenCalledTimes(1);
    const reqConfig = mockAdapter.mock.calls[0][0];
    expect(reqConfig.headers['X-XSRF-TOKEN'] || reqConfig.headers.get?.('X-XSRF-TOKEN')).toBe('cookie-token-123');
  });

  it('bootstraps XSRF-TOKEN cookie via GET /auth/captcha-config when missing before mutating request', async () => {
    const mockAdapter = vi.fn(async (config) => {
      if (config.url === '/auth/captcha-config') {
        document.cookie = 'XSRF-TOKEN=bootstrapped-token-999; path=/';
        return { data: { siteKey: 'test' }, status: 200, statusText: 'OK', headers: {}, config };
      }
      return { data: { ok: true }, status: 200, statusText: 'OK', headers: {}, config };
    });
    api.defaults.adapter = mockAdapter;

    const res = await api.post('/auth/logout');

    expect(res.status).toBe(200);
    expect(mockAdapter).toHaveBeenCalledTimes(2);
    expect(mockAdapter.mock.calls[0][0].url).toBe('/auth/captcha-config');
    const logoutConfig = mockAdapter.mock.calls[1][0];
    expect(logoutConfig.url).toBe('/auth/logout');
    expect(logoutConfig.headers['X-XSRF-TOKEN'] || logoutConfig.headers.get?.('X-XSRF-TOKEN')).toBe('bootstrapped-token-999');
  });

  it('refreshes CSRF cookie and retries once on generic 403', async () => {
    document.cookie = 'XSRF-TOKEN=stale-token; path=/';

    let verifyAttempts = 0;
    const mockAdapter = vi.fn(async (config) => {
      if (config.url === '/auth/captcha-config') {
        document.cookie = 'XSRF-TOKEN=fresh-token-456; path=/';
        return { data: { siteKey: 'test' }, status: 200, statusText: 'OK', headers: {}, config };
      }
      if (config.url === '/auth/webauthn/register/verify') {
        verifyAttempts += 1;
        const headerVal = config.headers['X-XSRF-TOKEN'] || config.headers.get?.('X-XSRF-TOKEN');
        if (verifyAttempts === 1) {
          const err = new Error('Request failed with status code 403');
          err.config = config;
          err.response = {
            status: 403,
            data: { status: 403, error: 'Forbidden', message: 'Forbidden' },
          };
          throw err;
        }
        expect(headerVal).toBe('fresh-token-456');
        return { data: { verified: true }, status: 201, statusText: 'Created', headers: {}, config };
      }
      return { data: {}, status: 200, statusText: 'OK', headers: {}, config };
    });
    api.defaults.adapter = mockAdapter;

    const res = await api.post('/auth/webauthn/register/verify', { id: 'cred-1' });

    expect(res.status).toBe(201);
    expect(verifyAttempts).toBe(2);
    expect(mockAdapter).toHaveBeenCalledTimes(3);
  });

  it('does NOT retry domain-level 403 responses with custom message', async () => {
    document.cookie = 'XSRF-TOKEN=valid-token; path=/';

    const mockAdapter = vi.fn(async (config) => {
      const err = new Error('Forbidden');
      err.config = config;
      err.response = {
        status: 403,
        data: { message: 'No tienes permiso para realizar esta acción.' },
      };
      throw err;
    });
    api.defaults.adapter = mockAdapter;

    await expect(api.post('/formations', {})).rejects.toThrow();
    expect(mockAdapter).toHaveBeenCalledTimes(1);
  });
});
