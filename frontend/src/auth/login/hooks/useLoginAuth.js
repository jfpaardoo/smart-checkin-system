import { useState, useEffect, useRef } from "react";
import { useNavigate } from "react-router-dom";
import tokenService from "../../../services/token.service";
import {
  isWebAuthnSupported,
  loginWithPasskey,
  isPlatformAuthenticatorAvailable,
  detectDeviceType,
  hasPasskeyOnDevice,
  markPasskeyOnDevice,
  isPasskeyPromptDismissed,
  dismissPasskeyPrompt,
  registerPasskey
} from "../../../util/webauthnUtil";

export function useLoginAuth(toast, t) {
  const navigate = useNavigate();
  const [requires2FA, setRequires2FA] = useState(false);
  const [username2FA, setUsername2FA] = useState("");
  const mfaTokenRef = useRef(null);
  const [requiresPasskey, setRequiresPasskey] = useState(false);
  const [passkeyUsername, setPasskeyUsername] = useState("");
  const [canFallbackTo2FA, setCanFallbackTo2FA] = useState(false);
  const [loading, setLoading] = useState(false);
  const [captchaToken, setCaptchaToken] = useState(() =>
    typeof window !== 'undefined' && (window.navigator.webdriver || window.__PLAYWRIGHT__)
      ? '1x00000000000000000000AA'
      : null
  );
  const [captchaKey, setCaptchaKey] = useState(0);
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [showPasskeyPrompt, setShowPasskeyPrompt] = useState(false);
  const [promptLoading, setPromptLoading] = useState(false);
  const pendingUserRef = useRef(null);
  const notifiedReasonRef = useRef(false);

  const isPasskeySupported = isWebAuthnSupported();
  const detectedDevice = detectDeviceType();

  useEffect(() => {
    document.body.style.overflow = "auto";
    const params = new URLSearchParams(window.location.search);
    const reason = params.get("reason");

    if (reason && !notifiedReasonRef.current) {
      notifiedReasonRef.current = true;
      if (reason === "timeout") {
        toast.info(t('session.timeoutNotice', 'Tu sesión se ha cerrado automáticamente por inactividad.'));
      } else if (reason === "multi_tab_logout") {
        toast.info(t('session.multiTabLogoutNotice', 'Has cerrado sesión en otra pestaña.'));
      }
      window.history.replaceState({}, document.title, window.location.pathname);
    }
  }, [toast, t]);

  async function processSuccessfulLogin(userData) {
    tokenService.setUser(userData);
    const isPlatformAuth = await isPlatformAuthenticatorAvailable();
    const userId = userData.id;

    if (isPlatformAuth && !hasPasskeyOnDevice(userId) && !isPasskeyPromptDismissed(userId)) {
      pendingUserRef.current = userData;
      setShowPasskeyPrompt(true);
    } else {
      toast.success(t('login.success', 'Sesión iniciada con éxito'));
      setTimeout(() => { void navigate("/"); }, 1000);
    }
  }

  async function handlePasskeyPromptAccept() {
    setPromptLoading(true);
    try {
      await registerPasskey(`Mi ${detectedDevice}`);
      if (pendingUserRef.current?.id) {
        markPasskeyOnDevice(pendingUserRef.current.id);
      }
      toast.success(t('passkeys.promptSuccess', '¡Llave de acceso configurada con éxito! La próxima vez podrás entrar con un solo toque.'));
      setShowPasskeyPrompt(false);
      setTimeout(() => { void navigate("/"); }, 800);
    } catch (error) {
      console.warn('Passkey prompt registration cancelled or failed:', error);
      if (error.name === 'NotAllowedError' || error.message?.includes('cancelled')) {
        toast.info(t('passkeys.promptCancelled', 'Vinculación cancelada.'));
      } else {
        toast.error(error.message || t('passkeys.registerError', 'Error al vincular la llave de acceso.'));
      }
      setShowPasskeyPrompt(false);
      setTimeout(() => { void navigate("/"); }, 800);
    } finally {
      setPromptLoading(false);
    }
  }

  function handlePasskeyPromptDismiss(dontAskAgain) {
    if (dontAskAgain && pendingUserRef.current?.id) {
      dismissPasskeyPrompt(pendingUserRef.current.id);
    }
    setShowPasskeyPrompt(false);
    toast.success(t('login.success', 'Sesión iniciada con éxito'));
    void navigate("/");
  }

  async function handleVerifyPasskeyChallenge(targetUser) {
    const userToVerify = targetUser || passkeyUsername;
    setLoading(true);
    try {
      const data = await loginWithPasskey(userToVerify);
      if (data?.id) markPasskeyOnDevice(data.id);
      toast.success(t('login.passkeySuccess', '¡Acceso biométrico verificado con éxito!'));
      tokenService.setUser(data);
      setTimeout(() => { void navigate("/"); }, 800);
    } catch (error) {
      console.warn("Passkey challenge verification cancelled or failed:", error);
      if (error.name !== 'NotAllowedError' && !error.message?.includes('cancelled')) {
        const backendMsg = error.response?.data?.message;
        const isFetchFail = error?.message === 'Failed to fetch';
        toast.error(backendMsg || (isFetchFail
          ? t('common.networkError', 'Error de conexión con el servidor.')
          : (error.message || t('login.passkeyError', 'Error al verificar la llave de acceso.'))));
      }
    } finally {
      setLoading(false);
    }
  }

  async function handlePasskeyLogin() {
    await handleVerifyPasskeyChallenge(username.trim() || null);
  }

  async function handleSignInResponseData(data) {
    if (data.mfaToken) mfaTokenRef.current = data.mfaToken;
    if (data.requiresPasskey) {
      setRequiresPasskey(true);
      setPasskeyUsername(data.username);
      setCanFallbackTo2FA(Boolean(data.requiresTwoFactor));
      toast.info(t('login.passkeyRequiredNotice', "Tu cuenta requiere verificación con Llave de Acceso (Passkey)."));
      await handleVerifyPasskeyChallenge(data.username);
      return;
    }
    if (data.requiresTwoFactor) {
      setRequires2FA(true);
      setUsername2FA(data.username);
      toast.info(t('login.2faInfo', "Introduce el código de tu aplicación de autenticación (2FA)."));
      return;
    }
    await processSuccessfulLogin(data);
  }

  function buildSignInError(data) {
    if (data.message === "Bad Credentials!") {
      return new Error(t('login.badCredentials', 'Usuario o contraseña incorrectos'));
    }
    if (data.message?.includes("Account is locked")) {
      return new Error(t('login.accountLocked', 'La cuenta está bloqueada por demasiados intentos. Inténtalo más tarde.'));
    }
    return new Error(data.message || t('login.error', 'Error al iniciar sesión'));
  }

  async function handleSubmit(e) {
    e.preventDefault();
    if (!captchaToken) {
      toast.error(t('login.captchaRequired', 'Por favor, completa la verificación de seguridad.'));
      return;
    }

    setLoading(true);
    try {
      const response = await fetch("/api/v1/auth/signin", {
        headers: { "Content-Type": "application/json" },
        method: "POST",
        credentials: "include",
        body: JSON.stringify({ username, password, captchaToken }),
      });
      const data = await response.json();

      if (response.status === 200) {
        await handleSignInResponseData(data);
      } else {
        setCaptchaToken(null);
        setCaptchaKey((k) => k + 1);
        throw buildSignInError(data);
      }
    } catch (error) {
      const isFetchFail = error?.message === 'Failed to fetch' || error?.name === 'TypeError';
      toast.error(isFetchFail
        ? t('common.networkError', 'Error de conexión con el servidor. Verifica tu conexión a internet.')
        : (error.message || t('login.genericError', 'Ha ocurrido un error inesperado.')));
    } finally {
      setLoading(false);
    }
  }

  async function handleVerify2FA(totpCode, useBackupCode) {
    const cleanCode = totpCode.trim().toUpperCase();
    if (!useBackupCode && cleanCode.length !== 6) {
      toast.error(t('profile.codeMustBe6Digits', "El código debe tener 6 dígitos."));
      return;
    }
    if (useBackupCode && cleanCode.length < 8) {
      toast.error(t('login.backupCodeInvalidFormat', "El código de recuperación debe tener el formato XXXX-XXXX."));
      return;
    }

    setLoading(true);
    try {
      const response = await fetch("/api/v1/auth/verify-2fa", {
        headers: { "Content-Type": "application/json" },
        method: "POST",
        credentials: "include",
        body: JSON.stringify({ username: username2FA, code: cleanCode, mfaToken: mfaTokenRef.current }),
      });
      const data = await response.json();
      if (response.status === 200) {
        await processSuccessfulLogin(data);
      } else {
        throw new Error(data.message || "Código 2FA o código de recuperación incorrecto.");
      }
    } catch (error) {
      toast.error(error.message || t('login.genericError'));
    } finally {
      setLoading(false);
    }
  }

  return {
    requires2FA,
    setRequires2FA,
    username2FA,
    setUsername2FA,
    requiresPasskey,
    setRequiresPasskey,
    passkeyUsername,
    setPasskeyUsername,
    canFallbackTo2FA,
    loading,
    captchaToken,
    setCaptchaToken,
    captchaKey,
    setCaptchaKey,
    username,
    setUsername,
    password,
    setPassword,
    showPasskeyPrompt,
    promptLoading,
    isPasskeySupported,
    detectedDevice,
    handlePasskeyPromptAccept,
    handlePasskeyPromptDismiss,
    handleSubmit,
    handleVerifyPasskeyChallenge,
    handlePasskeyLogin,
    handleVerify2FA
  };
}
