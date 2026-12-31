import { StatusBadge } from "@/components/StatusBadge";
import { Server as BackendIcon, Radio as WorkerIcon } from "lucide-react";
import { workerState } from "../../lib/engine-health";
import { accountRoleLabel } from "../../lib/account-roles";
import { HardDrive as StorageIcon } from "lucide-react";
import * as Dialog from "@radix-ui/react-dialog";
import { ArrowUpRight, HelpCircle } from "lucide-react";

const number = new Intl.NumberFormat("id-ID", { maximumFractionDigits: 1 });
const segmentCount = 20;
const forecastLabels = {
  database: "Ukuran database",
  native_backup: "Ukuran arsip backup native",
  backend_root_filesystem: "Sisa ruang filesystem backend",
  backup_filesystem: "Sisa ruang filesystem backup",
};
const storageLabels = {
  backend_root_filesystem: "Filesystem host backend",
  backup_filesystem: "Filesystem backup",
};

function formatBytes(bytes) {
  if (!Number.isFinite(bytes) || bytes < 0) return "—";
  for (const [factor, unit] of [[1e12, "TB"], [1e9, "GB"], [1e6, "MB"], [1e3, "kB"]]) {
    if (bytes >= factor) return `${number.format(bytes / factor)} ${unit}`;
  }
  return `${number.format(bytes)} B`;
}

function hasCapacity(volume) {
  return Number.isFinite(volume?.storage_total) && volume.storage_total > 0
    && Number.isFinite(volume.storage_used) && volume.storage_used >= 0
    && Number.isFinite(volume.storage_free) && volume.storage_free >= 0;
}

function percentOf(bytes, total) {
  return Math.min(100, Math.max(0, 100 * bytes / total));
}

function StorageForecast({ forecast }) {
  if (!forecast?.series) return <p>Sampel tren penyimpanan sedang dikumpulkan.</p>;
  return <>
    <h3 className="font-medium">Proyeksi {forecast.horizon_days} hari</h3>
    {forecast.sampled_at && <p>Sampel terakhir <time dateTime={forecast.sampled_at}>
      {new Date(forecast.sampled_at).toLocaleString("id-ID", { timeZone: "Asia/Jakarta" })} WIB
    </time></p>}
    <dl className="shell-storage-details">
      {forecast.series.map((series) => {
        const estimate = series.estimate;
        const trend = estimate?.bytes_per_day ?? 0;
        return <div key={series.scope}>
          <dt>{forecastLabels[series.scope] || "Penyimpanan"}</dt>
          {estimate ? <dd>
            {formatBytes(series.current_bytes)} saat disampel
            {" · "}{trend < 0 ? "−" : trend > 0 ? "+" : ""}{formatBytes(Math.abs(trend))}/hari
            <br />Perkiraan {formatBytes(estimate.projected_bytes)}
            {" · rentang "}{formatBytes(estimate.lower_bytes)}–{formatBytes(estimate.upper_bytes)}
            {estimate.days_until_full != null && (
              <><br />Perkiraan penuh dalam {number.format(estimate.days_until_full)} hari</>
            )}
          </dd> : <dd>{series.status === "insufficient_samples"
            ? `Sampel belum cukup (${series.sample_count}/${forecast.min_samples} sampel, rentang ${series.span_hours}/${forecast.min_span_hours} jam).`
            : "Sampel tidak tersedia."}</dd>}
        </div>;
      })}
    </dl>
  </>;
}

export function StorageDetails({ health }) {
  const storage = (health?.storage || []).filter(volume => storageLabels[volume?.scope]);
  return <>
          {storage.length ? <dl className="shell-storage-details">
            {storage.map(volume => <div key={volume.scope}>
              <dt>{storageLabels[volume.scope]}</dt>
              {hasCapacity(volume) && <dd className="noc-storage-track" aria-hidden="true">
                <span style={{ width: Math.min(100, 100 * volume.storage_used / volume.storage_total) + "%" }} />
              </dd>}
              <dd>{hasCapacity(volume)
                ? `${formatBytes(volume.storage_used)} / ${formatBytes(volume.storage_total)} · ${formatBytes(volume.storage_free)} tersedia`
                : "Kapasitas tidak tersedia"}</dd>
            </div>)}
          </dl> : <p>Data penyimpanan belum tersedia.</p>}
          <StorageForecast forecast={health?.storage_forecast} />
          <p>Ukuran database PostgreSQL dilaporkan terpisah dari kapasitas filesystem yang terlihat oleh backend.</p>
  </>;
}

function StorageSummary({ health, loading }) {
  const root = health?.system;
  const capacity = hasCapacity(root);
  const percent = capacity ? percentOf(root.storage_used, root.storage_total) : null;
  const remaining = capacity ? percentOf(root.storage_free, root.storage_total) : null;
  const total = capacity ? formatBytes(root.storage_total) : null;
  const spent = capacity ? formatBytes(root.storage_used) : null;

  return <section className="shell-footer-storage">
    <Dialog.Root>
      <Dialog.Trigger className="shell-storage-trigger" aria-label="Lihat rincian penyimpanan">
        Penyimpanan
      </Dialog.Trigger>
      <Dialog.Portal>
        <Dialog.Overlay className="shell-footer-overlay" />
        <Dialog.Content className="shell-footer-dialog">
          <Dialog.Title><StorageIcon size={20} aria-hidden="true" />Rincian penyimpanan</Dialog.Title>
          <Dialog.Description>Kapasitas dilaporkan per filesystem. Host backend dan direktori backup bisa berada pada filesystem yang sama.</Dialog.Description>
          <StorageDetails health={health} />
          <Dialog.Close className="shell-control">Tutup</Dialog.Close>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>

    <div className="shell-storage-values">
      {capacity ? <><span><strong>{spent}</strong> / {total}</span><span>{number.format(remaining)}% sisa</span></>
        : <span>{loading ? "Memuat kapasitas…" : "Kapasitas tidak tersedia"}</span>}
    </div>
    <div className="shell-storage-meter" data-level={root?.storage_state}
      role={capacity ? "meter" : undefined} aria-label={capacity ? "Pemakaian filesystem host backend" : undefined}
      aria-valuemin={capacity ? 0 : undefined} aria-valuemax={capacity ? 100 : undefined}
      aria-valuenow={capacity ? Math.round(percent) : undefined}
      aria-valuetext={capacity ? `${spent} dari ${total} terpakai` : undefined}
      aria-hidden={!capacity || undefined}>
      {Array.from({ length: segmentCount }, (_, index) => {
        const fill = Math.min(100, Math.max(0, percent * segmentCount - 100 * index));
        return <span key={index} style={{ "--shell-storage-fill": `${fill}%` }} />;
      })}
    </div>
  </section>;
}

export function SidebarFooter({
  auth, loadError, connected, systemHealth, worker,
  helpActive, onHelp,
}) {
  const health = systemHealth?.data;
  const connection = health
    ? health.status === "degraded" ? { label: "Backend terganggu", tone: "warning" } : { label: "Backend", tone: "ok" }
    : loadError ? { label: "Backend tidak tersedia", tone: "warning" }
    : connected ? { label: "Backend", tone: "ok" }
    : { label: "Menghubungkan…", tone: "neutral" };
  const workerStatus = workerState(worker);
  const initials = auth.username.trim().split(/[\s._-]+/).filter(Boolean).slice(0, 2)
    .map(word => Array.from(word)[0]).join("").toLocaleUpperCase("id-ID");
  const apiStatus = health
    ? [`API ${systemHealth.latencyMs} ms`, health.version && `v${health.version}`].filter(Boolean).join(" · ")
    : systemHealth?.unavailable ? "Metrik API tidak tersedia" : "Memeriksa API…";

  return <footer className="shell-sidebar-footer">
    <StorageSummary health={health} loading={!systemHealth} />
    <section className="shell-footer-health" aria-label="Status backend dan worker monitoring">
      <div className="shell-footer-connection" data-tone={connection.tone}>
        <StatusBadge compact icon={connection.tone === "warning" ? undefined : BackendIcon} tone={connection.tone}>{connection.label}</StatusBadge>
        {connection.tone === "ok" && <span className="sr-only"> Rust terhubung</span>}
      </div>
      <div className="shell-footer-service-meta">
        <span className="shell-footer-meta" data-tip-detail="" tabIndex={0} data-noc-tip="Waktu respons permintaan kesehatan dari browser">{apiStatus}</span>
        <StatusBadge compact tone={workerStatus.tone} icon={workerStatus.tone === "ok" ? WorkerIcon : undefined}><span className="sr-only">Worker: </span>{workerStatus.label}</StatusBadge>
      </div>
      {loadError && <p className="shell-footer-meta">Data monitoring mungkin lama.</p>}
    </section>
    <div className="shell-footer-help">
      <button type="button" className="shell-nav-item" onClick={onHelp} aria-current={helpActive ? "page" : undefined}>
        <HelpCircle size={17} aria-hidden="true" /><span>Bantuan &amp; panduan</span><ArrowUpRight size={14} aria-hidden="true" />
      </button>
    </div>
    <div className="shell-footer-account">
      <span className="shell-footer-avatar" aria-hidden="true">{initials}</span>
      <div className="shell-footer-identity">
        <strong data-tip-detail="" tabIndex={0} data-noc-tip={auth.username}>{auth.username}</strong>
        <p className="shell-footer-meta">{accountRoleLabel(auth.role)}</p>
      </div>
    </div>
  </footer>;
}
