import { useEffect, useRef, useState } from "react";
import { QRCodeSVG } from "qrcode.react";
import { ShieldCheck, Shield, KeyRound } from "lucide-react";
import { useAuth } from "../../context/AuthContext";
import { api } from "../../lib/api";

const errors = {
  MFA_CODE_INVALID: "Kode tidak valid atau sudah dipakai. Coba kode berikutnya.",
  MFA_CODE_REQUIRED: "Masukkan kode autentikator atau pemulihan.",
  REAUTH_INVALID: "Kata sandi salah. Coba lagi.",
  MFA_SETUP_EXPIRED: "Pendaftaran kedaluwarsa. Mulai lagi untuk mendapat kunci baru.",
};

export function AccountMfa({ enabled, busy, setBusy }) {
  const { auth, logout } = useAuth();
  const [editing, setEditing] = useState(false);
  const [setup, setSetup] = useState(null);
  const [password, setPassword] = useState("");
  const [code, setCode] = useState("");
  const [error, setError] = useState("");
  const control = useRef(null);
  const Icon = enabled ? ShieldCheck : Shield;

  useEffect(() => {
    if (editing) control.current?.focus();
  }, [editing, setup]);

  function reset() {
    setPassword("");
    setSetup(null);
    setCode("");
    setEditing(false);
    setError("");
  }

  async function submit(event) {
    event.preventDefault();
    if (busy) return;
    setError("");
    setBusy(true);
    try {
      if (enabled) {
        await api.disableMfa(password, code.trim());
        logout("MFA dinonaktifkan. Semua sesi berakhir. Masuk kembali dengan kata sandi.");
      } else if (setup) {
        const data = await api.confirmMfa(setup.challenge, code.trim());
        logout("MFA aktif. Masuk kembali dengan kode baru dari autentikator.", data.recovery_codes);
      } else {
        setSetup(await api.setupMfa(password));
      }
    } catch (issue) {
      if (issue.code === "MFA_SETUP_EXPIRED") setSetup(null);
      setError(errors[issue.code] || (issue.status === 429 ? "Terlalu banyak percobaan. Coba lagi nanti." : issue.message));
    } finally {
      setPassword("");
      setCode("");
      setBusy(false);
    }
  }

  return <section aria-labelledby="mfa-title" className="min-w-0 border-y border-nw-border py-4 text-sm">
    <div className="flex items-center gap-3">
      <Icon size={22} className={enabled ? "text-nw-success-ink" : "text-nw-text-secondary"} aria-hidden />
      <div className="min-w-0 flex-1">
        <h2 id="mfa-title" className="font-semibold">Autentikasi dua faktor (MFA)</h2>
        <p className="break-all text-xs text-nw-text-secondary">{auth.username}</p>
      </div>
      <span className={`flex items-center gap-1.5 text-xs font-semibold ${enabled ? "text-nw-success-ink" : "text-nw-text-secondary"}`}>
        <span aria-hidden className="size-2 rounded-full bg-current" />{enabled ? "Aktif" : "Nonaktif"}
      </span>
    </div>
    {!editing ? <>
      <p className="my-3 text-nw-text-secondary">{enabled
        ? "Login dan tindakan sensitif memerlukan kata sandi serta kode kedua."
        : "Tambahkan kode dari aplikasi autentikator untuk melindungi akun ini."}</p>
      <button type="button" disabled={busy} className={enabled ? "nw-btn-secondary" : "nw-btn-primary"} onClick={() => setEditing(true)}>
        {enabled ? "Nonaktifkan MFA" : "Aktifkan MFA"}
      </button>
    </> : <form className="mt-4 space-y-3" onSubmit={submit} noValidate>
      {setup ? <div className="flex flex-wrap items-center gap-4">
        <QRCodeSVG value={setup.otpauth_uri} size={156} marginSize={4} className="rounded-sm" aria-label="Kode QR autentikator" role="img" />
        <div className="min-w-0 flex-1 basis-48 space-y-2">
          <p>Pindai dengan aplikasi autentikator atau masukkan kunci ini secara manual.</p>
          <code className="block select-all break-all rounded-sm bg-nw-surface-2 p-2 font-mono text-sm">{setup.setup_key}</code>
          <p className="text-xs text-nw-text-secondary">Kunci pribadi · Berlaku hingga {new Date(setup.expires_at).toLocaleTimeString("id-ID")}</p>
        </div>
      </div> : <>
        <p className="text-nw-text-secondary">{enabled ? "Kode pemulihan akan dihapus. Akun ini hanya akan dilindungi kata sandi." : "Konfirmasi kata sandi untuk mendapatkan kode QR pribadi."}</p>
        <label className="block">Kata sandi saat ini
          <input className="nw-input mt-1 w-full" ref={control} type="password" autoComplete="current-password" disabled={busy} value={password} onChange={e => setPassword(e.target.value)} required />
        </label>
      </>}
      {(enabled || setup) && <label className="block">{enabled ? "Kode autentikator atau pemulihan" : "Kode 6 digit"}
        <input ref={setup ? control : null} className="nw-input mt-1 w-full font-mono tabular-nums" inputMode={enabled ? "text" : "numeric"}
          maxLength={enabled ? 40 : 6} autoComplete="one-time-code" spellCheck={false} value={code} disabled={busy}
          onChange={e => setCode(enabled ? e.target.value : e.target.value.replace(/\D/g, ""))} required />
      </label>}
      <p className="flex items-center gap-2 text-xs text-nw-text-secondary"><KeyRound size={15} aria-hidden />Setelah MFA berubah, semua perangkat akan keluar.</p>
      {error && <p role="alert" className="text-nw-danger-ink">{error}</p>}
      <div className="flex flex-wrap justify-end gap-2">
        <button className="nw-btn-ghost" type="button" disabled={busy} onClick={reset}>Batal</button>
        <button className="nw-btn-primary disabled:opacity-60" disabled={busy || (setup ? code.length !== 6 : !password || (enabled && !code.trim()))}>
          {busy ? "Memeriksa…" : enabled ? "Konfirmasi nonaktifkan" : setup ? "Verifikasi dan aktifkan" : "Tampilkan kode QR"}
        </button>
      </div>
    </form>}
  </section>;
}
