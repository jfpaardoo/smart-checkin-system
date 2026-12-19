import React, { useEffect, useMemo } from 'react';
import { Scanner, prepareZXingModule, setZXingModuleOverrides } from '@yudiel/react-qr-scanner';

if (typeof setZXingModuleOverrides === 'function') {
  setZXingModuleOverrides({
    locateFile: (path, prefix) => (path.endsWith('.wasm') ? '/wasm/zxing_reader.wasm' : `${prefix}${path}`),
  });
}

export default function QrScannerView({
  enabled = true,
  selectedCameraId = null,
  facingMode = 'environment',
  scanKey = 0,
  onScan,
  onError,
  onReady,
  className = 'w-full h-full'
}) {
  useEffect(() => {
    if (!enabled || typeof prepareZXingModule !== 'function') return;
    try {
      const result = prepareZXingModule();
      if (result && typeof result.catch === 'function') {
        result.catch(() => {});
      }
    } catch {
      // Ignore initialization errors here; Scanner will surface them via onError
    }
  }, [enabled]);

  const constraints = useMemo(() => {
    if (selectedCameraId && selectedCameraId !== 'environment' && selectedCameraId !== 'user') {
      return { deviceId: { exact: selectedCameraId } };
    }
    return { facingMode: selectedCameraId === 'user' || selectedCameraId === 'environment' ? selectedCameraId : facingMode };
  }, [selectedCameraId, facingMode]);

  const handleScan = (detectedCodes) => {
    if (!enabled || !Array.isArray(detectedCodes) || detectedCodes.length === 0) return;
    const rawValue = detectedCodes[0]?.rawValue;
    if (rawValue) {
      onReady?.();
      onScan?.(rawValue);
    }
  };

  if (!enabled) {
    return null;
  }

  return (
    <div className={className}>
      <Scanner
        key={`${scanKey}-${selectedCameraId || facingMode}`}
        formats={['qr_code']}
        constraints={constraints}
        onScan={handleScan}
        onError={(err) => {
          console.warn('QR scanner error:', err);
          onError?.(err);
        }}
        sound={false}
        scanDelay={250}
        components={{ finder: true, torch: true, zoom: false }}
        styles={{
          container: { width: '100%', height: '100%' },
          video: { width: '100%', height: '100%', objectFit: 'cover' },
        }}
      />
    </div>
  );
}
