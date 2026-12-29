import { createContext, useCallback, useContext, useEffect, useRef, useState } from "react";
import { api, setApiToken } from "../lib/api";

import { ReauthenticationDialog } from "../components/modals/ReauthenticationDialog";

const AuthContext = createContext(null);

export function AuthProvider({ children }) {
  const [auth, setAuth] = useState(null);
  const [recoveryCodes, setRecoveryCodes] = useState(null);
  const [sessionMessage, setSessionMessage] = useState("");
  const [authNotice, setAuthNotice] = useState("");
  const current = useRef(null);
  const sessionId = useRef(0);
  const restoring = useRef(false);
  const challenge = useRef(null);
  const [showReauthentication, setShowReauthentication] = useState(false);

  const finishChallenge = useCallback((error) => {
    const pending = challenge.current;
    if (!pending) return;
    challenge.current = null;
    setShowReauthentication(false);
    if (error) pending.reject(error);
    else pending.resolve();
  }, []);

  const logout = useCallback((reason = "", codes = null) => {
    setRecoveryCodes(codes);
    finishChallenge(new Error("Sesi sudah berakhir."));
    current.current = null;
    setApiToken(null);
    setAuth(null);
    setAuthNotice("");
    setSessionMessage(restoring.current ? "Data hasil restore sedang diaktifkan. Setelah aplikasi siap, masuk menggunakan akun dari backup NetWatch." : typeof reason === "string" ? reason : "");
    restoring.current = false;
  }, [finishChallenge]);

  const signOut = useCallback(async () => {
    const token = current.current?.token;
    if (!token) return;
    try {
      await api.logout({ token });
      if (current.current?.token === token) logout();
    } catch (error) {
      if (current.current?.token === token) setAuthNotice(error.message);
    }
  }, [logout]);

  const withRecentAuth = useCallback(async (action) => {
    const token = current.current?.token;
    if (!token) throw new Error("Sesi sudah berakhir.");
    try {
      return await action({ token });
    } catch (error) {
      if (error.code === "SESSION_UPGRADE_REQUIRED") {
        if (current.current?.token === token) logout("Masuk kembali untuk mengaktifkan pengelolaan sesi.");
        throw error;
      }
      if (error.code !== "REAUTH_REQUIRED" || current.current?.token !== token) throw error;
    }
    await new Promise((resolve, reject) => {
      if (challenge.current) {
        reject(new Error("Selesaikan konfirmasi yang sedang terbuka."));
        return;
      }
      challenge.current = { token, resolve, reject };
      setShowReauthentication(true);
    });
    if (current.current?.token !== token) throw new Error("Sesi sudah berakhir.");
    return action({ token });
  }, [logout]);

  const confirmReauthentication = async (password, mfaCode, signal) => {
    const pending = challenge.current;
    if (!pending) return;
    await api.reauthenticate(password, mfaCode, { token: pending.token, signal });
    if (challenge.current === pending) finishChallenge();
  };

  const login = useCallback((payload) => {
    if (!payload.access_token || !Number.isFinite(payload.expires_in) || payload.expires_in <= 0) {
      throw new Error("Respons sesi tidak valid. Silakan masuk kembali.");
    }
    const next = {
      token: payload.access_token,
      sessionId: ++sessionId.current,
      username: payload.username,
      role: payload.role,
      mfaEnabled: payload.mfa_enabled === true,
      expiresAt: Date.now() + payload.expires_in * 1000,
    };
    restoring.current = false;
    current.current = next;
    setApiToken(next.token);
    setAuth(next);
    setSessionMessage("");
    setAuthNotice("");
  }, []);

  useEffect(() => {
    const starting = () => { restoring.current = true; setAuthNotice("Data hasil restore sedang diaktifkan. Aplikasi akan dimuat ulang."); };
    const completed = () => { if (restoring.current) { restoring.current = false; logout("Pemulihan selesai. Masuk menggunakan akun dari backup NetWatch."); } };
    window.addEventListener("netwatch:restore-starting", starting);
    window.addEventListener("netwatch:restore-completed", completed);
    return () => { window.removeEventListener("netwatch:restore-starting", starting); window.removeEventListener("netwatch:restore-completed", completed); };
  }, [logout]);

  useEffect(() => {
    const unauthorized = (event) => {
      if (event.detail?.token && event.detail.token !== current.current?.token) return;
      if (current.current) logout("Sesi sudah berakhir atau hak akses berubah. Silakan masuk kembali.");
    };
    window.addEventListener("netwatch:unauthorized", unauthorized);
    return () => window.removeEventListener("netwatch:unauthorized", unauthorized);
  }, [logout]);

  useEffect(() => {
    if (!auth?.token) return;
    const token = auth.token;
    const controller = new AbortController();
    let inflight = false;
    const verify = async () => {
      if (inflight || controller.signal.aborted || current.current?.token !== token) return;
      inflight = true;
      try {
        const user = await api.me({ signal: controller.signal, token });
        if (controller.signal.aborted || current.current?.token !== token) return;
        const next = { ...current.current, username: user.username, role: user.role };
        current.current = next;
        setAuth((previous) => previous?.token === token ? next : previous);
        setAuthNotice("");
      } catch (error) {
        if (controller.signal.aborted || current.current?.token !== token) return;
        if (error.status === 401 || error.status === 403) {
          logout("Sesi sudah berakhir atau hak akses berubah. Silakan masuk kembali.");
        } else {
          setAuthNotice("Status sesi belum dapat diperiksa. Server sedang tidak tersedia; pemeriksaan akan diulang.");
        }
      } finally {
        inflight = false;
      }
    };
    const expiry = window.setTimeout(() => {
      if (current.current?.token === token) logout("Sesi kedaluwarsa. Silakan masuk kembali.");
    }, Math.max(0, auth.expiresAt - Date.now()));
    const interval = window.setInterval(verify, 30000);
    const focus = () => { if (document.visibilityState !== "hidden") verify(); };
    window.addEventListener("focus", focus);
    document.addEventListener("visibilitychange", focus);
    verify();
    return () => {
      controller.abort();
      window.clearTimeout(expiry);
      window.clearInterval(interval);
      window.removeEventListener("focus", focus);
      document.removeEventListener("visibilitychange", focus);
    };
  }, [auth?.token, auth?.expiresAt, logout]);

  return (
    <AuthContext.Provider value={{ auth, isAuth: !!auth, login, logout, signOut, withRecentAuth, sessionMessage, authNotice, recoveryCodes, clearRecovery: () => setRecoveryCodes(null) }}>
      {children}
      {showReauthentication && <ReauthenticationDialog
        mfaEnabled={auth?.mfaEnabled}
        onConfirm={confirmReauthentication}
        onCancel={() => finishChallenge(new Error("Tindakan dibatalkan."))}
      />}
    </AuthContext.Provider>
  );
}

// Auth hooks share the provider module so consumers use one session store.
// eslint-disable-next-line react-refresh/only-export-components
export function useAuth() {
  const ctx = useContext(AuthContext);
  if (!ctx) throw new Error("useAuth must be used inside <AuthProvider>");
  return ctx;
}

// eslint-disable-next-line react-refresh/only-export-components
export function useRole() {
  const { auth } = useAuth();
  const role = auth?.role ?? "user";
  return { role, isAdmin: role === "admin", isUser: !!auth };
}
