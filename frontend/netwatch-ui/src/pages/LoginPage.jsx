import { useState, useEffect } from "react";
import { Lock, User, Eye, EyeOff, AlertCircle, RefreshCw, ShieldCheck } from "lucide-react";
import { useAuth } from "../context/AuthContext";
import { cn } from "@/lib/utils";
import { api } from "../lib/api";

export function LoginPage() {
  const { login, sessionMessage } = useAuth();
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [showPw, setShowPw] = useState(false);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const [backendOk, setBackendOk] = useState(null);

  useEffect(() => {
    const controller = new AbortController();
    let checking = false;
    const check = async () => {
      if (checking) return;
      checking = true;
      try {
        await api.health({ signal: controller.signal });
        if (!controller.signal.aborted) setBackendOk("ready");
      } catch (error) {
        if (!controller.signal.aborted) setBackendOk(error.status === 503 ? "unready" : "unreachable");
      } finally { checking = false; }
    };
    check();
    const timer = window.setInterval(check, 30000);
    return () => { controller.abort(); window.clearInterval(timer); };
  }, []);

  async function handleSubmit(e) {
    e.preventDefault();
    if (loading || !username.trim() || !password) return;
    setLoading(true);
    setError("");
    try {
      const data = await api.login(username.trim(), password);
      login(data);
      setPassword("");
    } catch (err) {
      if (err.status === 401) setError("Username atau password tidak sesuai.");
      else if (err.status === 429) setError("Terlalu banyak percobaan masuk. Tunggu sebentar sebelum mencoba lagi.");
      else if (err.status === 503) setError("Server belum siap. Coba lagi setelah layanan tersedia.");
      else setError(err.message || "Tidak dapat terhubung ke server.");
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
      <div className="w-full max-w-[420px] relative z-10 [&_button:focus-visible]:outline-[#a5b4fc]">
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

          <p className="mb-5 text-xs text-nw-text-secondary leading-relaxed">
            Sesi disimpan selama halaman ini terbuka. Muat ulang halaman mengharuskan Anda masuk kembali.
          </p>
          {sessionMessage && <p role="status" className="mb-4 rounded-sm border border-nw-border p-3 text-sm text-nw-text">{sessionMessage}</p>}
          <form onSubmit={handleSubmit} className="space-y-5" aria-busy={loading}>
            {/* Username */}
            <div className="space-y-1.5">
              <label htmlFor="login-username" className="text-xs font-semibold text-nw-text-secondary uppercase tracking-wider">Username</label>
              <div className="relative">
                <User size={15} className="absolute left-3.5 top-1/2 -translate-y-1/2 text-nw-text-secondary" />
                <input
                  id="login-username"
                  type="text"
                  required
                  maxLength={100}
                  disabled={loading}
                  aria-invalid={!!error}
                  aria-describedby={error ? "login-error" : undefined}
                  placeholder="Enter username"
                  value={username}
                  onChange={(e) => setUsername(e.target.value)}
                  autoComplete="username"
                  autoFocus
                  className="w-full nw-input pl-10 border-[#718096] placeholder:text-nw-text-secondary focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[#a5b4fc]"
                />
              </div>
            </div>

            {/* Password */}
            <div className="space-y-1.5">
              <label htmlFor="login-password" className="text-xs font-semibold text-nw-text-secondary uppercase tracking-wider">Password</label>
              <div className="relative">
                <Lock size={15} className="absolute left-3.5 top-1/2 -translate-y-1/2 text-nw-text-secondary" />
                <input
                  id="login-password"
                  required
                  disabled={loading}
                  aria-invalid={!!error}
                  aria-describedby={error ? "login-error" : undefined}
                  type={showPw ? "text" : "password"}
                  placeholder="Enter password"
                  value={password}
                  onChange={(e) => setPassword(e.target.value)}
                  autoComplete="current-password"
                  className="w-full nw-input pl-10 pr-12 border-[#718096] placeholder:text-nw-text-secondary focus-visible:outline focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[#a5b4fc]"
                />
                <button
                  type="button"
                  onClick={() => setShowPw(p => !p)}
                  className="absolute right-3.5 top-1/2 -translate-y-1/2 text-nw-text-secondary hover:text-nw-text transition-colors"
                  aria-label={showPw ? "Sembunyikan password" : "Tampilkan password"}
                  aria-pressed={showPw}
                  disabled={loading}
                >
                  {showPw ? <EyeOff size={16} /> : <Eye size={16} />}
                </button>
              </div>
            </div>

            {/* Error */}
            {error && (
              <div className="flex items-center gap-2.5 p-3 rounded-sm border" style={{ background: "rgba(239,68,68,0.08)", borderColor: "rgba(239,68,68,0.2)" }}>
                <AlertCircle size={15} className="text-nw-danger-ink flex-shrink-0" />
                <p id="login-error" role="alert" className="text-xs font-medium text-[#fca5a5]">{error}</p>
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
                <RefreshCw size={11} className="text-nw-text-secondary animate-spin" />
              ) : backendOk === "ready" ? (
                <div className="nw-dot-online" />
              ) : (
                <div className="nw-dot-offline" />
              )}
              <span role="status" className="text-xs text-nw-text-secondary">
                Server: {backendOk === null ? "Menghubungkan..." : backendOk === "ready" ? "Siap" : backendOk === "unready" ? "Belum siap" : "Tidak terjangkau"}
              </span>
            </div>
            <p className="text-[11px] text-nw-text-secondary">
              Internal Use Only — Badan Nasional Penanggulangan Bencana
            </p>
          </div>
        </div>
      </div>
    </div>
  );
}
