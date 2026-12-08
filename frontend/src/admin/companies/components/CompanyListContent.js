import React from "react";
import { Building2, MapPin, Plus, SquarePen, Trash2 } from 'lucide-react';
import { Link } from "react-router-dom";
import GlassPagination from "../../../components/GlassPagination";
import { TableGhostLoader } from "../../../components/GhostLoader";
import SortableHeader from "../../../components/SortableHeader";
import MobileSortBar from "../../../components/MobileSortBar";

function CompanyEmptyState({ compact = false, t }) {
  return (
    <div className={`flex flex-col items-center justify-center gap-2 ${compact ? '' : 'py-4'}`}>
      <div className={`${compact ? 'p-3 rounded-xl' : 'p-3.5 rounded-2xl'} bg-[#b3c34c]/10 dark:bg-[#b3c34c]/20 text-[#73841e] dark:text-[#d4e84a]`}>
        <Building2 size={compact ? 18 : 22} aria-hidden="true" />
      </div>
      <p className="font-bold text-slate-700 dark:text-slate-200 text-sm m-0">
        {t("companies.emptyTitle", "No se encontraron empresas")}
      </p>
      <p className={`text-xs text-slate-400 dark:text-slate-500 m-0 ${compact ? '' : 'max-w-sm'}`}>
        {t("companies.emptySubtitle", "Añade una nueva empresa o modifica tu término de búsqueda.")}
      </p>
      <Link to="/companies/new" className="da-btn-primary inline-flex items-center gap-2 text-decoration-none mt-2 text-xs">
        <Plus size="1em" aria-hidden="true" /> {t("companies.create", "Nueva Empresa")}
      </Link>
    </div>
  );
}

export default function CompanyListContent({
  isLoading,
  companiesCount,
  filteredCount,
  paginatedCompanies,
  sortOptions,
  sortConfig,
  onSort,
  currentPage,
  pageSize,
  onPageChange,
  onPageSizeChange,
  onConfirmDelete,
  t
}) {
  if (isLoading && companiesCount === 0) {
    return <TableGhostLoader columns={4} rows={4} />;
  }

  return (
    <div className="w-full relative z-10 mt-2">
      <div className="hidden md:block overflow-x-auto rounded-3xl border border-white/60 dark:border-white/10 bg-white/40 dark:bg-slate-800/40 backdrop-blur-xl shadow-[0_8px_32px_0_rgba(31,38,135,0.06)]">
        <table className="w-full text-left border-collapse align-middle">
          <thead>
            <tr className="border-b border-white/40 dark:border-white/10 bg-white/50 dark:bg-slate-800/60 text-slate-700 dark:text-slate-200 text-xs font-bold uppercase tracking-wider">
              <SortableHeader label="#" sortKey="id" currentSort={sortConfig} onSort={onSort} width="8%" />
              <SortableHeader label={t("companies.name", "Nombre de Empresa")} sortKey="name" currentSort={sortConfig} onSort={onSort} width="45%" />
              <SortableHeader label={t("companies.description", "Descripción")} sortKey="description" currentSort={sortConfig} onSort={onSort} width="32%" />
              <th className="py-4 px-5 text-right font-bold uppercase tracking-wider" style={{ width: "15%" }}>{t("common.actions", "Acciones")}</th>
            </tr>
          </thead>
          <tbody className="divide-y divide-white/40 dark:divide-white/10 text-sm text-slate-800 dark:text-slate-100">
            {paginatedCompanies.length === 0 ? (
              <tr>
                <td colSpan={4} className="py-12 px-5 text-center">
                  <CompanyEmptyState t={t} />
                </td>
              </tr>
            ) : (
              paginatedCompanies.map((company) => (
                <tr key={company.id} className="hover:bg-white/50 dark:hover:bg-slate-700/50 transition duration-150">
                  <td className="py-4 px-5 font-semibold text-slate-400">#{company.id}</td>
                  <td className="py-4 px-5">
                    <div className="flex items-center gap-3">
                      <div className="p-2.5 rounded-2xl bg-[#b3c34c]/20 text-[#8fa228] shadow-xs flex-shrink-0">
                        <Building2 size={16} aria-hidden="true" />
                      </div>
                      <span className="font-bold text-slate-800 dark:text-slate-100 tracking-tight">{company.name}</span>
                    </div>
                  </td>
                  <td className="py-4 px-5 text-slate-600 dark:text-slate-300">
                    <div className="space-y-1">
                      {company.description && <p className="m-0 text-sm">{company.description}</p>}
                      {company.address && (
                        <p className="m-0 text-xs text-slate-500 dark:text-slate-400 flex items-center gap-1.5">
                          <MapPin size="1em" className="text-slate-400 flex-shrink-0" aria-hidden="true" /> {company.address}
                        </p>
                      )}
                      {company.latitude && company.longitude && (
                        <span className="inline-flex items-center gap-1.5 px-2 py-0.5 rounded-md text-[11px] font-medium bg-emerald-50 dark:bg-emerald-950/40 text-emerald-700 dark:text-emerald-300 border border-emerald-200 dark:border-emerald-800">
                          <MapPin size="1em" className="text-emerald-500" aria-hidden="true" /> Geofencing: {company.radiusMeters || 100}m
                        </span>
                      )}
                      {!company.description && !company.address && !company.latitude && (
                        <span className="text-slate-400 italic text-xs">{t("common.noDescription", "Sin descripción")}</span>
                      )}
                    </div>
                  </td>
                  <td className="py-4 px-5 text-right">
                    <div className="inline-flex gap-2">
                      <Link
                        to={`/companies/${company.id}`}
                        className="p-2 rounded-xl bg-white/60 dark:bg-slate-700/60 border border-white/80 dark:border-white/10 text-slate-700 dark:text-slate-200 hover:text-slate-900 hover:bg-white hover:scale-105 active:scale-95 transition shadow-xs"
                        title={t("common.edit", "Editar")}
                      >
                        <SquarePen size={14} aria-hidden="true" />
                      </Link>
                      <button
                        type="button"
                        onClick={() => onConfirmDelete(company)}
                        className="p-2 rounded-xl bg-white/60 dark:bg-slate-700/60 border border-white/80 dark:border-white/10 text-rose-500 hover:text-rose-700 hover:bg-rose-50/80 hover:scale-105 active:scale-95 transition shadow-xs cursor-pointer"
                        title={t("common.delete", "Eliminar")}
                      >
                        <Trash2 size={14} aria-hidden="true" />
                      </button>
                    </div>
                  </td>
                </tr>
              ))
            )}
          </tbody>
        </table>
      </div>

      <div className="grid grid-cols-1 gap-3 md:hidden">
        {paginatedCompanies.length > 0 && (
          <MobileSortBar options={sortOptions} currentSort={sortConfig} onSort={onSort} />
        )}
        {paginatedCompanies.length === 0 ? (
          <div className="text-center p-6 text-slate-500 dark:text-slate-400 bg-white/40 dark:bg-slate-800/40 rounded-2xl border border-white/40 dark:border-white/10 backdrop-blur-xl">
            <CompanyEmptyState compact t={t} />
          </div>
        ) : (
          paginatedCompanies.map((company) => (
            <div
              key={company.id}
              className="p-4 rounded-2xl bg-white/40 dark:bg-slate-800/40 backdrop-blur-xl border border-white/60 dark:border-white/10 shadow-sm hover:shadow-md transition flex flex-col gap-3"
            >
              <div className="flex items-start justify-between gap-2">
                <div className="flex items-center gap-2.5">
                  <div className="p-2 rounded-xl bg-[#b3c34c]/20 text-[#8fa228] flex-shrink-0">
                    <Building2 size={16} aria-hidden="true" />
                  </div>
                  <div>
                    <h4 className="font-bold text-slate-800 dark:text-slate-100 text-sm mb-0">{company.name}</h4>
                    <span className="text-[11px] text-slate-400">ID #{company.id}</span>
                  </div>
                </div>
                {company.latitude && company.longitude && (
                  <span className="text-[10px] px-2 py-0.5 rounded-md font-semibold bg-emerald-100 dark:bg-emerald-900/60 text-emerald-800 dark:text-emerald-200 inline-flex items-center gap-1">
                    <MapPin size={10} className="text-emerald-600 dark:text-emerald-400" aria-hidden="true" /> {company.radiusMeters || 100}m
                  </span>
                )}
              </div>

              {(company.description || company.address) && (
                <div className="text-xs text-slate-600 dark:text-slate-300 bg-white/30 dark:bg-slate-900/40 p-2.5 rounded-xl border border-white/40 dark:border-white/10 space-y-1 mb-0">
                  {company.description && <p className="m-0">{company.description}</p>}
                  {company.address && (
                    <p className="m-0 text-slate-500 dark:text-slate-400 flex items-center gap-1">
                      <MapPin size={11} className="text-slate-400" aria-hidden="true" /> {company.address}
                    </p>
                  )}
                </div>
              )}

              <div className="flex flex-col sm:flex-row items-stretch sm:items-center justify-end gap-1.5 sm:gap-2 pt-2.5 border-t border-white/30 dark:border-white/10 w-full">
                <Link
                  to={`/companies/${company.id}`}
                  className="px-3 py-1.5 rounded-xl bg-white/70 dark:bg-slate-700 border border-white dark:border-slate-600 text-xs font-semibold text-slate-700 dark:text-slate-200 hover:bg-white inline-flex items-center justify-center gap-1.5 shadow-xs w-full sm:w-auto text-center text-decoration-none"
                >
                  <SquarePen size={12} aria-hidden="true" /> {t("common.edit", "Editar")}
                </Link>
                <button
                  type="button"
                  onClick={() => onConfirmDelete(company)}
                  className="px-3 py-1.5 rounded-xl bg-rose-50/80 dark:bg-rose-950/40 border border-rose-200 dark:border-rose-800 text-xs font-semibold text-rose-600 dark:text-rose-300 hover:bg-rose-100 inline-flex items-center justify-center gap-1.5 shadow-xs w-full sm:w-auto cursor-pointer"
                >
                  <Trash2 size={12} aria-hidden="true" /> {t("common.delete", "Eliminar")}
                </button>
              </div>
            </div>
          ))
        )}
      </div>

      {!isLoading && filteredCount > 0 && (
        <GlassPagination
          currentPage={currentPage}
          totalItems={filteredCount}
          pageSize={pageSize}
          onPageChange={onPageChange}
          onPageSizeChange={onPageSizeChange}
          pageSizeOptions={[5, 10, 20, 50]}
        />
      )}
    </div>
  );
}
