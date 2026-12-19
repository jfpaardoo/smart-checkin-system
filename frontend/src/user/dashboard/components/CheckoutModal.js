import React, { useState, useRef, useCallback } from 'react';
import { Camera, Keyboard, QrCode, RefreshCw } from 'lucide-react';
import DynamicIcon from '../../../components/DynamicIcon';
import GlassModal from '../../../components/GlassModal';
import { useTranslation } from 'react-i18next';
import { useQrScanner } from '../../../hooks/useQrScanner';
import QrScannerView from '../../../components/QrScannerView';
import GlassDropdown from '../../../components/GlassDropdown';
import ManualCheckinForm from '../../checkin/components/ManualCheckinForm';
import SignatureStep from '../../checkin/components/SignatureStep';
import { useToast } from '../../../components/ToastProvider';

export default function CheckoutModal({ isOpen, onClose, selectedAtt, onSubmitCheckout, initialStep = 'scan' }) {
  const { t } = useTranslation();
  const toast = useToast();

  const [step, setStep] = useState(initialStep);
  const [isManualCheckout, setIsManualCheckout] = useState(false);
  const validatedTokenRef = useRef('');
  const scannerErrorShownRef = useRef(false);

  React.useEffect(() => {
    if (isOpen) {
      setStep(initialStep);
      scannerErrorShownRef.current = false;
    }
  }, [isOpen, initialStep]);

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

  const {
    cameras,
    selectedCameraId,
    setSelectedCameraId,
    toggleCamera,
    facingMode,
    isScannerReady,
    scannerKey,
    handleDecodedScan,
    resumeScanning,
    resetScannerState,
    stopScannerSafely
  } = useQrScanner('checkout-qr-reader', isOpen && step === 'scan' && !isManualCheckout, (decodedText) => {
    let extractedToken = '';
    try {
      const parsed = JSON.parse(decodedText);
      if (parsed?.formationId && selectedAtt?.formation?.id && String(parsed.formationId) !== String(selectedAtt.formation.id)) {
        toast.error(t('dashboard.wrongFormationQr', 'Este código QR pertenece a otra formación.'));
        resumeScanning();
        return;
      }
      extractedToken = String(parsed?.token ?? decodedText).trim();
    } catch (e) {
      console.debug("QR text is not JSON, using raw string:", e);
      extractedToken = String(decodedText).trim();
    }
    if (!/^\d{6}$/.test(extractedToken)) {
      toast.error(t('checkin.invalidOrExpiredQr', 'Código QR no válido o expirado'));
      resumeScanning();
      return;
    }
    validatedTokenRef.current = extractedToken;
    setStep('sign');
    toast.success(t('dashboard.qrValidated'));
  });

  React.useEffect(() => {
    scannerErrorShownRef.current = false;
  }, [scannerKey]);

  const handleClose = () => {
    const el = document.getElementById('checkout-qr-reader');
    if (el) el.innerHTML = '';
    stopScannerSafely();
    setStep(initialStep);
    setIsManualCheckout(false);
    validatedTokenRef.current = '';
    scannerErrorShownRef.current = false;
    resetScannerState();
    onClose();
  };

  const renderScanStep = () => (
    <div>
      <h5 className="text-center mb-2.5 text-sm font-semibold text-slate-800 dark:text-slate-100">{t('dashboard.scanStep')}</h5>

      <div className="mb-3 mx-auto max-w-[300px] p-1 rounded-2xl bg-slate-200/70 dark:bg-slate-800/70 border border-white/60 dark:border-white/10 flex gap-1">
        <button
          type="button"
          onClick={() => setIsManualCheckout(false)}
          className={`flex-1 py-2 px-2.5 rounded-xl text-xs font-bold transition duration-200 inline-flex items-center justify-center gap-1.5 border-0 cursor-pointer ${
            !isManualCheckout
              ? 'bg-white dark:bg-slate-700 text-slate-800 dark:text-slate-100 shadow-xs'
              : 'bg-transparent text-slate-500 dark:text-slate-400 hover:text-slate-700 dark:hover:text-slate-200'
          }`}
        >
          <QrCode size="1em"  className={!isManualCheckout ? 'text-[#73841e] dark:text-[#d4e84a]' : ''}  aria-hidden="true"/>
          <span>{t('dashboard.scanQrTab', 'Escanear QR')}</span>
        </button>
        <button
          type="button"
          onClick={() => setIsManualCheckout(true)}
          className={`flex-1 py-2 px-2.5 rounded-xl text-xs font-bold transition duration-200 inline-flex items-center justify-center gap-1.5 border-0 cursor-pointer ${
            isManualCheckout
              ? 'bg-white dark:bg-slate-700 text-slate-800 dark:text-slate-100 shadow-xs'
              : 'bg-transparent text-slate-500 dark:text-slate-400 hover:text-slate-700 dark:hover:text-slate-200'
          }`}
        >
          <Keyboard size="1em"  className={isManualCheckout ? 'text-[#73841e] dark:text-[#d4e84a]' : ''}  aria-hidden="true"/>
          <span>{t('dashboard.manualCodeTab', 'Código Manual')}</span>
        </button>
      </div>

      {!isManualCheckout ? (
        <>
          <div className="mb-2 mx-auto max-w-[300px] flex items-center justify-center gap-2">
            {cameras && cameras.length > 1 && (
              <div className="flex-1 min-w-0">
                <GlassDropdown
                  options={cameras}
                  value={selectedCameraId}
                  onChange={(camId) => setSelectedCameraId(camId)}
                  placeholder={t('dashboard.selectCamera', 'Seleccionar cámara')}
                />
              </div>
            )}
            <button
              type="button"
              className="da-btn da-btn-secondary px-2.5 py-2 rounded-full text-xs font-semibold shrink-0 inline-flex items-center gap-1.5"
              onClick={toggleCamera}
              title={facingMode === 'environment'
                ? t('checkin.useFrontCamera', 'Cambiar a cámara frontal')
                : t('checkin.useBackCamera', 'Cambiar a cámara trasera')}
            >
              <RefreshCw size="1em"   aria-hidden="true"/>
              <span className="text-[11px]">
                {facingMode === 'environment'
                  ? t('dashboard.frontCameraShort', 'Frontal')
                  : t('dashboard.backCameraShort', 'Trasera')}
              </span>
            </button>
          </div>

          <div
            className="relative w-full max-w-[280px] aspect-square mx-auto mb-2 bg-black rounded-2xl overflow-hidden shadow-sm flex items-center justify-center border border-white/20"
          >
            {!isScannerReady && (
              <div className="absolute inset-0 z-10 flex flex-col items-center justify-center gap-2 bg-slate-900 text-slate-200 p-3">
                <DynamicIcon icon={Camera} className="fa-spin text-2xl text-emerald-400" />
                <p className="text-xs font-semibold text-slate-300 mb-0">{t('checkin.startingCamera', 'Iniciando cámara...')}</p>
              </div>
            )}
            <div id="checkout-qr-reader" className="w-full h-full">
              <QrScannerView
                enabled={isOpen && step === 'scan' && !isManualCheckout}
                selectedCameraId={selectedCameraId}
                facingMode={facingMode}
                scanKey={scannerKey}
                onScan={handleDecodedScan}
                onError={handleScannerError}
              />
            </div>
          </div>

          <div className="text-center mt-2">
            <button
              type="button"
              className="da-btn da-btn-secondary w-full py-2 text-xs font-semibold rounded-full"
              onClick={() => setIsManualCheckout(true)}
            >
              {t('dashboard.cameraIssue', '¿Problemas con la cámara? Entrada manual')}
            </button>
          </div>
        </>
      ) : (
        <ManualCheckinForm
          onSubmit={(code) => {
            validatedTokenRef.current = code;
            setStep('sign');
            toast.success(t('dashboard.codeAccepted'));
          }}
          onCancel={() => setIsManualCheckout(false)}
        />
      )}
    </div>
  );

  return (
    <GlassModal
      isOpen={isOpen}
      toggle={handleClose}
      title={selectedAtt ? selectedAtt.formation.name : t('dashboard.formationDetails')}
      size="sm"
    >
      {step === 'scan' && renderScanStep()}
      {step === 'sign' && (
        <SignatureStep
          onSubmit={async (signatureBase64) => {
            try {
              const ok = await onSubmitCheckout(signatureBase64, validatedTokenRef.current);
              if (ok !== false) {
                handleClose();
              } else {
                validatedTokenRef.current = '';
                scannerErrorShownRef.current = false;
                setStep('scan');
                resumeScanning();
              }
            } catch (err) {
              console.error('Error al procesar checkout de formación:', err);
            }
          }}
          onCancel={() => setStep('scan')}
          cancelLabel={t('dashboard.backToCode', 'Cambiar código')}
          submitLabel={t('dashboard.confirmCheckout')}
        />
      )}

      <div className="flex justify-end mt-3 pt-2 border-t border-black/5 dark:border-white/10">
        <button type="button" className="da-btn da-btn-secondary m-0 px-3 py-1.5 text-xs rounded-full" onClick={handleClose}>
          {t('dashboard.close')}
        </button>
      </div>
    </GlassModal>
  );
}