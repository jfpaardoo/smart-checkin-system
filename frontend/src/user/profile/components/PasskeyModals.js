import React from 'react';
import { createPortal } from 'react-dom';
import { Fingerprint, KeyRound, ShieldCheck, Trash2 } from 'lucide-react';

export function PasskeyRegisterModal({ showModal, onClose, onSubmit, nickname, setNickname, registering, t }) {
  if (!showModal || typeof document === 'undefined') return null;

  return createPortal(
    <div className="fixed inset-0 bg-slate-900/60 backdrop-blur-md z-[9999] flex items-center justify-center p-4">
      <div className="bg-white/95 dark:bg-slate-900/95 backdrop-blur-2xl rounded-3xl p-6 max-w-md w-full border border-white/80 dark:border-white/10 shadow-2xl animate-fade-in">
        <div className="flex items-center gap-3 mb-4">
          <div className="w-10 h-10 rounded-2xl bg-[#b3c34c]/20 border border-[#b3c34c]/40 flex items-center justify-center flex-shrink-0">
            <Fingerprint size={20} className="text-[#73841e] dark:text-[#d4e84a]" aria-hidden="true" />
          </div>
          <div>
            <h4 className="font-bold text-slate-800 dark:text-slate-100 text-base m-0">
              {t('passkeys.modalTitle', 'Vincular Llave de Acceso')}
            </h4>
            <p className="text-xs text-slate-500 dark:text-slate-400 m-0">
              {t('passkeys.modalSubtitle', 'Introduce un nombre descriptivo para identificar este dispositivo.')}
            </p>
          </div>
        </div>

        <form onSubmit={onSubmit} className="space-y-4">
          <div>
            <label htmlFor="passkeyNicknameInput" className="block text-xs font-bold text-slate-700 dark:text-slate-200 mb-1">
              {t('passkeys.nicknameLabel', 'Nombre de la Llave / Dispositivo')}
            </label>
            <input
              id="passkeyNicknameInput"
              name="nickname"
              type="text"
              required
              value={nickname}
              onChange={(e) => setNickname(e.target.value)}
              className="w-full px-4 py-2.5 rounded-2xl border border-slate-200 dark:border-slate-700 bg-white/80 dark:bg-slate-800/80 focus:border-[#b3c34c] focus:ring-2 focus:ring-[#b3c34c]/20 outline-none text-xs font-semibold text-slate-800 dark:text-slate-100"
              placeholder={t('profile.passkeyNamePlaceholder', 'Ej. Mi iPhone, Portátil Trabajo...')}
              aria-label={t('passkeys.nicknameLabel', 'Nombre de la Llave / Dispositivo')}
            />
          </div>

          <div className="p-3 rounded-2xl bg-slate-50 dark:bg-slate-800/50 border border-slate-200 dark:border-slate-700 text-[11px] text-slate-500 dark:text-slate-400">
            {t('passkeys.modalPrompt', 'Al pulsar en continuar, tu navegador te pedirá verificar tu identidad mediante Touch ID, Face ID, Windows Hello o PIN del dispositivo.')}
          </div>

          <div className="flex justify-end gap-2 pt-2">
            <button
              type="button"
              onClick={onClose}
              disabled={registering}
              className="px-4 py-2 rounded-full font-bold text-xs text-slate-600 dark:text-slate-300 hover:bg-slate-100 dark:hover:bg-slate-800 transition-colors duration-200 cursor-pointer border-0 bg-transparent"
            >
              {t('common.cancel', 'Cancelar')}
            </button>
            <button
              type="submit"
              disabled={registering || !nickname.trim()}
              className="px-5 py-2 rounded-full font-bold text-xs text-slate-950 bg-[#b3c34c] hover:bg-[#a1b140] transition-colors duration-200 shadow-xs flex items-center gap-2 cursor-pointer border-0"
            >
              <KeyRound size={11} aria-hidden="true" />
              <span>{registering ? t('passkeys.registering', 'Verificando...') : t('common.continue', 'Continuar')}</span>
            </button>
          </div>
        </form>
      </div>
    </div>,
    document.body
  );
}

export function PasskeyDeleteModal({
  deleteTarget,
  deleteError,
  usePasswordFallback,
  setUsePasswordFallback,
  confirmPassword,
  setConfirmPassword,
  setDeleteError,
  deleting,
  onCancel,
  onConfirmPasskey,
  onConfirmPassword,
  t
}) {
  if (!deleteTarget || typeof document === 'undefined') return null;

  return createPortal(
    <div className="fixed inset-0 bg-slate-900/60 backdrop-blur-md z-[9999] flex items-center justify-center p-4">
      <div className="bg-white/95 dark:bg-slate-900/95 backdrop-blur-2xl rounded-3xl p-6 max-w-md w-full border border-white/80 dark:border-white/10 shadow-2xl animate-fade-in">
        <div className="flex items-center gap-3 mb-4">
          <div className="w-10 h-10 rounded-2xl bg-rose-500/20 border border-rose-500/40 flex items-center justify-center flex-shrink-0">
            <Fingerprint size={20} className="text-rose-500" aria-hidden="true" />
          </div>
          <div>
            <h4 className="font-bold text-slate-800 dark:text-slate-100 text-base m-0">
              {t('passkeys.confirmDeleteTitle', 'Verificación de Seguridad')}
            </h4>
            <p className="text-xs text-slate-500 dark:text-slate-400 m-0">
              {t('passkeys.confirmDeleteSubtitle', 'Introduce o valida tu Passkey para confirmar la desvinculación.')}
            </p>
          </div>
        </div>

        <div className="p-3 rounded-2xl bg-slate-50 dark:bg-slate-800/50 border border-slate-200 dark:border-slate-700 text-xs text-slate-600 dark:text-slate-300 mb-4">
          {t('passkeys.confirmDeleteWarning', '¿Estás seguro de que deseas eliminar la llave')} <strong className="text-slate-800 dark:text-slate-100">{deleteTarget.name}</strong>? {t('passkeys.confirmDeleteNote', 'Por seguridad, debes validar tu identidad antes de proceder.')}
        </div>

        {deleteError && (
          <div className="p-3 rounded-2xl bg-rose-500/10 border border-rose-500/30 text-rose-600 dark:text-rose-400 text-xs flex items-center gap-2 mb-4 animate-shake">
            <ShieldCheck size="1em" className="flex-shrink-0 text-sm" aria-hidden="true" />
            <span className="font-semibold">{deleteError}</span>
          </div>
        )}

        {!usePasswordFallback ? (
          <div className="space-y-4">
            <div className="p-3.5 rounded-2xl bg-white/70 dark:bg-slate-800/70 border border-white/80 dark:border-white/10 shadow-2xs text-center">
              <p className="text-xs text-slate-600 dark:text-slate-300 m-0">
                {t('passkeys.promptToUsePasskey', 'Pulsa en el botón para activar tu lector biométrico (Face ID, Touch ID, Windows Hello o llave física).')}
              </p>
            </div>

            <div className="flex flex-col gap-2 pt-1">
              <button
                type="button"
                onClick={onConfirmPasskey}
                disabled={deleting}
                className="da-btn-primary w-full py-3 px-4 rounded-2xl font-bold text-xs sm:text-sm text-slate-950 flex items-center justify-center gap-2 shadow-md hover:scale-102 active:scale-98 transition cursor-pointer border-0"
              >
                <Fingerprint size={16} aria-hidden="true" />
                <span>{deleting ? t('common.verifying', 'Verificando Passkey...') : t('passkeys.verifyPasskeyBtn', 'Validar Passkey y Eliminar')}</span>
              </button>

              <div className="flex justify-between items-center pt-2">
                <button
                  type="button"
                  onClick={onCancel}
                  disabled={deleting}
                  className="px-3 py-1.5 rounded-full text-xs text-slate-500 hover:text-slate-700 dark:hover:text-slate-300 transition-colors cursor-pointer border-0 bg-transparent"
                >
                  {t('common.cancel', 'Cancelar')}
                </button>
                <button
                  type="button"
                  onClick={() => { setUsePasswordFallback(true); setDeleteError(''); }}
                  disabled={deleting}
                  className="text-[11px] text-slate-500 hover:text-[#73841e] dark:hover:text-[#d4e84a] underline cursor-pointer border-0 bg-transparent"
                >
                  {t('passkeys.usePasswordFallback', '¿No puedes usar Passkey? Usar contraseña')}
                </button>
              </div>
            </div>
          </div>
        ) : (
          <form onSubmit={onConfirmPassword} className="space-y-4">
            <div>
              <label htmlFor="confirmPasswordInput" className="block text-xs font-bold text-slate-700 dark:text-slate-200 mb-1">
                {t('profile.enterCurrentPassword', 'Introduce tu contraseña actual para confirmar')}
              </label>
              <input
                id="confirmPasswordInput"
                name="confirmPassword"
                type="password"
                required
                value={confirmPassword}
                onChange={(e) => { setConfirmPassword(e.target.value); if (deleteError) setDeleteError(''); }}
                className="w-full px-4 py-2.5 rounded-2xl border border-slate-200 dark:border-slate-700 bg-white/80 dark:bg-slate-800/80 focus:border-[#b3c34c] focus:ring-2 focus:ring-[#b3c34c]/20 outline-none text-xs font-semibold text-slate-800 dark:text-slate-100"
                placeholder="••••••••"
              />
            </div>

            <div className="flex justify-between items-center pt-2">
              <button
                type="button"
                onClick={() => { setUsePasswordFallback(false); setConfirmPassword(''); setDeleteError(''); }}
                disabled={deleting}
                className="text-[11px] text-slate-500 hover:text-[#73841e] dark:hover:text-[#d4e84a] underline cursor-pointer border-0 bg-transparent"
              >
                {t('passkeys.backToPasskey', '← Volver a validar con Passkey')}
              </button>

              <div className="flex gap-2">
                <button
                  type="button"
                  onClick={onCancel}
                  disabled={deleting}
                  className="px-4 py-2 rounded-full font-bold text-xs text-slate-600 dark:text-slate-300 hover:bg-slate-100 dark:hover:bg-slate-800 transition-colors cursor-pointer border-0 bg-transparent"
                >
                  {t('common.cancel', 'Cancelar')}
                </button>
                <button
                  type="submit"
                  disabled={deleting || !confirmPassword}
                  className="px-5 py-2 rounded-full font-bold text-xs text-white bg-rose-600 hover:bg-rose-700 transition-colors shadow-xs flex items-center gap-2 cursor-pointer border-0"
                >
                  <Trash2 size={11} aria-hidden="true" />
                  <span>{deleting ? t('common.deleting', 'Eliminando...') : t('passkeys.confirmDeleteBtn', 'Confirmar y Eliminar')}</span>
                </button>
              </div>
            </div>
          </form>
        )}
      </div>
    </div>,
    document.body
  );
}
