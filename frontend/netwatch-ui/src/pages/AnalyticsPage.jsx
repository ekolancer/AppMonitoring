import { useEffect, useState } from "react";
import { jakartaMonth } from "../lib/period";
import { api } from "../lib/api";
import { Activity, AlertCircle } from "lucide-react";
import { AnalyticsMonthPicker, AnalyticsSelect } from "../components/AnalyticsFilters";
import "../analytics.css";

const number = (value, suffix = "") => value == null ? "Tidak ada data" : `${Number(value).toLocaleString("id-ID", { maximumFractionDigits: 4 })}${suffix}`;
const latencyPercentiles = ["P50", "P95", "P99"];
const wibDateTime = new Intl.DateTimeFormat("id-ID", {
  dateStyle: "medium", timeStyle: "short", timeZone: "Asia/Jakarta",
});
const cell = "px-3 py-3 text-left border-b border-nw-border whitespace-nowrap";

const sourceOptions = [
  { value: "raw", label: "Raw" },
  { value: "hourly", label: "Continuous aggregate hourly" },
];
const windowLabels = { "1h": "1 jam", "6h": "6 jam", "24h": "24 jam", "7d": "7 hari", "30d": "30 hari" };

function MetricBar({ value, coverage, partial }) {
  if (value == null) return number(value);
  return (
    <div className={`sla-meter${partial ? " is-partial" : coverage ? " is-coverage" : ""}`}>
      <div><strong>{number(value, "%")}</strong>{partial && <span>Parsial</span>}</div>
      <span className="sla-meter-track" aria-hidden="true">
        <span style={{ width: `${Math.max(0, Math.min(100, value))}%` }} />
      </span>
    </div>
  );
}

function MonthlySla({ records, domain, onDomainChange }) {
  const downtimeCount = records.filter(row => row.downtime_secs > 0).length;
  const partialCount = records.filter(row => row.completeness === "partial").length;

  return (
    <section className="sla-panel" aria-labelledby="sla-monthly-title">
      <div className="sla-panel-heading">
        <h2 id="sla-monthly-title">SLA bulanan per domain</h2>
        <div className="sla-status-group">
          {downtimeCount > 0 && <span className="sla-tag is-danger">{downtimeCount} domain · downtime</span>}
          {partialCount > 0 && <span className="sla-tag is-warning">{partialCount} domain · riwayat parsial</span>}
        </div>
      </div>
      {records.length === 0 ? <p className="sla-muted">Belum ada domain terkelola.</p> : (
        <div className="sla-table-scroll" role="region" aria-label="Tabel perbandingan SLA" tabIndex={0}>
          <table className="sla-monthly-table">
            <thead><tr>{["Domain", "Availability", "Coverage", "Uptime sampel", "Downtime", "MTTR", "MTBF",
              ...latencyPercentiles.map(label => `${label} (ms)`), "Sampel latency"].map(label =>
              <th scope="col" key={label}>{label}</th>,
            )}</tr></thead>
            <tbody>{records.map(row => (
              <tr key={row.domain} className={row.domain === domain ? "is-selected" : undefined}>
                <th scope="row">
                  <button type="button" aria-pressed={row.domain === domain} onClick={() => onDomainChange(row.domain)}>
                    {row.domain}
                  </button>
                </th>
                <td><MetricBar value={row.availability_time_pct} /></td>
                <td>
                  <MetricBar coverage value={row.coverage_pct} partial={row.completeness === "partial"} />
                  <span className={row.coverage_pct == null ? "sla-quality-note" : "sr-only"}>
                    {row.completeness === "partial" ? "Riwayat parsial" : "Riwayat lengkap"}
                  </span>
                  {row.incident_metrics_complete === false && <span className="sla-quality-note">Insiden perlu rekonsiliasi</span>}
                  {row.sample_identity_complete === false && <span className="sla-quality-note">Timestamp sampel ganda</span>}
                </td>
                <td>{number(row.uptime_pct, "%")}</td>
                <td className={row.downtime_secs > 0 ? "sla-downtime" : undefined}>{number(row.downtime_secs, " s")}</td>
                <td>{number(row.mttr_secs, " s")}</td>
                <td>{number(row.mtbf_secs, " s")}</td>
                {latencyPercentiles.map(label => <td key={label}>{number(row[`${label.toLowerCase()}_latency_ms`])}</td>)}
                <td>{number(row.latency_sample_count)}</td>
              </tr>
            ))}</tbody>
          </table>
        </div>
      )}
    </section>
  );
}

function SeriesSummary({ domain, latency, windows }) {
  return (
    <section className="sla-panel sla-series" aria-labelledby="sla-series-title">
      <div className="sla-series-latency">
        <h2 id="sla-series-title"><Activity size={17} aria-hidden="true" /> Time-series · 24 jam</h2>
        <p className="sla-muted break-all">{domain}</p>
        {latency.period_start && latency.period_end && <p className="sla-muted">
          {wibDateTime.formatRange(new Date(latency.period_start), new Date(latency.period_end))} WIB
        </p>}
        <dl className="sla-latency-metrics">
          <div><dt>Latency rata-rata</dt><dd>{number(latency.avg_ms, " ms")}</dd></div>
          <div><dt>Sampel latency</dt><dd>{number(latency.latency_sample_count)}</dd></div>
          {latencyPercentiles.map(label => <div key={label}>
            <dt>Latency {label}</dt><dd>{number(latency[`${label.toLowerCase()}_ms`], " ms")}</dd>
          </div>)}
        </dl>
        <span className={`sla-tag${latency.spike_count > 0 ? " is-warning" : ""}`}>
          {latency.spike_count > 0 && <AlertCircle size={13} aria-hidden="true" />}
          {latency.spike_count == null ? "Anomali: tidak ada data" : number(latency.spike_count, " anomali")}
        </span>
        {latency.anomalies?.length > 0 && (
          <ul className="sla-anomaly-list">{latency.anomalies.map(item => <li key={item}>{item}</li>)}</ul>
        )}
      </div>
      <div>
        <h3>Ketersediaan menurut jendela</h3>
        {windows.length > 0 ? <ul className="sla-window-grid">{windows.map(window => (
          <li className="sla-window" key={window.window}>
            <h4>{windowLabels[window.window] ?? window.window}</h4>
            <dl>
              <div className="sla-window-primary"><dt>Availability</dt><dd>{number(window.availability_time_pct, "%")}</dd></div>
              <div><dt>Uptime sampel</dt><dd>{number(window.uptime_pct, "%")}</dd></div>
              <div><dt>Coverage</dt><dd>{number(window.coverage_pct, "%")}</dd></div>
            </dl>
          </li>
        ))}</ul> : <p className="sla-muted">Belum ada jendela yang tersedia.</p>}
      </div>
    </section>
  );
}

export function AnalyticsPage({ domains = [] }) {
  const [period, setPeriod] = useState(jakartaMonth);
  const [domain, setDomain] = useState("");
  const [snapshot, setSnapshot] = useState(null);
  const [reload, setReload] = useState(0);
  const [seriesSnapshot, setSeriesSnapshot] = useState(null);
  const [source, setSource] = useState("raw");
  useEffect(() => {
    const controller = new AbortController();
    const [year, month] = period.split("-").map(Number);
    api.getAllSLA(year, month, { signal: controller.signal }).then(data => { if (!controller.signal.aborted) setSnapshot({ period, reload, data }); }).catch(e => { if (!controller.signal.aborted) setSnapshot({ period, reload, error: e.message }); });
    return () => controller.abort();
  }, [period, reload]);
  useEffect(() => {
    if (!domain) return;
    const controller = new AbortController();
    async function fetchSeries() {
      try {
        const latency = await api.getLatencyTrend(domain, { signal: controller.signal });
        const uptime = await api.getUptimeWindows(domain, { signal: controller.signal });
        const aggregate = await api.getAggregated(domain, { hours: 24, source, signal: controller.signal });
        if (!controller.signal.aborted) setSeriesSnapshot({ domain, source, reload, latency, uptime, aggregate });
      } catch (e) { if (!controller.signal.aborted) setSeriesSnapshot({ domain, source, reload, error: e.message }); }
    }
    fetchSeries();
    return () => controller.abort();
  }, [domain, source, reload]);
  const active = snapshot?.period === period && snapshot?.reload === reload ? snapshot : null;
  const data = active?.data; const error = active?.error;
  const series = seriesSnapshot?.domain === domain && seriesSnapshot?.source === source && seriesSnapshot?.reload === reload ? seriesSnapshot : null;
  const seriesError = series?.error;
  const records = data?.domains || [];
  const domainOptions = [
    { value: "none", label: "Pilih domain" },
    ...domains.map(item => ({ value: `domain:${item.domain}`, label: item.domain })),
  ];
  if (domain && !domains.some(item => item.domain === domain)) {
    domainOptions.push({ value: `domain:${domain}`, label: domain });
  }

  return <div className="sla-page">
    <header className="sla-page-header">
      <div>
        <h1>SLA &amp; time-series</h1>
        <p className="sla-muted">Bandingkan ketersediaan layanan dan kelengkapan riwayat per domain.</p>
      </div>
      <AnalyticsMonthPicker value={period} onChange={setPeriod} />
    </header>

    {error ? <div role="alert" className="sla-panel"><p>{error}</p><button className="nw-btn-secondary mt-3" onClick={() => setReload(v => v + 1)}>Coba lagi</button></div>
      : !data ? <p role="status">Memuat perhitungan SLA…</p>
      : <MonthlySla records={records} domain={domain} onDomainChange={setDomain} />}

    <section className="sla-detail" aria-label="Time-series domain">
      <div className="sla-series-filters">
        <AnalyticsSelect label="Domain time-series" value={domain ? `domain:${domain}` : "none"}
          onChange={value => setDomain(value === "none" ? "" : value.slice("domain:".length))} options={domainOptions} />
        <AnalyticsSelect label="Sumber bucket" value={source} onChange={setSource} options={sourceOptions} />
      </div>
      {!domain ? <p className="sla-muted">Pilih domain untuk melihat latency, anomali, dan ketersediaan.</p>
        : seriesError ? <p role="alert">{seriesError} <button className="underline" onClick={() => setReload(v => v + 1)}>Coba lagi</button></p>
        : series?.domain !== domain ? <p role="status">Memuat time-series…</p> : <>
          <SeriesSummary domain={domain} latency={series.latency} windows={series.uptime.windows} />
        <div className="nw-card overflow-x-auto"><p className="px-4 pt-4 text-sm text-nw-text-secondary">Kelengkapan bucket: {series.aggregate.completeness === "complete" ? "lengkap untuk observasi tersedia" : series.aggregate.completeness === "partial" ? "parsial" : "belum dapat dipastikan"}.{source === "hourly" && " Aggregate historis bergantung pada refresh; bandingkan Raw bila masih tersedia."}{series.aggregate.quality_reasons?.includes("raw_retention_boundary") && " Sebagian raw pada rentang ini dapat sudah dihapus oleh retention."}</p><table className="w-full text-sm"><caption className="text-left p-4">Bucket 60 menit · {series.aggregate.source} · jumlah observasi, bukan SLA lifecycle</caption><thead><tr>{["Waktu WIB", "Sampel", "Up", "Down", "Rata-rata (ms)"].map(s => <th scope="col" className={cell} key={s}>{s}</th>)}</tr></thead><tbody>{series.aggregate.buckets.map(b => <tr key={b.bucket}><th scope="row" className={cell}>{new Date(b.bucket).toLocaleString("id-ID", { timeZone: "Asia/Jakarta" })}</th><td className={cell}>{b.total}</td><td className={cell}>{b.online}</td><td className={cell}>{b.offline}</td><td className={cell}>{number(b.avg_ms)}</td></tr>)}</tbody></table>{series.aggregate.buckets.length === 0 && <p className="p-4">Tidak ada bucket yang tersedia untuk sumber ini.</p>}</div>
        </>}
    </section>

    <details className="sla-method">
      <summary>Cara metrik dihitung</summary>
      <ul>
        <li>Uptime adalah persentase sampel online di antara sampel yang statusnya diketahui. Sampel <i>unknown</i> dan waktu <i>paused</i> tidak dihitung sebagai uptime.</li>
        <li>Availability adalah persentase waktu online dari waktu terpantau. Coverage adalah persentase waktu terpantau dari waktu yang memenuhi syarat.</li>
        <li>MTTR memakai insiden yang sudah selesai dengan durasi dibatasi pada periode laporan. MTBF membagi waktu terpantau online dengan jumlah insiden yang dimulai dalam periode laporan.</li>
        <li>P50, P95, dan P99 dihitung dari sampel latency HTTP mentah yang memenuhi syarat, dengan interpolasi linear. Sampel harus memiliki status online atau offline yang diketahui dan durasi terukur yang valid. Ringkasan bulanan mengikuti pengecualian maintenance SLA.</li>
        <li>Anomali tampilan memakai baseline sampel online sebelumnya dengan median/MAD, multiplier, dan floor. Status alert memakai evaluator tersendiri.</li>
      </ul>
    </details>
  </div>;
}
