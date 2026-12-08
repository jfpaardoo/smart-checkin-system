import React from 'react';
import { ArrowLeft, CheckCheck, FileSpreadsheet, FileText, Loader2, Lock, Pencil, QrCode, Rocket, Trash2 } from 'lucide-react';
import { Link } from 'react-router-dom';
import DynamicIcon from '../../../components/DynamicIcon';
import GlassButton from '../../../components/GlassButton';
import CalendarSyncDropdown from '../../../components/CalendarSyncDropdown';

function ClosedFormationExportButtons({ isDownloadingSheet, downloadOfficialSheet, t }) {
  return (
    <>
      <button
        type="button"
        disabled={Boolean(isDownloadingSheet)}
        className="da-btn-excel col-span-3 sm:col-span-1 sm:w-auto px-4 py-2.5 rounded-2xl font-bold text-xs inline-flex items-center justify-center gap-2 shadow-xs hover:scale-105 active:scale-95 transition cursor-pointer disabled:opacity-60 disabled:cursor-not-allowed disabled:hover:scale-100 min-h-[40px]"
        onClick={() => downloadOfficialSheet('excel')}
        title={t('formationDetails.exportOfficialSheetExcel', 'FOR 99 (Excel)')}
      >
        <DynamicIcon
          icon={isDownloadingSheet === 'excel' ? Loader2 : FileSpreadsheet}
          className={isDownloadingSheet === 'excel' ? "fa-spin" : ""}
        />
        <span className="whitespace-nowrap">
          {isDownloadingSheet === 'excel'
            ? t('common.downloading', 'Descargando...')
            : t('formationDetails.exportOfficialSheetExcel', 'FOR 99 (Excel)')}
        </span>
      </button>

      <button
        type="button"
        disabled={Boolean(isDownloadingSheet)}
        className="da-btn-pdf col-span-3 sm:col-span-1 sm:w-auto px-4 py-2.5 rounded-2xl font-bold text-xs inline-flex items-center justify-center gap-2 shadow-xs hover:scale-105 active:scale-95 transition cursor-pointer disabled:opacity-60 disabled:cursor-not-allowed disabled:hover:scale-100 min-h-[40px]"
        onClick={() => downloadOfficialSheet('pdf')}
        title={t('formationDetails.exportOfficialSheetPdf', 'FOR 99 (PDF)')}
      >
        <DynamicIcon
          icon={isDownloadingSheet === 'pdf' ? Loader2 : FileText}
          className={isDownloadingSheet === 'pdf' ? "fa-spin" : ""}
        />
        <span className="whitespace-nowrap">
          {isDownloadingSheet === 'pdf'
            ? t('common.downloading', 'Descargando...')
            : t('formationDetails.exportOfficialSheetPdf', 'FOR 99 (PDF)')}
        </span>
      </button>
    </>
  );
}

function ActiveFormationActionButtons({
  id,
  formation,
  canCloseFormation,
  setPublishModalOpen,
  setCloseModalOpen,
  handleDeleteFormation,
  toast,
  t
}) {
  if (formation.isClosed) return null;

  return (
    <>
      {formation.status === 'DRAFT' && (
        <GlassButton
          type="button"
          variant="primary"
          className="col-span-3 sm:col-span-1 sm:w-auto px-4 py-2.5 rounded-2xl shadow-md min-h-[40px]"
          onClick={() => setPublishModalOpen(true)}
          icon={<Rocket size="1em" aria-hidden="true" />}
          title={t('formation.publishTitle', 'Publicar Formación')}
        >
          <span className="whitespace-nowrap">{t('formation.publishTitle', 'Publicar Formación')}</span>
        </GlassButton>
      )}

      {formation.status !== 'DRAFT' && (
        <button
          type="button"
          className={`col-span-3 sm:col-span-1 sm:w-auto px-4 py-2.5 rounded-2xl font-bold text-xs inline-flex items-center justify-center gap-2 transition hover:scale-105 active:scale-95 border-0 cursor-pointer min-h-[40px] ${
            canCloseFormation ? 'da-btn-primary shadow-md' : 'da-btn-secondary opacity-75 shadow-xs'
          }`}
          onClick={() => {
            if (canCloseFormation) {
              setCloseModalOpen(true);
            } else {
              toast.warning(t('formationDetails.cannotCloseAlert', 'Para finalizar la formación es obligatorio que todos los asistentes inscritos hayan completado el checkout y firmado.'));
            }
          }}
          title={t('formationDetails.closeAction', 'Finalizar Formación')}
        >
          <CheckCheck size="1em" aria-hidden="true" />
          <span className="whitespace-nowrap">{t('formationDetails.closeAction', 'Finalizar Formación')}</span>
        </button>
      )}

      <Link
        className="da-btn-secondary col-span-1 sm:w-auto px-2 sm:px-4 py-2.5 rounded-2xl font-bold text-xs inline-flex items-center justify-center gap-1.5 sm:gap-2 text-decoration-none shadow-xs hover:scale-105 active:scale-95 transition min-h-[40px]"
        to={`/formations/${id}`}
        title={t('formations.edit')}
      >
        <Pencil size="1em" aria-hidden="true" />
        <span className="whitespace-nowrap">{t('formations.edit', 'Editar')}</span>
      </Link>

      {formation.status !== 'CLOSED' && (
        <Link
          className="da-btn-blue col-span-1 sm:w-auto px-2 sm:px-4 py-2.5 rounded-2xl font-bold text-xs inline-flex items-center justify-center gap-1.5 sm:gap-2 text-decoration-none shadow-xs hover:scale-105 active:scale-95 transition min-h-[40px]"
          to={`/qr-generator?formationId=${id}`}
          title={t('formationDetails.qrButton')}
        >
          <QrCode size="1em" aria-hidden="true" />
          <span className="whitespace-nowrap">{t('formationDetails.qrButton', 'QR')}</span>
        </Link>
      )}

      <button
        type="button"
        className="da-btn-danger col-span-1 sm:w-auto px-2 sm:px-4 py-2.5 rounded-2xl font-bold text-xs inline-flex items-center justify-center gap-1.5 sm:gap-2 shadow-xs hover:scale-105 active:scale-95 transition border-0 cursor-pointer text-white min-h-[40px]"
        onClick={handleDeleteFormation}
        title={t('formations.delete')}
      >
        <Trash2 size="1em" aria-hidden="true" />
        <span className="whitespace-nowrap">{t('formations.delete', 'Eliminar')}</span>
      </button>
    </>
  );
}

export default function FormationDetailsHeader({
  id,
  formation,
  isDownloadingSheet,
  downloadOfficialSheet,
  canCloseFormation,
  setPublishModalOpen,
  setCloseModalOpen,
  handleDeleteFormation,
  toast,
  t
}) {
  return (
    <div className="da-card-header border-0 flex flex-col xl:flex-row justify-between items-start xl:items-center gap-4 pb-5 mb-6 border-b border-slate-200/60 dark:border-slate-700/60">
      <div className="flex items-start sm:items-center gap-3 w-full xl:w-auto">
        <Link
          to="/formations"
          className="p-2.5 rounded-2xl bg-white/50 dark:bg-slate-800/50 border border-white/70 dark:border-white/10 text-slate-600 dark:text-slate-300 hover:text-slate-900 dark:hover:text-white hover:bg-white dark:hover:bg-slate-700 hover:scale-105 active:scale-95 transition shadow-xs flex items-center justify-center shrink-0 text-decoration-none mt-1 sm:mt-0"
          title={t("common.back", "Volver")}
        >
          <ArrowLeft size="1em" aria-hidden="true" />
        </Link>

        <div className="flex flex-col items-start text-left min-w-0 flex-1">
          <div className="flex flex-wrap items-center gap-1.5 sm:gap-2 mb-1.5 max-w-full">
            <span className="text-[10px] sm:text-[11px] font-extrabold uppercase tracking-wider text-[#73841e] dark:text-[#d4e84a] bg-[#b3c34c]/20 px-2.5 sm:px-3 py-0.5 rounded-xl border border-[#b3c34c]/30 inline-flex items-center">
              {t('formationDetails.title', 'Detalles de la Formación')}
            </span>
            {formation.isClosed && (
              <span className="text-[10px] sm:text-[11px] font-extrabold uppercase tracking-wider text-emerald-700 dark:text-emerald-300 bg-emerald-500/20 px-2.5 sm:px-3 py-0.5 rounded-xl border border-emerald-500/30 inline-flex items-center gap-1.5">
                <Lock size="1em" className="text-xs" aria-hidden="true" />
                {t('formationDetails.closedBadge', 'Finalizada y Certificada')}
              </span>
            )}
          </div>
          <h2 className="mb-0 text-slate-800 dark:text-slate-100 font-bold text-xl sm:text-2xl break-words max-w-full leading-tight">
            {formation.name}
          </h2>
        </div>
      </div>

      <div className="grid grid-cols-3 sm:flex sm:flex-wrap xl:flex-nowrap items-stretch sm:items-center justify-start xl:justify-end gap-2 w-full xl:w-auto xl:shrink-0">
        {formation.isClosed && (
          <ClosedFormationExportButtons
            isDownloadingSheet={isDownloadingSheet}
            downloadOfficialSheet={downloadOfficialSheet}
            t={t}
          />
        )}

        <CalendarSyncDropdown
          formation={formation}
          buttonLabel={t('formationDetails.syncCalendar', 'Sincronizar Calendario')}
          className="col-span-3 sm:col-span-1 sm:w-auto h-[40px] min-h-[40px] px-3.5 !rounded-2xl"
        />

        <ActiveFormationActionButtons
          id={id}
          formation={formation}
          canCloseFormation={canCloseFormation}
          setPublishModalOpen={setPublishModalOpen}
          setCloseModalOpen={setCloseModalOpen}
          handleDeleteFormation={handleDeleteFormation}
          toast={toast}
          t={t}
        />
      </div>
    </div>
  );
}
