import { useState, useEffect, useRef } from "react";
import {
  Lock,
  User,
  Eye,
  EyeOff,
  AlertCircle,
  RefreshCw,
  ShieldCheck,
} from "lucide-react";
import { useAuth } from "../context/AuthContext";
import "./noc-login.css";
import { api } from "../lib/api";

export function LoginPage({ onLoginIntent }) {
  const { login, sessionMessage, recoveryCodes, clearRecovery } = useAuth();
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [needsMfa, setNeedsMfa] = useState(false);
  const [mfaCode, setMfaCode] = useState("");
  const [recovery, setRecovery] = useState(false);
  const codeRef = useRef(null);
  const [enrollment, setEnrollment] = useState(null);
  const [showPw, setShowPw] = useState(false);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const [backendOk, setBackendOk] = useState(null);

  const validCode = recovery
    ? /^[a-f0-9]{32}$/i.test(mfaCode.trim().replaceAll("-", ""))
    : /^\d{6}$/.test(mfaCode);
  const canSubmit =
    !loading && !!username.trim() && !!password && (!needsMfa || validCode);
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
        if (!controller.signal.aborted)
          setBackendOk(error.status === 503 ? "unready" : "unreachable");
      } finally {
        checking = false;
      }
    };
    check();
    const timer = window.setInterval(check, 30000);
    return () => {
      controller.abort();
      window.clearInterval(timer);
    };
  }, []);

  useEffect(() => {
    if (needsMfa && !loading) codeRef.current?.focus();
  }, [needsMfa, recovery, loading]);

  async function handleSubmit(e) {
    e.preventDefault();
    if (!canSubmit) return;
    setLoading(true);
    setError("");
    try {
      const request = api.login(username.trim(), password, {
        mfaCode: mfaCode.trim(),
      });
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
        setError(
          "Pendaftaran MFA diperlukan. Hubungi operator untuk menyiapkan autentikator.",
        );
      } else if (err.code === "MFA_CODE_INVALID") {
        setNeedsMfa(true);
        setMfaCode("");
        setError("Kode tidak valid, kedaluwarsa, atau sudah dipakai.");
      } else if (err.status === 401)
        setError("Nama pengguna atau kata sandi tidak sesuai.");
      else if (err.status === 429)
        setError(
          "Terlalu banyak percobaan masuk. Tunggu sebentar sebelum mencoba lagi.",
        );
      else if (err.status === 503)
        setError("Server belum siap. Coba lagi setelah layanan tersedia.");
      else setError(err.message || "Tidak dapat terhubung ke server.");
    } finally {
      setLoading(false);
    }
  }

  const codes = enrollment?.codes ?? recoveryCodes;
  const status =
    { ready: "Siap", unready: "Belum siap", unreachable: "Tidak terjangkau" }[
      backendOk
    ] ?? "Menghubungkan…";
  const describedBy = error ? "login-error" : undefined;
  return (
    <main className="login-noc">
      <Signal />
      <div className="login-wrap">
        <section className="login-panel" aria-labelledby="login-title">
          <header>
            <img src="/AppMonLogo.png" width="52" height="52" alt="" />
            <div>
              <strong>
                AppMon<span>.</span>
              </strong>
              <p>Monitoring Domain &amp; Infrastruktur</p>
            </div>
          </header>
          {codes ? (
            <>
              <h1 id="login-title">Simpan kode pemulihan MFA</h1>
              <p>
                Simpan kode ini di tempat privat. Setiap kode hanya dapat
                dipakai sekali dan hanya ditampilkan sekarang.
              </p>
              <ul className="login-codes">
                {codes.map((code) => (
                  <li key={code}>
                    <code>{code.match(/.{1,4}/g).join("-")}</code>
                  </li>
                ))}
              </ul>
              <button
                className="login-submit"
                type="button"
                onClick={() => {
                  setEnrollment(null);
                  if (enrollment) login(enrollment.session);
                  else clearRecovery();
                }}
              >
                Saya sudah menyimpan kode
              </button>
            </>
          ) : (
            <>
              <h1 id="login-title">
                {needsMfa ? "Verifikasi masuk" : "Selamat datang kembali"}
              </h1>
              <p>
                {needsMfa
                  ? "Pilih metode verifikasi untuk melanjutkan."
                  : "Masuk ke dashboard monitoring."}
              </p>
              {sessionMessage && (
                <p className="login-note" role="status">
                  <ShieldCheck size={18} aria-hidden />
                  {sessionMessage}
                </p>
              )}
              <form onSubmit={handleSubmit} aria-busy={loading}>
                <div>
                  <label htmlFor="login-username">Nama pengguna</label>
                  <div className="login-field">
                    <User size={18} aria-hidden />
                    <input
                      id="login-username"
                      required
                      autoFocus
                      autoComplete="username"
                      maxLength={100}
                      disabled={loading}
                      placeholder="Masukkan nama pengguna"
                      value={username}
                      aria-invalid={!!error}
                      aria-describedby={describedBy}
                      onChange={(event) => {
                        setUsername(event.target.value);
                        setNeedsMfa(false);
                        setMfaCode("");
                        setRecovery(false);
                        setError("");
                      }}
                    />
                  </div>
                </div>
                <div>
                  <label htmlFor="login-password">Kata sandi</label>
                  <div className="login-field">
                    <Lock size={18} aria-hidden />
                    <input
                      id="login-password"
                      required
                      onFocus={onLoginIntent}
                      autoComplete="current-password"
                      disabled={loading}
                      type={showPw ? "text" : "password"}
                      placeholder="Masukkan kata sandi"
                      value={password}
                      aria-invalid={!!error}
                      aria-describedby={describedBy}
                      onChange={(event) => setPassword(event.target.value)}
                    />
                    <button
                      type="button"
                      disabled={loading}
                      aria-pressed={showPw}
                      aria-label={
                        showPw
                          ? "Sembunyikan kata sandi"
                          : "Tampilkan kata sandi"
                      }
                      onClick={() => setShowPw(!showPw)}
                    >
                      {showPw ? <EyeOff size={19} /> : <Eye size={19} />}
                    </button>
                  </div>
                </div>
                {needsMfa && (
                  <>
                    <div
                      role="group"
                      aria-label="Metode verifikasi"
                      className="login-method" data-noc-segments=""
                    >
                      {["Autentikator", "Kode pemulihan"].map(
                        (label, index) => (
                          <button
                            type="button"
                            key={label}
                            disabled={loading}
                            aria-pressed={recovery === !!index}
                            onClick={() => {
                              if (recovery !== !!index) {
                                setMfaCode("");
                                setError("");
                                setRecovery(!!index);
                              }
                            }}
                          >
                            {label}
                          </button>
                        ),
                      )}
                    </div>
                    {recovery ? (
                      <div>
                        <label htmlFor="login-mfa-code">
                          Kode sekali pakai <small>32 karakter</small>
                        </label>
                        <textarea
                          id="login-mfa-code"
                          ref={codeRef}
                          autoComplete="one-time-code"
                          required
                          maxLength={48}
                          disabled={loading}
                          placeholder="Tempel kode pemulihan"
                          spellCheck={false}
                          autoCapitalize="none"
                          rows={2}
                          aria-describedby={describedBy}
                          aria-invalid={!!error}
                          value={mfaCode}
                          onChange={(event) =>
                            setMfaCode(
                              event.target.value.replace(/[\r\n]/g, ""),
                            )
                          }
                          onKeyDown={(event) => {
                            if (event.key === "Enter") {
                              event.preventDefault();
                              event.currentTarget.form.requestSubmit();
                            }
                          }}
                        />
                        {mfaCode && !validCode && (
                          <small>
                            Gunakan 32 karakter 0–9 dan A–F, dengan atau tanpa
                            tanda hubung.
                          </small>
                        )}
                      </div>
                    ) : (
                      <OtpField
                        inputRef={codeRef}
                        value={mfaCode}
                        onChange={setMfaCode}
                        disabled={loading}
                        error={describedBy}
                      />
                    )}
                  </>
                )}
                {error && (
                  <p className="login-note" id="login-error" role="alert">
                    <AlertCircle size={18} aria-hidden />
                    {error}
                  </p>
                )}
                <button
                  className="login-submit"
                  type="submit"
                  aria-busy={loading}
                  disabled={!canSubmit}
                >
                  {loading ? (
                    <>
                      <RefreshCw
                        className="animate-spin"
                        size={17}
                        aria-hidden
                      />
                      Memeriksa akun…
                    </>
                  ) : (
                    <>
                      <ShieldCheck size={18} aria-hidden />
                      Masuk
                    </>
                  )}
                </button>
              </form>
              <footer role="status" data-health={backendOk}>
                {backendOk ? (
                  <i />
                ) : (
                  <RefreshCw size={13} className="animate-spin" aria-hidden />
                )}
                Server <strong>{status}</strong>
              </footer>
            </>
          )}
        </section>
        <p className="login-credit">
          © {new Date().getFullYear()} Badan Nasional Penanggulangan Bencana
        </p>
      </div>
    </main>
  );
}

// A single native input keeps autofill, paste and keyboard selection intact.
function OtpField({ inputRef, value, onChange, disabled, error }) {
  const [selection, setSelection] = useState([0, 0]);
  function select(event) {
    setSelection([event.target.selectionStart, event.target.selectionEnd]);
  }
  return (
    <div>
      <label htmlFor="login-mfa-code">Kode 6 digit</label>
      <div className="login-otp" data-error={!!error}>
        <input
          id="login-mfa-code"
          ref={inputRef}
          value={value}
          required
          disabled={disabled}
          inputMode="numeric"
          autoComplete="one-time-code"
          pattern="[0-9]{6}"
          aria-invalid={!!error}
          aria-describedby={error}
          onSelect={select}
          onFocus={select}
          onChange={(event) =>
            onChange(event.target.value.replace(/\D/g, "").slice(0, 6))
          }
          onPaste={(event) => {
            const digits = event.clipboardData
              .getData("text")
              .replace(/[\s-]/g, "");
            if (!/^\d{1,6}$/.test(digits)) {
              event.preventDefault();
              return;
            }
            if (digits.length === 6) {
              event.preventDefault();
              onChange(digits);
              requestAnimationFrame(() =>
                inputRef.current?.setSelectionRange(6, 6),
              );
            }
          }}
          onClick={(event) => {
            if (!event.detail) return;
            const input = event.currentTarget;
            const slot = Math.min(
              value.length,
              Math.floor(
                (6 * (event.clientX - input.getBoundingClientRect().left)) /
                  input.offsetWidth,
              ),
            );
            input.setSelectionRange(slot, slot + 1);
          }}
        />
        {Array.from({ length: 6 }, (_, i) => (
          <span
            key={i}
            aria-hidden="true"
            data-active={
              selection[0] === i || (selection[0] < i && selection[1] > i)
            }
          >
            {value[i]}
          </span>
        ))}
      </div>
    </div>
  );
}
function Signal() {
  return (
    <div className="login-signal" aria-hidden="true">
      {[false, true].map((right) => (
        <svg
          key={String(right)}
          viewBox="0 0 472 256"
          preserveAspectRatio="none"
        >
          <path
            d="M0 128H76L99 112L127 146L155 60L182 195L207 119L221 128H305L334 106L354 138L375 128H472"
            fill="none"
            stroke="#1f635f"
            strokeWidth="2"
          />
          {[
            [76, 128],
            [155, 60],
            [305, 128],
          ].map(([cx, cy]) => (
            <circle
              key={cx}
              cx={cx}
              cy={cy}
              r="6"
              stroke="#103435"
              strokeWidth="4"
              fill="#4cddba"
            />
          ))}
        </svg>
      ))}
    </div>
  );
}
