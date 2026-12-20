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

export function MonitoringEngineHealth({ engine }) {
  if (!engine) return null;
  const { workers, observations, pools } = engine;
  return <details className="dashboard-panel px-4 py-3 text-sm text-nw-text-secondary">
    <summary className="cursor-pointer font-medium text-nw-text">Kesehatan mesin monitoring</summary>
    <p className="mt-2">Proses ini · waktu WIB</p>
    <div className="mt-3 grid gap-4 sm:grid-cols-2">
      <Worker title="Scheduler dan pemeriksaan" worker={workers?.probe_scheduler} />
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
  </details>;
}
