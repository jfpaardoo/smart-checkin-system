import React from 'react';
import { ChevronDown, ChevronUp, Download, FileText, Loader2, Share2 } from 'lucide-react';
import dayjs from 'dayjs';
import DynamicIcon from '../../../components/DynamicIcon';
import SecureImage from '../../../components/SecureImage';
import { getCleanFileInfo } from '../../../util/fileUtils';

export default function FormationInfoCard({
  formation,
  renderStatusBadge,
  docsOpen,
  setDocsOpen,
  docActionKey,
  openDocumentModal,
  handleQuickDocAction,
  t
}) {
  return (
    <div className="p-6 rounded-3xl bg-white/40 dark:bg-slate-800/40 backdrop-blur-xl border border-white/60 dark:border-white/10 shadow-[0_8px_32px_0_rgba(31,38,135,0.06)] mb-6 text-left">
      <div className="grid grid-cols-1 sm:grid-cols-2 md:grid-cols-4 gap-4 mb-4">
        <div>
          <h4 className="text-xs font-bold text-slate-500 dark:text-slate-400 uppercase tracking-wider mb-1">{t('formationDetails.dateTime')}</h4>
          <p className="text-sm font-semibold text-slate-800 dark:text-slate-100 mb-0">{dayjs(formation.formationDate).format('YYYY-MM-DD HH:mm')}</p>
        </div>
        <div>
          <h4 className="text-xs font-bold text-slate-500 dark:text-slate-400 uppercase tracking-wider mb-1">{t('formationDetails.locationLabel', 'Lugar')}</h4>
          <p className="text-sm font-semibold text-slate-800 dark:text-slate-100 mb-0">{formation.location || 'BA VILLAFRANCA'}</p>
        </div>
        <div>
          <h4 className="text-xs font-bold text-slate-500 dark:text-slate-400 uppercase tracking-wider mb-1">{t('formationDetails.trainerLabel', 'Formador')}</h4>
          <p className="text-sm font-semibold text-slate-800 dark:text-slate-100 mb-0">{formation.trainer || 'VICTOR PARDO'}</p>
        </div>
        <div>
          <h4 className="text-xs font-bold text-slate-500 dark:text-slate-400 uppercase tracking-wider mb-1">{t('formationDetails.statusLabel', 'Estado')}</h4>
          <div className="pt-0.5">{renderStatusBadge()}</div>
        </div>
      </div>

      <h4 className="text-xs font-bold text-slate-500 dark:text-slate-400 uppercase tracking-wider mb-1">{t('formationDetails.description')}</h4>
      <p className="text-sm font-semibold text-slate-800 dark:text-slate-100 mb-4">{formation.description || t('formationDetails.noDescription', 'Sin descripción')}</p>

      {formation.observations && (
        <div className="mt-4 pt-4 border-t border-white/40 dark:border-white/10">
          <h4 className="text-xs font-bold text-slate-500 dark:text-slate-400 uppercase tracking-wider mb-1">{t('formationDetails.observationsLabel', 'Observaciones / Registro de Incidencias')}</h4>
          <p className="text-sm font-semibold text-slate-800 dark:text-slate-100 bg-white/50 dark:bg-slate-800/50 p-3 rounded-2xl border border-slate-200 dark:border-slate-700 mb-0">
            {formation.observations}
          </p>
        </div>
      )}

      {formation.trainerSignature && (
        <div className="mt-4 pt-4 border-t border-white/40 dark:border-white/10">
          <h4 className="text-xs font-bold text-slate-500 dark:text-slate-400 uppercase tracking-wider mb-2">
            {t('formationDetails.trainerSignatureLabel', 'Firma del Formador')} ({formation.trainer || 'VICTOR PARDO'})
          </h4>
          <div className="max-w-[260px] bg-white rounded-2xl border border-dashed border-slate-300 p-2 shadow-inner">
            <SecureImage
              src={formation.trainerSignature.startsWith('data:image') ? formation.trainerSignature : `/api/v1/signatures/${formation.trainerSignature}`}
              alt="Firma del Formador"
              className="w-full h-[90px] object-contain block mx-auto"
            />
          </div>
        </div>
      )}

      {formation.documentUrls && formation.documentUrls.length > 0 && (
        <div className="formation-document-section mt-4 pt-4 border-t border-white/40 dark:border-white/10">
          <button
            type="button"
            className="flex justify-between items-center w-full border-0 bg-transparent p-0 m-0 text-left cursor-pointer"
            onClick={() => setDocsOpen(!docsOpen)}
          >
            <span className="text-sm text-[#73841e] dark:text-[#d4e84a] flex items-center gap-2 font-bold uppercase tracking-wider">
              <FileText size="1em" aria-hidden="true" />
              {t('formationDetails.documentation', 'Documentación Adjunta')} ({formation.documentUrls.length})
            </span>
            <span className="p-0 text-[#73841e] dark:text-[#d4e84a]">
              <DynamicIcon icon={docsOpen ? ChevronUp : ChevronDown} />
            </span>
          </button>

          {docsOpen && (
            <div className="mt-3 flex flex-wrap gap-2.5">
              {formation.documentUrls.map((item) => {
                const fileMeta = getCleanFileInfo(item);
                const isDownloadingThis = docActionKey === `download:${fileMeta.itemId}`;
                const isSharingThis = docActionKey === `share:${fileMeta.itemId}`;

                return (
                  <div
                    key={item}
                    className="px-3 py-2 rounded-xl bg-white/60 dark:bg-slate-700/60 border border-white/80 dark:border-white/10 shadow-xs inline-flex items-center gap-2 max-w-full"
                  >
                    <button
                      type="button"
                      className="bg-transparent border-0 p-0 m-0 text-slate-700 dark:text-slate-200 hover:text-slate-900 dark:hover:text-white inline-flex items-center gap-2 text-xs font-bold cursor-pointer min-w-0"
                      onClick={(e) => openDocumentModal(e, fileMeta)}
                      title={`${t('common.preview', 'Previsualizar')} ${fileMeta.name}`}
                    >
                      <DynamicIcon icon={fileMeta.icon} style={{ color: fileMeta.color }} />
                      <span className="truncate max-w-[180px] sm:max-w-[220px]">{fileMeta.name}</span>
                    </button>

                    {fileMeta.itemId && (
                      <div className="inline-flex items-center gap-1 pl-1.5 border-l border-slate-300/60 dark:border-slate-600/60 shrink-0">
                        <button
                          type="button"
                          disabled={Boolean(docActionKey)}
                          onClick={(e) => handleQuickDocAction(e, fileMeta, 'download')}
                          className="p-1.5 rounded-lg bg-sky-500/10 hover:bg-sky-500/20 text-sky-700 dark:text-sky-300 border-0 cursor-pointer inline-flex items-center justify-center disabled:opacity-50"
                          title={t('common.download', 'Descargar')}
                          aria-label={`${t('common.download', 'Descargar')} ${fileMeta.name}`}
                        >
                          <DynamicIcon icon={isDownloadingThis ? Loader2 : Download} spin={isDownloadingThis} size="xs" />
                        </button>
                        <button
                          type="button"
                          disabled={Boolean(docActionKey)}
                          onClick={(e) => handleQuickDocAction(e, fileMeta, 'share')}
                          className="p-1.5 rounded-lg bg-emerald-500/10 hover:bg-emerald-500/20 text-emerald-700 dark:text-emerald-300 border-0 cursor-pointer inline-flex items-center justify-center disabled:opacity-50"
                          title={t('common.share', 'Compartir')}
                          aria-label={`${t('common.share', 'Compartir')} ${fileMeta.name}`}
                        >
                          <DynamicIcon icon={isSharingThis ? Loader2 : Share2} spin={isSharingThis} size="xs" />
                        </button>
                      </div>
                    )}
                  </div>
                );
              })}
            </div>
          )}
        </div>
      )}
    </div>
  );
}
