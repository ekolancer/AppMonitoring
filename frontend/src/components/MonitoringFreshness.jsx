import { StatusBadge } from "./StatusBadge";
import { useState } from "react";
import { CircleCheck, RefreshCw } from "lucide-react";
import { newestObservation, observationAge } from "../lib/observation-freshness.js";
import { dashboardFilters } from "../lib/dashboard-summary.js";

const stamp = new Intl.DateTimeFormat("id-ID", {
  timeZone: "Asia/Jakarta", day: "numeric", month: "short", year: "numeric",
  hour: "2-digit", minute: "2-digit", second: "2-digit", hourCycle: "h23",
});

export function MonitoringFreshness({ entries, updatedAt, now, error, onRetry, suspendedFilter }) {
  const [retrying, setRetrying] = useState(false);
  const latest = newestObservation(entries);
  if (!error) return <details className="noc-freshness">
    <summary><CircleCheck size={15} />Pembaruan terakhir {Number.isFinite(updatedAt) ? stamp.format(updatedAt) + " WIB" : "belum tersedia"}</summary>
    <p>Umur observasi terbaru · {observationAge(latest, now)}</p>
  </details>;
  async function retry() {
    setRetrying(true);
    try { await onRetry(); } finally { setRetrying(false); }
  }

  return (
    <section className="monitor-sync" aria-label="Kesegaran data monitoring" data-failed={Boolean(error)}>
      <div className="monitor-sync-state">
        <StatusBadge compact tone="warn">Pembaruan gagal</StatusBadge>
      </div>
      <dl>
        <div>
          <dt>Pembaruan hasil terakhir</dt>
          <dd>{Number.isFinite(updatedAt)
            ? <time dateTime={new Date(updatedAt).toISOString()}>{stamp.format(updatedAt)} WIB</time>
            : "Belum tersedia"}</dd>
        </div>
        <div>
          <dt>Umur observasi terbaru</dt>
          <dd>{observationAge(latest, now)}</dd>
        </div>
      </dl>
      {error && <>
        <button type="button" disabled={retrying} onClick={retry}>
          <RefreshCw size={15} aria-hidden="true" />{retrying ? "Memuat…" : "Coba lagi"}
        </button>
        <p role="alert"><span className="sr-only">Pembaruan gagal. </span>{Number.isFinite(updatedAt) ? "Hasil terakhir tetap ditampilkan." : "Belum ada hasil tersimpan."} {error}
          {suspendedFilter && ` Filter ${dashboardFilters[suspendedFilter]} dijeda hingga pembaruan berhasil.`}
        </p>
      </>}
    </section>
  );
}
