import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { saveBlobFile, shareBlobFile, canShareFiles } from './downloadExportFile';

describe('downloadExportFile utilities (direct download vs share)', () => {
  let originalShare;
  let originalCanShare;
  let createObjectURLSpy;
  let clickSpy;

  beforeEach(() => {
    originalShare = navigator.share;
    originalCanShare = navigator.canShare;
    if (!window.URL.createObjectURL) {
      window.URL.createObjectURL = vi.fn(() => 'blob:mock-url');
    }
    if (!window.URL.revokeObjectURL) {
      window.URL.revokeObjectURL = vi.fn();
    }
    createObjectURLSpy = vi.spyOn(window.URL, 'createObjectURL').mockReturnValue('blob:mock-url');
    clickSpy = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {});
  });

  afterEach(() => {
    Object.defineProperty(navigator, 'share', {
      configurable: true,
      writable: true,
      value: originalShare
    });
    Object.defineProperty(navigator, 'canShare', {
      configurable: true,
      writable: true,
      value: originalCanShare
    });
    vi.restoreAllMocks();
  });

  it('saveBlobFile always triggers direct anchor download and NEVER calls navigator.share', async () => {
    const shareMock = vi.fn().mockResolvedValue(undefined);
    const canShareMock = vi.fn().mockReturnValue(true);
    Object.defineProperty(navigator, 'share', { configurable: true, value: shareMock });
    Object.defineProperty(navigator, 'canShare', { configurable: true, value: canShareMock });
    window.navigator.standalone = true;

    const blob = new Blob(['test-pdf'], { type: 'application/pdf' });
    const result = await saveBlobFile(blob, 'documento.pdf', 'application/pdf');

    expect(result).toBe(true);
    expect(createObjectURLSpy).toHaveBeenCalledTimes(1);
    expect(clickSpy).toHaveBeenCalledTimes(1);
    expect(shareMock).not.toHaveBeenCalled();
  });

  it('shareBlobFile invokes navigator.share with a File when supported', async () => {
    const shareMock = vi.fn().mockResolvedValue(undefined);
    const canShareMock = vi.fn().mockReturnValue(true);
    Object.defineProperty(navigator, 'share', { configurable: true, value: shareMock });
    Object.defineProperty(navigator, 'canShare', { configurable: true, value: canShareMock });

    expect(canShareFiles()).toBe(true);

    const blob = new Blob(['content'], { type: 'application/pdf' });
    const res = await shareBlobFile(blob, 'informe.pdf', 'application/pdf');

    expect(res).toEqual({ shared: true, cancelled: false, fallbackDownloaded: false });
    expect(shareMock).toHaveBeenCalledTimes(1);
    const sharePayload = shareMock.mock.calls[0][0];
    expect(sharePayload.title).toBe('informe.pdf');
    expect(sharePayload.files).toHaveLength(1);
    expect(sharePayload.files[0].name).toBe('informe.pdf');
    expect(clickSpy).not.toHaveBeenCalled();
  });

  it('shareBlobFile handles AbortError silently without fallback download or error toast', async () => {
    const abortErr = new Error('User cancelled');
    abortErr.name = 'AbortError';
    const shareMock = vi.fn().mockRejectedValue(abortErr);
    Object.defineProperty(navigator, 'share', { configurable: true, value: shareMock });
    Object.defineProperty(navigator, 'canShare', { configurable: true, value: () => true });

    const toast = { info: vi.fn(), error: vi.fn() };
    const t = (_k, fallback) => fallback;
    const blob = new Blob(['content'], { type: 'application/pdf' });

    const res = await shareBlobFile(blob, 'informe.pdf', 'application/pdf', { toast, t });

    expect(res).toEqual({ shared: false, cancelled: true, fallbackDownloaded: false });
    expect(clickSpy).not.toHaveBeenCalled();
    expect(toast.info).not.toHaveBeenCalled();
    expect(toast.error).not.toHaveBeenCalled();
  });

  it('shareBlobFile falls back to direct download + info toast when navigator.share is unavailable', async () => {
    Object.defineProperty(navigator, 'share', { configurable: true, value: undefined });
    Object.defineProperty(navigator, 'canShare', { configurable: true, value: undefined });

    const toast = { info: vi.fn(), error: vi.fn() };
    const t = (_k, fallback) => fallback;
    const blob = new Blob(['content'], { type: 'application/pdf' });

    const res = await shareBlobFile(blob, 'informe.pdf', 'application/pdf', { toast, t });

    expect(res).toEqual({ shared: false, cancelled: false, fallbackDownloaded: true });
    expect(clickSpy).toHaveBeenCalledTimes(1);
    expect(toast.info).toHaveBeenCalledTimes(1);
  });
});
