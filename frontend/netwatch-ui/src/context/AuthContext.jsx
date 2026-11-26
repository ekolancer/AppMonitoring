/**
 * AuthContext.jsx
 * Memory-only auth store — token is lost on page refresh (intentional).
 * Provides: token, user {username, role}, login(), logout()
 */
import { createContext, useContext, useState, useCallback } from "react";

const AuthContext = createContext(null);

export function AuthProvider({ children }) {
  const [auth, setAuth] = useState(null);
  // auth = { token, username, role, expiresAt }

  const login = useCallback((payload) => {
    // payload = LoginResponse from backend
    setAuth({
      token:     payload.access_token,
      username:  payload.username,
      role:      payload.role,
      expiresAt: Date.now() + payload.expires_in * 1000,
    });
  }, []);

  const logout = useCallback(() => setAuth(null), []);

  const isExpired = auth ? Date.now() > auth.expiresAt : true;
  const isAuth    = !!auth && !isExpired;

  return (
    <AuthContext.Provider value={{ auth, isAuth, login, logout }}>
      {children}
    </AuthContext.Provider>
  );
}

export function useAuth() {
  const ctx = useContext(AuthContext);
  if (!ctx) throw new Error("useAuth must be used inside <AuthProvider>");
  return ctx;
}

// Role helpers
export function useRole() {
  const { auth } = useAuth();
  const role = auth?.role ?? "user";
  return {
    role,
    isAdmin: role === "admin",
    isUser:  true, // all roles can view/monitor
  };
}