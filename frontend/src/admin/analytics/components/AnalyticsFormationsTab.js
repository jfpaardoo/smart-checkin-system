import React, { useState, useMemo, useEffect } from 'react';
import { GraduationCap } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import GlassSearchBar from '../../../components/GlassSearchBar';
import GlassDropdown from '../../../components/GlassDropdown';
import GlassPagination from '../../../components/GlassPagination';
import SortableHeader from '../../../components/SortableHeader';
import MobileSortBar from '../../../components/MobileSortBar';


const getProgressColor = (percentage) => {
  if (percentage >= 80) return 'bg-emerald-500';
  if (percentage >= 50) return 'bg-amber-500';
  return 'bg-rose-500';
};

const matchesFormationDate = (formationDate, dateFilter) => {
  if (!dateFilter || dateFilter === 'ALL') return true;
  if (!formationDate) return false;

  const fDate = new Date(formationDate);
  const now = new Date();
  const startOfToday = new Date(now.getFullYear(), now.getMonth(), now.getDate());
  const endOfToday = new Date(now.getFullYear(), now.getMonth(), now.getDate(), 23, 59, 59, 999);

  if (dateFilter === 'UPCOMING') return fDate > endOfToday;
  if (dateFilter === 'TODAY') return fDate >= startOfToday && fDate <= endOfToday;
  if (dateFilter === 'PAST') return fDate < startOfToday;
  return true;
};

const matchesFormationPerf = (percentage, perfFilter) => {
  if (!perfFilter || perfFilter === 'ALL') return true;
  if (perfFilter === 'HIGH') return percentage >= 80;
  if (perfFilter === 'MEDIUM') return percentage >= 50 && percentage < 80;
  if (perfFilter === 'LOW') return percentage < 50;
  return true;
};

const FormationTableRow = ({ formation, t }) => {
  const { formationName, formationDate, totalExpected, totalAttended, attendancePercentage } = formation;
  const formattedDate = formationDate ? new Date(formationDate).toLocaleDateString() : '-';
  const progressColor = getProgressColor(attendancePercentage);

  return (
    <tr key={formation.formationId} className="hover:bg-white/50 dark:hover:bg-slate-700/50 transition duration-150">
      <td className="py-4 px-5">
        <div className="flex items-center gap-3">
          <div className="p-2.5 rounded-2xl bg-[#b3c34c]/20 text-[#73841e] dark:text-[#d4e84a] shadow-xs flex-shrink-0">
            <GraduationCap size={15}  aria-hidden="true"/>
          </div>
          <span className="font-bold text-slate-800 dark:text-slate-100 tracking-tight">
            {formationName}
          </span>
        </div>
      </td>
      <td className="py-4 px-5 text-slate-600 dark:text-slate-300 font-medium text-xs sm:text-sm">
        {formattedDate}
      </td>
      <td className="py-4 px-5 text-center font-semibold text-slate-700 dark:text-slate-200">
        {totalExpected}
      </td>
      <td className="py-4 px-5 text-center font-semibold text-slate-700 dark:text-slate-200">
        {totalAttended}
      </td>
      <td className="py-4 px-5">
        <div className="flex items-center gap-3">
          <div className="w-full bg-slate-200/60 dark:bg-slate-700/60 rounded-full h-2.5 backdrop-blur-sm overflow-hidden">
            <div
              className={`h-2.5 rounded-full ${progressColor} transition-[width] duration-500 ease-in-out`}
              style={{ width: `${Math.min(100, Math.max(0, attendancePercentage))}%` }}
            ></div>
          </div>
          <span className="text-xs font-bold text-slate-700 dark:text-slate-200 min-w-[3rem]">
            {attendancePercentage}%
          </span>
        </div>
      </td>
    </tr>
  );
};

const DEFAULT_ARRAY = [];

export default function AnalyticsFormationsTab({ formations = DEFAULT_ARRAY }) {
  const { t } = useTranslation();
  const [searchQuery, setSearchQuery] = useState('');
  const [dateFilter, setDateFilter] = useState('ALL');
  const [perfFilter, setPerfFilter] = useState('ALL');

  // Paginación y Ordenación
  const [currentPage, setCurrentPage] = useState(1);
  const [pageSize, setPageSize] = useState(10);
  const [sortConfig, setSortConfig] = useState({ key: 'formationDate', direction: 'desc' });

  const handleSort = (key) => {
    setSortConfig((prev) => ({
      key,
      direction: prev.key === key && prev.direction === 'asc' ? 'desc' : 'asc'
    }));
  };

  const sortOptions = [
    { key: 'formationName', label: t('analytics.formationName', 'Nombre') },
    { key: 'formationDate', label: t('analytics.formationDate', 'Fecha') },
    { key: 'totalExpected', label: t('analytics.totalExpected', 'Esperados') },
    { key: 'totalAttended', label: t('analytics.totalAttended', 'Asistentes') },
    { key: 'attendancePercentage', label: t('analytics.attendanceRate', 'Tasa de Asistencia') }
  ];

  const filteredFormations = useMemo(() => {
    return formations.filter((f) => {
      // 1. Search
      if (searchQuery.trim()) {
        const q = searchQuery.toLowerCase().trim();
        const match = f.formationName?.toLowerCase()?.includes(q);
        if (!match) return false;
      }

      // 2. Date filter
      if (!matchesFormationDate(f.formationDate, dateFilter)) {
        return false;
      }

      // 3. Perf filter
      if (!matchesFormationPerf(f.attendancePercentage || 0, perfFilter)) {
        return false;
      }

      return true;
    });
  }, [formations, searchQuery, dateFilter, perfFilter]);

  const sortedFormations = useMemo(() => {
    if (!sortConfig.key) return filteredFormations;
    const { key, direction } = sortConfig;
    const modifier = direction === 'asc' ? 1 : -1;

    return [...filteredFormations].sort((a, b) => {
      if (key === 'formationName') {
        const nameA = a.formationName || '';
        const nameB = b.formationName || '';
        return nameA.localeCompare(nameB, 'es', { sensitivity: 'base' }) * modifier;
      }
      if (key === 'formationDate') {
        const timeA = a.formationDate ? new Date(a.formationDate).getTime() : 0;
        const timeB = b.formationDate ? new Date(b.formationDate).getTime() : 0;
        return (timeA - timeB) * modifier;
      }
      if (key === 'totalExpected') {
        const valA = Number(a.totalExpected) || 0;
        const valB = Number(b.totalExpected) || 0;
        return (valA - valB) * modifier;
      }
      if (key === 'totalAttended') {
        const valA = Number(a.totalAttended) || 0;
        const valB = Number(b.totalAttended) || 0;
        return (valA - valB) * modifier;
      }
      if (key === 'attendancePercentage') {
        const rateA = Number(a.attendancePercentage) || 0;
        const rateB = Number(b.attendancePercentage) || 0;
        return (rateA - rateB) * modifier;
      }
      return 0;
    });
  }, [filteredFormations, sortConfig]);

  useEffect(() => {
    setCurrentPage(1);
  }, [searchQuery, dateFilter, perfFilter, pageSize, sortConfig]);

  const paginatedFormations = useMemo(() => {
    const start = (currentPage - 1) * pageSize;
    return sortedFormations.slice(start, start + pageSize);
  }, [sortedFormations, currentPage, pageSize]);

  return (
    <div className="w-full mt-4">
      {/* Barra de Filtros y Búsqueda Liquid Glass */}
      <div className="p-4 rounded-[28px] bg-white/30 dark:bg-slate-800/30 backdrop-blur-md border border-white/50 dark:border-white/10 shadow-xs mb-4 grid grid-cols-1 md:grid-cols-12 gap-3 items-center relative z-40">
        <div className="md:col-span-6">
          <GlassSearchBar 
            placeholder={t('formations.searchPlaceholderShort', 'Buscar formación por nombre o título...')}
            onSearch={(q) => setSearchQuery(q)}
          />
        </div>

        <div className="md:col-span-3">
          <GlassDropdown
            options={[
              { value: 'ALL', label: t('formations.filterAll', 'Todas las fechas') },
              { value: 'UPCOMING', label: t('formations.filterUpcoming', 'Próximas formaciones') },
              { value: 'TODAY', label: t('formations.filterToday', 'Formaciones de hoy') },
              { value: 'PAST', label: t('formations.filterPast', 'Formaciones pasadas') }
            ]}
            value={dateFilter}
            onChange={(val) => setDateFilter(val)}
            placeholder={t('formations.filterDate', 'Filtrar por fecha')}
            dropup={false}
            className="w-full"
          />
        </div>

        <div className="md:col-span-3">
          <GlassDropdown
            options={[
              { value: 'ALL', label: t('analytics.allPerf', 'Tasa de Asistencia (Todas)') },
              { value: 'HIGH', label: t('analytics.highPerf', 'Alta (≥ 80%)') },
              { value: 'MEDIUM', label: t('analytics.medPerf', 'Media (50% - 79%)') },
              { value: 'LOW', label: t('analytics.lowPerf', 'Baja (< 50%)') }
            ]}
            value={perfFilter}
            onChange={(val) => setPerfFilter(val)}
            placeholder={t('analytics.filterPerf', 'Asistencia')}
            dropup={false}
            className="w-full"
          />
        </div>
      </div>

      {filteredFormations.length === 0 ? (
        <div className="text-center p-8 text-slate-500 bg-white/40 dark:bg-slate-800/40 rounded-3xl border border-white/40 dark:border-white/10 mt-4">
          <p className="mb-0 text-sm font-semibold">{t('analytics.noFormations', 'No hay datos de formaciones que coincidan con los filtros.')}</p>
        </div>
      ) : (
        <>
          {/* 1. VISTA ESCRITORIO */}
          <div className="hidden lg:block overflow-x-auto rounded-3xl border border-white/60 dark:border-white/10 bg-white/40 dark:bg-slate-800/40 backdrop-blur-xl shadow-[0_8px_32px_0_rgba(31,38,135,0.06)] relative z-10">
            <table aria-label="formations analytics" className="w-full text-left border-collapse align-middle">
              <thead>
                <tr className="border-b border-white/40 dark:border-white/10 bg-white/50 dark:bg-slate-800/60 text-slate-700 dark:text-slate-200 text-xs font-bold uppercase tracking-wider">
                  <SortableHeader
                    label={t('analytics.formationName', 'Nombre')}
                    sortKey="formationName"
                    currentSort={sortConfig}
                    onSort={handleSort}
                    width="32%"
                  />
                  <SortableHeader
                    label={t('analytics.formationDate', 'Fecha')}
                    sortKey="formationDate"
                    currentSort={sortConfig}
                    onSort={handleSort}
                    width="18%"
                  />
                  <SortableHeader
                    label={t('analytics.totalExpected', 'Esperados')}
                    sortKey="totalExpected"
                    currentSort={sortConfig}
                    onSort={handleSort}
                    align="center"
                    width="15%"
                  />
                  <SortableHeader
                    label={t('analytics.totalAttended', 'Asistentes')}
                    sortKey="totalAttended"
                    currentSort={sortConfig}
                    onSort={handleSort}
                    align="center"
                    width="15%"
                  />
                  <SortableHeader
                    label={t('analytics.attendanceRate', 'Tasa de Asistencia')}
                    sortKey="attendancePercentage"
                    currentSort={sortConfig}
                    onSort={handleSort}
                    width="20%"
                  />
                </tr>
              </thead>
              <tbody className="divide-y divide-white/40 dark:divide-white/10 text-sm text-slate-800 dark:text-slate-100">
                {paginatedFormations.map((f) => (
                  <FormationTableRow key={f.formationId} formation={f} t={t} />
                ))}
              </tbody>
            </table>
          </div>

          {/* 2. VISTA MÓVIL / TABLET */}
          <div className="lg:hidden flex flex-col gap-3 mt-2">
            {sortedFormations.length > 0 && (
              <MobileSortBar
                options={sortOptions}
                currentSort={sortConfig}
                onSort={handleSort}
              />
            )}
            {paginatedFormations.map((f) => {
              const { formationName, formationDate, totalExpected, totalAttended, attendancePercentage } = f;
              const formattedDate = formationDate ? new Date(formationDate).toLocaleDateString() : '-';
              const progressColor = getProgressColor(attendancePercentage);

              return (
                <div key={f.formationId} className="bg-white/70 dark:bg-slate-800/70 backdrop-blur-md shadow-sm rounded-[24px] p-5 border border-white/50 dark:border-white/10 flex flex-col gap-3">
                  <div>
                    <h3 className="font-bold text-slate-800 dark:text-slate-100 m-0 text-base">{formationName}</h3>
                    <p className="text-xs text-slate-500 dark:text-slate-400 m-0 mt-0.5">{formattedDate}</p>
                  </div>
                  
                  <div className="flex items-center justify-between border-t border-slate-200/50 dark:border-slate-700/50 pt-2.5 text-xs">
                    <span className="font-semibold text-slate-500 dark:text-slate-400">{t('analytics.totalExpected', 'Empleados Esperados')}:</span>
                    <span className="font-bold text-slate-800 dark:text-slate-100">{totalExpected}</span>
                  </div>
                  
                  <div className="flex items-center justify-between border-t border-slate-200/50 dark:border-slate-700/50 pt-2.5 text-xs">
                    <span className="font-semibold text-slate-500 dark:text-slate-400">{t('analytics.totalAttended', 'Asistentes')}:</span>
                    <span className="font-bold text-slate-800 dark:text-slate-100">{totalAttended}</span>
                  </div>

                  <div className="flex flex-col gap-1 border-t border-slate-200/50 dark:border-slate-700/50 pt-2.5">
                    <div className="flex justify-between items-center mb-1 text-xs">
                      <span className="font-semibold text-slate-500 dark:text-slate-400">{t('analytics.attendanceRate', 'Tasa de Asistencia')}</span>
                      <span className="font-bold text-slate-800 dark:text-slate-100">{attendancePercentage}%</span>
                    </div>
                    <div className="w-full bg-slate-200/60 dark:bg-slate-700/60 rounded-full h-2.5 backdrop-blur-sm overflow-hidden">
                      <div className={`h-2.5 rounded-full ${progressColor} transition-[width] duration-500 ease-in-out`} style={{ width: `${attendancePercentage}%` }}></div>
                    </div>
                  </div>
                </div>
              );
            })}
          </div>

          {/* Paginación Liquid Glass */}
          <div className="relative z-10 mt-3">
            <GlassPagination
              currentPage={currentPage}
              totalItems={filteredFormations.length}
              pageSize={pageSize}
              onPageChange={(p) => setCurrentPage(p)}
              onPageSizeChange={(s) => setPageSize(s)}
              pageSizeOptions={[5, 10, 20, 50]}
            />
          </div>
        </>
      )}
    </div>
  );
}
