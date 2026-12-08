import React, { useEffect, useRef, useState } from 'react';
import { Download, ExternalLink, Loader2, Share2 } from 'lucide-react';
import DynamicIcon from '../../../components/DynamicIcon';
import SignaturePadCanvas from '../../../components/SignaturePadCanvas';
import { useTranslation } from "react-i18next";
import { useToast } from "../../../components/ToastProvider";
import api from "../../../services/api";
import { saveBlobFile, shareBlobFile } from "../../../util/downloadExportFile";
import { getFileIconAndType, getEmbedUrl, isMicrosoftCloudHost } from "../../../util/fileUtils";
import { formatDate } from "../../../util/dateUtils";
import SecureImage from "../../../components/SecureImage";
import GlassModal from "../../../components/GlassModal";

export function DocumentPreviewModal({ isOpen, toggle, document, fileUrl, fileName, formationId }) {
  const { t } = useTranslation();
  const toast = useToast();
  const [blobUrl, setBlobUrl] = useState(null);
  const blobDataRef = useRef(null);
  const [loadingDoc, setLoadingDoc] = useState(false);
  const [loadError, setLoadError] = useState(false);

  const doc = document || (fileUrl ? { url: fileUrl, name: fileName || 'Documento' } : null);
  const effectiveFormationId = formationId || doc?.formationId;
  const itemId = doc?.itemId;
  const useProxy = Boolean(isOpen && effectiveFormationId && itemId);

  useEffect(() => {
    if (!useProxy) {
      setBlobUrl(null);
      blobDataRef.current = null;
      setLoadError(false);
      return;
    }

    let cancelled = false;
    let objectUrl = null;
    setLoadingDoc(true);
    setLoadError(false);

    api.get(`/formations/${effectiveFormationId}/documents/download`, {
      params: { itemId },
      responseType: 'blob'
    })
      .then((res) => {
        if (cancelled) return;
        objectUrl = URL.createObjectURL(res.data);
        blobDataRef.current = res.data;
        setBlobUrl(objectUrl);
      })
      .catch((err) => {
        if (cancelled) return;
        console.error("Error loading formation document via proxy:", err);
        setLoadError(true);
      })
      .finally(() => {
        if (!cancelled) setLoadingDoc(false);
      });

    return () => {
      cancelled = true;
      if (objectUrl) {
        URL.revokeObjectURL(objectUrl);
      }
    };
  }, [useProxy, effectiveFormationId, itemId]);

  if (!doc) return null;

  const fileInfo = getFileIconAndType(doc.name);

  const handleProxyDownload = async () => {
    const blobData = blobDataRef.current;
    if (!blobData) return;
    const saved = await saveBlobFile(blobData, doc.name, blobData.type || 'application/octet-stream');
    if (saved && toast) {
      toast.success(t('common.downloadSuccess', 'Documento descargado con éxito'));
    }
  };

  const handleProxyShare = async () => {
    const blobData = blobDataRef.current;
    if (!blobData) return;
    await shareBlobFile(blobData, doc.name, blobData.type || 'application/octet-stream', { toast, t });
  };

  const modalTitle = (
    <div className="truncate max-w-[55vw] text-slate-800 dark:text-slate-100 flex items-center gap-2">
      <DynamicIcon icon={fileInfo.icon} style={{ color: fileInfo.color }} />
      <span>{doc.name}</span>
    </div>
  );

  const renderProxyBody = () => {
    if (loadingDoc) {
      return (
        <div className="mb-4 flex flex-col items-center justify-center h-[260px] bg-slate-50 dark:bg-slate-900 rounded-xl border border-slate-200 dark:border-slate-700">
          <DynamicIcon icon={Loader2} spin size="2x" className="text-[#73841e] dark:text-[#d4e84a] mb-3" />
          <p className="text-slate-500 dark:text-slate-400 text-xs font-semibold mb-0">
            {t('common.loading', 'Cargando documento...')}
          </p>
        </div>
      );
    }

    if (loadError || !blobUrl) {
      return (
        <div className="mb-4 flex flex-col items-center justify-center h-[220px] bg-slate-50 dark:bg-slate-900 rounded-xl border border-dashed border-slate-300 dark:border-slate-700">
          <DynamicIcon icon={fileInfo.icon} style={{ fontSize: "48px", color: fileInfo.color, marginBottom: "12px" }} />
          <p className="text-slate-500 dark:text-slate-400 text-xs text-center px-4 mb-0">
            {t('formationDetails.documentLoadError', 'No se pudo cargar la vista previa del documento.')}
          </p>
        </div>
      );
    }

    if (fileInfo.type === 'image') {
      return (
        <div className="mb-4 max-h-[55dvh] sm:max-h-[500px] w-full overflow-auto rounded-xl border border-slate-200 dark:border-slate-700 bg-slate-50 dark:bg-slate-900 p-2 flex justify-center">
          <img src={blobUrl} alt={doc.name} className="max-h-[50dvh] sm:max-h-[480px] object-contain rounded-lg" />
        </div>
      );
    }

    if (fileInfo.type === 'pdf') {
      const isCoarsePointer = typeof window !== 'undefined' && Boolean(window.matchMedia?.('(pointer: coarse)')?.matches);
      if (isCoarsePointer) {
        return (
          <div className="mb-4 flex flex-col items-center justify-center min-h-[200px] px-4 py-5 bg-slate-50 dark:bg-slate-900 rounded-xl border border-dashed border-slate-300 dark:border-slate-700 overflow-hidden">
            <DynamicIcon icon={fileInfo.icon} style={{ fontSize: "50px", color: fileInfo.color, marginBottom: "12px" }} />
            <p className="text-slate-600 dark:text-slate-300 font-semibold text-xs text-center px-2 mb-0 max-w-full break-words">
              {t('formationDetails.mobilePdfHint', 'Usa Descargar o Abrir en pestaña nueva para visualizar este PDF en dispositivos móviles.')}
            </p>
          </div>
        );
      }
      return (
        <div className="mb-4 h-[55dvh] sm:h-[500px] min-h-[260px] w-full overflow-hidden rounded-xl border border-slate-200 dark:border-slate-700">
          <iframe
            src={blobUrl}
            width="100%"
            height="100%"
            style={{ border: 'none' }}
            title={doc.name}
            sandbox="allow-same-origin allow-popups"
          ></iframe>
        </div>
      );
    }

    return (
      <div className="mb-4 flex flex-col items-center justify-center min-h-[200px] px-4 py-5 bg-slate-50 dark:bg-slate-900 rounded-xl border border-dashed border-slate-300 dark:border-slate-700 overflow-hidden">
        <DynamicIcon icon={fileInfo.icon} style={{ fontSize: "50px", color: fileInfo.color, marginBottom: "12px" }} />
        <h5 className="text-slate-600 dark:text-slate-300 font-bold text-sm mb-1 max-w-full break-all text-center">{doc.name}</h5>
        <p className="text-slate-400 text-xs text-center px-2 mb-0 max-w-full break-words">
          {t('formationDetails.downloadReady', 'Documento listo para descargar directamente sin iniciar sesión.')}
        </p>
      </div>
    );
  };

  return (
    <GlassModal
      isOpen={isOpen}
      toggle={toggle}
      title={modalTitle}
      size="lg"
      footer={
        <button
          type="button"
          className="da-btn-secondary px-5 py-2 rounded-full font-bold text-xs"
          onClick={toggle}
        >
          {t('formationDetails.close')}
        </button>
      }
    >
      <div className="p-2 text-center">
        <div className="p-4 bg-white/70 dark:bg-slate-800/70 rounded-2xl shadow-xs border border-slate-200 dark:border-slate-700 overflow-hidden">
          <h5 className="text-slate-800 dark:text-slate-100 mb-3 break-all max-w-full font-bold">{doc.name}</h5>

          {useProxy ? (
            <>
              {renderProxyBody()}
              {blobUrl && (
                <div className="flex flex-wrap items-center justify-center gap-2">
                  <button
                    type="button"
                    onClick={handleProxyDownload}
                    className="da-btn-blue px-4 py-2 inline-flex items-center justify-center gap-2 rounded-xl text-xs font-bold border-0 cursor-pointer"
                  >
                    <Download size="1em"   aria-hidden="true"/>
                    {t('common.download', 'Descargar')}
                  </button>
                  <button
                    type="button"
                    onClick={handleProxyShare}
                    className="px-4 py-2 inline-flex items-center justify-center gap-2 rounded-xl text-xs font-bold bg-emerald-500/15 hover:bg-emerald-500/25 text-emerald-700 dark:text-emerald-300 border border-emerald-500/30 transition-colors cursor-pointer"
                  >
                    <Share2 size="1em"   aria-hidden="true"/>
                    {t('common.share', 'Compartir')}
                  </button>
                  {(fileInfo.type === 'pdf' || fileInfo.type === 'image') && (
                    <a
                      href={blobUrl}
                      target="_blank"
                      rel="noopener noreferrer"
                      className="da-btn-secondary px-4 py-2 inline-flex items-center justify-center gap-2 rounded-xl text-xs font-bold text-decoration-none"
                    >
                      <ExternalLink size="1em"   aria-hidden="true"/>
                      {t('common.openInNewTab', 'Abrir en pestaña nueva')}
                    </a>
                  )}
                </div>
              )}
            </>
          ) : (
            <>
              {!isMicrosoftCloudHost(doc.url) ? (
                <div className="mb-4 h-[500px] w-full overflow-hidden rounded-xl border border-slate-200 dark:border-slate-700">
                  <iframe
                    src={getEmbedUrl(doc.url)}
                    width="100%"
                    height="100%"
                    style={{ border: 'none' }}
                    title={doc.name}
                    allowFullScreen
                    sandbox="allow-scripts allow-popups"
                  ></iframe>
                </div>
              ) : (
                <div className="mb-4 flex flex-col items-center justify-center h-[220px] bg-slate-50 dark:bg-slate-900 rounded-xl border border-dashed border-slate-300 dark:border-slate-700">
                  <DynamicIcon icon={fileInfo.icon} style={{ fontSize: "50px", color: fileInfo.color, marginBottom: "15px" }} />
                  <h5 className="text-slate-500 dark:text-slate-400 font-bold text-sm">{t('formationDetails.previewNotAvailable', 'Previsualización no disponible')}</h5>
                  <p className="text-slate-400 text-xs text-center px-4 mb-0">
                    {t('formationDetails.cspMessage', 'Por políticas de seguridad de Microsoft OneDrive, este documento no puede incrustarse directamente aquí.')}
                  </p>
                </div>
              )}

              <p className="text-slate-500 dark:text-slate-400 text-xs mb-4">
                {t('formationDetails.cloudDocDescription', 'Este documento está almacenado de forma segura en la nube. Haz clic en el botón inferior para abrirlo.')}
              </p>
              <a
                href={doc.url}
                target="_blank"
                rel="noopener noreferrer"
                className="da-btn-blue px-4 py-2 inline-flex items-center justify-center gap-2 text-decoration-none rounded-xl text-xs font-bold"
              >
                <ExternalLink size="1em"   aria-hidden="true"/>
                {t('common.openSecure', 'Abrir / Ver Documento en la Nube')}
              </a>
            </>
          )}
        </div>
      </div>
    </GlassModal>
  );
}

function renderAttendanceSignature(attendance, t) {
  if (attendance.signature === 'ADMIN_MANUAL_CHECKOUT') {
    return (
      <div className="text-center p-3 rounded-xl bg-emerald-500/10 border border-emerald-500/25">
        <small className="text-emerald-700 dark:text-emerald-300 font-semibold">
          {t('formationDetails.adminManualCheckoutBadge', 'Salida registrada manualmente por administración (sin firma gráfica)')}
        </small>
      </div>
    );
  }
  if (attendance.signature) {
    return (
      <div className="mx-auto max-w-[265px] bg-white rounded-xl border border-dashed border-slate-300 p-2 shadow-inner overflow-hidden flex justify-center items-center">
        <SecureImage 
          src={attendance.signature.startsWith('data:image') ? attendance.signature : `/api/v1/signatures/${attendance.signature}`} 
          alt={`Firma de ${attendance.user.firstName}`}
          className="w-full h-[110px] object-contain block mx-auto" 
          loading="lazy"
        />
      </div>
    );
  }
  return (
    <div className="text-center p-3 rounded-xl bg-slate-50 dark:bg-slate-900 border border-slate-200 dark:border-slate-700">
      <small className="text-slate-400">{t('formationDetails.noSignature')}</small>
    </div>
  );
}

export function AttendanceDetailsModal({ isOpen, toggle, attendance, formationName }) {
  const { t } = useTranslation();

  const renderBadge = (att) => {
    if (att.checkOutDate) return <span className="badge-glass-success text-xs">{t('formationDetails.statusCompleted')}</span>;
    if (att.checkInDate)  return <span className="badge-glass-warning text-dark text-xs">{t('formationDetails.statusInProgress')}</span>;
    return <span className="badge-glass-secondary text-xs">{t('formationDetails.statusPending')}</span>;
  };

  const modalTitle = (
    <span className="text-slate-800 dark:text-slate-100 font-bold text-sm sm:text-base">
      {t('formationDetails.attendanceDetails')} - {formationName}
    </span>
  );

  return (
    <GlassModal
      isOpen={isOpen}
      toggle={toggle}
      title={modalTitle}
      size="sm"
      footer={
        <button
          type="button"
          className="da-btn-secondary px-5 py-2 rounded-full font-bold text-xs"
          onClick={toggle}
        >
          {t('formationDetails.close')}
        </button>
      }
    >
      <div className="py-2">
        {attendance && (
          <div className="p-3 bg-white/70 dark:bg-slate-800/70 rounded-2xl border border-slate-200 dark:border-slate-700 shadow-xs flex flex-col gap-2">
            <div>
              <span className="text-slate-400 text-xs font-semibold block">{t('formationDetails.formation')}:</span>
              <p className="mb-0 font-bold text-slate-800 dark:text-slate-100 text-sm">{formationName}</p>
            </div>

            <div>
              <span className="text-slate-400 text-xs font-semibold block">{t('formationDetails.employee')}:</span>
              <p className="mb-0 font-bold text-slate-800 dark:text-slate-100 text-sm">
                {attendance.user.firstName} {attendance.user.lastName} ({attendance.user.username})
              </p>
            </div>

            <div>
              <span className="text-slate-400 text-xs font-semibold block">{t('formationDetails.personalCodeLabel')}:</span>
              <p className="mb-0 font-bold text-slate-800 dark:text-slate-100 text-sm">{attendance.user.personalCode}</p>
            </div>

            <div>
              <span className="text-slate-400 text-xs font-semibold block mb-1">{t('formationDetails.statusLabel')}:</span>
              <div className="flex items-center gap-2">
                {renderBadge(attendance)}
                {attendance.checkInDate && (
                  <span className={`da-badge text-xs font-semibold ${attendance.withinWorkingHours !== false ? 'bg-blue-500/15 text-blue-700 dark:text-blue-300 border border-blue-500/20' : 'bg-amber-500/15 text-amber-700 dark:text-amber-300 border border-amber-500/20'}`}>
                    {attendance.withinWorkingHours !== false
                      ? t('checkin.insideWorkingHours', 'Dentro del horario')
                      : t('checkin.outsideWorkingHours', 'Fuera del horario')}
                  </span>
                )}
              </div>
            </div>

            <div>
              <span className="text-slate-400 text-xs font-semibold block">{t('formationDetails.checkInTime')}:</span>
              <p className="mb-0 font-bold text-slate-800 dark:text-slate-100 text-sm notranslate" translate="no">
                {attendance.checkInDate ? formatDate(attendance.checkInDate) : t('formationDetails.notRecorded')}
              </p>
            </div>

            <div>
              <span className="text-slate-400 text-xs font-semibold block">{t('formationDetails.checkOutTime')}:</span>
              <p className="mb-0 font-bold text-slate-800 dark:text-slate-100 text-sm notranslate" translate="no">
                {attendance.checkOutDate ? formatDate(attendance.checkOutDate) : t('formationDetails.notRecorded')}
              </p>
            </div>

            <div>
              <span className="text-slate-400 text-xs font-semibold block mb-1">{t('formationDetails.digitalSignature')}:</span>
              {renderAttendanceSignature(attendance, t)}
            </div>
          </div>
        )}
      </div>
    </GlassModal>
  );
}

export function CloseFormationModal({ isOpen, toggle, formation, onCloseFormation }) {
  const { t } = useTranslation();
  const toast = useToast();
  const sigCanvas = React.useRef(null);
  const [observations, setObservations] = React.useState('');
  const [trainerName, setTrainerName] = React.useState(formation?.trainer || 'VICTOR PARDO');
  const [isSubmitting, setIsSubmitting] = React.useState(false);

  React.useEffect(() => {
    if (formation?.trainer) {
      setTrainerName(formation.trainer);
    }
  }, [formation]);

  const handleClear = () => {
    if (sigCanvas.current) {
      sigCanvas.current.clear();
    }
  };

  const handleSubmit = async (e) => {
    e.preventDefault();
    if (!sigCanvas.current || sigCanvas.current.isEmpty()) {
      toast.warning(t('formationDetails.signatureRequired', 'Por favor, estampe su firma como formador para cerrar la convocatoria.'));
      return;
    }

    let signatureBase64;
    try {
      if (typeof sigCanvas.current.getTrimmedCanvas === 'function') {
        const trimmed = sigCanvas.current.getTrimmedCanvas();
        if (trimmed && typeof trimmed.toDataURL === 'function') {
          signatureBase64 = trimmed.toDataURL('image/png');
        }
      }
    } catch (err) {
      console.warn('[FormationModal] Fallback to standard canvas export due to trimming issue:', err);
    }

    if (!signatureBase64 && sigCanvas.current?.getCanvas) {
      signatureBase64 = sigCanvas.current.getCanvas().toDataURL('image/png');
    }

    setIsSubmitting(true);
    try {
      const success = await onCloseFormation({
        signature: signatureBase64,
        observations: observations.trim(),
        trainerName: trainerName.trim() || 'VICTOR PARDO',
        location: formation?.location || 'BA VILLAFRANCA'
      });
      if (success) {
        toggle();
      }
    } finally {
      setIsSubmitting(false);
    }
  };

  if (!formation) return null;

  const totalAttendees = formation.attendances?.length || 0;

  return (
    <GlassModal
      isOpen={isOpen}
      toggle={toggle}
      title={
        <div className="flex items-center gap-2 text-slate-800 dark:text-slate-100 font-bold">
          <span>{t('formationDetails.closeModalTitle', 'Finalizar y Certificar Formación')}</span>
        </div>
      }
      size="md"
    >
      <form onSubmit={handleSubmit} className="p-2 flex flex-col gap-4 text-left">
        <div className="p-3.5 bg-emerald-500/10 dark:bg-emerald-500/20 border border-emerald-500/30 rounded-2xl">
          <p className="text-xs text-emerald-800 dark:text-emerald-300 font-semibold mb-0">
            {t('formationDetails.closeNotice', `Todos los asistentes (${totalAttendees}/${totalAttendees}) han completado su asistencia. Al finalizar, la formación quedará bloqueada para edición y se guardará el registro oficial con su firma.`)}
          </p>
        </div>

        <div>
          <label htmlFor="close-trainer-name" className="text-xs font-bold text-slate-600 dark:text-slate-300 block mb-1">
            {t('formationDetails.trainerNameLabel', 'Nombre del Formador')}
          </label>
          <input
            id="close-trainer-name"
            type="text"
            className="w-full px-3.5 py-2.5 rounded-xl bg-white/70 dark:bg-slate-800/70 border border-slate-300 dark:border-slate-600 text-slate-800 dark:text-slate-100 text-sm font-semibold focus:outline-none focus:ring-2 focus:ring-emerald-500"
            value={trainerName}
            onChange={(e) => setTrainerName(e.target.value)}
            required
          />
        </div>

        <div>
          <label htmlFor="close-observations" className="text-xs font-bold text-slate-600 dark:text-slate-300 block mb-1">
            {t('formationDetails.observationsLabel', 'Observaciones / Registro de Incidencias (Opcional)')}
          </label>
          <textarea
            id="close-observations"
            rows="3"
            className="w-full px-3.5 py-2.5 rounded-xl bg-white/70 dark:bg-slate-800/70 border border-slate-300 dark:border-slate-600 text-slate-800 dark:text-slate-100 text-sm focus:outline-none focus:ring-2 focus:ring-emerald-500"
            placeholder={t('formationDetails.observationsPlaceholder', 'Indique si hubo alguna incidencia, incidencias técnicas o puntualizaciones durante la sesión...')}
            value={observations}
            onChange={(e) => setObservations(e.target.value)}
          />
        </div>

        <div>
          <div className="flex justify-between items-center mb-1">
            <span className="text-xs font-bold text-slate-600 dark:text-slate-300">
              {t('formationDetails.trainerSignatureLabel', 'Firma del Formador')} <span className="text-red-500">*</span>
            </span>
            <button
              type="button"
              className="text-[11px] font-bold text-slate-500 hover:text-red-500 bg-transparent border-0 cursor-pointer"
              onClick={handleClear}
            >
              {t('common.clear', 'Limpiar')}
            </button>
          </div>
          <div className="w-full max-w-[380px] mx-auto border border-dashed border-slate-300 dark:border-slate-600 rounded-2xl bg-white overflow-hidden shadow-inner flex justify-center items-center">
            <SignaturePadCanvas
              ref={sigCanvas}
              penColor="#000000"
              canvasProps={{
                width: 380,
                height: 160,
                className: "sigCanvas cursor-crosshair block w-full h-[160px]"
              }}
            />
          </div>
          <small className="text-[11px] text-slate-400 block mt-1">
            {t('formationDetails.signHint', 'Firme con el ratón o el dedo en la pantalla táctil.')}
          </small>
        </div>

        <div className="flex items-center justify-end gap-2 pt-2 border-t border-slate-200 dark:border-slate-700">
          <button
            type="button"
            className="da-btn-secondary px-4 py-2 rounded-full font-bold text-xs"
            onClick={toggle}
            disabled={isSubmitting}
          >
            {t('common.cancel', 'Cancelar')}
          </button>
          <button
            type="submit"
            className="da-btn-success px-5 py-2 rounded-full font-bold text-xs bg-emerald-600 hover:bg-emerald-500 text-white border-0 transition hover:scale-105 active:scale-95 disabled:opacity-50"
            disabled={isSubmitting}
          >
            {isSubmitting ? t('common.saving', 'Finalizando...') : t('formationDetails.confirmClose', 'Finalizar Formación')}
          </button>
        </div>
      </form>
    </GlassModal>
  );
}

export function AdminCheckoutModal({ isOpen, toggle, attendance, onConfirmCheckout }) {
  const { t } = useTranslation();
  const sigCanvas = React.useRef(null);
  const [isSubmitting, setIsSubmitting] = React.useState(false);

  if (!attendance) return null;

  const fullName = `${attendance.user?.firstName || ''} ${attendance.user?.lastName || ''}`.trim() || attendance.user?.username || '';

  const handleClear = () => {
    if (sigCanvas.current) sigCanvas.current.clear();
  };

  const handleSubmit = async (e) => {
    e.preventDefault();
    const signatureDataUrl = sigCanvas.current && !sigCanvas.current.isEmpty()
      ? sigCanvas.current.getCanvas().toDataURL('image/png')
      : null;

    setIsSubmitting(true);
    try {
      const success = await onConfirmCheckout(attendance.user?.id, signatureDataUrl);
      if (success) {
        handleClear();
        toggle();
      }
    } finally {
      setIsSubmitting(false);
    }
  };

  return (
    <GlassModal
      isOpen={isOpen}
      toggle={toggle}
      title={t('formationDetails.manualCheckoutTitle', 'Registrar Salida Manual')}
      size="md"
    >
      <form onSubmit={handleSubmit} className="p-2 flex flex-col gap-4">
        <div className="p-3 rounded-2xl bg-emerald-500/10 border border-emerald-500/25 text-xs text-slate-700 dark:text-slate-200">
          {t('formationDetails.manualCheckoutDesc', 'Vas a registrar manualmente la salida de:')} <strong>{fullName}</strong>
        </div>

        <div>
          <div className="flex justify-between items-center mb-1.5">
            <span
              id="admin-checkout-signature-label"
              className="text-xs font-bold text-slate-600 dark:text-slate-300 uppercase tracking-wider mb-0"
            >
              {t('formationDetails.optionalAttendeeSignature', 'Firma del Asistente (Opcional)')}
            </span>
            <button
              type="button"
              className="text-[11px] font-bold text-slate-500 hover:text-red-500 bg-transparent border-0 cursor-pointer"
              onClick={handleClear}
            >
              {t('common.clear', 'Limpiar')}
            </button>
          </div>
          <div className="w-full max-w-[380px] mx-auto border border-dashed border-slate-300 dark:border-slate-600 rounded-2xl bg-white overflow-hidden shadow-inner flex justify-center items-center">
            <SignaturePadCanvas
              ref={sigCanvas}
              penColor="#000000"
              canvasProps={{
                width: 380,
                height: 150,
                'aria-labelledby': 'admin-checkout-signature-label',
                className: "sigCanvas cursor-crosshair block w-full h-[150px]"
              }}
            />
          </div>
          <small className="text-[11px] text-slate-400 block mt-1">
            {t('formationDetails.manualCheckoutHint', 'Puedes capturar la firma en pantalla o confirmar directamente la salida manual.')}
          </small>
        </div>

        <div className="flex items-center justify-end gap-2 pt-2 border-t border-slate-200 dark:border-slate-700">
          <button
            type="button"
            className="da-btn-secondary px-4 py-2 rounded-full font-bold text-xs"
            onClick={toggle}
            disabled={isSubmitting}
          >
            {t('common.cancel', 'Cancelar')}
          </button>
          <button
            type="submit"
            className="px-5 py-2 rounded-full font-bold text-xs bg-emerald-600 hover:bg-emerald-500 text-white border-0 transition-[transform,background-color,opacity] hover:scale-105 active:scale-95 disabled:opacity-50 cursor-pointer"
            disabled={isSubmitting}
          >
            {isSubmitting ? t('common.saving', 'Guardando...') : t('formationDetails.confirmManualCheckout', 'Confirmar Salida')}
          </button>
        </div>
      </form>
    </GlassModal>
  );
}