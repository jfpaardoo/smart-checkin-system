import React, { useState, useEffect, useCallback, useRef } from 'react';
import { Fingerprint, KeyRound, Laptop, Plus, ShieldCheck, Smartphone, Trash2 } from 'lucide-react';
import api from '../../../services/api';
import tokenService from '../../../services/token.service';
import {
  isWebAuthnSupported,
  registerPasskey,
  detectDeviceType,
  markPasskeyOnDevice,
  loginWithPasskey
} from '../../../util/webauthnUtil';
import dayjs from 'dayjs';
import { PasskeyRegisterModal, PasskeyDeleteModal } from './PasskeyModals';

function getDeviceIcon(deviceType = '') {
  if (deviceType.includes('Apple') || deviceType.includes('Android') || deviceType.includes('Mobile')) {
    return <Smartphone size="1em" className="text-blue-500 text-lg flex-shrink-0"  aria-hidden="true"/>;
  }
  if (deviceType.includes('Windows') || deviceType.includes('Mac') || deviceType.includes('Linux')) {
    return <Laptop size="1em" className="text-[#73841e] dark:text-[#d4e84a] text-lg flex-shrink-0"  aria-hidden="true"/>;
  }
  return <KeyRound size="1em" className="text-amber-500 text-lg flex-shrink-0"  aria-hidden="true"/>;
}

export default function PasskeySettings({ t, toast }) {
  const [passkeys, setPasskeys] = useState([]);
  const [loading, setLoading] = useState(true);
  const [registering, setRegistering] = useState(false);
  const [nickname, setNickname] = useState('');
  const [showModal, setShowModal] = useState(false);
  const [deleteTarget, setDeleteTarget] = useState(null);
  const [deleting, setDeleting] = useState(false);
  const [usePasswordFallback, setUsePasswordFallback] = useState(false);
  const [confirmPassword, setConfirmPassword] = useState('');
  const [deleteError, setDeleteError] = useState('');
  const isDeletingRef = useRef(false);
  const isSupported = isWebAuthnSupported();

  const fetchPasskeys = useCallback(async () => {
    try {
      const res = await api.get('/auth/webauthn/credentials');
      setPasskeys(Array.isArray(res.data) ? res.data : []);
    } catch (error) {
      console.error('Error fetching passkeys:', error);
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void fetchPasskeys();
  }, [fetchPasskeys]);

  const handleStartRegister = () => {
    setNickname(`Mi ${detectDeviceType()}`);
    setShowModal(true);
  };

  const handleConfirmRegister = async (e) => {
    e.preventDefault();
    setRegistering(true);
    try {
      await registerPasskey(nickname.trim());
      const currentUser = tokenService.getUser();
      if (currentUser?.id) {
        markPasskeyOnDevice(currentUser.id);
      }
      toast.success(t('passkeys.registerSuccess', '¡Llave de acceso vinculada con éxito!'));
      setShowModal(false);
      void fetchPasskeys();
    } catch (error) {
      console.warn('Passkey registration failed or cancelled:', error);
      if (error.name !== 'NotAllowedError' && !error.message?.includes('cancelled')) {
        toast.error(error.message || t('passkeys.registerError', 'Error al vincular la llave de acceso.'));
      }
    } finally {
      setRegistering(false);
    }
  };

  const handleConfirmDeleteWithPasskey = async () => {
    if (isDeletingRef.current || !deleteTarget) return;
    isDeletingRef.current = true;
    setDeleting(true);
    setDeleteError('');
    try {
      const currentUser = tokenService.getUser();
      // Solicitar autenticación biométrica / meter la passkey
      await loginWithPasskey(currentUser?.username);
      
      // Tras verificación biométrica exitosa, eliminar la llave
      await api.delete(`/auth/webauthn/credentials/${deleteTarget.id}`);
      toast.success(t('passkeys.deleteSuccess', `Llave "${deleteTarget.name}" eliminada correctamente.`));
      setDeleteTarget(null);
      setUsePasswordFallback(false);
      setConfirmPassword('');
      setDeleteError('');
      void fetchPasskeys();
    } catch (error) {
      console.warn('Error al verificar passkey para borrado:', error);
      if (error.name === 'NotAllowedError' || error.message?.includes('cancelled')) {
        toast.info(t('passkeys.verificationCancelled', 'Verificación con Passkey cancelada.'));
      } else {
        const msg = error.message || t('passkeys.deleteError', 'No se pudo verificar la llave de acceso.');
        setDeleteError(msg);
        toast.error(msg);
      }
    } finally {
      isDeletingRef.current = false;
      setDeleting(false);
    }
  };

  const handleConfirmDeleteWithPassword = async (e) => {
    if (e) e.preventDefault();
    if (isDeletingRef.current || !deleteTarget || !confirmPassword) return;
    isDeletingRef.current = true;
    setDeleting(true);
    setDeleteError('');
    try {
      // Validar contraseña del usuario autenticado en endpoint seguro sin captcha
      await api.post('/users/me/verify-password', {
        password: confirmPassword,
      });

      // Proceder con la eliminación tras validar credenciales
      await api.delete(`/auth/webauthn/credentials/${deleteTarget.id}`);
      toast.success(t('passkeys.deleteSuccess', `Llave "${deleteTarget.name}" eliminada correctamente.`));
      setDeleteTarget(null);
      setUsePasswordFallback(false);
      setConfirmPassword('');
      setDeleteError('');
      void fetchPasskeys();
    } catch (error) {
      console.warn('Error al verificar contraseña para borrado:', error);
      const msg = error.response?.data?.message || t('profile.incorrectPassword', 'La contraseña introducida no es correcta.');
      setDeleteError(msg);
      toast.error(msg);
    } finally {
      isDeletingRef.current = false;
      setDeleting(false);
    }
  };

  const renderPasskeyList = () => {
    if (loading) {
      return (
        <div className="text-center py-6 text-slate-400 text-xs">
          {t('common.loading', 'Cargando llaves de acceso...')}
        </div>
      );
    }

    if (passkeys.length === 0) {
      return (
        <div className="text-center py-6 px-4 bg-white/30 dark:bg-slate-800/30 rounded-2xl border border-white/40 dark:border-white/10">
          <KeyRound size="1em" className="text-slate-300 dark:text-slate-600 text-3xl mx-auto mb-2"  aria-hidden="true"/>
          <p className="text-xs font-semibold text-slate-600 dark:text-slate-300 m-0">
            {t('passkeys.empty', 'No tienes ninguna llave de acceso vinculada a tu cuenta.')}
          </p>
          <p className="text-[11px] text-slate-400 dark:text-slate-500 m-0 mt-1">
            {t('passkeys.emptySub', 'Vincula este dispositivo para iniciar sesión en un solo toque.')}
          </p>
        </div>
      );
    }

    return (
      <div className="space-y-2 max-h-56 overflow-y-auto pr-1">
        {passkeys.map((pk) => (
          <div 
            key={pk.id} 
            className="flex items-center justify-between p-2.5 sm:p-3 rounded-2xl bg-white/70 dark:bg-slate-800/70 hover:bg-white/90 dark:hover:bg-slate-700/80 border border-white/70 dark:border-white/10 transition-colors shadow-2xs gap-2.5 w-full min-w-0"
          >
            <div className="flex items-center gap-2.5 min-w-0 flex-1">
              <div className="p-2 rounded-xl bg-white/80 dark:bg-slate-700 border border-white dark:border-white/10 shadow-2xs flex-shrink-0">
                {getDeviceIcon(pk.deviceType)}
              </div>
              <div className="min-w-0 flex-1">
                <div className="font-bold text-slate-800 dark:text-slate-100 text-xs truncate" title={pk.nickname}>
                  {pk.nickname}
                </div>
                <div className="text-[10px] text-slate-500 dark:text-slate-400 truncate mt-0.5">
                  {t('passkeys.created', 'Vinculada:')} {dayjs(pk.createdAt).format('DD/MM/YYYY')} • {pk.deviceType}
                </div>
              </div>
            </div>

            <button
              type="button"
              onClick={() => setDeleteTarget({ id: pk.id, name: pk.nickname })}
              className="p-2 rounded-xl text-rose-400 hover:text-rose-600 hover:bg-rose-500/15 transition-colors flex-shrink-0 cursor-pointer border-0 bg-transparent"
              title={t('common.delete', 'Eliminar llave')}
              aria-label={t('common.delete', 'Eliminar llave')}
            >
              <Trash2 size={13}  aria-hidden="true"/>
            </button>
          </div>
        ))}
      </div>
    );
  };

  return (
    <div className="bg-white/50 dark:bg-slate-900/60 backdrop-blur-2xl shadow-xl rounded-3xl border border-white/60 dark:border-white/10 p-5 sm:p-6 flex flex-col justify-between h-full">
      <div>
        {/* Cabecera de la tarjeta */}
        <div className="flex items-center gap-3 mb-3 border-b border-white/40 dark:border-white/10 pb-3">
          <div className="w-10 h-10 rounded-2xl bg-[#b3c34c]/20 border border-[#b3c34c]/40 flex items-center justify-center flex-shrink-0 shadow-2xs">
            <Fingerprint size={20} className="text-[#73841e] dark:text-[#d4e84a]"  aria-hidden="true"/>
          </div>
          <div>
            <h3 className="font-extrabold text-slate-800 dark:text-slate-100 text-base sm:text-lg m-0 leading-tight">
              {t('passkeys.title', 'Llaves de Acceso (Passkeys & Biometría)')}
            </h3>
            <p className="text-xs text-slate-500 dark:text-slate-400 m-0 mt-0.5">
              {t('passkeys.subtitle', 'Acceso seguro sin contraseñas mediante Face ID, Touch ID o Windows Hello.')}
            </p>
          </div>
        </div>

        {!isSupported ? (
          <div className="p-4 rounded-2xl bg-amber-500/10 border border-amber-500/30 text-amber-900 dark:text-amber-200 text-xs my-3 flex items-center gap-2">
            <ShieldCheck size="1em" className="text-amber-600 dark:text-amber-400 text-base flex-shrink-0"  aria-hidden="true"/>
            <span>{t('passkeys.unsupported', 'Tu navegador o dispositivo actual no admite el estándar FIDO2 / WebAuthn.')}</span>
          </div>
        ) : (
          <div className="space-y-3 my-3">
            {renderPasskeyList()}
          </div>
        )}
      </div>

      {/* Botón de añadir llave */}
      {isSupported && (
        <div className="pt-3 border-t border-white/40 dark:border-white/10">
          <button
            type="button"
            onClick={handleStartRegister}
            disabled={registering}
            className="da-btn-primary w-full py-3 px-4 rounded-2xl font-bold text-xs sm:text-sm text-slate-950 flex items-center justify-center gap-2 shadow-md hover:scale-102 active:scale-98 transition cursor-pointer border-0"
          >
            <Plus size={12} className="flex-shrink-0"  aria-hidden="true"/>
            <span className="leading-tight">{t('passkeys.addBtn', 'Vincular este dispositivo (Passkey)')}</span>
          </button>
        </div>
      )}

      <PasskeyRegisterModal
        showModal={showModal}
        onClose={() => setShowModal(false)}
        onSubmit={handleConfirmRegister}
        nickname={nickname}
        setNickname={setNickname}
        registering={registering}
        t={t}
      />

      <PasskeyDeleteModal
        deleteTarget={deleteTarget}
        deleteError={deleteError}
        usePasswordFallback={usePasswordFallback}
        setUsePasswordFallback={setUsePasswordFallback}
        confirmPassword={confirmPassword}
        setConfirmPassword={setConfirmPassword}
        setDeleteError={setDeleteError}
        deleting={deleting}
        onCancel={() => { setDeleteTarget(null); setUsePasswordFallback(false); setDeleteError(''); }}
        onConfirmPasskey={handleConfirmDeleteWithPasskey}
        onConfirmPassword={handleConfirmDeleteWithPassword}
        t={t}
      />
    </div>
  );
}
