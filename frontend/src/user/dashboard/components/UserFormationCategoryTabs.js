import React, { useMemo } from 'react';
import { Award, Calendar, Clock } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import GlassDropdown from '../../../components/GlassDropdown';

const TAB_CONFIG = [
  {
    key: 'UPCOMING',
    icon: Calendar,
    countKey: 'upcoming',
    labelKey: 'dashboard.tabUpcoming',
    defaultLabel: 'Próximas Programadas',
    activeBtn: 'bg-sky-500 text-white shadow-xs',
    activeText: 'text-white',
    activeBadge: 'bg-white/30 text-white',
    inactiveBadge: 'bg-slate-200 dark:bg-slate-700 text-slate-700 dark:text-slate-300',
  },
  {
    key: 'IN_PROGRESS',
    icon: Clock,
    countKey: 'inProgress',
    labelKey: 'dashboard.tabInProgress',
    defaultLabel: 'En Curso',
    activeBtn: 'bg-amber-500 text-slate-950 shadow-xs',
    activeText: 'text-slate-950 font-extrabold',
    activeBadge: 'bg-slate-950/20 text-slate-950',
    inactiveBadge: 'bg-amber-500/20 text-amber-700 dark:text-amber-300',
  },
  {
    key: 'COMPLETED',
    icon: Award,
    countKey: 'completed',
    labelKey: 'dashboard.tabCompleted',
    defaultLabel: 'Completadas & Diplomas',
    activeBtn: 'bg-emerald-600 text-white shadow-xs',
    activeText: 'text-white',
    activeBadge: 'bg-white/30 text-white',
    inactiveBadge: 'bg-slate-200 dark:bg-slate-700 text-slate-700 dark:text-slate-300',
  },
  {
    key: 'ALL',
    icon: null,
    countKey: 'total',
    labelKey: 'dashboard.tabAll',
    defaultLabel: 'Todas',
    activeBtn: 'bg-[#73841e] dark:bg-[#d4e84a] text-white dark:text-slate-950 shadow-xs',
    activeText: 'text-white dark:text-slate-950',
    activeBadge: 'bg-black/20 dark:bg-black/20 text-white dark:text-slate-950',
    inactiveBadge: 'bg-slate-200 dark:bg-slate-700 text-slate-700 dark:text-slate-300',
  },
];

export default function UserFormationCategoryTabs({ activeTab, onSelectTab, counts }) {
  const { t } = useTranslation();

  const categoryOptions = useMemo(() => [
    { value: 'ALL', label: `${t('dashboard.tabAll', 'Todas las formaciones')} (${counts.total})` },
    { value: 'UPCOMING', label: `${t('dashboard.tabUpcoming', 'Próximas Programadas')} (${counts.upcoming})` },
    { value: 'IN_PROGRESS', label: `${t('dashboard.tabInProgress', 'En Curso')} (${counts.inProgress})` },
    { value: 'COMPLETED', label: `${t('dashboard.tabCompleted', 'Completadas & Diplomas')} (${counts.completed})` }
  ], [t, counts]);

  return (
    <div className="w-full">
      <div className="sm:hidden w-full">
        <GlassDropdown
          options={categoryOptions}
          value={activeTab}
          onChange={onSelectTab}
          className="w-full"
        />
      </div>

      <div className="hidden sm:flex items-center gap-1.5 p-1.5 rounded-2xl bg-white/40 dark:bg-slate-800/40 border border-white/60 dark:border-white/10 backdrop-blur-md">
        {TAB_CONFIG.map((tab) => {
          const isActive = activeTab === tab.key;
          const Icon = tab.icon;
          return (
            <button
              key={tab.key}
              type="button"
              onClick={() => onSelectTab(tab.key)}
              className={`px-3.5 py-2 rounded-xl text-xs font-bold transition flex items-center gap-2 cursor-pointer ${
                isActive ? tab.activeBtn : 'text-slate-600 dark:text-slate-300 hover:bg-white/60 dark:hover:bg-slate-700/60'
              }`}
            >
              {Icon && <Icon size="1em" className={isActive ? tab.activeText : ''} aria-hidden="true" />}
              <span className={isActive ? tab.activeText : ''}>{t(tab.labelKey, tab.defaultLabel)}</span>
              <span className={`px-1.5 py-0.2 text-[10px] rounded-full font-extrabold ${isActive ? tab.activeBadge : tab.inactiveBadge}`}>
                {counts[tab.countKey]}
              </span>
            </button>
          );
        })}
      </div>
    </div>
  );
}
