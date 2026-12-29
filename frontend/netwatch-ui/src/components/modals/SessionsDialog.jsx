import { useEffect, useState } from "react";
import { Dialog, DialogContent, DialogDescription, DialogTitle } from "../ui/dialog";
import { useAuth } from "../../context/AuthContext";
import { api } from "../../lib/api";

import { AccountMfa } from "./AccountMfa";

const date = new Intl.DateTimeFormat("id-ID", { dateStyle: "medium", timeStyle: "short" });
const factors = { password: "Kata sandi", enrollment: "Pendaftaran MFA", totp: "Autentikator", recovery_code: "Kode pemulihan" };
const formatDate = (value) => date.format(new Date(value));

function SessionList({ rows, active }) {
  if (!rows.length) return <p className="text-sm text-nw-text-secondary">Belum ada data.</p>;
  return (
    <ul className="space-y-2">
      {rows.map((row) => (
        <li key={row.id} className="rounded-sm border border-nw-border p-3 text-sm">
          <p className="break-all">{row.user_agent || "Klien tanpa identitas browser"}</p>
          <p className="text-xs text-nw-text-secondary">
            {formatDate(row.signed_in_at)} · {factors[row.factor]}
            {row.current && " · Sesi ini"}
          </p>
          {active && <p className="text-xs text-nw-text-secondary">Berakhir {formatDate(row.expires_at)}</p>}
        </li>
      ))}
    </ul>
  );
}

export function SessionsDialog({ onClose }) {
  const { withRecentAuth, logout } = useAuth();
  const [data, setData] = useState(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const [attempt, setAttempt] = useState(0);

  useEffect(() => {
    const controller = new AbortController();
    api.getSessions({ signal: controller.signal }).then(setData).catch((issue) => {
      if (!controller.signal.aborted) setError(issue.message);
    });
    return () => controller.abort();
  }, [attempt]);

  async function revokeAll() {
    setBusy(true);
    setError("");
    try {
      await withRecentAuth(api.revokeAllSessions);
      logout("Seluruh sesi akun telah dicabut. Silakan masuk kembali.");
    } catch (issue) {
      setError(issue.message);
    } finally {
      setBusy(false);
      setConfirming(false);
    }
  }

  return (
    <Dialog open onOpenChange={(open) => { if (!open && !busy) onClose(); }}>
      <DialogContent className="bg-nw-surface border-nw-border text-nw-text max-h-[90dvh] overflow-auto">
        <DialogTitle>Sesi saya</DialogTitle>
        <DialogDescription className="text-nw-text-secondary">Kelola MFA, perangkat aktif, dan 50 login terakhir dalam 30 hari.</DialogDescription>
        {error && <p role="alert" className="text-sm text-nw-danger">{error}</p>}
        {data ? <>
          {data.current_tracked && typeof data.mfa_enabled === "boolean" && <AccountMfa enabled={data.mfa_enabled} busy={busy} setBusy={setBusy} />}
          {!data.current_tracked && <p className="text-sm">Masuk kembali agar sesi ini tercatat.</p>}
          <section className="space-y-2">
            <h2 className="font-medium">Sesi aktif</h2>
            <SessionList rows={data.active} active />
          </section>
          <section className="space-y-2">
            <h2 className="font-medium">Riwayat login</h2>
            <SessionList rows={data.history} />
          </section>
          {confirming ? <div className="space-y-2">
            <p className="text-sm">Semua perangkat, termasuk perangkat ini, akan keluar.</p>
            <button className="nw-btn-primary" onClick={revokeAll} disabled={busy}>Cabut semua sesi</button>
            <button className="nw-btn-ghost" onClick={() => setConfirming(false)} disabled={busy}>Batal</button>
          </div> : <button className="nw-btn-secondary" disabled={busy} onClick={() => setConfirming(true)}>Keluar dari semua perangkat</button>}
        </> : error ? <button className="nw-btn-secondary" onClick={() => { setError(""); setAttempt(attempt + 1); }}>Muat ulang</button>
          : <p role="status">Memuat sesi…</p>}
      </DialogContent>
    </Dialog>
  );
}
