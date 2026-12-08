import React from 'react';
import { Fingerprint, KeyRound, LogIn } from 'lucide-react';
import { Link } from 'react-router-dom';
import { Turnstile } from '@marsidev/react-turnstile';

export default function CredentialsLoginForm({
  isPasskeySupported,
  loading,
  onPasskeyLogin,
  onSubmit,
  username,
  setUsername,
  password,
  setPassword,
  siteKey,
  captchaKey,
  isDark,
  captchaToken,
  setCaptchaToken,
  glassButtonClass,
  t
}) {
  return (
    <div className="flex flex-col gap-4">
      {isPasskeySupported && (
        <div className="flex flex-col gap-2">
          <button
            type="button"
            onClick={onPasskeyLogin}
            disabled={loading}
            className="w-full min-h-[48px] py-2.5 px-3.5 rounded-2xl font-bold text-slate-800 dark:text-slate-200 bg-white/80 dark:bg-slate-800/80 backdrop-blur-md border border-white/80 dark:border-white/10 shadow-sm hover:bg-white dark:hover:bg-slate-700 hover:shadow-md transition duration-200 active:scale-[0.98] flex items-center justify-center gap-2 cursor-pointer text-xs sm:text-sm text-center"
          >
            <div className="flex items-center gap-1.5 flex-shrink-0">
              <Fingerprint size="1em" className="text-[#73841e] dark:text-[#d4e84a] text-base sm:text-lg" aria-hidden="true" />
              <KeyRound size="1em" className="text-[#8fa228] dark:text-[#d4e84a] text-xs sm:text-sm" aria-hidden="true" />
            </div>
            <span className="leading-tight">{t('login.passkeyBtn', 'Acceder con Llave de Acceso (Biometría)')}</span>
          </button>

          <div className="flex items-center gap-3 my-2">
            <div className="h-px bg-white/40 dark:bg-white/10 flex-1"></div>
            <span className="text-[11px] text-slate-400 dark:text-slate-500 font-bold uppercase tracking-wider">
              {t('common.or', 'o con credenciales')}
            </span>
            <div className="h-px bg-white/40 dark:bg-white/10 flex-1"></div>
          </div>
        </div>
      )}

      <form onSubmit={onSubmit} className="flex flex-col gap-4">
        <div className="flex flex-col w-full text-left">
          <label htmlFor="username" className="text-xs font-bold uppercase tracking-wider text-slate-700 dark:text-slate-300 mb-1.5 ml-1">
            {t('login.usernameOrEmail', 'Usuario o Correo Electrónico')} <span className="text-rose-500">*</span>
          </label>
          <input
            type="text"
            id="username"
            required
            value={username}
            onChange={(e) => setUsername(e.target.value)}
            disabled={loading}
            placeholder={t('login.usernamePlaceholder', 'Introduce tu usuario o correo')}
            autoComplete="username webauthn"
            className="w-full px-4 py-3 rounded-2xl border border-white/60 dark:border-white/10 bg-white/60 dark:bg-slate-800/60 backdrop-blur-sm focus:border-[#b3c34c] dark:focus:border-[#d4e84a] focus:bg-white dark:focus:bg-slate-800 focus:ring-4 focus:ring-[#b3c34c]/20 outline-none transition duration-200 text-slate-800 dark:text-slate-100 shadow-inner text-sm font-medium"
          />
        </div>

        <div className="flex flex-col w-full text-left">
          <div className="flex justify-between items-center mb-1.5 ml-1">
            <label htmlFor="password" className="text-xs font-bold uppercase tracking-wider text-slate-700 dark:text-slate-300">
              {t('login.password', 'Contraseña')} <span className="text-rose-500">*</span>
            </label>
            <Link to="/forgot-password" className="text-xs text-[#68771b] dark:text-[#d4e84a] hover:underline font-semibold">
              {t('login.forgotPassword', '¿Olvidaste tu contraseña?')}
            </Link>
          </div>
          <input
            type="password"
            id="password"
            required
            value={password}
            onChange={(e) => setPassword(e.target.value)}
            disabled={loading}
            placeholder="••••••••"
            autoComplete="current-password"
            className="w-full px-4 py-3 rounded-2xl border border-white/60 dark:border-white/10 bg-white/60 dark:bg-slate-800/60 backdrop-blur-sm focus:border-[#b3c34c] dark:focus:border-[#d4e84a] focus:bg-white dark:focus:bg-slate-800 focus:ring-4 focus:ring-[#b3c34c]/20 outline-none transition duration-200 text-slate-800 dark:text-slate-100 shadow-inner text-sm font-medium"
          />
        </div>

        <div className="flex justify-center items-center my-1 w-full overflow-hidden rounded-2xl">
          <div
            style={{ transform: 'scale(var(--turnstile-scale, 1))', transformOrigin: 'center center' }}
            ref={el => {
              if (el) {
                const parentWidth = el.parentElement?.offsetWidth || 300;
                const scale = Math.min(1, parentWidth / 310);
                el.style.setProperty('--turnstile-scale', scale);
                document.documentElement.style.setProperty('--turnstile-scale', scale);
              }
            }}
          >
            <Turnstile
              key={`${siteKey}-${captchaKey}-${isDark ? 'dark' : 'light'}`}
              siteKey={siteKey}
              onSuccess={(token) => setCaptchaToken(token)}
              onError={() => setCaptchaToken(null)}
              onExpire={() => setCaptchaToken(null)}
              options={{ theme: isDark ? 'dark' : 'light' }}
            />
          </div>
        </div>

        <button
          type="submit"
          disabled={loading || !captchaToken}
          className={`${glassButtonClass} disabled:opacity-50 disabled:cursor-not-allowed`}
        >
          <LogIn size="1em" aria-hidden="true" />
          <span>{loading ? t('common.loading', 'Iniciando...') : t('login.title', 'Iniciar Sesión')}</span>
        </button>
      </form>
    </div>
  );
}
