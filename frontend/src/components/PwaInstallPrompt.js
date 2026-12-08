import React, { useState, useEffect, useRef } from 'react';
import { RefreshCw, X } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { isAppStandalone, getDevicePlatform, getDeferredPrompt, promptDirectInstall } from '../util/pwaHelper';
import { IosInstallCard, AndroidInstallCard, DesktopInstallCard } from './PwaInstallModals';

export default function PwaInstallPrompt() {
  const { t } = useTranslation();
  const deferredPromptRef = useRef(null);
  const waitingWorkerRef = useRef(null);

  const [platform, setPlatform] = useState('desktop');
  const [isOpen, setIsOpen] = useState(false);
  const [hasNativePrompt, setHasNativePrompt] = useState(Boolean(getDeferredPrompt()));
  const [showManualSteps, setShowManualSteps] = useState(false);
  const [showUpdatePrompt, setShowUpdatePrompt] = useState(false);

  useEffect(() => {
    // Si ya está ejecutándose como PWA instalada, no mostrar nada
    if (isAppStandalone()) {
      return;
    }

    const detectedPlatform = getDevicePlatform();
    setPlatform(detectedPlatform);

    // Si ya había un prompt diferido capturado
    const existingPrompt = getDeferredPrompt();
    if (existingPrompt) {
      deferredPromptRef.current = existingPrompt;
      setHasNativePrompt(true);
    }

    // Comprobar si el usuario ya descartó el aviso en esta sesión
    const isDismissed = sessionStorage.getItem('da_pwa_dismissed') === 'true';

    // 1. En iOS no hay evento beforeinstallprompt, por lo que se muestra el aviso guiado si no se ha descartado
    if (detectedPlatform === 'ios' && !isDismissed) {
      setIsOpen(true);
    }

    // 2. En Android, si no se descarta, mostrar el aviso
    if (detectedPlatform === 'android' && !isDismissed) {
      setIsOpen(true);
    }

    // 3. Capturar evento nativo de instalación en Android / Desktop Chrome / Edge
    const handleBeforeInstallPrompt = (e) => {
      e.preventDefault();
      deferredPromptRef.current = e;
      setHasNativePrompt(true);
      if (!sessionStorage.getItem('da_pwa_dismissed')) {
        setIsOpen(true);
      }
    };

    const handlePromptAvailable = () => {
      const p = getDeferredPrompt();
      if (p) {
        deferredPromptRef.current = p;
        setHasNativePrompt(true);
      }
    };

    window.addEventListener('beforeinstallprompt', handleBeforeInstallPrompt);
    window.addEventListener('da-pwa-prompt-available', handlePromptAvailable);

    // 4. Escuchar evento para abrir manualmente desde la barra de navegación o perfil
    const handleManualOpen = () => {
      setIsOpen(true);
      setShowManualSteps(true);
    };

    window.addEventListener('da-open-pwa-install', handleManualOpen);

    return () => {
      window.removeEventListener('beforeinstallprompt', handleBeforeInstallPrompt);
      window.removeEventListener('da-pwa-prompt-available', handlePromptAvailable);
      window.removeEventListener('da-open-pwa-install', handleManualOpen);
    };
  }, []);

  // Detección de actualización del Service Worker
  useEffect(() => {
    if ('serviceWorker' in navigator) {
      navigator.serviceWorker.ready.then((registration) => {
        registration.addEventListener('updatefound', () => {
          const newWorker = registration.installing;
          if (newWorker) {
            newWorker.addEventListener('statechange', () => {
              if (newWorker.state === 'installed' && navigator.serviceWorker.controller) {
                waitingWorkerRef.current = newWorker;
                setShowUpdatePrompt(true);
              }
            });
          }
        });
      }).catch(() => {});
    }
  }, []);

  const handleInstallClick = async () => {
    const installed = await promptDirectInstall();
    if (installed) {
      setIsOpen(false);
      setHasNativePrompt(false);
      return;
    }

    const promptEvent = deferredPromptRef.current;
    if (promptEvent) {
      try {
        await promptEvent.prompt();
        const { outcome } = await promptEvent.userChoice;
        if (outcome === 'accepted') {
          setIsOpen(false);
        }
      } catch (err) {
        console.warn('Install prompt error:', err);
      }
      deferredPromptRef.current = null;
      setHasNativePrompt(false);
    } else {
      setShowManualSteps(true);
    }
  };

  const handleDismiss = () => {
    setIsOpen(false);
    try {
      sessionStorage.setItem('da_pwa_dismissed', 'true');
    } catch {
      // Ignorar errores de almacenamiento
    }
  };

  const handleUpdate = () => {
    if (waitingWorkerRef.current) {
      waitingWorkerRef.current.postMessage({ type: 'SKIP_WAITING' });
    }
    window.location.reload();
  };

  // Banner prioritario de Actualización Disponible
  if (showUpdatePrompt) {
    return (
      <aside
        role="alert"
        aria-label={t('pwa.updateTitle', 'Nueva versión disponible')}
        className="fixed bottom-4 left-4 right-4 sm:left-auto sm:right-6 sm:max-w-md z-[9999] bg-white/95 dark:bg-slate-900/95 text-slate-900 dark:text-white backdrop-blur-xl border border-slate-200/80 dark:border-white/20 p-4 rounded-2xl shadow-2xl flex items-center justify-between gap-3 animate-bounce"
      >
        <div className="flex items-center gap-3">
          <div className="w-10 h-10 rounded-full bg-[#b3c34c]/30 text-[#7a8a18] dark:text-[#b3c34c] flex items-center justify-center shrink-0">
            <RefreshCw className="animate-spin" size={18}  aria-hidden="true"/>
          </div>
          <div>
            <h4 className="text-sm font-bold m-0 text-slate-900 dark:text-white">
              {t('pwa.updateTitle', 'Nueva versión disponible')}
            </h4>
            <p className="text-xs text-slate-600 dark:text-white/70 m-0">
              {t('pwa.updateDesc', 'Hay mejoras listas. Actualiza para aplicarlas.')}
            </p>
          </div>
        </div>
        <button
          type="button"
          onClick={handleUpdate}
          className="px-4 py-2 bg-[#b3c34c] hover:bg-[#a2b144] text-slate-900 font-bold text-xs rounded-xl shadow transition cursor-pointer border-0"
        >
          {t('pwa.updateBtn', 'Actualizar')}
        </button>
      </aside>
    );
  }

  if (!isOpen || isAppStandalone()) {
    return null;
  }

  if (platform === 'ios') {
    return <IosInstallCard onDismiss={handleDismiss} t={t} />;
  }

  if (platform === 'android') {
    return (
      <AndroidInstallCard
        hasNativePrompt={hasNativePrompt}
        showManualSteps={showManualSteps}
        setShowManualSteps={setShowManualSteps}
        onInstall={handleInstallClick}
        onDismiss={handleDismiss}
        t={t}
      />
    );
  }

  return (
    <DesktopInstallCard
      hasNativePrompt={hasNativePrompt}
      onInstall={handleInstallClick}
      onDismiss={handleDismiss}
      t={t}
    />
  );
}
