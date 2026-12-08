import { useSyncExternalStore } from 'react';
import tokenService from '../services/token.service';

let cachedSerializedUser = undefined;
let cachedParsedUser = null;

function subscribeToAuthUser(callback) {
  if (typeof window === 'undefined') return () => {};
  window.addEventListener('auth-change', callback);
  window.addEventListener('storage', callback);
  return () => {
    window.removeEventListener('auth-change', callback);
    window.removeEventListener('storage', callback);
  };
}

function getAuthUserSnapshot() {
  let user = null;
  try {
    user = tokenService.getUser();
  } catch {
    user = null;
  }

  let serialized = null;
  try {
    serialized = user ? JSON.stringify(user) : null;
  } catch {
    serialized = null;
  }

  if (serialized !== cachedSerializedUser) {
    cachedSerializedUser = serialized;
    cachedParsedUser = user;
  }
  return cachedParsedUser;
}

export function useAuthUser() {
  return useSyncExternalStore(subscribeToAuthUser, getAuthUserSnapshot, () => null);
}
