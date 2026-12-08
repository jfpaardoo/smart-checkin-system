import React, { useState, useEffect, useRef } from "react";
import { RefreshCw, Rocket, X } from 'lucide-react';
import { useTranslation } from "react-i18next";
import { AnimatePresence, LazyMotion, domAnimation, m } from "framer-motion";
import { checkLatestBuildTime } from "../util/pwaHelper";

function setupSwLifecycle({ onWaitingWorker, isMountedRef }) {
  let activeRegistration = null;
  let installingWorker = null;

  const handleWorkerStateChange = () => {
    if (installingWorker?.state === 'installed' && navigator.serviceWorker.controller) {
      onWaitingWorker(installingWorker);
    }
  };

  const handleUpdateFound = () => {
    if (!activeRegistration) return;
    if (installingWorker) {
      installingWorker.removeEventListener('statechange', handleWorkerStateChange);
    }
    installingWorker = activeRegistration.installing;
    if (!installingWorker) return;
    installingWorker.addEventListener('statechange', handleWorkerStateChange);
  };

  navigator.serviceWorker.register('/sw.js').then((registration) => {
    if (!isMountedRef.current) return;
    activeRegistration = registration;

    if (registration.waiting) {
      onWaitingWorker(registration.waiting);
    }

    registration.addEventListener('updatefound', handleUpdateFound);
  }).catch((err) => {
    console.warn("ServiceWorker registration error:", err);
  });

  return {
    checkForUpdates: () => {
      if (activeRegistration) {
        activeRegistration.update().catch(() => {});
      }
    },
    cleanup: () => {
      if (activeRegistration) {
        activeRegistration.removeEventListener('updatefound', handleUpdateFound);
      }
      if (installingWorker) {
        installingWorker.removeEventListener('statechange', handleWorkerStateChange);
      }
    }
  };
}

export default function PwaUpdateNotification() {
  const { t } = useTranslation();
  const [updateAvailable, setUpdateAvailable] = useState(false);
  const [isUpdating, setIsUpdating] = useState(false);
  const [dismissed, setDismissed] = useState(false);
  const waitingWorkerRef = useRef(null);
  const currentBuildTimeRef = useRef(null);

  // 1. Verificación de version.json periódica y al volver a enfocar la app
  useEffect(() => {
    let isMounted = true;

    const checkVersion = async () => {
      try {
        const latestBuild = await checkLatestBuildTime();
        if (!latestBuild) return;

        if (!currentBuildTimeRef.current) {
          currentBuildTimeRef.current = latestBuild;
        } else if (latestBuild !== currentBuildTimeRef.current && isMounted) {
          setUpdateAvailable(true);
          setDismissed(false);
        }
      } catch (err) {
        console.debug("PWA version check network info:", err);
      }
    };

    // Comprobar al iniciar
    void checkVersion();

    const handleVisibility = () => {
      if (document.visibilityState === 'visible') {
        void checkVersion();
      }
    };

    document.addEventListener('visibilitychange', handleVisibility);
    const interval = setInterval(checkVersion, 5 * 60 * 1000); // cada 5 minutos

    return () => {
      isMounted = false;
      document.removeEventListener('visibilitychange', handleVisibility);
      clearInterval(interval);
    };
  }, []);

  // 2. Detección por Service Worker Lifecycle
  useEffect(() => {
    if (!('serviceWorker' in navigator)) return undefined;

    const isMountedRef = { current: true };
    let refreshing = false;

    const swWatcher = setupSwLifecycle({
      isMountedRef,
      onWaitingWorker: (worker) => {
        waitingWorkerRef.current = worker;
        setUpdateAvailable(true);
        setDismissed(false);
      }
    });

    const handleControllerChange = () => {
      if (!refreshing) {
        refreshing = true;
        window.location.reload();
      }
    };

    const handleVisibilityChange = () => {
      if (document.visibilityState === 'visible') {
        swWatcher.checkForUpdates();
      }
    };

    navigator.serviceWorker.addEventListener('controllerchange', handleControllerChange);
    document.addEventListener('visibilitychange', handleVisibilityChange);
    const intervalId = setInterval(swWatcher.checkForUpdates, 10 * 60 * 1000);

    return () => {
      isMountedRef.current = false;
      navigator.serviceWorker.removeEventListener('controllerchange', handleControllerChange);
      document.removeEventListener('visibilitychange', handleVisibilityChange);
      swWatcher.cleanup();
      clearInterval(intervalId);
    };
  }, []);

  const handleApplyUpdate = async () => {
    setIsUpdating(true);
    try {
      if ('caches' in window) {
        const keys = await window.caches.keys();
        await Promise.all(keys.map(key => window.caches.delete(key)));
      }
      if (waitingWorkerRef.current) {
        waitingWorkerRef.current.postMessage({ type: 'SKIP_WAITING' });
      }
    } catch (e) {
      console.warn("Error purging caches on update:", e);
    } finally {
      window.location.href = window.location.href.split('?')[0] + '?t=' + Date.now();
    }
  };

  return (
    <LazyMotion features={domAnimation}>
      <AnimatePresence>
        {updateAvailable && !dismissed && (
          <m.div
            key="pwa-update-toast"
            initial={{ opacity: 0, y: 24, scale: 0.96 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: 16, scale: 0.96 }}
            transition={{ type: "spring", stiffness: 420, damping: 28 }}
            className="fixed bottom-5 left-4 right-4 sm:left-auto sm:right-6 z-[99999] flex justify-center transform-gpu"
          >
            <div
              className="w-full max-w-sm sm:max-w-md p-3.5 sm:p-4 rounded-2xl flex items-center justify-between gap-3 bg-white/90 dark:bg-slate-900/90 backdrop-blur-2xl backdrop-saturate-180 border border-white/80 dark:border-[#b3c34c]/40 shadow-[0_20px_50px_rgba(15,23,42,0.15),inset_0_1px_1.5px_rgba(255,255,255,0.9)] dark:shadow-[0_20px_40px_rgba(0,0,0,0.45),0_0_20px_rgba(179,195,76,0.2)]"
            >
              <div className="flex items-center gap-3 min-w-0">
                <div className="w-10 h-10 rounded-xl bg-gradient-to-tr from-[#8a9e29] to-[#b3c34c] text-slate-950 flex items-center justify-center text-lg shrink-0 shadow-md">
                  <Rocket size="1em" className="animate-pulse"  aria-hidden="true"/>
                </div>
                <div className="flex flex-col min-w-0">
                  <p className="text-sm font-bold text-slate-900 dark:text-white mb-0 truncate">
                    {t('pwa.updateTitle', '¡Nueva versión disponible!')}
                  </p>
                  <p className="text-xs text-slate-500 dark:text-slate-300 mb-0 truncate">
                    {t('pwa.updateDesc', 'Pulsa para aplicar las mejoras')}
                  </p>
                </div>
              </div>

              <div className="flex items-center gap-2 shrink-0">
                <button
                  type="button"
                  onClick={handleApplyUpdate}
                  disabled={isUpdating}
                  className="px-3.5 py-1.5 rounded-full text-xs font-bold shadow-md hover:scale-105 active:scale-95 transition-transform flex items-center gap-1.5 cursor-pointer disabled:opacity-50 border-0 bg-gradient-to-r from-[#b3c34c] to-[#9eb038] hover:from-[#a2b144] hover:to-[#8d9e2e] text-slate-950"
                >
                  <RefreshCw size="1em" className={isUpdating ? "animate-spin text-xs" : "text-xs"}  aria-hidden="true"/>
                  <span>{isUpdating ? t('pwa.updating', 'Actualizando...') : t('pwa.updateBtn', 'Actualizar')}</span>
                </button>

                <button
                  type="button"
                  onClick={() => setDismissed(true)}
                  className="w-7 h-7 rounded-full flex items-center justify-center text-slate-400 hover:text-slate-700 dark:text-slate-400 dark:hover:text-white hover:bg-slate-100 dark:hover:bg-white/10 transition-colors border-0 bg-transparent cursor-pointer p-0"
                  title={t('common.close', 'Cerrar')}
                >
                  <X size="1em" className="text-xs"  aria-hidden="true"/>
                </button>
              </div>
            </div>
          </m.div>
        )}
      </AnimatePresence>
    </LazyMotion>
  );
}
