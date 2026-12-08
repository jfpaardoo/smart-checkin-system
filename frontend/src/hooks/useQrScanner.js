import { useState, useEffect, useRef, useCallback, useMemo } from 'react';
import { useDevices } from '@yudiel/react-qr-scanner';

function triggerHapticAndAudio() {
  try {
    if (typeof navigator !== 'undefined' && 'vibrate' in navigator) {
      navigator.vibrate([80, 40, 80]);
    }
  } catch (error_) {
    console.debug('Haptic feedback not supported', error_);
  }

  try {
    const AudioContext = window.AudioContext || window.webkitAudioContext;
    if (AudioContext) {
      const ctx = new AudioContext();
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();

      osc.type = 'sine';
      osc.frequency.setValueAtTime(880, ctx.currentTime);
      osc.frequency.exponentialRampToValueAtTime(1760, ctx.currentTime + 0.12);

      gain.gain.setValueAtTime(0.15, ctx.currentTime);
      gain.gain.exponentialRampToValueAtTime(0.01, ctx.currentTime + 0.15);

      osc.connect(gain);
      gain.connect(ctx.destination);

      osc.start();
      osc.stop(ctx.currentTime + 0.16);
      setTimeout(() => {
        ctx.close().catch(() => {});
      }, 300);
    }
  } catch (error_) {
    console.debug('Audio chime failed', error_);
  }
}

function formatCameraLabel(device, index) {
  const l = (device.label || '').toLowerCase();
  if (l.includes('back') || l.includes('trasera') || l.includes('rear') || l.includes('environment')) {
    if (l.includes('ultra') || l.includes('wide') || l.includes('gran')) return 'Cámara Trasera (Gran Angular)';
    if (l.includes('tele') || l.includes('zoom')) return 'Cámara Trasera (Teleobjetivo)';
    if (l.includes('macro')) return 'Cámara Trasera (Macro)';
    return 'Cámara Trasera Principal';
  }
  if (l.includes('front') || l.includes('delantera') || l.includes('user') || l.includes('selfie')) {
    return 'Cámara Frontal';
  }
  return device.label || `Cámara ${index + 1}`;
}

function formatCameraList(devices) {
  const labelsSeen = {};
  return devices.map((d, index) => {
    let baseLabel = formatCameraLabel(d, index);
    if (labelsSeen[baseLabel]) {
      labelsSeen[baseLabel]++;
      baseLabel = `${baseLabel} (${labelsSeen[baseLabel]})`;
    } else {
      labelsSeen[baseLabel] = 1;
    }
    return {
      value: d.deviceId,
      label: baseLabel
    };
  });
}

const isIOS = typeof navigator !== 'undefined' && (
  /iPad|iPhone|iPod/.test(navigator.userAgent) ||
  (navigator.platform === 'MacIntel' && navigator.maxTouchPoints > 1)
);

export function useQrScanner(elementId, isScanningEnabled, onScanSuccess) {
  const rawDevices = useDevices();
  const [selectedCameraId, setSelectedCameraId] = useState(() => {
    if (isIOS) return 'environment';
    try {
      return localStorage.getItem('da_preferred_camera') || null;
    } catch {
      return null;
    }
  });
  const [facingMode, setFacingMode] = useState('environment');
  const [isScannerReady, setIsScannerReady] = useState(false);
  const [scannerKey, setScannerKey] = useState(0);

  const scanLockRef = useRef(false);
  const onScanSuccessRef = useRef(onScanSuccess);
  useEffect(() => {
    onScanSuccessRef.current = onScanSuccess;
  }, [onScanSuccess]);

  const cameras = useMemo(() => {
    if (isIOS) {
      return [
        { value: 'environment', label: 'Cámara Trasera' },
        { value: 'user', label: 'Cámara Frontal' }
      ];
    }
    return formatCameraList(rawDevices || []);
  }, [rawDevices]);

  useEffect(() => {
    if (!isScanningEnabled) {
      setIsScannerReady(false);
      return;
    }
    scanLockRef.current = false;
    setIsScannerReady(true);
  }, [isScanningEnabled, facingMode, selectedCameraId, scannerKey]);

  const handleDecodedScan = useCallback((decodedText) => {
    if (!isScanningEnabled || scanLockRef.current || !decodedText) return;
    scanLockRef.current = true;
    triggerHapticAndAudio();
    onScanSuccessRef.current?.(decodedText);
  }, [isScanningEnabled]);

  const resumeScanning = useCallback(() => {
    scanLockRef.current = false;
  }, []);

  const resetScannerState = useCallback(() => {
    scanLockRef.current = false;
    setScannerKey((k) => k + 1);
  }, []);

  const toggleCamera = useCallback(() => {
    const nextFacing = facingMode === 'environment' ? 'user' : 'environment';
    setFacingMode(nextFacing);
    setSelectedCameraId(isIOS ? nextFacing : null);
    setScannerKey((k) => k + 1);
  }, [facingMode]);

  const handleSelectCamera = useCallback((camId) => {
    if (!camId) return;

    if (isIOS) {
      const nextFacing = (camId === 'user' || camId.toLowerCase().includes('front') || camId.toLowerCase().includes('delantera'))
        ? 'user'
        : 'environment';
      setFacingMode(nextFacing);
      setSelectedCameraId(nextFacing);
      setScannerKey((k) => k + 1);
      return;
    }

    const foundCam = cameras.find((c) => c.value === camId);
    if (foundCam) {
      const label = foundCam.label.toLowerCase();
      if (label.includes('front') || label.includes('delantera') || label.includes('user') || label.includes('selfie')) {
        setFacingMode('user');
      } else if (label.includes('back') || label.includes('trasera') || label.includes('rear') || label.includes('environment')) {
        setFacingMode('environment');
      }
    }

    setSelectedCameraId(camId);
    try {
      localStorage.setItem('da_preferred_camera', camId);
    } catch {
      // ignore storage failure
    }
    setScannerKey((k) => k + 1);
  }, [cameras]);

  return {
    cameras,
    selectedCameraId,
    setSelectedCameraId: handleSelectCamera,
    isScannerReady,
    scannerKey,
    handleDecodedScan,
    resumeScanning,
    resetScannerState,
    toggleCamera,
    facingMode,
    stopScannerSafely: () => {}
  };
}
