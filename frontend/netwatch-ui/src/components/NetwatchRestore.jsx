import { useEffect, useRef, useState } from "react";
import * as Dialog from "@radix-ui/react-dialog";
import { api } from "../lib/api";

const labels = {
  queued: "Menunggu pemulihan", restoring: "Membaca arsip NetWatch", preparing: "Menyiapkan histori",
  importing: "Memulihkan data", verifying: "Memeriksa kecocokan histori", ready: "Hasil restore siap digunakan",
  activating: "Mengaktifkan data hasil restore", completed: "Pemulihan selesai", failed: "Pemulihan gagal", cancelled: "Hasil restore dibatalkan",
};
const phases = ["restoring", "preparing", "importing", "verifying", "ready"];
const pending = job => job && !["failed", "cancelled", "completed"].includes(job.phase);
const count = value => new Intl.NumberFormat("id-ID").format(value);
const date = value => new Intl.DateTimeFormat("id-ID", { dateStyle: "medium", timeStyle: "short", timeZone: "Asia/Jakarta" }).format(new Date(value));
const noticeKey = "appmon:netwatch-restore";
function savedJob() { try { return JSON.parse(sessionStorage.getItem(noticeKey) || "null"); } catch { return null; } }

export function NetwatchRestore({ disabled, onBusyChange }) {
  const [job, setJob] = useState(savedJob);
  const [file, setFile] = useState(null);
  const [trusted, setTrusted] = useState(false);
  const [error, setError] = useState("");
  const [loading, setLoading] = useState(true);
  const [sending, setSending] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const input = useRef(null);
  const guard = useRef(false);
  const alive = useRef(true);

  useEffect(() => { alive.current = true; return () => { alive.current = false; }; }, []);
  const isPending = !!pending(job);
  const jobId = job?.job_id;
  const phase = job?.phase;
  useEffect(() => { onBusyChange(isPending || sending); return () => onBusyChange(false); }, [isPending, sending, onBusyChange]);
  useEffect(() => { try { if (job) sessionStorage.setItem(noticeKey, JSON.stringify(job)); } catch { /* Progress also persists on the server. */ } }, [job]);
  useEffect(() => {
    const controller = new AbortController();
    api.currentNetwatchRestore({ signal: controller.signal }).then(async value => {
      if (controller.signal.aborted) return;
      if (value.job) setJob(value.job);
      else if (value.active_restore_id) setJob(await api.getNetwatchRestore(value.active_restore_id, { signal: controller.signal }));
    }).catch(e => { if (!controller.signal.aborted) setError(e.message); }).finally(() => { if (!controller.signal.aborted) setLoading(false); });
    return () => controller.abort();
  }, []);
  useEffect(() => {
    if (!jobId || !["queued", "restoring", "preparing", "importing", "verifying", "activating"].includes(phase)) return;
    const controller = new AbortController(); let timer;
    const poll = async () => {
      try {
        if (phase === "activating") {
          const health = await api.health({ signal: controller.signal, timeoutMs: 5000 });
          if (health.restore_id === jobId) {
            if (!controller.signal.aborted) { setJob(current => ({ ...current, phase: "completed" })); window.dispatchEvent(new Event("netwatch:restore-completed")); }
            return;
          }
        } else {
          const next = await api.getNetwatchRestore(jobId, { signal: controller.signal });
          if (!controller.signal.aborted) { setJob(next); setError(""); }
        }
      } catch (e) {
        if (!controller.signal.aborted && phase !== "activating") setError(e.message);
      }
      if (!controller.signal.aborted) timer = setTimeout(poll, 2000);
    };
    poll(); return () => { controller.abort(); clearTimeout(timer); };
  }, [jobId, phase]);

  async function action(fn) {
    if (guard.current) return;
    guard.current = true; setSending(true); setError("");
    try { await fn(); } catch (e) { if (alive.current) setError(e.message); }
    finally { guard.current = false; if (alive.current) setSending(false); }
  }
  const blocked = disabled || loading || sending || pending(job);
  const result = job?.result;
  return <section className="nw-card p-5 space-y-4" aria-labelledby="netwatch-restore-title">
    <div><h2 id="netwatch-restore-title" className="font-semibold">Pulihkan backup NetWatch</h2><p className="text-sm text-nw-text-secondary mt-2">Pilih satu file .dump. Histori diperiksa pada database terpisah sebelum Anda menggunakannya. Tidak perlu manifest manual. Maksimal 50 MiB.</p></div>
    <form className="space-y-4" onSubmit={e => { e.preventDefault(); action(async () => {
      if (!file || !trusted) throw new Error("Pilih file backup dan konfirmasikan sumbernya.");
      if (!file.name.toLowerCase().endsWith(".dump") || file.size > 50 * 1024 * 1024) throw new Error("Pilih file .dump maksimal 50 MiB.");
      const accepted = await api.uploadNetwatchBackup(file, { trusted });
      setJob(accepted); setFile(null); setTrusted(false); if (input.current) input.current.value = "";
    }); }}>
      <label className="block text-sm">File backup NetWatch (.dump)<input ref={input} className="block mt-2 max-w-full" type="file" accept=".dump" onChange={e => setFile(e.target.files?.[0] || null)} disabled={!!blocked} /></label>
      <label className="flex items-start gap-2 text-sm"><input className="mt-1" type="checkbox" checked={trusted} onChange={e => setTrusted(e.target.checked)} disabled={!!blocked} /><span>File ini adalah backup NetWatch yang saya percayai.</span></label>
      <button className="nw-btn-primary disabled:opacity-50 disabled:cursor-not-allowed" disabled={!!blocked || !file || !trusted}>{sending && !job ? "Mengunggah backup…" : "Periksa dan pulihkan"}</button>
    </form>
    {error && <p role="alert" className="text-sm">{error}</p>}
    {job && <div className="space-y-3 border-t border-nw-border pt-4">
      <p role="status" aria-live="polite" className="text-sm font-medium">{labels[job.phase] || "Memeriksa status pemulihan"}</p>
      <p className="text-sm text-nw-text-secondary break-all">{job.filename}</p>
      {phases.includes(job.phase) && job.phase !== "ready" && <ol className="list-decimal pl-5 text-sm space-y-1">{phases.slice(0, 4).map((phase, index) => <li key={phase} aria-current={phase === job.phase ? "step" : undefined} className={index > phases.indexOf(job.phase) ? "text-nw-text-secondary" : ""}>{labels[phase]}{index < phases.indexOf(job.phase) ? " — selesai" : ""}</li>)}</ol>}
      {job.phase === "failed" && <p role="alert" className="text-sm">Backup belum berhasil dipulihkan. Database aktif tidak berubah. Kode: {job.error_code}. Anda dapat mencoba file lain.</p>}
      {result && <><dl className="grid grid-cols-1 sm:grid-cols-3 gap-3 text-sm"><div><dt className="text-nw-text-secondary">Histori terverifikasi</dt><dd className="font-semibold">{count(result.history_rows)}</dd></div><div><dt className="text-nw-text-secondary">Domain</dt><dd className="font-semibold">{count(result.domains)}</dd></div><div><dt className="text-nw-text-secondary">Pengguna</dt><dd className="font-semibold">{count(result.users)}</dd></div></dl><p className="text-sm text-nw-text-secondary">Rentang histori: {date(result.first_checked_at)} – {date(result.last_checked_at)} WIB.</p></>}
      {job.phase === "ready" && <div className="space-y-3"><p className="text-sm">Seluruh histori cocok dengan backup. Data ini belum menggantikan database aktif. Izin jaringan Rust yang berlaku tetap dipertahankan saat aktivasi.</p><div className="flex flex-wrap gap-3"><button className="nw-btn-primary disabled:opacity-50 disabled:cursor-not-allowed" disabled={sending || disabled} onClick={() => setConfirming(true)}>Gunakan data hasil restore</button><button className="nw-btn-secondary disabled:opacity-50 disabled:cursor-not-allowed" disabled={sending || disabled} onClick={() => action(async () => setJob(await api.discardNetwatchRestore(job.job_id)))}>Batalkan hasil restore</button></div></div>}
      {job.phase === "activating" && <p className="text-sm">Aplikasi sedang dimuat ulang. Setelah siap, masuk kembali menggunakan akun dari backup NetWatch.</p>}
      {job.phase === "completed" && <p className="text-sm">Histori hasil restore sudah digunakan. Hasil monitoring baru akan ditambahkan ke histori ini.</p>}
    </div>}
    <Dialog.Root open={confirming} onOpenChange={open => { if (!sending) setConfirming(open); }}><Dialog.Portal><Dialog.Overlay className="fixed inset-0 bg-black/60 z-50" /><Dialog.Content className="fixed z-50 left-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2 bg-nw-surface border border-nw-border rounded-sm p-6 w-[calc(100%-2rem)] max-w-md"><Dialog.Title className="font-semibold">Gunakan histori dari backup ini?</Dialog.Title><Dialog.Description className="text-sm text-nw-text-secondary mt-3">Aplikasi akan dimuat ulang dan menggunakan data hasil restore. Data aktif sebelumnya tetap disimpan. Histori setelah waktu backup tidak ikut masuk. Masuk kembali dengan akun NetWatch dari backup; notifikasi Telegram tetap nonaktif sampai Anda mengaktifkannya.</Dialog.Description><div className="flex flex-wrap gap-3 justify-end mt-5"><Dialog.Close className="nw-btn-secondary disabled:opacity-50 disabled:cursor-not-allowed" disabled={sending}>Kembali</Dialog.Close><button className="nw-btn-primary disabled:opacity-50 disabled:cursor-not-allowed" disabled={sending} onClick={() => action(async () => {
      await api.activateNetwatchRestore(job.job_id); setJob({ ...job, phase: "activating" }); setConfirming(false); window.dispatchEvent(new Event("netwatch:restore-starting"));
    })}>Ya, gunakan data ini</button></div></Dialog.Content></Dialog.Portal></Dialog.Root>
  </section>;
}
