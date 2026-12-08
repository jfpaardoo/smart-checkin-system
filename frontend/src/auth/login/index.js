import React from "react";
import { Smartphone } from 'lucide-react';
import { Link } from "react-router-dom";
import { useTranslation } from "react-i18next";
import { useToast } from "../../components/ToastProvider";
import { isAppStandalone, executeOrOpenInstall } from "../../util/pwaHelper";
import { useCaptchaSiteKey } from "../../hooks/useCaptchaSiteKey";
import { useTheme } from "../../context/ThemeContext";
import TwoFactorLoginForm from "./components/TwoFactorLoginForm";
import PasskeyPromptModal from "./components/PasskeyPromptModal";
import PasskeyVerifyLoginForm from "./components/PasskeyVerifyLoginForm";
import CredentialsLoginForm from "./components/CredentialsLoginForm";
import { useLoginAuth } from "./hooks/useLoginAuth";

const GLASS_BTN_CLASS = "w-full mt-2 h-[50px] rounded-2xl font-bold text-slate-950 dark:text-slate-950 bg-[#b3c34c] hover:bg-[#a3b33d] shadow-[0_8px_25px_rgba(179,195,76,0.35)] transition duration-200 active:scale-95 flex justify-center items-center gap-2 cursor-pointer border-0";

export default function Login() {
  const { t } = useTranslation();
  const toast = useToast();
  const siteKey = useCaptchaSiteKey();
  const { isDark } = useTheme();
  const auth = useLoginAuth(toast, t);

  const renderContent = () => {
    if (auth.requiresPasskey) {
      return (
        <PasskeyVerifyLoginForm
          passkeyUsername={auth.passkeyUsername}
          loading={auth.loading}
          canFallbackTo2FA={auth.canFallbackTo2FA}
          onVerify={auth.handleVerifyPasskeyChallenge}
          onFallbackTo2FA={() => {
            auth.setRequiresPasskey(false);
            auth.setRequires2FA(true);
            auth.setUsername2FA(auth.passkeyUsername);
          }}
          onCancel={() => {
            auth.setRequiresPasskey(false);
            auth.setPasskeyUsername("");
            auth.setCaptchaToken(null);
            auth.setCaptchaKey((k) => k + 1);
          }}
          t={t}
          glassButtonClass={GLASS_BTN_CLASS}
        />
      );
    }

    if (auth.requires2FA) {
      return (
        <TwoFactorLoginForm
          username2FA={auth.username2FA}
          loading={auth.loading}
          onVerify={auth.handleVerify2FA}
          t={t}
          glassButtonClass={GLASS_BTN_CLASS}
        />
      );
    }

    return (
      <CredentialsLoginForm
        isPasskeySupported={auth.isPasskeySupported}
        loading={auth.loading}
        onPasskeyLogin={auth.handlePasskeyLogin}
        onSubmit={auth.handleSubmit}
        username={auth.username}
        setUsername={auth.setUsername}
        password={auth.password}
        setPassword={auth.setPassword}
        siteKey={siteKey}
        captchaKey={auth.captchaKey}
        isDark={isDark}
        captchaToken={auth.captchaToken}
        setCaptchaToken={auth.setCaptchaToken}
        glassButtonClass={GLASS_BTN_CLASS}
        t={t}
      />
    );
  };

  return (
    <div className="flex flex-col items-center justify-center min-h-[calc(100vh-80px)] min-h-[calc(100dvh-80px)] w-full px-4 py-8 overflow-y-auto">
      <div className="w-full max-w-md bg-white/50 dark:bg-slate-900/60 backdrop-blur-2xl shadow-2xl rounded-[32px] p-6 sm:p-8 border border-white/60 dark:border-white/10">
        <h1 className="text-2xl sm:text-3xl font-extrabold text-slate-800 dark:text-slate-100 mb-6 drop-shadow-sm text-center">
          {t('login.title', 'Iniciar Sesión')}
        </h1>

        {renderContent()}

        {!isAppStandalone() && (
          <div className="mt-5 pt-4 border-t border-slate-200/60 dark:border-white/10 text-center">
            <button
              type="button"
              onClick={executeOrOpenInstall}
              className="w-full py-2.5 px-4 rounded-2xl bg-white/70 dark:bg-white/5 hover:bg-white dark:hover:bg-white/10 border border-slate-200/80 dark:border-white/10 text-slate-700 dark:text-slate-200 text-xs font-semibold flex items-center justify-center gap-2 transition shadow-xs cursor-pointer"
            >
              <Smartphone className="text-[#7a8a18] dark:text-[#d4e157]" size={14} aria-hidden="true" />
              <span>{t('pwa.loginPrompt', 'Instalar la aplicación en este dispositivo')}</span>
            </button>
          </div>
        )}
      </div>

      <PasskeyPromptModal
        isOpen={auth.showPasskeyPrompt}
        deviceType={auth.detectedDevice}
        loading={auth.promptLoading}
        onAccept={auth.handlePasskeyPromptAccept}
        onDismiss={auth.handlePasskeyPromptDismiss}
        t={t}
      />

      <div className="flex flex-col gap-2 mt-8 text-center text-xs text-slate-500 dark:text-slate-400 z-10">
        <div>
          &copy; {new Date().getFullYear()} Distribution Academy |{' '}
          <Link to="/terms" className="font-semibold text-slate-600 dark:text-slate-300 hover:text-[#73841e] dark:hover:text-[#d4e84a] transition-colors">
            {t('login.termsAndConditions', 'Términos y Condiciones')}
          </Link>
          {' '}•{' '}
          <Link to="/privacy-policy" className="font-semibold text-slate-600 dark:text-slate-300 hover:text-[#73841e] dark:hover:text-[#d4e84a] transition-colors">
            {t('login.privacyPolicy', 'Política de Privacidad')}
          </Link>
        </div>
      </div>
    </div>
  );
}
