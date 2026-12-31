import { useEffect, useRef, useState } from "react";
import { LockKeyhole } from "lucide-react";
import { Dialog, DialogContent, DialogDescription, DialogTitle } from "../ui/dialog";

export function ReauthenticationDialog({ mfaEnabled, onConfirm, onCancel }) {
  const [password, setPassword] = useState("");
  const [mfaCode, setMfaCode] = useState("");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const pending = useRef(null);

  useEffect(() => () => pending.current?.abort(), []);

  async function submit(event) {
    event.preventDefault();
    if (pending.current) return;
    const controller = new AbortController();
    pending.current = controller;
    setBusy(true);
    setError("");
    try {
      await onConfirm(password, mfaCode, controller.signal);
    } catch (issue) {
      if (!controller.signal.aborted) {
        setPassword("");
        setMfaCode("");
        setError(issue.message);
        setBusy(false);
      }
    } finally {
      pending.current = null;
    }
  }

  return (
    <Dialog open onOpenChange={(open) => { if (!open && !busy) onCancel(); }}>
      <DialogContent className="reauth-dialog bg-nw-surface border-nw-border text-nw-text">
        <DialogTitle><LockKeyhole size={19} aria-hidden="true" />Konfirmasi identitas</DialogTitle>
        <DialogDescription className="text-nw-text-secondary">
          Masukkan kredensial akun saat ini untuk melanjutkan.
        </DialogDescription>
        <form onSubmit={submit} className="space-y-3">
          <label className="block text-sm">
            Kata sandi
            <input className="nw-input mt-1 w-full" type="password" autoComplete="current-password"
              value={password} onChange={(event) => setPassword(event.target.value)} required disabled={busy} />
          </label>
          {mfaEnabled && <label className="block text-sm">
            Kode autentikator atau pemulihan
            <input className="nw-input mt-1 w-full" autoComplete="one-time-code" autoCapitalize="none"
              spellCheck={false} maxLength={40} value={mfaCode} onChange={(event) => setMfaCode(event.target.value)}
              required disabled={busy} />
          </label>}
          {error && <p role="alert" className="text-sm text-nw-danger">{error}</p>}
          <div className="flex justify-end gap-2">
            <button type="button" className="nw-btn-secondary" onClick={onCancel} disabled={busy}>Batal</button>
            <button type="submit" className="nw-btn-primary" disabled={busy}>{busy ? "Memeriksa…" : "Konfirmasi"}</button>
          </div>
        </form>
      </DialogContent>
    </Dialog>
  );
}
