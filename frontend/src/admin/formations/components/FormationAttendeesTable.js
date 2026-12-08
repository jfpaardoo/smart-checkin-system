import React, { useState, useMemo, useEffect } from 'react';
import { CheckCircle2, Clock, Eye, FileText, Loader2, LogIn, LogOut, PenTool, Trash2, User, UserCheck, UserPlus } from 'lucide-react';
import DynamicIcon from '../../../components/DynamicIcon';
import { useTranslation } from "react-i18next";
import dayjs from "dayjs";
import utc from "dayjs/plugin/utc";
import GlassSearchBar from "../../../components/GlassSearchBar";
import GlassPagination from "../../../components/GlassPagination";
import StatusBadge from "../../../components/StatusBadge";

dayjs.extend(utc);

const EMPTY_USERS = [];
const EMPTY_BUSY_MAP = {};

const STATUS_PRIORITY = {
  IN_PROGRESS: 0,
  PENDING: 1,
  NOT_REGISTERED: 2,
  COMPLETED: 3
};

function getRosterStatus(attendance) {
  if (!attendance) return 'NOT_REGISTERED';
  if (attendance.checkOutDate) return 'COMPLETED';
  if (attendance.checkInDate) return 'IN_PROGRESS';
  return 'PENDING';
}

function getCompanyName(user) {
  if (!user?.company) return '';
  return typeof user.company === 'string' ? user.company : (user.company.name || '');
}

function buildRosterItems(attendances, allUsers, isClosed) {
  const attendanceByUserId = new Map();
  for (const att of attendances || []) {
    if (att?.user?.id != null) {
      attendanceByUserId.set(att.user.id, att);
    }
  }

  const itemsMap = new Map();

  if (!isClosed && Array.isArray(allUsers)) {
    for (const user of allUsers) {
      if (user?.id == null) continue;
      const attendance = attendanceByUserId.get(user.id) || null;
      itemsMap.set(user.id, {
        user,
        attendance,
        status: getRosterStatus(attendance)
      });
    }
  }

  for (const att of attendances || []) {
    if (att?.user?.id == null || itemsMap.has(att.user.id)) continue;
    itemsMap.set(att.user.id, {
      user: att.user,
      attendance: att,
      status: getRosterStatus(att)
    });
  }

  return Array.from(itemsMap.values()).sort((a, b) => {
    const priorityDiff = STATUS_PRIORITY[a.status] - STATUS_PRIORITY[b.status];
    if (priorityDiff !== 0) return priorityDiff;
    const nameA = `${a.user.firstName || ''} ${a.user.lastName || ''}`.trim().toLowerCase();
    const nameB = `${b.user.firstName || ''} ${b.user.lastName || ''}`.trim().toLowerCase();
    return nameA.localeCompare(nameB);
  });
}

function renderRosterStatusBadge(status, t) {
  if (status === 'COMPLETED') {
    return <StatusBadge variant="success">{t('formationDetails.statusCompleted', 'Completada')}</StatusBadge>;
  }
  if (status === 'IN_PROGRESS') {
    return <StatusBadge variant="warning" pulse>{t('formationDetails.statusInProgress', 'En Curso')}</StatusBadge>;
  }
  if (status === 'PENDING') {
    return <StatusBadge variant="info">{t('formationDetails.statusPending', 'Pendiente')}</StatusBadge>;
  }
  return <StatusBadge variant="neutral">{t('formationDetails.statusNotRegistered', 'Sin registrar')}</StatusBadge>;
}

function renderScheduleBadge(attendance, t) {
  if (!attendance?.checkInDate) return null;
  const isInside = attendance.withinWorkingHours !== false;
  return isInside ? (
    <StatusBadge variant="info">
      {t('checkin.insideWorkingHoursShort', 'Dentro horario')}
    </StatusBadge>
  ) : (
    <StatusBadge variant="warning">
      {t('checkin.outsideWorkingHoursShort', 'Fuera horario')}
    </StatusBadge>
  );
}

function PrimaryRosterAction({
  item,
  formation,
  isAddingUser,
  busyAction,
  withinWorkingHours,
  handleAddUser,
  onManualCheckin,
  onQuickManualCheckout,
  onManualCheckout,
  t
}) {
  const { user, attendance, status } = item;
  const isClosed = Boolean(formation?.isClosed);
  const isDraft = formation?.status === 'DRAFT';
  const isBusy = Boolean(busyAction);

  if (status === 'COMPLETED') {
    return (
      <span className="inline-flex items-center gap-1 px-2.5 py-1.5 rounded-xl bg-emerald-500/15 text-emerald-700 dark:text-emerald-300 border border-emerald-500/25 text-xs font-bold whitespace-nowrap">
        <CheckCircle2 size="1em" aria-hidden="true" />
        <span>{t('formationDetails.statusCompleted', 'Completada')}</span>
      </span>
    );
  }

  if (isClosed) {
    return null;
  }

  if (status === 'IN_PROGRESS') {
    return (
      <>
        {onQuickManualCheckout && (
          <button
            type="button"
            disabled={isBusy}
            onClick={() => onQuickManualCheckout(user.id)}
            className="px-3.5 py-2 rounded-xl bg-emerald-600 hover:bg-emerald-500 text-white border border-emerald-700/30 font-bold text-xs inline-flex items-center justify-center gap-1.5 transition hover:scale-[1.03] active:scale-95 shadow-xs cursor-pointer disabled:opacity-60 whitespace-nowrap"
            title={t('formationDetails.manualCheckout', 'Registrar salida manual')}
            aria-label={`${t('formationDetails.manualCheckoutButton', 'Check-out')} ${user.firstName} ${user.lastName}`}
          >
            <DynamicIcon icon={busyAction === 'checkout' ? Loader2 : LogOut} spin={busyAction === 'checkout'} />
            <span>{t('formationDetails.manualCheckoutButton', 'Check-out')}</span>
          </button>
        )}
        {onManualCheckout && attendance && (
          <button
            type="button"
            disabled={isBusy}
            onClick={() => onManualCheckout(attendance)}
            className="p-2.5 rounded-xl bg-emerald-500/15 border border-emerald-500/30 text-emerald-700 dark:text-emerald-300 hover:bg-emerald-500/25 hover:scale-105 active:scale-95 transition shadow-xs inline-flex items-center justify-center cursor-pointer disabled:opacity-50"
            title={t('formationDetails.signAndCheckout', 'Salida con firma')}
            aria-label={t('formationDetails.signAndCheckout', 'Salida con firma')}
          >
            <PenTool size="1em" aria-hidden="true" />
          </button>
        )}
      </>
    );
  }

  if (isDraft) {
    if (status !== 'NOT_REGISTERED' || !handleAddUser) return null;
    return (
      <button
        type="button"
        disabled={isAddingUser}
        onClick={() => handleAddUser(user.id)}
        className="px-3 py-2 rounded-xl bg-sky-500/15 hover:bg-sky-500/25 border border-sky-500/30 text-sky-700 dark:text-sky-300 font-bold text-xs inline-flex items-center gap-1.5 transition hover:scale-[1.02] active:scale-95 shadow-xs cursor-pointer disabled:opacity-50 whitespace-nowrap"
        title={t('formationDetails.publishRequiredForCheckin', 'Publica la formación para habilitar el check-in')}
      >
        <UserPlus size="1em" aria-hidden="true" />
        <span>{t('formationDetails.preassignButton', 'Preasignar')}</span>
      </button>
    );
  }

  if (!onManualCheckin) return null;
  return (
    <button
      type="button"
      disabled={isBusy}
      onClick={() => onManualCheckin(user.id, withinWorkingHours)}
      className="px-3.5 py-2 rounded-xl bg-[#b3c34c] hover:bg-[#9fb03b] text-slate-900 border border-[#8e9e2f]/40 font-bold text-xs inline-flex items-center justify-center gap-1.5 transition hover:scale-[1.03] active:scale-95 shadow-xs cursor-pointer disabled:opacity-60 whitespace-nowrap"
      title={t('formationDetails.manualCheckinButton', 'Check-in')}
      aria-label={`${t('formationDetails.manualCheckinButton', 'Check-in')} ${user.firstName} ${user.lastName}`}
    >
      <DynamicIcon icon={busyAction === 'checkin' ? Loader2 : LogIn} spin={busyAction === 'checkin'} />
      <span>{t('formationDetails.manualCheckinButton', 'Check-in')}</span>
    </button>
  );
}

function SecondaryAttendanceActions({ item, isClosed, handleRemoveUser, onViewSignature, onDownloadPdf, t }) {
  const { user, attendance } = item;
  if (!attendance) return null;

  const hasDigitalSignature = Boolean(attendance.signature && attendance.signature !== 'ADMIN_MANUAL_CHECKOUT');

  return (
    <>
      <button
        type="button"
        className="p-2.5 rounded-xl bg-white/60 dark:bg-slate-700/60 border border-white/80 dark:border-white/10 text-slate-700 dark:text-slate-200 hover:text-slate-900 dark:hover:text-white hover:bg-white dark:hover:bg-slate-600 hover:scale-105 active:scale-95 transition shadow-xs inline-flex items-center justify-center cursor-pointer"
        onClick={() => onViewSignature(attendance)}
        title={t('formationDetails.viewSignature', 'Ver Firma / Detalles')}
        aria-label={t('formationDetails.viewSignature', 'Ver Firma / Detalles')}
      >
        <Eye size="1em" aria-hidden="true" />
      </button>
      {hasDigitalSignature && (
        <button
          type="button"
          className="p-2.5 rounded-xl bg-white/60 dark:bg-slate-700/60 border border-white/80 dark:border-white/10 text-rose-500 hover:text-rose-700 hover:bg-rose-500/20 hover:scale-105 active:scale-95 transition shadow-xs inline-flex items-center justify-center cursor-pointer"
          onClick={() => onDownloadPdf(attendance.id)}
          title={t('profile.downloadCertificate', 'Descargar Diploma PDF')}
          aria-label={t('profile.downloadCertificate', 'Descargar Diploma PDF')}
        >
          <FileText size="1em" aria-hidden="true" />
        </button>
      )}
      {!isClosed && (
        <button
          type="button"
          className="p-2.5 rounded-xl bg-white/60 dark:bg-slate-700/60 border border-white/80 dark:border-white/10 text-rose-500 hover:text-rose-700 hover:bg-rose-500/20 hover:scale-105 active:scale-95 transition shadow-xs inline-flex items-center justify-center cursor-pointer"
          onClick={() => handleRemoveUser(user.id)}
          title={t('formations.delete', 'Eliminar')}
          aria-label={t('formations.delete', 'Eliminar')}
        >
          <Trash2 size="1em" aria-hidden="true" />
        </button>
      )}
    </>
  );
}

function RosterActionButtons(props) {
  const { item, formation, handleRemoveUser, onViewSignature, onDownloadPdf, t } = props;
  const isClosed = Boolean(formation?.isClosed);

  return (
    <div className="inline-flex flex-wrap gap-1.5 justify-end items-center">
      <PrimaryRosterAction {...props} />
      <SecondaryAttendanceActions
        item={item}
        isClosed={isClosed}
        handleRemoveUser={handleRemoveUser}
        onViewSignature={onViewSignature}
        onDownloadPdf={onDownloadPdf}
        t={t}
      />
    </div>
  );
}

function RosterHeaderPanel({
  counts,
  isClosed,
  formationStatus,
  withinWorkingHours,
  setWithinWorkingHours,
  progressPct,
  searchQuery,
  onSearch,
  filterPills,
  statusFilter,
  onSelectFilter,
  t
}) {
  return (
    <div className="p-4 sm:p-5 rounded-3xl bg-white/40 dark:bg-slate-800/40 backdrop-blur-xl border border-white/60 dark:border-white/10 shadow-[0_8px_32px_0_rgba(31,38,135,0.06)]">
      <div className="flex flex-col lg:flex-row lg:items-center justify-between gap-4">
        <div className="min-w-0">
          <h3 className="text-base sm:text-lg font-extrabold text-slate-800 dark:text-slate-100 m-0 flex items-center gap-2">
            <UserCheck size="1em" className="text-[#73841e] dark:text-[#d4e84a]" aria-hidden="true" />
            <span>{t('formationDetails.rosterTitle', 'Check-in / Check-out de Asistentes')}</span>
          </h3>
          <p className="text-xs text-slate-500 dark:text-slate-400 m-0 mt-1">
            {t('formationDetails.rosterSubtitle', 'Pulsa el botón junto a cada persona para registrar su entrada o salida al instante.')}
          </p>
        </div>

        <div className="flex flex-wrap items-center gap-3 shrink-0">
          <div className="px-3.5 py-2 rounded-2xl bg-white/60 dark:bg-slate-900/50 border border-white/70 dark:border-white/10 text-xs font-bold text-slate-700 dark:text-slate-200 flex items-center gap-3">
            <span>
              <strong className="text-[#73841e] dark:text-[#d4e84a] text-sm">{counts.checkedInTotal}</strong> / {counts.all} {t('formationDetails.progressCheckedIn', 'con entrada')}
            </span>
            <span className="text-slate-300 dark:text-slate-600">•</span>
            <span>
              <strong className="text-emerald-600 dark:text-emerald-400 text-sm">{counts.completed}</strong> {t('formationDetails.progressCompleted', 'completados')}
            </span>
          </div>

          {!isClosed && formationStatus !== 'DRAFT' && (
            <div className="inline-flex items-center gap-1.5 p-1 rounded-2xl bg-white/60 dark:bg-slate-900/50 border border-white/70 dark:border-white/10">
              <span className="text-[11px] font-bold text-slate-500 dark:text-slate-400 px-2 flex items-center gap-1">
                <Clock size="1em" aria-hidden="true" />
                <span className="hidden sm:inline">{t('formationDetails.manualCheckinScheduleLabel', 'Horario check-in:')}</span>
              </span>
              <button
                type="button"
                onClick={() => setWithinWorkingHours(true)}
                className={`px-2.5 py-1 rounded-xl text-[11px] font-bold border-0 cursor-pointer transition ${
                  withinWorkingHours
                    ? 'bg-[#b3c34c] text-slate-900 shadow-xs'
                    : 'bg-transparent text-slate-500 dark:text-slate-400 hover:text-slate-800 dark:hover:text-slate-200'
                }`}
              >
                {t('checkin.insideWorkingHoursShort', 'Dentro horario')}
              </button>
              <button
                type="button"
                onClick={() => setWithinWorkingHours(false)}
                className={`px-2.5 py-1 rounded-xl text-[11px] font-bold border-0 cursor-pointer transition ${
                  !withinWorkingHours
                    ? 'bg-amber-500 text-slate-950 shadow-xs'
                    : 'bg-transparent text-slate-500 dark:text-slate-400 hover:text-slate-800 dark:hover:text-slate-200'
                }`}
              >
                {t('checkin.outsideWorkingHoursShort', 'Fuera horario')}
              </button>
            </div>
          )}
        </div>
      </div>

      <div className="mt-3 h-2 w-full rounded-full bg-slate-200/80 dark:bg-slate-700/60 overflow-hidden">
        <div
          className="h-full rounded-full bg-gradient-to-r from-[#b3c34c] to-emerald-500 transition-[width] duration-300"
          style={{ width: `${progressPct}%` }}
        />
      </div>

      <div className="mt-4 flex flex-col md:flex-row gap-3 items-stretch md:items-center justify-between">
        <div className="flex-1 min-w-0">
          <GlassSearchBar
            value={searchQuery}
            placeholder={t('formationDetails.searchAttendee', 'Buscar asistente por nombre, usuario o código...')}
            onSearch={onSearch}
          />
        </div>
        <fieldset className="flex flex-wrap gap-1.5 border-0 p-0 m-0" aria-label={t('formationDetails.filterStatus', 'Filtrar estado')}>
          {filterPills.map((pill) => {
            const active = statusFilter === pill.key;
            return (
              <button
                key={pill.key}
                type="button"
                onClick={() => onSelectFilter(pill.key)}
                className={`px-3 py-1.5 rounded-full text-xs font-bold border cursor-pointer transition inline-flex items-center gap-1.5 ${
                  active
                    ? 'bg-[#b3c34c] text-slate-900 border-[#8e9e2f]/50 shadow-xs'
                    : 'bg-white/60 dark:bg-slate-700/50 text-slate-600 dark:text-slate-300 border-white/70 dark:border-white/10 hover:bg-white/80 dark:hover:bg-slate-700'
                }`}
              >
                <span>{pill.label}</span>
                <span className={`px-1.5 py-0.5 rounded-full text-[10px] ${active ? 'bg-slate-900/15 text-slate-900' : 'bg-slate-500/15 text-slate-600 dark:text-slate-300'}`}>
                  {pill.count}
                </span>
              </button>
            );
          })}
        </fieldset>
      </div>
    </div>
  );
}

export default function FormationAttendeesTable({
  formation,
  allUsers = EMPTY_USERS,
  isAddingUser = false,
  busyUserIds = EMPTY_BUSY_MAP,
  handleAddUser,
  handleRemoveUser,
  onViewSignature,
  onDownloadPdf,
  onManualCheckin,
  onQuickManualCheckout,
  onManualCheckout
}) {
  const { t } = useTranslation();
  const [searchQuery, setSearchQuery] = useState("");
  const [statusFilter, setStatusFilter] = useState("ALL");
  const [withinWorkingHours, setWithinWorkingHours] = useState(true);
  const [currentPage, setCurrentPage] = useState(1);
  const [pageSize, setPageSize] = useState(10);

  const isClosed = Boolean(formation?.isClosed);
  const attendances = useMemo(() => formation?.attendances || [], [formation?.attendances]);

  const rosterItems = useMemo(
    () => buildRosterItems(attendances, allUsers, isClosed),
    [attendances, allUsers, isClosed]
  );

  const counts = useMemo(() => {
    let notCheckedIn = 0;
    let inProgress = 0;
    let completed = 0;
    for (const item of rosterItems) {
      if (item.status === 'COMPLETED') completed += 1;
      else if (item.status === 'IN_PROGRESS') inProgress += 1;
      else notCheckedIn += 1;
    }
    return {
      all: rosterItems.length,
      notCheckedIn,
      inProgress,
      completed,
      checkedInTotal: inProgress + completed
    };
  }, [rosterItems]);

  const filteredItems = useMemo(() => {
    const q = searchQuery.toLowerCase().trim();
    return rosterItems.filter((item) => {
      const u = item.user;
      const fullName = `${u.firstName || ''} ${u.lastName || ''}`.toLowerCase();
      const companyName = getCompanyName(u).toLowerCase();
      const matchesSearch = !q ||
        fullName.includes(q) ||
        u.username?.toLowerCase().includes(q) ||
        u.personalCode?.toLowerCase().includes(q) ||
        companyName.includes(q);

      if (!matchesSearch) return false;

      if (statusFilter === 'NOT_CHECKED_IN') {
        return item.status === 'NOT_REGISTERED' || item.status === 'PENDING';
      }
      if (statusFilter === 'IN_PROGRESS') {
        return item.status === 'IN_PROGRESS';
      }
      if (statusFilter === 'COMPLETED') {
        return item.status === 'COMPLETED';
      }
      return true;
    });
  }, [rosterItems, searchQuery, statusFilter]);

  useEffect(() => {
    setCurrentPage(1);
  }, [searchQuery, statusFilter, pageSize]);

  const paginatedItems = useMemo(() => {
    const start = (currentPage - 1) * pageSize;
    return filteredItems.slice(start, start + pageSize);
  }, [filteredItems, currentPage, pageSize]);

  const progressPct = counts.all > 0 ? Math.round((counts.checkedInTotal / counts.all) * 100) : 0;

  const filterPills = [
    { key: 'ALL', label: t('formationDetails.filterAll', 'Todos'), count: counts.all },
    { key: 'NOT_CHECKED_IN', label: t('formationDetails.filterNotCheckedIn', 'Sin entrar'), count: counts.notCheckedIn },
    { key: 'IN_PROGRESS', label: t('formationDetails.filterInProgress', 'En curso'), count: counts.inProgress },
    { key: 'COMPLETED', label: t('formationDetails.filterCompleted', 'Completados'), count: counts.completed }
  ];

  return (
    <div className="w-full mt-4 relative z-10 flex flex-col gap-4">
      <RosterHeaderPanel
        counts={counts}
        isClosed={isClosed}
        formationStatus={formation?.status}
        withinWorkingHours={withinWorkingHours}
        setWithinWorkingHours={setWithinWorkingHours}
        progressPct={progressPct}
        searchQuery={searchQuery}
        onSearch={(q) => { setSearchQuery(q); setCurrentPage(1); }}
        filterPills={filterPills}
        statusFilter={statusFilter}
        onSelectFilter={(key) => { setStatusFilter(key); setCurrentPage(1); }}
        t={t}
      />

      {filteredItems.length === 0 ? (
        <div className="text-center p-8 rounded-3xl bg-white/40 dark:bg-slate-800/40 backdrop-blur-xl border border-white/60 dark:border-white/10 text-slate-500 dark:text-slate-400">
          <p className="mb-3 font-medium">
            {rosterItems.length === 0
              ? t('formationDetails.noAttendees', 'No hay asistentes registrados aún.')
              : t('formationDetails.noUsersMatchFilter', 'Ningún usuario coincide con el filtro actual.')}
          </p>
          {(searchQuery || statusFilter !== 'ALL') && (
            <button
              type="button"
              onClick={() => { setSearchQuery(''); setStatusFilter('ALL'); }}
              className="da-btn-secondary px-4 py-2 rounded-full text-xs font-bold cursor-pointer border-0"
            >
              {t('common.clearFilters', 'Limpiar filtros')}
            </button>
          )}
        </div>
      ) : (
        <>
          {/* 1. VISTA ESCRITORIO (md y superior) */}
          <div className="hidden md:block overflow-x-auto rounded-3xl border border-white/60 dark:border-white/10 bg-white/40 dark:bg-slate-800/40 backdrop-blur-xl shadow-[0_8px_32px_0_rgba(31,38,135,0.06)]">
            <table className="w-full text-left border-collapse align-middle">
              <thead>
                <tr className="border-b border-white/40 dark:border-white/10 bg-white/50 dark:bg-slate-800/60 text-slate-700 dark:text-slate-200 text-xs font-bold uppercase tracking-wider">
                  <th className="py-4 px-5" style={{ width: '11%' }}>{t('formationDetails.personalCode', 'Código')}</th>
                  <th className="py-4 px-5" style={{ width: '27%' }}>{t('formationDetails.name', 'Asistente')}</th>
                  <th className="py-4 px-5" style={{ width: '11%' }}>{t('formationDetails.checkIn', 'Check-in')}</th>
                  <th className="py-4 px-5" style={{ width: '11%' }}>{t('formationDetails.checkOut', 'Check-out')}</th>
                  <th className="py-4 px-5 text-center" style={{ width: '16%' }}>{t('formationDetails.status', 'Estado')}</th>
                  <th className="py-4 px-5 text-right" style={{ width: '24%' }}>{t('formationDetails.actions', 'Acciones')}</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-white/40 dark:divide-white/10 text-sm text-slate-800 dark:text-slate-100">
                {paginatedItems.map((item) => {
                  const { user, attendance, status } = item;
                  const hasCheckedIn = Boolean(attendance?.checkInDate);
                  const isCompleted = Boolean(attendance?.checkOutDate);
                  const companyName = getCompanyName(user);
                  return (
                    <tr key={user.id} className="hover:bg-white/50 dark:hover:bg-slate-700/50 transition duration-150">
                      <td className="py-4 px-5 font-bold font-mono text-slate-800 dark:text-slate-100 text-xs sm:text-sm">
                        #{user.personalCode || '-'}
                      </td>
                      <td className="py-4 px-5">
                        <div className="flex items-center gap-3">
                          <div className="p-2.5 rounded-2xl bg-[#b3c34c]/20 text-[#73841e] dark:text-[#d4e84a] shadow-xs flex-shrink-0">
                            <User size="1em"   aria-hidden="true"/>
                          </div>
                          <div className="min-w-0">
                            <div className="font-bold text-slate-800 dark:text-slate-100 tracking-tight leading-tight">
                              {user.firstName} {user.lastName}
                            </div>
                            <div className="text-xs text-slate-500 dark:text-slate-400 mt-0.5 truncate">
                              @{user.username}{companyName ? ` • ${companyName}` : ''}
                            </div>
                          </div>
                        </div>
                      </td>
                      <td className="py-4 px-5 text-slate-600 dark:text-slate-300 font-mono text-xs">
                        {hasCheckedIn ? dayjs.utc(attendance.checkInDate).local().format('HH:mm:ss') : '-'}
                      </td>
                      <td className="py-4 px-5 text-slate-600 dark:text-slate-300 font-mono text-xs">
                        {isCompleted ? dayjs.utc(attendance.checkOutDate).local().format('HH:mm:ss') : '-'}
                      </td>
                      <td className="py-4 px-5 text-center">
                        <div className="flex flex-col items-center gap-1">
                          {renderRosterStatusBadge(status, t)}
                          {renderScheduleBadge(attendance, t)}
                        </div>
                      </td>
                      <td className="py-4 px-5 text-right">
                        <RosterActionButtons
                          item={item}
                          formation={formation}
                          isAddingUser={isAddingUser}
                          busyAction={busyUserIds[user.id]}
                          withinWorkingHours={withinWorkingHours}
                          handleAddUser={handleAddUser}
                          handleRemoveUser={handleRemoveUser}
                          onViewSignature={onViewSignature}
                          onDownloadPdf={onDownloadPdf}
                          onManualCheckin={onManualCheckin}
                          onQuickManualCheckout={onQuickManualCheckout}
                          onManualCheckout={onManualCheckout}
                          t={t}
                        />
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>

          {/* 2. VISTA MÓVIL */}
          <div className="md:hidden flex flex-col gap-3">
            {paginatedItems.map((item) => {
              const { user, attendance, status } = item;
              const hasCheckedIn = Boolean(attendance?.checkInDate);
              const isCompleted = Boolean(attendance?.checkOutDate);
              return (
                <div key={user.id} className="bg-white/70 dark:bg-slate-800/70 backdrop-blur-md shadow-sm rounded-2xl p-4 border border-white/40 dark:border-white/10 flex flex-col gap-3">
                  <div className="flex items-start justify-between gap-3">
                    <div className="flex items-center gap-3 min-w-0">
                      <div className="p-2.5 rounded-2xl bg-[#b3c34c]/20 text-[#73841e] dark:text-[#d4e84a] shadow-xs flex-shrink-0">
                        <User size="1em"   aria-hidden="true"/>
                      </div>
                      <div className="min-w-0">
                        <h4 className="font-bold text-slate-800 dark:text-slate-100 m-0 text-base leading-tight break-words">
                          {user.firstName} {user.lastName}
                        </h4>
                        <p className="text-xs text-slate-500 dark:text-slate-400 m-0 mt-0.5 truncate">
                          @{user.username} • #{user.personalCode || '-'}
                        </p>
                      </div>
                    </div>
                    <div className="flex flex-col items-end gap-1 shrink-0">
                      {renderRosterStatusBadge(status, t)}
                      {renderScheduleBadge(attendance, t)}
                    </div>
                  </div>

                  {attendance && (
                    <div className="flex justify-between text-xs text-slate-600 dark:text-slate-300 bg-white/40 dark:bg-slate-900/40 p-2.5 rounded-xl border border-white/40 dark:border-white/10 font-mono">
                      <span><strong>{t('formationDetails.checkinTime', 'Entrada:')}</strong> {hasCheckedIn ? dayjs.utc(attendance.checkInDate).local().format('HH:mm:ss') : '-'}</span>
                      <span><strong>{t('formationDetails.checkoutTime', 'Salida:')}</strong> {isCompleted ? dayjs.utc(attendance.checkOutDate).local().format('HH:mm:ss') : '-'}</span>
                    </div>
                  )}

                  <div className="flex justify-end pt-2 border-t border-slate-200/50 dark:border-slate-700/50">
                    <RosterActionButtons
                      item={item}
                      formation={formation}
                      isAddingUser={isAddingUser}
                      busyAction={busyUserIds[user.id]}
                      withinWorkingHours={withinWorkingHours}
                      handleAddUser={handleAddUser}
                      handleRemoveUser={handleRemoveUser}
                      onViewSignature={onViewSignature}
                      onDownloadPdf={onDownloadPdf}
                      onManualCheckin={onManualCheckin}
                      onQuickManualCheckout={onQuickManualCheckout}
                      onManualCheckout={onManualCheckout}
                      t={t}
                    />
                  </div>
                </div>
              );
            })}
          </div>

          <GlassPagination
            currentPage={currentPage}
            totalItems={filteredItems.length}
            pageSize={pageSize}
            onPageChange={(p) => setCurrentPage(p)}
            onPageSizeChange={(s) => setPageSize(s)}
            pageSizeOptions={[5, 10, 20, 50]}
          />
        </>
      )}
    </div>
  );
}
