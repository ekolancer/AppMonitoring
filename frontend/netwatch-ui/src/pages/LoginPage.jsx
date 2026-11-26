import { useState, useEffect } from "react";
import { Lock, User, Eye, EyeOff, AlertCircle, RefreshCw, Wifi, WifiOff, ShieldCheck } from "lucide-react";
import { useAuth } from "../context/AuthContext";
import { cn } from "@/lib/utils";

export function LoginPage() {
  const { login } = useAuth();
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [showPw, setShowPw] = useState(false);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const [backendOk, setBackendOk] = useState(null);

  useEffect(() => {
    const check = () => {
      fetch("/api/health/live")
        .then(res => setBackendOk(res.ok))
        .catch(() => setBackendOk(false));
    };
    check();
    const timer = setInterval(check, 30000);
    return () => clearInterval(timer);
  }, []);

  async function handleSubmit(e) {
    e.preventDefault();
    if (!username.trim() || !password) return;
    setLoading(true);
    setError("");
    try {
      const res = await fetch("/api/auth/login", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ username: username.trim(), password }),
      });
      if (!res.ok) {
        const data = await res.json().catch(() => ({}));
        throw new Error(data.detail || "Invalid username or password");
      }
      const data = await res.json();
      login(data);
    } catch (err) {
      setError(err.message);
    } finally {
      setLoading(false);
    }
  }

  return (
    <div className="min-h-screen w-full flex items-center justify-center p-6 relative overflow-hidden" style={{ background: "#1C2434" }}>

      {/* Background grid effect */}
      <div className="absolute inset-0 opacity-[0.03]"
        style={{
          backgroundImage: `linear-gradient(rgba(255,255,255,0.5) 1px, transparent 1px), linear-gradient(90deg, rgba(255,255,255,0.5) 1px, transparent 1px)`,
          backgroundSize: "40px 40px"
        }}
      />

      {/* Radial glow accents */}
      <div className="absolute top-1/4 left-1/4 w-96 h-96 rounded-full blur-[120px]" style={{ background: "rgba(60,80,224,0.15)" }} />
      <div className="absolute bottom-1/4 right-1/4 w-80 h-80 rounded-full blur-[120px]" style={{ background: "rgba(16,185,129,0.08)" }} />

      {/* Login Card */}
      <div className="w-full max-w-[420px] relative z-10">
        <div className="rounded-md border p-10 shadow-nw-lg" style={{ background: "#24303F", borderColor: "#2E3A47" }}>

          {/* Logo & Branding */}
          <div className="flex flex-col items-center mb-8">
            <div className="w-16 h-16 rounded-md flex items-center justify-center mb-5 relative overflow-hidden"
              style={{ background: "rgba(60,80,224,0.15)", border: "1px solid rgba(60,80,224,0.3)" }}>
              <img src="/NetwatchLogo.png" alt="Appmon" className="w-full h-full object-contain p-2.5" />
            </div>
            <h1 className="text-2xl font-bold text-nw-text tracking-tight">
              APPMON<span style={{ color: "#3C50E0" }}>.</span>
            </h1>
            <p className="text-xs font-medium text-nw-text-secondary mt-1.5 tracking-wide">
              Domain & Infrastructure Monitoring
            </p>
          </div>

          <form onSubmit={handleSubmit} className="space-y-5">
            {/* Username */}
            <div className="space-y-1.5">
              <label className="text-xs font-semibold text-nw-text-secondary uppercase tracking-wider">Username</label>
              <div className="relative">
                <User size={15} className="absolute left-3.5 top-1/2 -translate-y-1/2 text-nw-text-muted" />
                <input
                  type="text"
                  placeholder="Enter username"
                  value={username}
                  onChange={(e) => setUsername(e.target.value)}
                  autoComplete="username"
                  autoFocus
                  className="w-full nw-input pl-10"
                />
              </div>
            </div>

            {/* Password */}
            <div className="space-y-1.5">
              <label className="text-xs font-semibold text-nw-text-secondary uppercase tracking-wider">Password</label>
              <div className="relative">
                <Lock size={15} className="absolute left-3.5 top-1/2 -translate-y-1/2 text-nw-text-muted" />
                <input
                  type={showPw ? "text" : "password"}
                  placeholder="Enter password"
                  value={password}
                  onChange={(e) => setPassword(e.target.value)}
                  autoComplete="current-password"
                  className="w-full nw-input pl-10 pr-12"
                />
                <button
                  type="button"
                  onClick={() => setShowPw(p => !p)}
                  className="absolute right-3.5 top-1/2 -translate-y-1/2 text-nw-text-muted hover:text-nw-text transition-colors"
                  tabIndex={-1}
                >
                  {showPw ? <EyeOff size={16} /> : <Eye size={16} />}
                </button>
              </div>
            </div>

            {/* Error */}
            {error && (
              <div className="flex items-center gap-2.5 p-3 rounded-sm border" style={{ background: "rgba(239,68,68,0.08)", borderColor: "rgba(239,68,68,0.2)" }}>
                <AlertCircle size={15} className="text-nw-danger flex-shrink-0" />
                <p className="text-xs font-medium text-nw-danger">{error}</p>
              </div>
            )}

            {/* Submit */}
            <button
              type="submit"
              disabled={loading || !username.trim() || !password}
              className={cn(
                "w-full py-3 rounded-sm text-sm font-semibold transition-all duration-150 flex items-center justify-center gap-2",
                loading || !username.trim() || !password
                  ? "cursor-not-allowed opacity-40"
                  : "text-white hover:opacity-90 active:scale-[0.98]"
              )}
              style={loading || !username.trim() || !password
                ? { background: "#24303F", border: "1px solid #2E3A47", color: "#98a2b3" }
                : { background: "#3C50E0", boxShadow: "0 4px 20px rgba(60,80,224,0.35)" }
              }
            >
              {loading ? (
                <>
                  <RefreshCw size={14} className="animate-spin" />
                  <span>Authenticating...</span>
                </>
              ) : (
                <>
                  <ShieldCheck size={14} />
                  <span>Sign In</span>
                </>
              )}
            </button>
          </form>

          {/* Footer */}
          <div className="mt-8 pt-6 border-t text-center space-y-3" style={{ borderColor: "#2E3A47" }}>
            <div className="flex items-center justify-center gap-2">
              {backendOk === null ? (
                <RefreshCw size={11} className="text-nw-text-muted animate-spin" />
              ) : backendOk ? (
                <div className="nw-dot-online" />
              ) : (
                <div className="nw-dot-offline" />
              )}
              <span className="text-xs text-nw-text-secondary">
                Server: {backendOk === null ? "Connecting..." : backendOk ? "Online" : "Offline"}
              </span>
            </div>
            <p className="text-[11px] text-nw-text-muted">
              Internal Use Only — Badan Nasional Penanggulangan Bencana
            </p>
          </div>
        </div>
      </div>
    </div>
  );
}
