import React, { useState, useEffect, useMemo } from 'react';
import { Download, Loader2, X } from 'lucide-react';
import DynamicIcon from '../../../components/DynamicIcon';
import { useTranslation } from 'react-i18next';
import { useToast } from '../../../components/ToastProvider';
import downloadExportFile from '../../../util/downloadExportFile';
import GlassModal from '../../../components/GlassModal';
import ExportFilterPanel from './ExportFilterPanel';
import api from '../../../services/api';
import {
  REPORT_TYPE_CONFIG,
  FORMAT_CONFIG,
  buildQueryParams,
  resolveExportTarget,
  formatUserDisplay,
  formatUserKeywords,
  formatFormationOption,
  countActiveFilters
} from './exportModalConfig';

const EMPTY_LIST = [];
const EMPTY_FILTERS = {};

export default function AdvancedExportModal({
  isOpen,
  toggle,
  companies = EMPTY_LIST,
  users = EMPTY_LIST,
  formations = EMPTY_LIST,
  initialFilters = EMPTY_FILTERS
}) {
  const { t } = useTranslation();
  const toast = useToast();

  const [reportType, setReportType] = useState('USER_FORMATIONS');
  const [exportFormat, setExportFormat] = useState('excel');
  const [isExporting, setIsExporting] = useState(false);

  // Lists for searchable dropdowns (only fetched when not passed via props)
  const [fetchedUsers, setFetchedUsers] = useState(EMPTY_LIST);
  const [fetchedFormations, setFetchedFormations] = useState(EMPTY_LIST);
  const availableUsers = users && users.length > 0 ? users : fetchedUsers;
  const availableFormations = formations && formations.length > 0 ? formations : fetchedFormations;

  // Dynamic Filters State
  const [selectedUserId, setSelectedUserId] = useState('');
  const [selectedFormationId, setSelectedFormationId] = useState('');
  const [companyId, setCompanyId] = useState('');
  const [locator, setLocator] = useState('');
  const [role, setRole] = useState('ALL');
  const [performance, setPerformance] = useState('ALL');
  const [isWorking, setIsWorking] = useState('ALL');
  const [startDate, setStartDate] = useState('');
  const [endDate, setEndDate] = useState('');
  const [attendanceStatus, setAttendanceStatus] = useState('ALL');

  // Load users and formations if not provided via props
  useEffect(() => {
    if (!isOpen) return;

    if (!users || users.length === 0) {
      api.get('/analytics/users')
        .then(res => {
          if (Array.isArray(res.data)) setFetchedUsers(res.data);
        })
        .catch(() => { });
    }

    if (!formations || formations.length === 0) {
      api.get('/formations')
        .then(res => {
          if (Array.isArray(res.data)) setFetchedFormations(res.data);
        })
        .catch(() => { });
    }
  }, [isOpen, users, formations]);

  // Pre-fill filters when modal opens or initialFilters change
  useEffect(() => {
    if (!isOpen) return;
    setSelectedUserId(initialFilters.userId || '');
    setSelectedFormationId(initialFilters.formationId || '');
    setCompanyId(initialFilters.companyId || '');
    setLocator(initialFilters.locator || '');
    setRole(initialFilters.role || 'ALL');
    setPerformance(initialFilters.performance || 'ALL');
    setIsWorking(initialFilters.isWorking || 'ALL');
    setStartDate(initialFilters.startDate || '');
    setEndDate(initialFilters.endDate || '');
    if (initialFilters.reportType) setReportType(initialFilters.reportType);
  }, [isOpen, initialFilters]);

  const handleResetFilters = () => {
    setSelectedUserId('');
    setSelectedFormationId('');
    setCompanyId('');
    setLocator('');
    setRole('ALL');
    setPerformance('ALL');
    setIsWorking('ALL');
    setStartDate('');
    setEndDate('');
    setAttendanceStatus('ALL');
  };

  const currentFilters = useMemo(() => ({
    userId: selectedUserId,
    formationId: selectedFormationId,
    companyId,
    locator,
    role,
    performance,
    isWorking,
    startDate,
    endDate,
    attendanceStatus
  }), [selectedUserId, selectedFormationId, companyId, locator, role, performance, isWorking, startDate, endDate, attendanceStatus]);

  const activeFiltersCount = useMemo(() => countActiveFilters(currentFilters), [currentFilters]);

  const userDropdownOptions = useMemo(() => [
    { value: '', label: t('analytics.allUsersOption', 'Todos los empleados / usuarios'), searchKeywords: '' },
    ...availableUsers.map(u => ({
      value: String(u.id || u.userId),
      label: formatUserDisplay(u),
      searchKeywords: formatUserKeywords(u)
    }))
  ], [availableUsers, t]);

  const formationDropdownOptions = useMemo(() => [
    { value: '', label: t('analytics.allFormationsOption', 'Todas las formaciones') },
    ...availableFormations.map(f => ({
      value: String(f.id || f.formationId),
      label: formatFormationOption(f)
    }))
  ], [availableFormations, t]);

  const handleGenerateExport = async () => {
    if (isExporting) return;
    setIsExporting(true);

    try {
      const qs = buildQueryParams(currentFilters);
      const { endpoint, filename } = resolveExportTarget(reportType, exportFormat, qs);

      await downloadExportFile(endpoint, filename, toast, t);
      toggle();
    } finally {
      setIsExporting(false);
    }
  };

  const modalTitle = (
    <div className="flex items-center gap-3">
      <div className="p-2.5 rounded-2xl bg-[#b3c34c]/25 text-[#73841e] text-lg flex items-center justify-center shadow-xs">
        <Download size="1em"   aria-hidden="true"/>
      </div>
      <div>
        <h5 className="font-bold text-slate-800 dark:text-slate-100 m-0 text-base sm:text-lg">
          {t('analytics.advancedExportTitle', 'Generador Avanzado de Informes y Exportaciones')}
        </h5>
        <p className="text-xs text-slate-500 dark:text-slate-400 m-0">
          {t('analytics.advancedExportSub', 'Descarga datos detallados de asistencia, horas dedicadas y rendimiento con filtros dinámicos')}
        </p>
      </div>
    </div>
  );

  return (
    <GlassModal
      isOpen={isOpen}
      toggle={toggle}
      title={modalTitle}
      maxWidth="1100px"
      size="xl"
      footer={
        <div className="flex flex-col sm:flex-row items-center justify-between gap-3 w-full">
          <div className="text-xs text-slate-500 dark:text-slate-400 text-center sm:text-left">
            <span className="font-bold text-slate-700 dark:text-slate-200">{activeFiltersCount}</span> {t('analytics.filtersActive', 'filtros aplicados')}
          </div>

          <div className="flex flex-col sm:flex-row items-center gap-2.5 w-full sm:w-auto justify-end">
            <button
              type="button"
              disabled={isExporting}
              onClick={toggle}
              className="w-full sm:w-auto px-5 py-2.5 text-xs font-bold rounded-xl text-slate-700 dark:text-slate-200 bg-slate-200 hover:bg-slate-300 dark:bg-slate-700 dark:hover:bg-slate-600 border border-slate-300 dark:border-slate-600 active:scale-95 transition flex items-center justify-center gap-1.5 cursor-pointer shadow-xs"
            >
              <X size="1em"  className="text-slate-500 dark:text-slate-400"  aria-hidden="true"/>
              <span>{t('common.cancel', 'Cancelar')}</span>
            </button>

            <button
              type="button"
              disabled={isExporting}
              onClick={handleGenerateExport}
              className="w-full sm:w-auto px-5 py-2.5 text-xs font-bold rounded-xl text-white bg-[#7a8a18] hover:bg-[#687614] border-0 shadow-md active:scale-95 transition flex items-center justify-center gap-2 cursor-pointer"
            >
              <DynamicIcon icon={isExporting ? Loader2 : Download} spin={isExporting} />
              <span>
                {isExporting ? t('common.generating', 'Generando...') : t('analytics.downloadReport', 'Generar y Descargar')}
              </span>
            </button>
          </div>
        </div>
      }
    >
      <div className="flex flex-col gap-4">
        {/* 1. SELECCIÓN DEL TIPO DE REPORTE */}
        <div>
          <span className="block text-xs font-bold text-slate-500 dark:text-slate-400 uppercase tracking-wider mb-2">
            1. {t('analytics.selectReportType', 'Selecciona el Tipo de Informe')}
          </span>
          <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-2.5">
            {REPORT_TYPE_CONFIG.map(item => {
              const isSelected = reportType === item.type;
              return (
                <button
                  key={item.type}
                  type="button"
                  onClick={() => setReportType(item.type)}
                  className={`p-3 rounded-2xl border cursor-pointer transition duration-200 flex items-start gap-2.5 text-left w-full ${isSelected
                    ? 'border-[#8a9b1c] bg-[#b3c34c]/15 ring-2 ring-[#b3c34c]/40 shadow-xs dark:bg-[#b3c34c]/25'
                    : 'border-slate-200/80 dark:border-slate-700/80 bg-white/70 dark:bg-slate-800/70 hover:bg-slate-50 dark:hover:bg-slate-700/50'
                    }`}
                >
                  <div className={`p-2 rounded-xl text-base flex-shrink-0 ${isSelected ? 'bg-[#8a9b1c] text-white' : 'bg-slate-100 dark:bg-slate-700 text-slate-600 dark:text-slate-300'}`}>
                    <DynamicIcon icon={item.icon} />
                  </div>
                  <div className="flex-1 min-w-0">
                    <div className="flex items-center gap-1.5 flex-wrap">
                      <span className="font-bold text-xs text-slate-800 dark:text-slate-100 leading-tight">
                        {t(item.titleKey, item.defaultTitle)}
                      </span>
                      {item.badgeKey && (
                        <span className="px-1.5 py-0.2 rounded-md text-[9px] font-bold bg-[#8a9b1c] text-white flex-shrink-0">
                          {t(item.badgeKey, item.defaultBadge)}
                        </span>
                      )}
                    </div>
                    <p className="text-[10.5px] text-slate-500 dark:text-slate-400 m-0 mt-1 leading-tight line-clamp-2">
                      {t(item.descKey, item.defaultDesc)}
                    </p>
                  </div>
                </button>
              );
            })}
          </div>
        </div>

        {/* 2. SELECCIÓN DEL FORMATO */}
        <div>
          <span className="block text-xs font-bold text-slate-500 dark:text-slate-400 uppercase tracking-wider mb-2">
            2. {t('analytics.selectFormat', 'Formato de Exportación')}
          </span>
          <div className="grid grid-cols-3 gap-2.5">
            {FORMAT_CONFIG.map(fmt => {
              const isSelected = exportFormat === fmt.id;
              return (
                <button
                  key={fmt.id}
                  type="button"
                  onClick={() => setExportFormat(fmt.id)}
                  className={`p-2.5 rounded-2xl border text-center transition duration-200 flex flex-col items-center justify-center gap-1 cursor-pointer ${isSelected
                    ? fmt.activeClass
                    : 'border-slate-200/80 dark:border-slate-700/80 bg-white/70 dark:bg-slate-800/70 text-slate-700 dark:text-slate-200 hover:bg-slate-50 dark:hover:bg-slate-700/50'
                    }`}
                >
                  <DynamicIcon icon={fmt.icon} className={`text-lg ${fmt.iconColor}`} />
                  <span className="font-bold text-xs">{fmt.label}</span>
                  <span className="text-[10px] text-slate-500 dark:text-slate-400 leading-none">{fmt.sublabel}</span>
                </button>
              );
            })}
          </div>
        </div>

        <ExportFilterPanel
          activeFiltersCount={activeFiltersCount}
          onResetFilters={handleResetFilters}
          userDropdownOptions={userDropdownOptions}
          selectedUserId={selectedUserId}
          onSelectUserId={setSelectedUserId}
          formationDropdownOptions={formationDropdownOptions}
          selectedFormationId={selectedFormationId}
          onSelectFormationId={setSelectedFormationId}
          companies={companies}
          companyId={companyId}
          setCompanyId={setCompanyId}
          locator={locator}
          setLocator={setLocator}
          role={role}
          setRole={setRole}
          performance={performance}
          setPerformance={setPerformance}
          attendanceStatus={attendanceStatus}
          setAttendanceStatus={setAttendanceStatus}
          isWorking={isWorking}
          setIsWorking={setIsWorking}
          startDate={startDate}
          setStartDate={setStartDate}
          endDate={endDate}
          setEndDate={setEndDate}
          t={t}
        />
      </div>
    </GlassModal>
  );
}
