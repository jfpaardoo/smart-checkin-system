import React, { useState, useRef, useEffect, useCallback } from 'react';
import { Briefcase, CalendarCheck, Camera, CheckCircle2, Keyboard, Loader2, MapPin, Moon, QrCode, RefreshCw, Smartphone } from 'lucide-react';
import DynamicIcon from '../../components/DynamicIcon';
import { useNavigate } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import { m } from 'framer-motion';
import { useToast } from '../../components/ToastProvider';
import api from '../../services/api';
import ManualCheckinForm from './components/ManualCheckinForm';
import SignatureStep from './components/SignatureStep';
import GlassDropdown from '../../components/GlassDropdown';
import GlassModal from '../../components/GlassModal';
import { useQrScanner } from '../../hooks/useQrScanner';
import QrScannerView from '../../components/QrScannerView';
import { formatDate } from '../../util/dateUtils';
import { saveOfflineCheckin, initOfflineSync } from '../../util/offlineQueue';
import soundAndHaptics from '../../util/soundAndHaptics';
import { isAppStandalone, executeOrOpenInstall } from '../../util/pwaHelper';

const parseRawInput = (rawInput) => {
  try {
    const parsed = JSON.parse(rawInput);
    return {
      token: parsed.token || rawInput,
      ...(parsed.formationId && { formationId: parsed.formationId }),
      ...(parsed.adminLat && { adminLat: parsed.adminLat }),
      ...(parsed.adminLng && { adminLng: parsed.adminLng }),
    };
  } catch {
    return { token: rawInput };
  }
};

function QrCameraScannerSection({
  isScanningEnabled,
  gpsStatus,
  requestGps,
  cameras,
  selectedCameraId,
  setSelectedCameraId,
  toggleCamera,
  facingMode,
  isScannerReady,
  scannerKey,
  handleDecodedScan,
  onScannerError,
  onManualInput,
  t
}) {
  return (
    <div className={isScanningEnabled ? 'block' : 'hidden'}>
      <div className="text-center mb-6">
        <QrCode size={40} className="mb-4 text-[#b3c34c]" aria-hidden="true" />
        <h2 className="text-slate-800 dark:text-slate-100 font-bold text-2xl sm:text-3xl mb-2">
          {t('checkin.scanQr', 'Escanear el QR')}
        </h2>
        <p className="text-slate-600 dark:text-slate-300 text-sm sm:text-base mb-3">
          {t('checkin.qrSubtitle', 'Enfoca el código QR de la formación con tu cámara')}
        </p>

        <div className="flex items-center justify-center gap-2 mb-3 mx-auto max-w-[380px]">
          {gpsStatus === 'granted' ? (
            <span className="inline-flex items-center gap-1.5 px-3 py-1 rounded-full text-xs font-semibold bg-emerald-50 text-emerald-700 dark:bg-emerald-950/50 dark:text-emerald-300 border border-emerald-200 dark:border-emerald-800 shadow-2xs">
              <CheckCircle2 size="1em" className="text-emerald-500" aria-hidden="true" />
              {t('checkin.gpsActive', 'Ubicación GPS verificada')}
            </span>
          ) : (
            <button
              type="button"
              onClick={requestGps}
              className="inline-flex items-center gap-1.5 px-3 py-1 rounded-full text-xs font-semibold bg-amber-50 text-amber-800 dark:bg-amber-950/50 dark:text-amber-300 border border-amber-200 dark:border-amber-800 hover:bg-amber-100 transition shadow-2xs cursor-pointer"
              title={t('checkin.enableGpsTooltip', 'Pulsa para conceder permiso de ubicación')}
            >
              <MapPin size="1em" className="text-amber-600" aria-hidden="true" />
              {t('checkin.enableGps', 'Permitir acceso a ubicación GPS')}
            </button>
          )}
        </div>
      </div>

      <div className="scanner-section text-center flex flex-col items-center">
        <div className="mb-3 w-full max-w-[360px] flex items-center justify-center gap-2">
          {cameras && cameras.length > 1 && (
            <div className="flex-1 min-w-0">
              <GlassDropdown
                options={cameras}
                value={selectedCameraId}
                onChange={(camId) => setSelectedCameraId(camId)}
                placeholder={t('checkin.selectCamera', 'Seleccionar cámara')}
                floating={true}
              />
            </div>
          )}
          <button
            type="button"
            className="da-btn da-btn-secondary px-3 py-2 rounded-full text-xs font-semibold shrink-0 inline-flex items-center gap-2"
            onClick={toggleCamera}
            title={facingMode === 'environment'
              ? t('checkin.useFrontCamera', 'Cambiar a cámara frontal')
              : t('checkin.useBackCamera', 'Cambiar a cámara trasera')}
          >
            <RefreshCw size="1em" aria-hidden="true" />
            <span className="hidden sm:inline">
              {facingMode === 'environment'
                ? t('checkin.useFrontCamera', 'Frontal')
                : t('checkin.useBackCamera', 'Trasera')}
            </span>
          </button>
        </div>

        <div className="w-full max-w-[360px] aspect-square bg-black rounded-2xl overflow-hidden shadow-md relative flex items-center justify-center border border-white/20">
          {!isScannerReady && (
            <div className="absolute inset-0 z-10 flex flex-col items-center justify-center gap-3 bg-slate-900 text-slate-200 p-4">
              <DynamicIcon icon={Camera} className="fa-spin text-3xl text-emerald-400" />
              <p className="text-xs font-semibold text-slate-300 mb-0">
                {t('checkin.startingCamera', 'Iniciando cámara...')}
              </p>
            </div>
          )}
          <div id="qr-reader" className="w-full h-full">
            <QrScannerView
              enabled={isScanningEnabled}
              selectedCameraId={selectedCameraId}
              facingMode={facingMode}
              scanKey={scannerKey}
              onScan={handleDecodedScan}
              onError={onScannerError}
            />
          </div>
        </div>

        <div className="mt-6 pt-2 flex flex-col items-center gap-3 w-full">
          <button
            type="button"
            className="da-btn da-btn-secondary py-3 px-4 w-full max-w-[360px] text-xs sm:text-sm"
            onClick={onManualInput}
          >
            <Keyboard size="1em" className="mr-2" aria-hidden="true" />
            {t('checkin.cantScan', '¿No puedes escanear? Ingresar código manualmente')}
          </button>

          {!isAppStandalone() && (
            <button
              type="button"
              onClick={executeOrOpenInstall}
              className="py-2.5 px-4 w-full max-w-[360px] rounded-2xl bg-white/60 dark:bg-white/5 hover:bg-white dark:hover:bg-white/10 border border-slate-200/80 dark:border-white/10 text-slate-700 dark:text-slate-300 text-xs font-semibold flex items-center justify-center gap-2 transition cursor-pointer shadow-xs"
            >
              <Smartphone className="text-[#7a8a18] dark:text-[#d4e157]" size={14} aria-hidden="true" />
              <span>{t('pwa.scannerPrompt', 'Instalar App en el móvil para fichar más rápido')}</span>
            </button>
          )}
        </div>
      </div>
    </div>
  );
}

function CheckinSuccessModal({ isOpen, onClose, formationDetails, t }) {
  return (
    <GlassModal
      isOpen={isOpen}
      toggle={onClose}
      title={t('checkin.successTitle', '¡Proceso Completado!')}
      size="sm"
      footer={
        <button
          type="button"
          className="da-btn da-btn-primary px-8 py-2.5 rounded-full text-base font-bold w-full sm:w-auto"
          onClick={onClose}
        >
          {t('checkin.close', 'Cerrar')}
        </button>
      }
    >
      <div className="text-center py-4">
        <div className="mb-4 flex justify-center">
          <m.div
            initial={{ scale: 0, rotate: -45 }}
            animate={{ scale: 1, rotate: 0 }}
            transition={{ type: 'spring', damping: 15, stiffness: 300, delay: 0.1 }}
            className="inline-flex items-center justify-center rounded-full shadow-lg p-4 bg-[#b3c34c]/20 border-2 border-[#b3c34c]"
          >
            <svg width="48" height="48" viewBox="0 0 24 24" fill="none" stroke="var(--da-primary)" strokeWidth="3" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
              <m.path
                d="M20 6L9 17l-5-5"
                initial={{ pathLength: 0 }}
                animate={{ pathLength: 1 }}
                transition={{ duration: 0.45, ease: 'easeOut', delay: 0.25 }}
              />
            </svg>
          </m.div>
        </div>
        <h4 className="font-bold text-slate-800 dark:text-slate-100 mb-2 text-xl">
          {formationDetails?.description}
        </h4>
        <p className="text-slate-600 dark:text-slate-300 mb-3">
          {t('checkin.formationLabel', 'Formación')}: <strong>{formationDetails?.name}</strong>
        </p>
        {formationDetails?.formationDate && (
          <div className="p-3 mx-auto bg-white/50 dark:bg-white/5 rounded-2xl border border-white/70 dark:border-white/10 inline-block shadow-2xs backdrop-blur-md">
            <p className="mb-0 font-medium text-slate-700 dark:text-slate-200 text-sm">
              <CalendarCheck size="1em" className="mr-2 text-[#b3c34c]" aria-hidden="true" />
              {t('checkin.dateLabel', 'Fecha')}: {formatDate(formationDetails.formationDate)}
            </p>
          </div>
        )}
      </div>
    </GlassModal>
  );
}

function WorkingHoursSelector({ withinWorkingHours, onChange, t }) {
  return (
    <div className="mb-6">
      <span className="block text-center text-xs font-bold uppercase tracking-wider text-slate-500 dark:text-slate-400 mb-2">
        {t('checkin.schedulePrompt', 'En este momento estoy:')}
      </span>
      <div className="w-full max-w-[440px] mx-auto p-1.5 rounded-2xl bg-white/40 dark:bg-slate-800/40 backdrop-blur-md border border-white/60 dark:border-white/10 shadow-xs flex gap-2">
        <button
          type="button"
          onClick={() => onChange(true)}
          className={`flex-1 py-2.5 px-3 rounded-xl text-xs sm:text-sm font-bold transition duration-200 flex items-center justify-center gap-2 border-0 cursor-pointer ${
            withinWorkingHours
              ? 'bg-white dark:bg-slate-700 text-slate-800 dark:text-slate-100 shadow-md scale-[1.02]'
              : 'bg-transparent text-slate-500 dark:text-slate-400 hover:text-slate-700 dark:hover:text-slate-200'
          }`}
        >
          <Briefcase size="1em" className={withinWorkingHours ? 'text-[#73841e] dark:text-[#d4e84a]' : ''} aria-hidden="true" />
          <span>{t('checkin.insideWorkingHours', 'Dentro de horario')}</span>
        </button>

        <button
          type="button"
          onClick={() => onChange(false)}
          className={`flex-1 py-2.5 px-3 rounded-xl text-xs sm:text-sm font-bold transition duration-200 flex items-center justify-center gap-2 border-0 cursor-pointer ${
            !withinWorkingHours
              ? 'bg-white dark:bg-slate-700 text-slate-800 dark:text-slate-100 shadow-md scale-[1.02]'
              : 'bg-transparent text-slate-500 dark:text-slate-400 hover:text-slate-700 dark:hover:text-slate-200'
          }`}
        >
          <Moon size="1em" className={!withinWorkingHours ? 'text-amber-500' : ''} aria-hidden="true" />
          <span>{t('checkin.outsideWorkingHours', 'Fuera de horario')}</span>
        </button>
      </div>
    </div>
  );
}

function useCheckinGps() {
  const [gpsCoords, setGpsCoords] = useState({});
  const [gpsStatus, setGpsStatus] = useState('prompt'); // 'prompt', 'granted', 'denied', 'unsupported'

  const requestGps = useCallback(async () => {
    if (typeof navigator === 'undefined' || !navigator.geolocation || navigator.webdriver || (typeof window !== 'undefined' && (window.__PLAYWRIGHT__ || window.Cypress))) {
      setGpsStatus('unsupported');
      return {};
    }

    const gpsPromise = (async () => {
      const getPos = (highAccuracy, timeoutMs, maxAge = 10000) => {
        return new Promise((resolve, reject) => {
          navigator.geolocation.getCurrentPosition(resolve, reject, {
            enableHighAccuracy: highAccuracy,
            timeout: timeoutMs,
            maximumAge: maxAge
          });
        });
      };

      try {
        setGpsStatus('prompt');
        let pos;
        try {
          pos = await getPos(true, 5000, 5000);
        } catch (highAccuracyErr) {
          console.debug('[GPS] High accuracy fallback:', highAccuracyErr);
          pos = await getPos(false, 8000, 15000);
        }

        const coords = {
          userLat: pos.coords.latitude,
          userLng: pos.coords.longitude
        };
        setGpsCoords(coords);
        setGpsStatus('granted');
        return coords;
      } catch (err) {
        console.debug('[GPS] Location permission or acquisition denied:', err);
        setGpsStatus('denied');
        return {};
      }
    })();

    return Promise.race([
      gpsPromise,
      new Promise(resolve => setTimeout(() => resolve({}), 8500))
    ]);
  }, []);

  return { gpsCoords, gpsStatus, requestGps };
}

export default function ScannerCheckin() {
  const { t } = useTranslation();
  const toast = useToast();
  const navigate = useNavigate();

  const [loading, setLoading] = useState(false);
  const [needsSignature, setNeedsSignature] = useState(false);
  const pendingTokenRef = useRef('');
  const pendingFormationIdRef = useRef(null);
  const scannerErrorShownRef = useRef(false);

  const [withinWorkingHours, setWithinWorkingHours] = useState(true);

  const [successModal, setSuccessModal] = useState(false);
  const [formationDetails, setFormationDetails] = useState(null);

  const [isManualInput, setIsManualInput] = useState(false);
  const { gpsCoords, gpsStatus, requestGps } = useCheckinGps();

  // Solicitar GPS al montar la vista e inicializar sincronizador offline
  useEffect(() => {
    void requestGps();
    const cleanupSync = initOfflineSync(api, toast, t);
    return () => {
      if (cleanupSync) cleanupSync();
    };
  }, [requestGps, toast, t]);

  // Hook personalizado de la cámara (Reemplaza al Html5QrcodeScanner directo)
  const isScanningEnabled = !isManualInput && !needsSignature && !successModal;
  
  const { 
    cameras, 
    selectedCameraId, 
    setSelectedCameraId, 
    toggleCamera, 
    facingMode,
    isScannerReady,
    scannerKey,
    handleDecodedScan,
    resumeScanning
  } = useQrScanner(
    "qr-reader",
    isScanningEnabled,
    (decodedText) => {
      soundAndHaptics.playScanBeep();
      void handleCheckinExecution(decodedText);
    }
  );

  const handleScannerError = useCallback((err) => {
    if (scannerErrorShownRef.current) return;
    scannerErrorShownRef.current = true;
    const detail = typeof err === 'string' ? err : err?.message;
    toast.error(
      t(
        'checkin.scannerError',
        'No se pudo inicializar el escáner QR. Verifica los permisos de cámara o usa el código manual.'
      ) + (detail ? ` (${detail})` : '')
    );
  }, [toast, t]);

  useEffect(() => {
    scannerErrorShownRef.current = false;
  }, [scannerKey]);

  const resetScanner = () => {
    setNeedsSignature(false);
    pendingTokenRef.current = '';
    pendingFormationIdRef.current = null;
    scannerErrorShownRef.current = false;
    setIsManualInput(false);
    resumeScanning();
  };

  const handleCloseSuccess = () => {
    setSuccessModal(false);
    resetScanner();
    void navigate('/dashboard');
  };

  const prepareCheckinPayload = async (rawInput, signature) => {
    const basePayload = parseRawInput(rawInput);
    const coords = gpsCoords.userLat ? gpsCoords : await requestGps();

    if (!coords.userLat && !basePayload.userLat && !navigator.webdriver && !(typeof window !== 'undefined' && (window.__PLAYWRIGHT__ || window.Cypress))) {
      toast.warning(t('checkin.gpsMissingWarning', 'No se ha detectado ubicación GPS. Por favor, autoriza la ubicación en tu navegador si el administrador exige control de distancia.'));
    }

    return {
      ...basePayload,
      withinWorkingHours,
      ...coords,
      ...(signature ? { signature } : {})
    };
  };

  const handleOfflineFlow = async (payload) => {
    if (!payload) return;
    await saveOfflineCheckin(payload);
    toast.info(t('checkin.savedOffline', 'Sin conexión: Fichaje guardado localmente en tu dispositivo. Se sincronizará automáticamente al recuperar cobertura.'));
    setFormationDetails({
      name: t('formations.title', 'Fichaje Guardado Offline'),
      description: t('checkin.offlineQueued', 'Tu registro ha quedado almacenado en el dispositivo y se enviará al recuperar conexión.'),
      formationDate: new Date().toISOString(),
      type: 'ENTRADA'
    });
    setSuccessModal(true);
  };

  const handleCheckinExecution = async (rawInput, signature = null) => {
    setLoading(true);
    let payload;
    try {
      payload = await prepareCheckinPayload(rawInput, signature);

      const res = await api.post('/checkins/qr-fichaje', payload, {
        validateStatus: status => (status >= 200 && status < 300) || status === 202
      });

      if (res.status === 202 && res.data?.needsSignature) {
        pendingTokenRef.current = payload.token;
        pendingFormationIdRef.current = res.data.formationId || payload.formationId || null;
        setIsManualInput(false);
        setNeedsSignature(true);
        toast.info(t('checkin.signatureRequiredInfo', 'Se requiere su firma para registrar la salida.'));
        setLoading(false);
        return;
      }

      const data = res.data;
      setFormationDetails({
        name: data.formationName || data.formation?.name || t('formations.title', 'Formación'),
        description: data.checkin?.type === 'ENTRADA' ? t('checkin.checkinRecorded', 'Entrada registrada con éxito') : t('checkin.checkoutRecorded', 'Salida registrada con éxito'),
        formationDate: data.formationDate || data.formation?.formationDate || data.checkin?.timestamp || new Date().toISOString(),
        type: data.checkin?.type || 'ENTRADA'
      });
      setSuccessModal(true);
      setLoading(false);
    } catch (error) {
      setLoading(false);
      resumeScanning();

      if ((typeof navigator !== 'undefined' && !navigator.onLine) || !error.response) {
        await handleOfflineFlow(payload);
        return;
      }

      const errMsg = error.response?.data?.message 
        || (typeof error.response?.data === 'string' ? error.response.data : null) 
        || error.message 
        || t('checkin.processError', 'Error al procesar la solicitud');
      toast.error(errMsg);
    }
  };

  return (
    <div className="da-container flex flex-col justify-center items-center min-h-[calc(100vh-80px)] py-8 relative">
      {/* Overlay de carga */}
      {loading && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-slate-900/40 backdrop-blur-sm">
          <div className="bg-white/95 dark:bg-slate-800/95 backdrop-blur-xl rounded-[28px] p-8 border border-white/40 dark:border-white/10 shadow-2xl text-center flex flex-col items-center gap-4 max-w-[320px] w-full mx-4 animate-in fade-in zoom-in-95 duration-200">
            <DynamicIcon icon={Loader2} className="fa-spin text-4xl text-[#b3c34c]" />
            <p className="text-slate-800 dark:text-slate-100 font-bold mb-0 text-base">
              {t('checkin.processing', 'Procesando registro...')}
            </p>
          </div>
        </div>
      )}

      <div className="da-card mx-auto w-full max-w-[600px] p-6 sm:p-8 shadow-xl">
        
        {/* Selector de Horario Laboral */}
        <WorkingHoursSelector
          withinWorkingHours={withinWorkingHours}
          onChange={setWithinWorkingHours}
          t={t}
        />

        <QrCameraScannerSection
          isScanningEnabled={isScanningEnabled}
          gpsStatus={gpsStatus}
          requestGps={requestGps}
          cameras={cameras}
          selectedCameraId={selectedCameraId}
          setSelectedCameraId={setSelectedCameraId}
          toggleCamera={toggleCamera}
          facingMode={facingMode}
          isScannerReady={isScannerReady}
          scannerKey={scannerKey}
          handleDecodedScan={handleDecodedScan}
          onScannerError={handleScannerError}
          onManualInput={() => setIsManualInput(true)}
          t={t}
        />

        {isManualInput && (
          <div>
            <div className="text-center mb-6">
              <Keyboard size={40} className="mb-4 text-[#b3c34c]" aria-hidden="true" />
              <h2 className="text-slate-800 dark:text-slate-100 font-bold text-3xl mb-2">
                {t('checkin.manualCheckinOrOut', 'Registro Manual (Entrada / Salida)')}
              </h2>
              <p className="text-slate-600 dark:text-slate-300 text-lg">
                {t('checkin.manualSubtitle', 'Introduce el código que te proporcionó el administrador')}
              </p>
            </div>
            <ManualCheckinForm
              onSubmit={handleCheckinExecution}
              onCancel={() => setIsManualInput(false)}
            />
          </div>
        )}

        {needsSignature && (
          <SignatureStep
            onSubmit={(signatureBase64) => {
              const rawInput = pendingFormationIdRef.current
                ? JSON.stringify({ token: pendingTokenRef.current, formationId: pendingFormationIdRef.current })
                : pendingTokenRef.current;
              return handleCheckinExecution(rawInput, signatureBase64);
            }}
            onCancel={resetScanner}
            submitLabel={t('checkin.confirmSignature', 'Confirmar Firma y Registrar Salida')}
          />
        )}
      </div>

      <CheckinSuccessModal
        isOpen={successModal}
        onClose={handleCloseSuccess}
        formationDetails={formationDetails}
        t={t}
      />
    </div>
  );
}
