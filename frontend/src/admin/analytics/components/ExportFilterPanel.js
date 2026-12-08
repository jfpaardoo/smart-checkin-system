import React from 'react';
import { BookOpen, Building2, Calendar, Clock, Filter, GraduationCap, MapPin, PieChart, RotateCcw, UserCheck, UserCog } from 'lucide-react';
import GlassDropdown from '../../../components/GlassDropdown';
import { PREDEFINED_LOCATORS } from './exportModalConfig';

export default function ExportFilterPanel({
  activeFiltersCount,
  onResetFilters,
  userDropdownOptions,
  selectedUserId,
  onSelectUserId,
  formationDropdownOptions,
  selectedFormationId,
  onSelectFormationId,
  companies,
  companyId,
  setCompanyId,
  locator,
  setLocator,
  role,
  setRole,
  performance,
  setPerformance,
  attendanceStatus,
  setAttendanceStatus,
  isWorking,
  setIsWorking,
  startDate,
  setStartDate,
  endDate,
  setEndDate,
  t
}) {
  return (
    <div className="p-4 rounded-2xl bg-slate-50/80 dark:bg-slate-800/80 border border-slate-200/70 dark:border-slate-700/70">
      <div className="flex items-center justify-between mb-3">
        <span className="text-xs font-bold text-slate-600 dark:text-slate-300 uppercase tracking-wider flex items-center gap-1.5">
          <Filter size="1em" className="text-[#8a9b1c]" aria-hidden="true" />
          3. {t('analytics.filtersSection', 'Filtros y Segmentación')}
          {activeFiltersCount > 0 && (
            <span className="px-1.5 py-0.5 rounded-full text-[10px] bg-[#8a9b1c] text-white font-bold">
              {activeFiltersCount} {t('analytics.active', 'activos')}
            </span>
          )}
        </span>
        {activeFiltersCount > 0 && (
          <button
            type="button"
            onClick={onResetFilters}
            className="text-[11px] font-semibold text-rose-500 hover:text-rose-600 flex items-center gap-1 bg-transparent border-0 p-0 cursor-pointer"
          >
            <RotateCcw size="1em" className="text-[10px]" aria-hidden="true" />
            {t('analytics.clearFilters', 'Limpiar filtros')}
          </button>
        )}
      </div>

      <div className="flex flex-col gap-3">
        <div className="grid grid-cols-1 md:grid-cols-2 gap-2.5">
          <div>
            <span className="text-[11px] font-semibold text-slate-600 dark:text-slate-300 mb-1 flex items-center gap-1">
              <UserCheck size="1em" className="text-[#8a9b1c] text-[10px]" aria-hidden="true" />
              {t('analytics.filterUserSelect', 'Empleado / Usuario (con búsqueda)')}
            </span>
            <GlassDropdown
              options={userDropdownOptions}
              value={selectedUserId}
              onChange={(val) => onSelectUserId(String(val))}
              placeholder={t('analytics.allUsersOption', 'Todos los empleados / usuarios')}
              searchable={true}
              compact={true}
            />
          </div>

          <div>
            <span className="text-[11px] font-semibold text-slate-600 dark:text-slate-300 mb-1 flex items-center gap-1">
              <BookOpen size="1em" className="text-[#8a9b1c] text-[10px]" aria-hidden="true" />
              {t('analytics.filterFormationSelect', 'Formación / Convocatoria (con búsqueda)')}
            </span>
            <GlassDropdown
              options={formationDropdownOptions}
              value={selectedFormationId}
              onChange={(val) => onSelectFormationId(String(val))}
              placeholder={t('analytics.allFormationsOption', 'Todas las formaciones')}
              searchable={true}
              compact={true}
            />
          </div>
        </div>

        <div className="grid grid-cols-1 sm:grid-cols-2 md:grid-cols-3 lg:grid-cols-6 gap-2">
          <div>
            <span className="text-[10.5px] font-semibold text-slate-600 dark:text-slate-300 mb-1 flex items-center gap-1">
              <Building2 size="1em" className="text-[#8a9b1c] text-[9px]" aria-hidden="true" />
              <span className="truncate">{t('analytics.company', 'Empresa')}</span>
            </span>
            <GlassDropdown
              options={[
                { value: '', label: t('analytics.allCompanies', 'Todas las empresas') },
                ...companies.map(c => ({ value: String(c.id), label: c.name }))
              ]}
              value={companyId}
              onChange={setCompanyId}
              compact={true}
            />
          </div>

          <div>
            <span className="text-[10.5px] font-semibold text-slate-600 dark:text-slate-300 mb-1 flex items-center gap-1">
              <MapPin size="1em" className="text-[#8a9b1c] text-[9px]" aria-hidden="true" />
              <span className="truncate">{t('analytics.locator', 'Sede')}</span>
            </span>
            <GlassDropdown
              options={[
                { value: '', label: t('analytics.allLocators', 'Todas las sedes') },
                { value: 'NONE', label: t('analytics.noLocatorFilter', 'Sin sede') },
                ...PREDEFINED_LOCATORS.map(l => ({ value: l, label: `Sede ${l}` }))
              ]}
              value={locator}
              onChange={setLocator}
              compact={true}
            />
          </div>

          <div>
            <span className="text-[10.5px] font-semibold text-slate-600 dark:text-slate-300 mb-1 flex items-center gap-1">
              <UserCog size="1em" className="text-[#8a9b1c] text-[9px]" aria-hidden="true" />
              <span className="truncate">{t('analytics.role', 'Rol')}</span>
            </span>
            <GlassDropdown
              options={[
                { value: 'ALL', label: t('analytics.allRoles', 'Todos los roles') },
                { value: 'ADMIN', label: 'ADMIN' },
                { value: 'EMPLOYEE', label: 'EMPLOYEE' },
                { value: 'USER', label: 'USER' }
              ]}
              value={role}
              onChange={setRole}
              compact={true}
            />
          </div>

          <div>
            <span className="text-[10.5px] font-semibold text-slate-600 dark:text-slate-300 mb-1 flex items-center gap-1">
              <PieChart size="1em" className="text-[#8a9b1c] text-[9px]" aria-hidden="true" />
              <span className="truncate">{t('analytics.perfRate', 'Tasa')}</span>
            </span>
            <GlassDropdown
              options={[
                { value: 'ALL', label: t('analytics.allPerf', 'Todas las tasas') },
                { value: 'HIGH', label: t('analytics.highPerf', 'Alta (≥ 75%)') },
                { value: 'MEDIUM', label: t('analytics.medPerf', 'Media (50% - 74%)') },
                { value: 'LOW', label: t('analytics.lowPerf', 'Baja (< 50%)') }
              ]}
              value={performance}
              onChange={setPerformance}
              compact={true}
            />
          </div>

          <div>
            <span className="text-[10.5px] font-semibold text-slate-600 dark:text-slate-300 mb-1 flex items-center gap-1">
              <GraduationCap size="1em" className="text-[#8a9b1c] text-[9px]" aria-hidden="true" />
              <span className="truncate">{t('analytics.attendanceStatus', 'Asistencia')}</span>
            </span>
            <GlassDropdown
              options={[
                { value: 'ALL', label: t('analytics.allStatuses', 'Todos') },
                { value: 'ATTENDED', label: t('analytics.attended', 'Asistió') },
                { value: 'IN_PROGRESS', label: t('analytics.inProgress', 'En curso') },
                { value: 'MISSED', label: t('analytics.missed', 'No asistió') }
              ]}
              value={attendanceStatus}
              onChange={setAttendanceStatus}
              compact={true}
            />
          </div>

          <div>
            <span className="text-[10.5px] font-semibold text-slate-600 dark:text-slate-300 mb-1 flex items-center gap-1">
              <Clock size="1em" className="text-[#8a9b1c] text-[9px]" aria-hidden="true" />
              <span className="truncate">{t('analytics.workStatus', 'Estado')}</span>
            </span>
            <GlassDropdown
              options={[
                { value: 'ALL', label: t('analytics.allWorkStatus', 'Todos') },
                { value: 'WORKING', label: t('users.statusWorking', 'Trabajando') },
                { value: 'RESTING', label: t('users.statusResting', 'Descansando') }
              ]}
              value={isWorking}
              onChange={setIsWorking}
              compact={true}
            />
          </div>
        </div>

        <div className="flex flex-col sm:flex-row items-start sm:items-center gap-2 pt-2 border-t border-slate-200/60 dark:border-slate-700/60">
          <span className="text-[11px] font-semibold text-slate-600 dark:text-slate-300 flex items-center gap-1 m-0 whitespace-nowrap">
            <Calendar size="1em" className="text-[#8a9b1c] text-[10px]" aria-hidden="true" />
            {t('analytics.dateRange', 'Rango de fechas:')}
          </span>
          <div className="grid grid-cols-1 sm:grid-cols-2 gap-2 w-full flex-1 max-w-full">
            <div className="flex flex-col sm:flex-row sm:items-center gap-1">
              <span className="text-[10px] text-slate-400 font-semibold whitespace-nowrap">{t('analytics.startDate', 'Desde')}:</span>
              <input
                type="date"
                value={startDate}
                onChange={(e) => setStartDate(e.target.value)}
                className="w-full min-w-0 px-2.5 py-1 text-xs rounded-xl border border-slate-200 dark:border-slate-700 bg-white dark:bg-slate-700 text-slate-700 dark:text-slate-200 focus:outline-none focus:ring-2 focus:ring-[#b3c34c]/50"
                aria-label={t('analytics.startDate', 'Fecha Inicio')}
              />
            </div>
            <div className="flex flex-col sm:flex-row sm:items-center gap-1">
              <span className="text-[10px] text-slate-400 font-semibold whitespace-nowrap">{t('analytics.endDate', 'Hasta')}:</span>
              <input
                type="date"
                value={endDate}
                onChange={(e) => setEndDate(e.target.value)}
                className="w-full min-w-0 px-2.5 py-1 text-xs rounded-xl border border-slate-200 dark:border-slate-700 bg-white dark:bg-slate-700 text-slate-700 dark:text-slate-200 focus:outline-none focus:ring-2 focus:ring-[#b3c34c]/50"
                aria-label={t('analytics.endDate', 'Fecha Fin')}
              />
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
