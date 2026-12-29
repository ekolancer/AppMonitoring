import { useState, useEffect } from "react";
import { Lock, User, Eye, EyeOff, AlertCircle, RefreshCw, ShieldCheck } from "lucide-react";
import { useAuth } from "../context/AuthContext";
import { cn } from "@/lib/utils";
import { api } from "../lib/api";

export function LoginPage({ onLoginIntent }) {
  const { login, sessionMessage, recoveryCodes, clearRecovery } = useAuth();
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [needsMfa, setNeedsMfa] = useState(false);
  const [mfaCode, setMfaCode] = useState("");
  const [enrollment, setEnrollment] = useState(null);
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
    if (loading || !username.trim() || !password || (needsMfa && !mfaCode.trim())) return;
    setLoading(true);
    setError("");
    try {
      const request = api.login(username.trim(), password, { mfaCode: mfaCode.trim() });
      onLoginIntent?.();
      const data = await request;
      setPassword("");
      setMfaCode("");
      const { recovery_codes: codes, ...session } = data;
      if (codes?.length) setEnrollment({ codes, session });
      else login(session);
    } catch (err) {
      if (err.code === "MFA_CODE_REQUIRED") {
        setNeedsMfa(true);
      } else if (err.code === "MFA_ENROLLMENT_REQUIRED") {
        setError("Pendaftaran MFA diperlukan. Hubungi operator untuk menyiapkan autentikator.");
      } else if (err.code === "MFA_CODE_INVALID") {
        setNeedsMfa(true);
        setMfaCode("");
        setError("Kode tidak valid, kedaluwarsa, atau sudah dipakai.");
      } else if (err.status === 401) setError("Username atau password tidak sesuai.");
      else if (err.status === 429) setError("Terlalu banyak percobaan masuk. Tunggu sebentar sebelum mencoba lagi.");
      else if (err.status === 503) setError("Server belum siap. Coba lagi setelah layanan tersedia.");
      else setError(err.message || "Tidak dapat terhubung ke server.");
    } finally {
      setLoading(false);
    }
  }

  if (enrollment || recoveryCodes) return <main className="min-h-screen grid place-items-center bg-nw-bg p-6">
    <section className="w-full max-w-md space-y-4 rounded-md border border-nw-border bg-nw-surface p-6">
      <h1 className="text-xl font-semibold text-nw-text">Simpan kode pemulihan MFA</h1>
      <p className="text-sm text-nw-text-secondary">Simpan kode ini di tempat privat. Setiap kode hanya dapat dipakai sekali dan hanya ditampilkan sekarang.</p>
      <ul className="space-y-1">{(enrollment?.codes ?? recoveryCodes).map(code => <li key={code}>
        <code className="break-all">{code.match(/.{4}/g).join("-")}</code>
      </li>)}</ul>
      <button type="button" className="nw-btn-primary" onClick={() => {
        setEnrollment(null);
        if (enrollment) login(enrollment.session);
        else clearRecovery();
      }}>Saya sudah menyimpan kode</button>
    </section>
  </main>;

  return (
    <div className="min-h-screen w-full flex items-center justify-center p-6 relative overflow-hidden bg-nw-bg">

      {/* Login Card */}
      <div className="w-full max-w-[420px] relative z-10 [&_button:focus-visible]:outline-[#a5b4fc]">
        <div className="rounded-md border border-nw-border bg-nw-surface p-6 sm:p-10">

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
              Monitoring Domain & Infrastruktur
            </p>
          </div>

          <p className="mb-5 text-xs text-nw-text-secondary leading-relaxed">
            Selamat Datang kembali,  <strong>Silahkan login</strong> untuk melanjutkan ke dashboard monitoring.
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
                  onChange={e => { setUsername(e.target.value); setNeedsMfa(false); setMfaCode(""); }}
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
                  onFocus={onLoginIntent}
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

            {needsMfa && <div className="space-y-1.5">
              <label htmlFor="login-mfa-code" className="text-xs font-semibold text-nw-text-secondary">
                Kode autentikator atau kode pemulihan
              </label>
              <input id="login-mfa-code" className="nw-input w-full" value={mfaCode}
                autoComplete="one-time-code" autoFocus maxLength={48}
                onChange={event => setMfaCode(event.target.value)}
                aria-describedby={error ? "login-error" : undefined} />
            </div>}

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
              disabled={loading || !username.trim() || !password || (needsMfa && !mfaCode.trim())}
              className={cn(
                "w-full py-3 rounded-sm text-sm font-semibold transition-all duration-150 flex items-center justify-center gap-2",
                loading || !username.trim() || !password
                  ? "cursor-not-allowed opacity-40"
                  : "text-white hover:opacity-90 active:scale-[0.98]"
              )}
              style={loading || !username.trim() || !password
                ? { background: "var(--nw-surface)", border: "1px solid var(--nw-border)", color: "var(--nw-text-secondary)" }
                : { background: "#3C50E0", boxShadow: "0 4px 20px rgba(60,80,224,0.35)" }
              }
            >
              {loading ? (
                <>
                  <RefreshCw size={14} className="animate-spin" />
                  <span>Memeriksa akun…</span>
                </>
              ) : (
                <>
                  <ShieldCheck size={14} />
                  <span>Masuk</span>
                </>
              )}
            </button>
          </form>

          {/* Footer */}
          <div className="mt-8 pt-6 border-t border-nw-border text-center space-y-3">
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
              © {new Date().getFullYear()} Badan Nasional Penanggulangan Bencana
            </p>
          </div>
        </div>
      </div>
    </div>
  );
}
