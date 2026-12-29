import { useState } from "react";
import { ChevronDown, ArrowUpRight } from "lucide-react";
import { workerState, scheduleLag, duration, backupState, storageState } from "../lib/engine-health";
import { StorageDetails } from "./shell/SidebarFooter";
import "./engine-health.css";

const dateTime = new Intl.DateTimeFormat("id-ID", {
  timeZone: "Asia/Jakarta",
  dateStyle: "short",
  timeStyle: "medium",
});

function time(value) {
  if (!value) return "—";
  const date = new Date(value);
  return Number.isFinite(date.getTime()) ? dateTime.format(date) : "—";
}

function Failure({ failure }) {
  if (!failure) return "—";
  return <span className="break-words">{failure.stage} · {failure.code} · {time(failure.at)}</span>;
}

function Worker({ title, worker }) {
  if (!worker) return null;
  const status = worker.responsive
    ? (worker.error_code ? "Terganggu" : "Berjalan")
    : (worker.last_attempt_at ? "Tidak responsif" : "Belum terpantau");
  return <div>
    <h3 className="font-medium text-nw-text">{title} · {status}</h3>
    <dl className="space-y-1">
      <div><dt className="inline">Siklus terakhir</dt> <dd className="inline">{time(worker.last_attempt_at)}</dd></div>
      <div><dt className="inline">Siklus sukses terakhir</dt> <dd className="inline">{time(worker.last_success_at)}</dd></div>
      <div><dt className="inline">Siklus gagal</dt> <dd className="inline">{worker.failed_cycles_total}</dd></div>
      <div><dt className="inline">Kegagalan terakhir</dt> <dd className="inline"><Failure failure={worker.last_failure} /></dd></div>
    </dl>
  </div>;
}

function WorkerDetails({ engine, probe }) {
  const { workers, observations, pools } = engine ?? {};
  return (
    <div className="mt-3 grid gap-4 sm:grid-cols-2">
      <Worker title="Scheduler dan pemeriksaan" worker={probe} />
      <Worker title="Digest SSL" worker={workers?.ssl_digest} />
      {observations && <div>
        <h3 className="font-medium text-nw-text">Observasi</h3>
        <dl className="space-y-1">
          <div><dt className="inline">Terakhir tersimpan</dt> <dd className="inline">{time(observations.last_committed_observation_at)}</dd></div>
          <div><dt className="inline">Terakhir online</dt> <dd className="inline">{time(observations.last_online_observation_at)}</dd></div>
          <div><dt className="inline">Tersimpan</dt> <dd className="inline">{observations.committed_total} ({observations.offline_total} offline)</dd></div>
          <div><dt className="inline">Job gagal</dt> <dd className="inline">{observations.failed_total}</dd></div>
          <div><dt className="inline">Kegagalan job terakhir</dt> <dd className="inline"><Failure failure={observations.last_failure} /></dd></div>
        </dl>
      </div>}
      <div>
        <h3 className="font-medium text-nw-text">Pool database</h3>
        <dl className="space-y-1">
          {[["API", pools?.api], ["Worker", pools?.worker]].map(([label, pool]) => pool && (
            <div key={label}><dt className="inline">{label}</dt>{" "}
              <dd className="inline">{pool.in_use}/{pool.limit} digunakan · {pool.idle} idle · {pool.open} terbuka</dd>
            </div>
          ))}
        </dl>
      </div>
    </div>
  );
}

export function MonitoringEngineHealth({ status, systemHealth, onBackup }) {
  const [open, setOpen] = useState(null);
  const health = systemHealth?.data;
  const lag = scheduleLag(status);
  const probe = status?.engine?.workers?.probe_scheduler ?? status?.worker;
  const worker = workerState(probe);
  const digestWarning = workerState(status?.engine?.workers?.ssl_digest).tone === "warning";
  const storage = storageState(health);
  const backup = backupState(health?.backup);
  const pending = status?.pending_jobs;
  const running = status?.running_jobs;
  const metrics = [
    ["scheduler", "Scheduler", status?.enabled == null ? "—" : status.enabled ? "Aktif" : "Dijeda", status?.enabled ? "ok" : "neutral"],
    ["lag", "Lag jadwal", duration(lag), lag > 0 ? "warning" : "neutral"],
    ["queue", "Antrean", pending == null ? "—" : pending + " menunggu", pending >= status?.limits?.queue ? "warning" : "neutral"],
    ["worker", "Worker", digestWarning && worker.tone === "ok"
      ? "Digest terganggu" : worker.label, digestWarning ? "warning" : worker.tone],
    ["storage", "Penyimpanan", storage, storage === "Kritis" ? "danger" : storage === "Normal" ? "ok" : storage === "—" ? "neutral" : "warning"],
    ["backup", "Backup", backup, backup === "Gagal" ? "danger" : backup === "Berhasil" ? "ok" : "neutral"],
  ];
  const system = open === "storage" || open === "backup";
  const missing = system ? !health : !status;
  const selected = metrics.find(([key]) => key === open);
  return <section className="dashboard-panel engine" aria-label="Kesehatan mesin monitoring">
    <div className="engine-strip">
      {metrics.map(([key, label, value, tone]) =>
        <button key={key} type="button" data-tone={tone} aria-expanded={open === key}
          aria-controls="engine-detail" onClick={() => setOpen(open === key ? null : key)}>
          <span>{label}<ChevronDown size={14} aria-hidden="true" /></span>
          <strong>{systemHealth == null && (key === "storage" || key === "backup") ? "Memuat…" : value}</strong>
        </button>)}
    </div>
    <div id="engine-detail" hidden={!open} role="region" aria-label={selected?.[1]}>
      <header><h2>Rincian {selected?.[1]}</h2>
        {!missing && <span>Sampel · {time(system ? health.timestamp : status.observed_at)} WIB</span>}
      </header>
      {missing ? <p role="status">{system && !systemHealth ? "Memuat metrik…" : "Metrik tidak tersedia. Data akan diperbarui otomatis."}</p> : <>
        {open === "scheduler" && <p>{status.active_domains ?? "—"} domain aktif · Interval {status.interval_label ?? "—"} · Jadwal terdekat {time(status.next_due_at)} WIB</p>}
        {open === "lag" && <>
          <p>Selisih waktu sampel dengan jadwal paling awal yang sudah jatuh tempo. Jadwal mendatang memiliki lag nol.</p>
          <p>Jatuh tempo {status.schedule?.due_domains ?? "—"} domain · Terlambat {status.schedule?.overdue_slots ?? "—"} slot · Digabung {status.schedule?.coalesced_slots ?? "—"} slot</p>
        </>}
        {open === "queue" && <>
          <p>Menunggu {pending ?? "—"} / {status.limits?.queue ?? "—"} · Berjalan {running ?? "—"} / {status.limits?.monitoring ?? "—"} · Waktu tunggu terlama {duration(status.queue?.oldest_pending_seconds)}</p>
          <p>Ditolak karena kapasitas penuh · {status.queue?.capacity_rejections_total ?? "—"}</p>
        </>}
        {open === "worker" && <WorkerDetails engine={status.engine} probe={probe} />}
        {open === "storage" && <StorageDetails health={health} />}
        {open === "backup" && <>
          <p>Terakhir berhasil · {health.backup?.last_backup ? time(health.backup.last_backup) + " WIB" : "—"}</p>
          <p>Riwayat keberhasilan juga mencakup arsip yang sudah dihapus.</p>
        </>}
      </>}
      {open === "backup" && onBackup && <button className="engine-link" onClick={onBackup}>Kelola backup <ArrowUpRight size={16} /></button>}
    </div>
  </section>;
}
