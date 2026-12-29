import { useCallback, useEffect, useRef, useState } from "react";
import * as Dialog from "@radix-ui/react-dialog";
import { Archive, Trash2 } from "lucide-react";
import { api } from "../lib/api";
import { NetwatchRestore } from "../components/NetwatchRestore";
import { DataCheck, DataSelect, FilePicker, PanelIcon } from "../components/data-tools/Controls";

const modes = [{ value: "interval", label: "Interval" }, { value: "daily", label: "Harian" }];
const backupSteps = [
  "Verifikasi arsip tepercaya dan checksum.",
  "Hentikan proses penulisan sesuai runbook.",
  "Pulihkan dengan CLI dan validasi pada database baru.",
  "Aktifkan setelah validasi dan rekonsiliasi.",
];

function BackupSchedule({ config, timezone, disabled, onSave }) {
  const settings = config.settings;
  const [mode, setMode] = useState(settings.auto_backup_schedule_mode);
  const [validation, setValidation] = useState(null);

  function submit(event) {
    event.preventDefault();
    const form = event.currentTarget;
    const values = new FormData(form);
    const time = String(values.get("time")).trim();
    const interval = String(values.get("interval")).trim();
    const retention = String(values.get("retention")).trim();
    const integerInRange = (value, min, max) => /^\d+$/.test(value) && Number(value) >= min && Number(value) <= max;
    const issue = !/^([01]\d|2[0-3]):[0-5]\d$/.test(time)
      ? { field: "time", message: "Masukkan jam dalam format 24 jam, misalnya 02:00." }
      : !integerInRange(interval, 1, 8760)
      ? { field: "interval", message: "Interval harus berupa bilangan bulat antara 1 dan 8.760 jam." }
      : !integerInRange(retention, 0, 3650)
      ? { field: "retention", message: "Retensi harus berupa bilangan bulat antara 0 dan 3.650 hari." }
      : null;
    setValidation(issue);
    if (issue) {
      form.elements.namedItem(issue.field)?.focus();
      return;
    }
    onSave({
      auto_backup_enabled: values.get("enabled") === "on",
      auto_backup_schedule_mode: mode,
      auto_backup_time: time,
      auto_backup_interval_hours: Number(interval),
      backup_keep_days: Number(retention),
    });
  }

  return <form className="data-panel flex min-w-0 flex-col gap-4" onSubmit={submit} noValidate>
    <div className="flex flex-wrap items-center justify-between gap-x-4">
      <h2>Jadwal backup</h2>
      <DataCheck name="enabled" defaultChecked={settings.auto_backup_enabled} disabled={disabled}>Jadwal otomatis</DataCheck>
    </div>
    <fieldset className="grid min-w-0 grid-cols-1 gap-3 sm:grid-cols-2 2xl:grid-cols-4" disabled={disabled}>
      <DataSelect label="Mode" options={modes} value={mode} onValueChange={setMode} disabled={disabled} />
      {[
        ["time", `Jam · ${timezone}`, settings.auto_backup_time, "text", "02:00"],
        ["interval", "Interval jam", settings.auto_backup_interval_hours, "numeric", "1–8760"],
        ["retention", "Retensi hari", settings.backup_keep_days, "numeric", "0–3650"],
      ].map(([name, label, value, inputMode, placeholder]) => <label key={name} className="data-field">
        <span>{label}</span>
        <input className="data-control" name={name} inputMode={inputMode} placeholder={placeholder}
          defaultValue={value} required aria-invalid={validation?.field === name || undefined}
          aria-describedby={validation?.field === name ? "backup-schedule-error" : undefined}
          onChange={() => { if (validation?.field === name) setValidation(null); }} />
      </label>)}
    </fieldset>
    <p className="data-muted">Retensi 0 hari mematikan penghapusan otomatis. Jika konfigurasi berubah, muat ulang sebelum menyimpan.</p>
    {validation && <p id="backup-schedule-error" role="alert" className="text-sm text-nw-danger">{validation.message}</p>}
    <button className="data-action mt-auto self-start" type="submit" disabled={disabled}>Simpan jadwal</button>
  </form>;
}

const relativeBackupAge = new Intl.RelativeTimeFormat("id-ID", { numeric: "always" });

function backupAge(seconds) {
  if (!Number.isFinite(seconds) || seconds < 0) return "Belum tersedia";
  if (seconds < 60) return "Kurang dari 1 menit lalu";
  const [unit, divisor] = seconds >= 86400 ? ["day", 86400]
    : seconds >= 3600 ? ["hour", 3600] : ["minute", 60];
  return relativeBackupAge.format(-Math.floor(seconds / divisor), unit);
}

const terminal = status => ["completed", "failed", "cancelled"].includes(status);
export function BackupPage({ username }) {
  const [data, setData] = useState(null); const [config, setConfig] = useState(null); const [error, setError] = useState(""); const [busy, setBusy] = useState(false);
  const [job, setJob] = useState(() => { try { return JSON.parse(sessionStorage.getItem(`appmon:backup:${username}`) || "null"); } catch { return null; } });
  const [deleting, setDeleting] = useState(null); const [dump, setDump] = useState(null); const [manifest, setManifest] = useState(null); const lock = useRef(false); const uploadForm = useRef(null);
  const [restoringNetwatch, setRestoringNetwatch] = useState(false);
  const nativeBusy = busy || restoringNetwatch;
  const load = useCallback(async signal => { const [files, status, cfg] = await Promise.all([api.listBackups({ signal }), api.backupStatus({ signal }), api.getConfig({ signal })]); if (!signal?.aborted) { setData({ files: files.backups, status }); setConfig(cfg); } }, []);
  useEffect(() => { const c = new AbortController(); load(c.signal).catch(e => { if (!c.signal.aborted) setError(e.message); }); return () => c.abort(); }, [load]);
  useEffect(() => { try { if (job && !terminal(job.status)) sessionStorage.setItem(`appmon:backup:${username}`, JSON.stringify({ job_id: job.job_id, status: job.status })); else sessionStorage.removeItem(`appmon:backup:${username}`); } catch { /* The accepted job remains in the backend registry. */ } }, [job, username]);
  useEffect(() => {
    if (!job?.job_id || terminal(job.status)) return;
    const c = new AbortController(); let timer;
    async function poll() { try { const next = await api.getJob(job.job_id, { signal: c.signal }); if (c.signal.aborted) return; if (terminal(next.status)) { await load(c.signal); if (!c.signal.aborted) setJob(next); return; } setJob(next); } catch (e) { if (c.signal.aborted) return; setError(e.message); } timer = setTimeout(poll, 2000); }
    poll(); return () => { c.abort(); clearTimeout(timer); };
  }, [job?.job_id, job?.status, load]);
  useEffect(() => {
    if (nativeBusy || (job && !terminal(job.status))) return;
    const controller = new AbortController();
    let pending = false;
    const timer = setInterval(async () => {
      if (document.hidden || pending) return;
      pending = true;
      try {
        const status = await api.backupStatus({ signal: controller.signal });
        if (!controller.signal.aborted) setData(previous => previous && ({ ...previous, status }));
      } catch {
        // Keep the last status available between automatic refresh attempts.
      } finally {
        pending = false;
      }
    }, 30000);
    return () => { controller.abort(); clearInterval(timer); };
  }, [nativeBusy, job]);
  async function action(fn) { if (lock.current || restoringNetwatch) return; lock.current = true; setBusy(true); setError(""); try { await fn(); await load(); } catch (e) { setError(e.message); } finally { lock.current = false; setBusy(false); } }
  async function upload() {
    if (!dump || !manifest) throw new Error("Pilih dump dan manifest JSON pendamping.");
    if (dump.size > 50 * 1024 * 1024 || manifest.size > 1024 * 1024) throw new Error("Dump maksimal 50 MiB; manifest maksimal 1 MiB.");
    const parsed = JSON.parse(await manifest.text()); if (parsed.filename !== dump.name) throw new Error("Nama file dump berbeda dari manifest.");
    const content = await new Promise((resolve, reject) => { const reader = new FileReader(); reader.onload = () => resolve(String(reader.result).split(",")[1]); reader.onerror = () => reject(new Error("File tidak dapat dibaca.")); reader.readAsDataURL(dump); });
    await api.uploadBackup({ manifest: parsed, content_base64: content }); setDump(null); setManifest(null); uploadForm.current?.reset();
  }
  const status = data?.status;
  return <div className="data-page">
    <div className="data-stack">
      <header className="data-intro">
        <h1>Backup & pemulihan</h1>
        <p className="data-muted">Pulihkan histori dari NetWatch atau kelola arsip AppMon Rust.</p>
      </header>
      <NetwatchRestore disabled={busy} onBusyChange={setRestoringNetwatch} />
      {error && !deleting && <div role="alert" className="data-panel flex flex-wrap items-center justify-between gap-3">
        <p className="break-all text-sm text-nw-danger">{error}</p>
        <button className="data-action" type="button" disabled={nativeBusy} onClick={() => action(async () => {})}>Muat ulang</button>
      </div>}
      <section className="data-stack" aria-labelledby="appmon-backup-title">
        <h2 id="appmon-backup-title" className="data-group-title">Backup AppMon Rust</h2>
        {!data ? !error && <p role="status" className="data-muted">Memuat backup…</p> : <>
          <div className="grid min-w-0 gap-5 xl:grid-cols-[minmax(0,4fr)_minmax(0,7fr)]">
            <section className="data-panel flex flex-col gap-4" aria-labelledby="backup-operations">
              <h2 id="backup-operations">Operasi backup</h2>
              <p className="data-muted">Deployment <strong className="text-nw-text">{status.deployment_enabled ? "aktif" : "nonaktif"}</strong>
                {" · "}{modes.find(mode => mode.value === status.mode)?.label || status.mode}
                {" · "}{status.timezone}{" · Retensi "}{status.keep_days} hari
              </p>
              <p className="data-muted">
                Backup lokal terverifikasi terakhir <strong className="text-nw-text">{backupAge(status.last_valid_backup_age_seconds)}</strong>
                {status.last_valid_backup_at && (
                  <> · <time dateTime={status.last_valid_backup_at}>{new Date(status.last_valid_backup_at).toLocaleString("id-ID", { timeZone: "Asia/Jakarta" })} WIB</time></>
                )}
              </p>
              <p className="data-muted">Salinan terpisah {status.secondary_copy_configured ? "dikonfigurasi" : "belum dikonfigurasi"}</p>
              {status.last_error_present && <p role="alert" className="text-sm text-nw-danger">Backup terakhir gagal.</p>}
              <div className="data-rule space-y-2 pt-4">
                <h3 className="text-sm font-medium">Pekerjaan backup</h3>
                {job ? <p role="status" className="data-muted break-all">
                  Job {job.job_id}: {job.status}{job.error_code && ` · ${job.error_code}`}{job.result?.file && ` · ${job.result.file}`}
                </p> : <p className="data-muted">ID, status, dan hasil muncul setelah pekerjaan dimulai.</p>}
              </div>
              <button className="data-action data-action-primary mt-auto self-start" type="button"
                disabled={nativeBusy || !status.deployment_enabled || (job && !terminal(job.status))}
                onClick={() => action(async () => { setJob(await api.createBackup()); })}>Buat backup</button>
            </section>
            {config && <BackupSchedule key={config.revision} config={config} timezone={status.timezone} disabled={nativeBusy}
              onSave={settings => action(() => api.saveConfig({ settings }, config.revision))} />}
          </div>
          <section className="data-panel space-y-4" aria-labelledby="backup-archive">
            <div className="data-panel-title"><PanelIcon icon={Archive} /><div>
              <h2 id="backup-archive">Arsip backup</h2><p className="data-muted">Maksimal 100 arsip terbaru, dengan checksum per file.</p>
            </div></div>
            <div className="overflow-x-auto">
              <table className="backup-table text-left text-sm">
                <thead className="data-muted"><tr>{["File", "Ukuran", "Schema", "Waktu · WIB", "Tindakan"].map(label =>
                  <th key={label} scope="col">{label}</th>)}</tr></thead>
                <tbody>
                  {data.files.length === 0 && <tr><td colSpan={5} className="data-muted">Belum ada backup yang tersedia.</td></tr>}
                  {data.files.map(file => <tr key={file.file}>
                    <th scope="row" className="min-w-44 break-all font-normal">
                      <p>{file.file}</p><p className="data-muted">SHA-256 {file.sha256}</p>
                    </th>
                    <td className="whitespace-nowrap">{file.size_bytes} byte</td>
                    <td>{file.schema_version}</td>
                    <td className="whitespace-nowrap">{new Date(file.created_at).toLocaleString("id-ID", { timeZone: "Asia/Jakarta" })}</td>
                    <td><button className="data-action data-action-danger" type="button" aria-label={`Hapus ${file.file}`}
                      disabled={nativeBusy} onClick={() => { setError(""); setDeleting(file.file); }}><Trash2 size={16} aria-hidden="true" />Hapus</button></td>
                  </tr>)}
                </tbody>
              </table>
            </div>
          </section>
          <div className="grid min-w-0 gap-5 xl:grid-cols-2">
            <form ref={uploadForm} className="data-panel flex flex-col gap-4" onSubmit={e => { e.preventDefault(); action(upload); }}>
              <div><h2>Unggah backup AppMon Rust</h2><p className="data-muted mt-1">Pilih dump beserta manifest JSON pendamping.</p></div>
              <div className="grid min-w-0 gap-3 sm:grid-cols-2">
                <div className="data-field"><span>Dump .dump · maks. 50 MiB</span>
                  <FilePicker label="Pilih dump" accept=".dump" file={dump} onChange={setDump} disabled={nativeBusy} />
                </div>
                <div className="data-field"><span>Manifest .json · maks. 1 MiB</span>
                  <FilePicker label="Pilih manifest" accept=".json" file={manifest} onChange={setManifest} disabled={nativeBusy} />
                </div>
              </div>
              <p className="data-muted">Nama file dump harus cocok dengan manifest.</p>
              <button className="data-action mt-auto self-start" type="submit" disabled={nativeBusy || !dump || !manifest}>Validasi & unggah</button>
            </form>
            <section className="data-panel space-y-4">
              <div><h2>Pemulihan native AppMon Rust</h2><p className="data-muted mt-1">Operator menjalankan pemulihan melalui CLI sesuai runbook.</p></div>
              <ol className="backup-steps data-rule data-muted space-y-2 pt-4">
                {backupSteps.map(step => <li key={step}>{step}</li>)}
              </ol>
              <p className="data-muted">CLI menolak database yang sudah ada. Database aktif tetap digunakan hingga hasil pemulihan diaktifkan.</p>
            </section>
          </div>
          <p className="data-muted">Aktivasi deployment memakai APPMON_BACKUPS_ENABLED=true. Kunci aplikasi dan identitas age untuk restore arsip terenkripsi disimpan terpisah. Arsip .dump.age dipulihkan lewat CLI maintenance.</p>
        </>}
      </section>
    </div>
    <Dialog.Root open={!!deleting} onOpenChange={open => { if (!nativeBusy && !open) setDeleting(null); }}>
      <Dialog.Portal>
        <Dialog.Overlay className="data-overlay" />
        <Dialog.Content className="data-dialog space-y-4">
          <Dialog.Title>Hapus file backup?</Dialog.Title>
          <Dialog.Description className="data-muted break-all">{deleting} akan dihapus. Database aktif tidak berubah.</Dialog.Description>
          {error && <p role="alert" className="text-sm text-nw-danger">{error}</p>}
          <div className="flex flex-wrap justify-end gap-3">
            <Dialog.Close className="data-action" disabled={nativeBusy}>Batal</Dialog.Close>
            <button className="data-action data-action-danger" type="button" disabled={nativeBusy}
              onClick={() => action(async () => { await api.deleteBackup(deleting); setDeleting(null); })}>Hapus backup</button>
          </div>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  </div>;
}
