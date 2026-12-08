import React, { useState, useEffect, useRef } from 'react';
import { GraduationCap, Home, QrCode, TrendingUp, User } from 'lucide-react';
import { NavLink, useLocation, useNavigate } from 'react-router-dom';
import { LazyMotion, domAnimation, m } from 'framer-motion';
import { useTranslation } from 'react-i18next';
import tokenService from '../services/token.service';
import soundAndHaptics from '../util/soundAndHaptics';

const DRAG_THRESHOLD_PX = 6;

function extractUserRoles(user) {
    if (Array.isArray(user?.roles)) {
        return user.roles;
    }
    if (user?.authority?.authority) {
        return [user.authority.authority];
    }
    if (user?.authority) {
        return [user.authority];
    }
    return [];
}

function getNavigationItems(roles, t) {
    const isAdmin = roles.includes('ADMIN');
    const isHR = roles.includes('HR_MANAGER');

    if (isAdmin) {
        return [
            {
                to: '/',
                icon: Home,
                label: t('nav.home', 'Inicio'),
                exact: true
            },
            {
                to: '/formations',
                icon: GraduationCap,
                label: t('nav.formations', 'Formaciones')
            },
            {
                to: '/qr-generator',
                icon: QrCode,
                label: t('nav.qrGenerator', 'QR Aula')
            },
            {
                to: '/profile',
                icon: User,
                label: t('nav.profile', 'Perfil')
            }
        ];
    }

    if (isHR) {
        return [
            {
                to: '/',
                icon: Home,
                label: t('nav.home', 'Inicio'),
                exact: true
            },
            {
                to: '/formations',
                icon: GraduationCap,
                label: t('nav.formations', 'Formaciones')
            },
            {
                to: '/analytics',
                icon: TrendingUp,
                label: t('nav.analytics', 'Analíticas')
            },
            {
                to: '/profile',
                icon: User,
                label: t('nav.profile', 'Perfil')
            }
        ];
    }

    // Empleados y alumnos estándar
    return [
        {
            to: '/',
            icon: Home,
            label: t('nav.home', 'Inicio'),
            exact: true
        },
        {
            to: '/checkin',
            icon: QrCode,
            label: t('nav.checkin', 'Fichar')
        },
        {
            to: '/dashboard',
            icon: GraduationCap,
            label: t('nav.myFormations', 'Mis Cursos')
        },
        {
            to: '/profile',
            icon: User,
            label: t('nav.profile', 'Perfil')
        }
    ];
}

function computeTabIndexFromClientX(clientX, rect, itemCount) {
    if (!rect || rect.width <= 0 || itemCount <= 0) {
        return 0;
    }
    const relX = Math.max(0, Math.min(rect.width - 1, clientX - rect.left));
    return Math.min(itemCount - 1, Math.floor((relX / rect.width) * itemCount));
}

function computeLensOffsetPx(clientX, rect, itemCount, grabOffsetPx) {
    if (!rect || rect.width <= 0 || itemCount <= 0) {
        return 0;
    }
    const tabWidth = rect.width / itemCount;
    const maxOffset = rect.width - tabWidth;
    const rawOffset = clientX - rect.left - grabOffsetPx;
    return Math.max(0, Math.min(maxOffset, rawOffset));
}

function getTabIconScaleClass(isMagnified, isActive) {
    if (isMagnified) {
        return 'scale-125 -translate-y-0.5';
    }
    if (isActive) {
        return 'scale-110';
    }
    return '';
}

export default function BottomTabBar() {
    const { t } = useTranslation();
    const location = useLocation();
    const navigate = useNavigate();
    const [user, setUser] = useState(() => tokenService.getUser());

    const trackRef = useRef(null);
    const dragStateRef = useRef({
        active: false,
        moved: false,
        pointerId: null,
        startX: 0,
        grabOffsetPx: 0,
        lastHoverIdx: -1
    });
    const justDraggedRef = useRef(false);

    const [isPressed, setIsPressed] = useState(false);
    const [isScrubbing, setIsScrubbing] = useState(false);
    const [dragX, setDragX] = useState(null);
    const [hoverIndex, setHoverIndex] = useState(null);

    useEffect(() => {
        const handleAuthChange = () => {
            setUser(tokenService.getUser());
        };
        window.addEventListener('storage', handleAuthChange);
        window.addEventListener('auth-change', handleAuthChange);
        return () => {
            window.removeEventListener('storage', handleAuthChange);
            window.removeEventListener('auth-change', handleAuthChange);
        };
    }, []);

    const roles = extractUserRoles(user);
    const navItems = getNavigationItems(roles, t);

    const activeIndex = navItems.findIndex((item) =>
        item.exact
            ? location.pathname === item.to
            : location.pathname.startsWith(item.to)
    );

    if (!user) {
        return null;
    }

    const highlightedIndex = isScrubbing && hoverIndex !== null ? hoverIndex : activeIndex;
    const showCapsule = highlightedIndex >= 0 || isScrubbing;

    const resetGestureState = () => {
        dragStateRef.current.active = false;
        dragStateRef.current.pointerId = null;
        setIsPressed(false);
        setIsScrubbing(false);
        setDragX(null);
        setHoverIndex(null);
    };

    const handlePointerDown = (e) => {
        if (e.button !== undefined && e.button !== 0) {
            return;
        }
        const rect = trackRef.current?.getBoundingClientRect();
        const itemCount = navItems.length;
        const startIdx = computeTabIndexFromClientX(e.clientX, rect, itemCount);
        const tabWidth = rect && rect.width > 0 ? rect.width / itemCount : 0;
        const currentCapsuleLeft = (activeIndex >= 0 ? activeIndex : startIdx) * tabWidth;
        const pointerRelX = rect ? e.clientX - rect.left : 0;
        const grabOffsetPx = Math.max(0, Math.min(tabWidth, pointerRelX - currentCapsuleLeft));

        dragStateRef.current = {
            active: true,
            moved: false,
            pointerId: e.pointerId ?? null,
            startX: e.clientX,
            grabOffsetPx: tabWidth > 0 ? grabOffsetPx : 0,
            lastHoverIdx: startIdx
        };
        justDraggedRef.current = false;
        setIsPressed(true);
    };

    const handlePointerMove = (e) => {
        const state = dragStateRef.current;
        if (!state.active) {
            return;
        }
        const deltaX = Math.abs(e.clientX - state.startX);
        if (!state.moved && deltaX < DRAG_THRESHOLD_PX) {
            return;
        }

        if (!state.moved) {
            state.moved = true;
            setIsScrubbing(true);
            if (trackRef.current && typeof trackRef.current.setPointerCapture === 'function' && state.pointerId !== null) {
                try {
                    trackRef.current.setPointerCapture(state.pointerId);
                } catch {
                    // Ignore in environments without active pointer capture
                }
            }
        }

        const rect = trackRef.current?.getBoundingClientRect();
        const nextIdx = computeTabIndexFromClientX(e.clientX, rect, navItems.length);
        const nextOffsetPx = computeLensOffsetPx(e.clientX, rect, navItems.length, state.grabOffsetPx);

        setDragX(nextOffsetPx);
        setHoverIndex(nextIdx);

        if (nextIdx !== state.lastHoverIdx) {
            state.lastHoverIdx = nextIdx;
            soundAndHaptics.vibrateLight?.();
        }
    };

    const handlePointerUp = (e) => {
        const state = dragStateRef.current;
        if (!state.active) {
            return;
        }
        const didMove = state.moved;
        const rect = trackRef.current?.getBoundingClientRect();
        const targetIdx = didMove
            ? computeTabIndexFromClientX(e.clientX, rect, navItems.length)
            : state.lastHoverIdx;

        if (didMove) {
            justDraggedRef.current = true;
            setTimeout(() => {
                justDraggedRef.current = false;
            }, 60);
        }

        resetGestureState();

        if (didMove && targetIdx >= 0 && targetIdx < navItems.length) {
            soundAndHaptics.playClick();
            const targetRoute = navItems[targetIdx].to;
            if (targetIdx !== activeIndex) {
                Promise.resolve(navigate(targetRoute)).catch(() => {});
            }
        }
    };

    const handlePointerCancel = () => {
        if (dragStateRef.current.active) {
            resetGestureState();
        }
    };

    const handleTabClick = (e) => {
        if (justDraggedRef.current) {
            e.preventDefault();
            return;
        }
        soundAndHaptics.playClick();
    };

    const capsuleTargetX = isScrubbing && dragX !== null
        ? dragX
        : `${Math.max(0, highlightedIndex) * 100}%`;

    const isLensExpanded = isScrubbing || isPressed;

    return (
        <LazyMotion features={domAnimation}>
            <nav
                className="da-bottom-tab-bar md:hidden fixed bottom-[max(0.75rem,env(safe-area-inset-bottom))] inset-x-3 sm:inset-x-6 max-w-md mx-auto z-40 rounded-full p-1 transition-transform duration-300"
                aria-label={t('nav.bottomNavAria', 'Navegación inferior móvil')}
            >
                <div
                    ref={trackRef}
                    data-testid="bottom-tab-track"
                    onPointerDown={handlePointerDown}
                    onPointerMove={handlePointerMove}
                    onPointerUp={handlePointerUp}
                    onPointerCancel={handlePointerCancel}
                    style={{ touchAction: 'pan-y' }}
                    className="relative flex items-center justify-between w-full select-none"
                >
                    {showCapsule && (
                        <m.div
                            data-testid="bottom-tab-capsule"
                            aria-hidden="true"
                            initial={false}
                            animate={{
                                x: capsuleTargetX,
                                scale: isLensExpanded ? 1.12 : 1,
                                y: isScrubbing ? -2 : 0
                            }}
                            transition={
                                isScrubbing
                                    ? {
                                        x: { type: 'spring', stiffness: 900, damping: 45, mass: 0.35 },
                                        scale: { type: 'spring', stiffness: 520, damping: 28 },
                                        y: { type: 'spring', stiffness: 520, damping: 28 }
                                    }
                                    : { type: 'spring', stiffness: 430, damping: 32, mass: 0.8 }
                            }
                            style={{ width: `${100 / navItems.length}%` }}
                            className={`absolute top-0.5 bottom-0.5 left-0 rounded-full pointer-events-none z-0 overflow-hidden ${
                                isLensExpanded ? 'da-tab-lens-active' : 'da-tab-sliding-capsule'
                            }`}
                        >
                            {isLensExpanded && (
                                <div className="absolute inset-0 bg-gradient-to-b from-white/45 via-transparent to-transparent dark:from-white/20 pointer-events-none rounded-full" />
                            )}
                        </m.div>
                    )}

                    {navItems.map((item, idx) => {
                        const Icon = item.icon;
                        const isActive = idx === activeIndex;
                        const isMagnified = isScrubbing && idx === hoverIndex;
                        const isHighlighted = isMagnified || (!isScrubbing && isActive);
                        const iconScaleClass = getTabIconScaleClass(isMagnified, isActive);

                        return (
                            <NavLink
                                key={item.to}
                                to={item.to}
                                onClick={handleTabClick}
                                draggable={false}
                                className={`relative z-10 flex-1 flex flex-col items-center justify-center py-2 px-1 rounded-full no-underline select-none transition-all duration-200 ${
                                    isHighlighted
                                        ? 'text-[#73841e] dark:text-[#d4e84a] da-tab-active-glow font-bold'
                                        : 'text-slate-600 dark:text-slate-400 hover:text-slate-900 dark:hover:text-white'
                                } ${isMagnified ? 'scale-105' : ''}`}
                                title={item.label}
                            >
                                <div className="relative flex items-center justify-center">
                                    <Icon className={`text-base sm:text-lg transition-transform duration-150 ${iconScaleClass}`} />
                                </div>
                                <span className={`text-[10px] sm:text-[11px] font-semibold mt-0.5 tracking-tight leading-none transition-transform duration-150 ${
                                    isMagnified ? 'scale-105' : ''
                                }`}>
                                    {item.label}
                                </span>
                            </NavLink>
                        );
                    })}
                </div>
            </nav>
        </LazyMotion>
    );
}
