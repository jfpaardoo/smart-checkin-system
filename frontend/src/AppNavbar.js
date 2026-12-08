import React, { useState, useEffect, useRef } from 'react';
import { Bell, BookOpen, Building2, Check, CloudUpload, GraduationCap, Headset, IdCard, LogIn, LogOut, Menu, QrCode, ShieldCheck, Smartphone, TrendingUp, User, UserPlus, Users, X } from 'lucide-react';
import { Link, useLocation } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import { isAppStandalone, executeOrOpenInstall } from './util/pwaHelper';
import tokenService from './services/token.service';
import { useTheme } from './context/ThemeContext';
import { useNotifications } from './context/NotificationContext';

import LanguageSwitcher from './components/LanguageSwitcher';
import NotificationBell from './components/NotificationBell';
import HelpSupportModal from './components/HelpSupportModal';
import soundAndHaptics from './util/soundAndHaptics';
import { preload } from 'swr';
import api from './services/api';

const swrFetcher = (url) => api.get(url).then((res) => res.data).catch(() => null);

const safePreload = (url) => {
    Promise.resolve(preload(url, swrFetcher)).catch(() => null);
};

const prefetchRouteData = (route) => {
    if (route === '/users') {
        safePreload('/users');
        safePreload('/users/pending');
    } else if (route === '/companies') {
        safePreload('/companies');
    } else if (route === '/formations') {
        safePreload('/formations');
    } else if (route === '/audit') {
        safePreload('/audit');
    }
};

const LANGUAGES = [
    { code: 'es', label: 'Español' },
    { code: 'en', label: 'English' },
    { code: 'pt', label: 'Português' },
    { code: 'fr', label: 'Français' },
    { code: 'de', label: 'Deutsch' },
    { code: 'pl', label: 'Polski' },
    { code: 'bg', label: 'Български' },
    { code: 'ro', label: 'Română' },
];

/** Botón sol/luna para cambiar entre modo claro y oscuro */
function ThemeToggleButton() {
    const { isDark, toggleTheme } = useTheme();
    const handleToggle = () => {
        soundAndHaptics.playClick();
        toggleTheme();
    };
    return (
        <button
            type="button"
            onClick={handleToggle}
            aria-label={isDark ? 'Cambiar a modo claro' : 'Cambiar a modo oscuro'}
            title={isDark ? 'Modo claro' : 'Modo oscuro'}
            className="relative p-2 rounded-[20px] text-slate-700 dark:text-white hover:bg-white/50 dark:hover:bg-white/15 focus:outline-none transition-all duration-300 group"
        >
            <span
                className={`inset-0 flex items-center justify-center transition-[transform,opacity] duration-500 ${
                    isDark ? 'relative opacity-100 rotate-0 scale-100' : 'absolute opacity-0 rotate-[30deg] scale-85'
                }`}
            >
                {/* Sol */}
                <svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                    <circle cx="12" cy="12" r="5"/>
                    <line x1="12" y1="1" x2="12" y2="3"/><line x1="12" y1="21" x2="12" y2="23"/>
                    <line x1="4.22" y1="4.22" x2="5.64" y2="5.64"/><line x1="18.36" y1="18.36" x2="19.78" y2="19.78"/>
                    <line x1="1" y1="12" x2="3" y2="12"/><line x1="21" y1="12" x2="23" y2="12"/>
                    <line x1="4.22" y1="19.78" x2="5.64" y2="18.36"/><line x1="18.36" y1="5.64" x2="19.78" y2="4.22"/>
                </svg>
            </span>
            <span
                className={`inset-0 flex items-center justify-center transition-[transform,opacity] duration-500 ${
                    isDark ? 'absolute opacity-0 -rotate-[30deg] scale-85' : 'relative opacity-100 rotate-0 scale-100'
                }`}
            >
                {/* Luna */}
                <svg aria-hidden="true" xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="currentColor">
                    <path d="M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z"/>
                </svg>
            </span>
        </button>
    );
}

function AdminDropdownMenu({ isOpen, toggleMenu, closeAll, t, roles = [] }) {
    const isAdmin = roles.includes("ADMIN");
    return (
        <div className="relative dropdown-container">
            <button type="button" onClick={(e) => toggleMenu('admin', e)} className="da-nav-btn">
                <ShieldCheck size="1em" className="text-slate-600 dark:text-white/80"  aria-hidden="true"/>
                {isAdmin ? t('nav.administration', 'Administración') : t('nav.management', 'Gestión RRHH')}
                <svg aria-hidden="true" className={`w-4 h-4 ml-1 transition-transform duration-300 ${isOpen ? 'rotate-180' : ''}`} fill="none" stroke="currentColor" viewBox="0 0 24 24"><path strokeLinecap="round" strokeLinejoin="round" strokeWidth="2" d="M19 9l-7 7-7-7"></path></svg>
            </button>
            <div className={`da-nav-dropdown-container left-0 w-[240px] transition-all duration-300 origin-top-left ${isOpen ? 'opacity-100 scale-100 translate-y-0 visible' : 'opacity-0 scale-95 -translate-y-4 invisible pointer-events-none'}`}>
                <div className="py-1" role="menu">
                    <Link to="/users" className="da-nav-dropdown-item" onMouseEnter={() => prefetchRouteData('/users')} onClick={closeAll}><Users size="1em" className="text-slate-500 dark:text-white/60"  aria-hidden="true"/> {t('nav.manageUsers', 'Usuarios')}</Link>
                    {isAdmin && (
                        <Link to="/companies" className="da-nav-dropdown-item" onMouseEnter={() => prefetchRouteData('/companies')} onClick={closeAll}><Building2 size="1em" className="text-slate-500 dark:text-white/60"  aria-hidden="true"/> {t('nav.manageCompanies', 'Empresas')}</Link>
                    )}
                    <Link to="/formations" className="da-nav-dropdown-item" onMouseEnter={() => prefetchRouteData('/formations')} onClick={closeAll}><GraduationCap size="1em" className="text-slate-500 dark:text-white/60"  aria-hidden="true"/> {t('nav.manageFormations', 'Formaciones')}</Link>
                    <Link to="/analytics" className="da-nav-dropdown-item" onClick={closeAll}><TrendingUp size="1em" className="text-slate-500 dark:text-white/60"  aria-hidden="true"/> {t('nav.analytics', 'Analíticas')}</Link>
                    {isAdmin && (
                        <>
                            <Link to="/audit" className="da-nav-dropdown-item" onMouseEnter={() => prefetchRouteData('/audit')} onClick={closeAll}><ShieldCheck size="1em" className="text-slate-500 dark:text-white/60"  aria-hidden="true"/> {t('nav.audit', 'Auditoría')}</Link>
                            <Link to="/admin/cloud-settings" className="da-nav-dropdown-item" onClick={closeAll}><CloudUpload size="1em" className="text-slate-500 dark:text-white/60"  aria-hidden="true"/> {t('nav.cloudSettings', 'Ajustes de Nube')}</Link>
                        </>
                    )}
                    <div className="border-t border-slate-300/40 dark:border-white/20 my-1 mx-2"></div>
                    <Link to="/qr-generator" className="da-nav-dropdown-item" onClick={closeAll}><QrCode size="1em" className="text-slate-500 dark:text-white/60"  aria-hidden="true"/> {t('nav.qrGenerator', 'Generador QR')}</Link>
                    {isAdmin && (
                        <Link to="/docs" className="da-nav-dropdown-item" onClick={closeAll}><BookOpen size="1em" className="text-slate-500 dark:text-white/60"  aria-hidden="true"/> {t('nav.docs', 'Documentación API')}</Link>
                    )}
                </div>
            </div>
        </div>
    );
}

function UserDropdownMenu({ isOpen, toggleMenu, closeAll, username, t, onOpenSupport }) {
    return (
        <div className="relative dropdown-container">
            <button type="button" onClick={(e) => toggleMenu('user', e)} className="da-nav-btn">
                <User size="1em" className="text-slate-600 dark:text-white/80"  aria-hidden="true"/>
                {username}
                <svg aria-hidden="true" className={`w-4 h-4 ml-1 transition-transform duration-300 ${isOpen ? 'rotate-180' : ''}`} fill="none" stroke="currentColor" viewBox="0 0 24 24"><path strokeLinecap="round" strokeLinejoin="round" strokeWidth="2" d="M19 9l-7 7-7-7"></path></svg>
            </button>
            <div className={`da-nav-dropdown-container right-0 w-[230px] transition-all duration-300 origin-top-right ${isOpen ? 'opacity-100 scale-100 translate-y-0 visible' : 'opacity-0 scale-95 -translate-y-4 invisible pointer-events-none'}`}>
                <div className="py-1" role="menu">
                    <Link to="/profile" className="da-nav-dropdown-item" onClick={closeAll}><IdCard size="1em" className="text-slate-500 dark:text-white/60"  aria-hidden="true"/> {t('nav.profile', 'Mi Perfil')}</Link>
                    <button
                        type="button"
                        className="da-nav-dropdown-item w-full text-left bg-transparent border-0 cursor-pointer"
                        onClick={() => {
                            closeAll();
                            onOpenSupport();
                        }}
                    >
                        <Headset size="1em" className="text-[#8a9e22] dark:text-[#d4e84a]"  aria-hidden="true"/> {t('nav.support', 'Ayuda y Soporte')}
                    </button>
                    {!isAppStandalone() && (
                        <button
                            type="button"
                            className="da-nav-dropdown-item w-full text-left bg-transparent border-0 cursor-pointer"
                            onClick={() => {
                                closeAll();
                                void executeOrOpenInstall();
                            }}
                        >
                            <Smartphone size="1em" className="text-[#8a9e22] dark:text-[#d4e84a]"  aria-hidden="true"/> {t('pwa.menuInstall', 'Instalar Aplicación')}
                        </button>
                    )}
                    <div className="border-t border-slate-300/40 dark:border-white/20 my-1 mx-2"></div>
                    <Link to="/logout" className="da-nav-dropdown-item" onClick={closeAll}><LogOut size="1em" className="text-red-500 dark:text-red-400"  aria-hidden="true"/> {t('nav.logout', 'Salir')}</Link>
                </div>
            </div>
        </div>
    );
}

function PublicNavLinks({ t, onOpenSupport }) {
    return (
        <div className="flex flex-col lg:flex-row gap-2.5 xl:gap-4 items-center shrink-0">
            <button
                type="button"
                onClick={onOpenSupport}
                className="flex items-center justify-center gap-1.5 text-slate-600 dark:text-white/80 hover:text-slate-900 dark:hover:text-white no-underline font-medium transition-colors duration-300 bg-transparent border-0 cursor-pointer p-0 text-xs xl:text-sm whitespace-nowrap"
            >
                <Headset size="1em" className="text-[#8a9e22] dark:text-[#d4e84a]"  aria-hidden="true"/> {t('nav.support', 'Ayuda y Soporte')}
            </button>
            {!isAppStandalone() && (
                <button
                    type="button"
                    onClick={executeOrOpenInstall}
                    className="hidden xl:flex items-center justify-center gap-1.5 text-slate-600 dark:text-white/80 hover:text-slate-900 dark:hover:text-white no-underline font-medium transition-colors duration-300 bg-transparent border-0 cursor-pointer p-0 text-xs xl:text-sm whitespace-nowrap"
                >
                    <Smartphone size="1em" className="text-[#8a9e22] dark:text-[#d4e84a]"  aria-hidden="true"/> {t('pwa.menuInstall', 'Instalar App')}
                </button>
            )}
            <Link to="/register" className="flex items-center justify-center gap-1.5 text-slate-600 dark:text-white/80 hover:text-slate-900 dark:hover:text-white no-underline font-medium transition-colors duration-300 text-xs xl:text-sm whitespace-nowrap">
                <UserPlus size="1em"  aria-hidden="true"/> {t('nav.register', 'Solicitar Registro')}
            </Link>
            <Link to="/login" className="flex items-center justify-center gap-1.5 text-slate-600 dark:text-white/80 hover:text-slate-900 dark:hover:text-white no-underline font-medium transition-colors duration-300 text-xs xl:text-sm whitespace-nowrap">
                <LogIn size="1em"  aria-hidden="true"/> {t('nav.login', 'Iniciar Sesión')}
            </Link>
        </div>
    );
}

function MobileMenuDrawer({ isOpen, roles, user, username, mobileLangOpen, toggleMobileLang, currentLangCode, closeAll, t, i18n, onOpenSupport }) {
    return (
        <div className={`lg:hidden transition-all duration-500 ease-in-out w-full rounded-b-[40px] ${!isOpen ? 'max-h-0 opacity-0 overflow-hidden' : 'max-h-[calc(100dvh-5.5rem-env(safe-area-inset-top,0px)-env(safe-area-inset-bottom,0px))] opacity-100 bg-white/45 dark:bg-slate-900/65 backdrop-blur-3xl border-t border-white/60 dark:border-white/10 shadow-[0_16px_40px_rgba(0,0,0,0.18)] overflow-y-auto'}`}>
            <div className="px-6 pt-4 pb-12 space-y-2">
                {(roles.includes("ADMIN") || roles.includes("HR_MANAGER")) && (
                    <div className="py-2 border-b border-slate-300/40 dark:border-white/10 mb-3">
                        <div className="text-[10px] font-extrabold text-slate-500 dark:text-white/40 mb-3 uppercase tracking-widest">
                            {roles.includes("ADMIN") ? t('nav.administration', 'Administración') : t('nav.management', 'Gestión RRHH')}
                        </div>
                        <div className="space-y-1">
                            <Link to="/users" className="da-nav-dropdown-item" onTouchStart={() => prefetchRouteData('/users')} onMouseEnter={() => prefetchRouteData('/users')} onClick={closeAll}><Users size="1em" className="text-slate-500 dark:text-white/60"  aria-hidden="true"/> {t('nav.manageUsers', 'Usuarios')}</Link>
                            {roles.includes("ADMIN") && (
                                <Link to="/companies" className="da-nav-dropdown-item" onTouchStart={() => prefetchRouteData('/companies')} onMouseEnter={() => prefetchRouteData('/companies')} onClick={closeAll}><Building2 size="1em" className="text-slate-500 dark:text-white/60"  aria-hidden="true"/> {t('nav.manageCompanies', 'Empresas')}</Link>
                            )}
                            <Link to="/formations" className="da-nav-dropdown-item" onTouchStart={() => prefetchRouteData('/formations')} onMouseEnter={() => prefetchRouteData('/formations')} onClick={closeAll}><GraduationCap size="1em" className="text-slate-500 dark:text-white/60"  aria-hidden="true"/> {t('nav.manageFormations', 'Formaciones')}</Link>
                            <Link to="/analytics" className="da-nav-dropdown-item" onClick={closeAll}><TrendingUp size="1em" className="text-slate-500 dark:text-white/60"  aria-hidden="true"/> {t('nav.analytics', 'Analíticas')}</Link>
                            {roles.includes("ADMIN") && (
                                <>
                                    <Link to="/audit" className="da-nav-dropdown-item" onTouchStart={() => prefetchRouteData('/audit')} onMouseEnter={() => prefetchRouteData('/audit')} onClick={closeAll}><ShieldCheck size="1em" className="text-slate-500 dark:text-white/60"  aria-hidden="true"/> {t('nav.audit', 'Auditoría')}</Link>
                                    <Link to="/admin/cloud-settings" className="da-nav-dropdown-item" onClick={closeAll}><CloudUpload size="1em" className="text-slate-500 dark:text-white/60"  aria-hidden="true"/> {t('nav.cloudSettings', 'Ajustes de Nube')}</Link>
                                </>
                            )}
                            <div className="border-t border-slate-300/40 dark:border-white/20 my-1 mx-2"></div>
                            <Link to="/qr-generator" className="da-nav-dropdown-item" onClick={closeAll}><QrCode size="1em" className="text-slate-500 dark:text-white/60"  aria-hidden="true"/> {t('nav.qrGenerator', 'Generador QR')}</Link>
                            {roles.includes("ADMIN") && (
                                <Link to="/docs" className="da-nav-dropdown-item" onClick={closeAll}><BookOpen size="1em" className="text-slate-500 dark:text-white/60"  aria-hidden="true"/> {t('nav.docs', 'Documentación API')}</Link>
                            )}
                        </div>
                    </div>
                )}
                <div className="flex flex-col gap-2 py-2">
                    {!user ? (
                        <div className="flex flex-col gap-2">
                            <button
                                type="button"
                                className="da-nav-dropdown-item w-full text-left bg-transparent border-0 cursor-pointer"
                                onClick={() => {
                                    closeAll();
                                    onOpenSupport();
                                }}
                            >
                                <Headset size="1em" className="text-[#8a9e22] dark:text-[#d4e84a]"  aria-hidden="true"/> {t('nav.support', 'Ayuda y Soporte')}
                            </button>
                            {!isAppStandalone() && (
                                <button
                                    type="button"
                                    className="da-nav-dropdown-item w-full text-left bg-transparent border-0 cursor-pointer"
                                    onClick={() => {
                                        closeAll();
                                        void executeOrOpenInstall();
                                    }}
                                >
                                    <Smartphone size="1em" className="text-[#8a9e22] dark:text-[#d4e84a]"  aria-hidden="true"/> {t('pwa.menuInstall', 'Instalar Aplicación')}
                                </button>
                            )}
                            <Link to="/register" className="da-nav-dropdown-item" onClick={closeAll}><UserPlus size="1em" className="text-slate-500 dark:text-white/60"  aria-hidden="true"/> {t('nav.register', 'Solicitar Registro')}</Link>
                            <Link to="/login" className="flex items-center gap-3 px-[18px] py-[10px] my-1 text-[0.95rem] bg-[#b3c34c] text-slate-900 rounded-[20px] font-semibold shadow-md" onClick={closeAll}><LogIn size="1em"  aria-hidden="true"/> {t('nav.login', 'Iniciar Sesión')}</Link>
                        </div>
                    ) : (
                        <div className="border-t border-slate-300/40 dark:border-white/10 pt-4 mt-2">
                            <div className="text-[10px] font-extrabold text-slate-500 dark:text-white/40 mb-3 uppercase tracking-widest">{username}</div>
                            <div className="space-y-1">
                                {!roles.includes("ADMIN") && (
                                    <>
                                        <Link to="/checkin" className="da-nav-dropdown-item font-semibold text-[#73841e] dark:text-[#d4e84a]" onClick={closeAll}><QrCode size="1em" className="text-[#73841e] dark:text-[#d4e84a]"  aria-hidden="true"/> {t('nav.checkin', 'Fichar con QR')}</Link>
                                        <Link to="/dashboard" className="da-nav-dropdown-item" onClick={closeAll}><GraduationCap size="1em" className="text-slate-500 dark:text-white/60"  aria-hidden="true"/> {t('nav.myFormations', 'Mis Formaciones')}</Link>
                                    </>
                                )}
                                <Link to="/profile" className="da-nav-dropdown-item" onClick={closeAll}><IdCard size="1em" className="text-slate-500 dark:text-white/60"  aria-hidden="true"/> {t('nav.profile', 'Mi Perfil')}</Link>
                                <button
                                    type="button"
                                    className="da-nav-dropdown-item w-full text-left bg-transparent border-0 cursor-pointer"
                                    onClick={() => {
                                        closeAll();
                                        onOpenSupport();
                                    }}
                                >
                                    <Headset size="1em" className="text-[#8a9e22] dark:text-[#d4e84a]"  aria-hidden="true"/> {t('nav.support', 'Ayuda y Soporte')}
                                </button>
                                {!isAppStandalone() && (
                                    <button
                                        type="button"
                                        className="da-nav-dropdown-item w-full text-left bg-transparent border-0 cursor-pointer"
                                        onClick={() => {
                                            closeAll();
                                            void executeOrOpenInstall();
                                        }}
                                    >
                                        <Smartphone size="1em" className="text-[#8a9e22] dark:text-[#d4e84a]"  aria-hidden="true"/> {t('pwa.menuInstall', 'Instalar Aplicación')}
                                    </button>
                                )}
                                <div className="border-t border-slate-300/40 dark:border-white/20 my-1 mx-2"></div>
                                <Link to="/logout" className="da-nav-dropdown-item" onClick={closeAll}><LogOut size="1em" className="text-red-500 dark:text-red-400"  aria-hidden="true"/> {t('nav.logout', 'Salir')}</Link>
                            </div>
                        </div>
                    )}

                    <div className="pt-4 flex flex-col border-t border-slate-300/40 dark:border-white/10 mt-2">
                        <div className="flex items-center justify-between w-full">
                            <LanguageSwitcher
                                isMobile={true}
                                isOpen={mobileLangOpen}
                                onToggle={toggleMobileLang}
                            />
                            <ThemeToggleButton />
                        </div>
                        <div className={`w-full transition-all duration-300 overflow-hidden ${mobileLangOpen ? 'max-h-60 mt-3 opacity-100' : 'max-h-0 opacity-0'}`}>
                            <div className="bg-white/30 dark:bg-white/5 backdrop-blur-md rounded-2xl p-2 space-y-1 border border-slate-300/50 dark:border-white/10 max-h-48 overflow-y-auto [&::-webkit-scrollbar]:hidden [-ms-overflow-style:none] [scrollbar-width:none]">
                                {LANGUAGES.map(({ code, label }) => {
                                    const isSelected = currentLangCode === code;
                                    return (
                                        <button
                                            key={code}
                                            type="button"
                                            onClick={() => {
                                                i18n.changeLanguage(code);
                                                closeAll();
                                            }}
                                            className={`flex items-center gap-3 px-[18px] py-[10px] my-1 text-[0.95rem] font-medium text-slate-800 dark:text-white rounded-[20px] hover:bg-white/50 dark:hover:bg-white/15 transition-all duration-300 w-full text-left cursor-pointer border-0 ${isSelected ? 'bg-white/60 dark:bg-white/20 font-bold shadow-xs' : 'bg-transparent'}`}
                                        >
                                            <span>{label}</span>
                                            {isSelected && <Check size="1em" className="text-[#73841e] dark:text-[#b3c34c] text-xs ml-auto"  aria-hidden="true"/>}
                                        </button>
                                    );
                                })}
                            </div>
                        </div>
                    </div>
                </div>
            </div>
        </div>
    );
}

function MobileNotificationDrawer({ isOpen, t }) {
    const { notifications, clearAll } = useNotifications();
    return (
        <div className={`lg:hidden transition-all duration-500 ease-in-out w-full rounded-b-[40px] ${!isOpen ? 'max-h-0 opacity-0 overflow-hidden' : 'max-h-[calc(100dvh-5.5rem-env(safe-area-inset-top,0px)-env(safe-area-inset-bottom,0px))] opacity-100 bg-white/45 dark:bg-slate-900/65 backdrop-blur-3xl border-t border-white/60 dark:border-white/10 shadow-[0_16px_40px_rgba(0,0,0,0.18)] overflow-y-auto shadow-[inset_0_1px_1px_rgba(255,255,255,0.4)]'}`}>
            <div className="px-6 pt-3 pb-6">
                <div className="flex justify-between items-center pb-2 border-b border-slate-300/40 dark:border-white/10 mb-3">
                    <span className="text-[11px] font-extrabold text-slate-800 dark:text-white uppercase tracking-widest flex items-center gap-1.5">
                        <Bell size="1em" className="text-[#73841e] dark:text-[#d4e157] text-xs"  aria-hidden="true"/>
                        {t('notifications.title', 'Notificaciones')}
                    </span>
                    {notifications.length > 0 && (
                        <button
                            type="button"
                            className="text-[10px] text-slate-500 hover:text-slate-900 dark:text-white/60 dark:hover:text-white transition-colors uppercase font-bold cursor-pointer bg-transparent border-0"
                            onClick={clearAll}
                        >
                            {t('notifications.clearAll', 'Limpiar todo')}
                        </button>
                    )}
                </div>
                <div className="space-y-2">
                    {notifications.length === 0 ? (
                        <div className="text-center py-6">
                            <Bell className="mx-auto mb-2 text-slate-400 dark:text-white/30" size={28}  aria-hidden="true"/>
                            <p className="text-xs text-slate-600 dark:text-white/60 font-medium m-0">{t('notifications.empty', 'Sin notificaciones')}</p>
                        </div>
                    ) : (
                        notifications.map(n => (
                            <div 
                                key={n.id} 
                                className={`block px-4 py-3 rounded-2xl border transition-colors ${!n.read ? 'bg-white/60 dark:bg-white/15 text-slate-900 dark:text-white border-slate-200/80 dark:border-white/10 shadow-xs' : 'bg-white/30 dark:bg-white/5 text-slate-700 dark:text-white/70 border-slate-200/40 dark:border-white/5'}`}
                            >
                                <div className={`text-xs mb-1 leading-snug break-words ${!n.read ? 'font-bold text-slate-900 dark:text-white' : 'font-medium'}`}>
                                    {n.text}
                                </div>
                                <div className="text-[10px] text-slate-400 dark:text-white/40">
                                    {new Date(n.timestamp).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })}
                                </div>
                            </div>
                        ))
                    )}
                </div>
            </div>
        </div>
    );
}

export default function AppNavbar() {
    const { t, i18n } = useTranslation();
    useLocation();
    const user = tokenService.getUser();
    const roles = user?.roles || [];
    const username = user?.username || "";

    const [openMenu, setOpenMenu] = useState(null);
    const [mobileLangOpen, setMobileLangOpen] = useState(false);
    const [isSupportOpen, setIsSupportOpen] = useState(false);
    const navRef = useRef(null);

    const currentLangCode = i18n.resolvedLanguage || 'es';

    const toggleMenu = (menuName, e) => {
        if (e) e.stopPropagation();
        soundAndHaptics.playClick();
        setOpenMenu(prev => prev === menuName ? null : menuName);
        setMobileLangOpen(false);
    };

    const toggleMobileLang = (e) => {
        if (e) e.stopPropagation();
        soundAndHaptics.playClick();
        setMobileLangOpen(prev => !prev);
    };

    const closeAll = () => {
        setOpenMenu(null);
        setMobileLangOpen(false);
    };

    useEffect(() => {
        const handleClickOutside = (event) => {
            if (navRef.current && !navRef.current.contains(event.target)) {
                closeAll();
            }
        };
        document.addEventListener('click', handleClickOutside);
        document.addEventListener('touchstart', handleClickOutside, { passive: true });
        return () => {
            document.removeEventListener('click', handleClickOutside);
            document.removeEventListener('touchstart', handleClickOutside);
        };
    }, []);

    const isAdminOpen = openMenu === 'admin';
    const isUserOpen = openMenu === 'user';
    const isLangOpen = openMenu === 'lang';
    const isNotifOpen = openMenu === 'notif';
    const isNavMobileOpen = openMenu === 'menu';
    const isMobileDrawerOpen = isNavMobileOpen || isNotifOpen;

    useEffect(() => {
        if (isMobileDrawerOpen) {
            document.body.setAttribute('data-mobile-menu-open', 'true');
        } else {
            document.body.removeAttribute('data-mobile-menu-open');
        }
        return () => {
            document.body.removeAttribute('data-mobile-menu-open');
        };
    }, [isMobileDrawerOpen]);

    return (
        <>
            <nav
                ref={navRef}
                className={`sticky ${isMobileDrawerOpen ? 'z-50' : 'z-40'} mx-auto w-[calc(100%-24px)] lg:w-[calc(100%-48px)] max-w-[1440px] mb-6 sm:mb-8 rounded-[40px] bg-white/45 dark:bg-slate-900/50 backdrop-blur-3xl border border-white/65 dark:border-white/10 border-t-white/85 dark:border-t-white/20 shadow-[0_12px_40px_rgba(15,23,42,0.08),inset_0_1px_1.5px_rgba(255,255,255,0.85)] dark:shadow-[0_16px_40px_rgba(0,0,0,0.45),inset_0_1px_1px_rgba(255,255,255,0.1)] transition-all duration-300 da-navbar-sticky ${isMobileDrawerOpen ? 'overflow-hidden lg:overflow-visible' : 'lg:overflow-visible'}`}
            >
                <div className="w-full px-3.5 sm:px-6 lg:px-8">
                    <div className="flex justify-between items-center h-[58px] sm:h-[64px]">
                        <div className="flex items-center min-w-0 flex-1">
                            <Link to="/" className="flex items-center gap-2.5 sm:gap-3 group text-slate-800 dark:text-white hover:text-slate-950 dark:hover:text-white no-underline shrink-0" onClick={closeAll}>
                                <div className="w-8 h-8 sm:w-10 sm:h-10 rounded-full overflow-hidden flex items-center justify-center shadow-[0_2px_5px_rgba(0,0,0,0.12)] group-hover:scale-105 transition-transform duration-300 shrink-0 bg-white/40 dark:bg-white/10 backdrop-blur-md">
                                    <img src="/logo.png" alt={t('common.companyLogo', 'Logo de la empresa')} className="w-[48px] h-[48px] sm:w-[60px] sm:h-[60px] object-cover" />
                                </div>
                                <span className="text-[1.25rem] lg:text-[1.4rem] font-semibold tracking-tight hidden lg:block whitespace-nowrap text-slate-800 dark:text-white">
                                    Distribution Academy
                                </span>
                                <div className="flex flex-col justify-center leading-none lg:hidden shrink-0">
                                    <span className="text-[11.5px] sm:text-sm font-bold tracking-tight text-slate-800 dark:text-white whitespace-nowrap">
                                        Distribution
                                    </span>
                                    <span className="text-[8.5px] sm:text-[10px] font-extrabold text-[#7a8a18] dark:text-[#d4e157] tracking-widest uppercase mt-0.5">
                                        Academy
                                    </span>
                                </div>
                            </Link>
                            {(roles.includes("ADMIN") || roles.includes("HR_MANAGER")) && (
                                <div className="hidden lg:flex ml-4 xl:ml-8 shrink-0">
                                    <AdminDropdownMenu
                                        isOpen={isAdminOpen}
                                        toggleMenu={toggleMenu}
                                        closeAll={closeAll}
                                        t={t}
                                        roles={roles}
                                    />
                                </div>
                            )}
                        </div>

                        <div className="hidden lg:flex lg:items-center lg:space-x-2 xl:space-x-3 shrink-0">
                            {!user ? (
                                <PublicNavLinks t={t} onOpenSupport={() => setIsSupportOpen(true)} />
                            ) : (
                                <>
                                    <div className="text-white list-none">
                                        <NotificationBell
                                            isOpen={isNotifOpen}
                                            onToggle={(e) => toggleMenu('notif', e)}
                                        />
                                    </div>
                                    <UserDropdownMenu
                                        isOpen={isUserOpen}
                                        toggleMenu={toggleMenu}
                                        closeAll={closeAll}
                                        username={username}
                                        t={t}
                                        onOpenSupport={() => setIsSupportOpen(true)}
                                    />
                                </>
                            )}
                            <div className="text-white ml-2 list-none">
                                <LanguageSwitcher
                                    isMobile={false}
                                    isOpen={isLangOpen}
                                    onToggle={(e) => toggleMenu('lang', e)}
                                />
                            </div>
                            <ThemeToggleButton />
                        </div>

                        {/* Mobile Hamburger & Bell Toggle */}
                        <div className="flex items-center space-x-1 sm:space-x-2 lg:hidden">
                            {user && (
                                <NotificationBell
                                    isMobile={true}
                                    isOpen={isNotifOpen}
                                    onToggle={(e) => toggleMenu('notif', e)}
                                />
                            )}
                            <button type="button"
                                onClick={(e) => toggleMenu('menu', e)}
                                aria-label={t('nav.toggleMenu', 'Toggle navigation')}
                                aria-expanded={isNavMobileOpen}
                                className="mobile-menu-btn p-2 rounded-[20px] text-slate-700 dark:text-white hover:bg-white/40 dark:hover:bg-white/20 focus:outline-none transition-colors"
                            >
                                {!isNavMobileOpen ? <Menu size="1em" className="h-5 w-5 sm:h-6 sm:w-6"  aria-hidden="true"/> : <X size="1em" className="h-5 w-5 sm:h-6 sm:w-6"  aria-hidden="true"/>}
                            </button>
                        </div>
                    </div>
                </div>

                <MobileMenuDrawer
                    isOpen={isNavMobileOpen}
                    roles={roles}
                    user={user}
                    username={username}
                    mobileLangOpen={mobileLangOpen}
                    toggleMobileLang={toggleMobileLang}
                    currentLangCode={currentLangCode}
                    closeAll={closeAll}
                    t={t}
                    i18n={i18n}
                    onOpenSupport={() => setIsSupportOpen(true)}
                />

                <MobileNotificationDrawer
                    isOpen={isNotifOpen}
                    t={t}
                />
            </nav>

            <HelpSupportModal
                isOpen={isSupportOpen}
                onClose={() => setIsSupportOpen(false)}
            />
        </>
    );
}