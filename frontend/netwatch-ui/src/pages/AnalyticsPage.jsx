import { useEffect, useState } from "react";
import { jakartaMonth } from "../lib/period";
import { api } from "../lib/api";

const number = (value, suffix = "") => value == null ? "Tidak ada data" : `${Number(value).toLocaleString("id-ID", { maximumFractionDigits: 4 })}${suffix}`;
const cell = "px-3 py-3 text-left border-b border-nw-border whitespace-nowrap";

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
  return <div className="h-full overflow-y-auto p-4 sm:p-8 space-y-6 min-w-0">
    <header className="flex flex-wrap items-end justify-between gap-4"><div><h1 className="text-xl font-semibold">SLA & time-series</h1><p className="text-sm text-nw-text-secondary mt-2">Bulan Asia/Jakarta. Sampel unknown dan waktu paused tidak dihitung sebagai uptime.</p></div><label className="text-sm">Bulan laporan<input aria-label="Bulan laporan" type="month" value={period} min="1970-01"  onChange={e => { if (e.target.value) setPeriod(e.target.value); }} className="nw-input block mt-2" /></label></header>
    {error ? <div role="alert" className="nw-card p-4"><p>{error}</p><button className="nw-btn-secondary mt-3" onClick={() => setReload(v => v + 1)}>Coba lagi</button></div> : !data ? <p role="status">Memuat perhitungan SLA…</p> : <section className="nw-card overflow-hidden" aria-label="SLA bulanan"><div className="overflow-x-auto"><table className="w-full text-sm"><thead className="text-nw-text-secondary"><tr>{["Domain", "Uptime sampel", "Availability waktu", "Coverage", "Downtime (s)", "MTTR (s)", "MTBF (s)"].map(label => <th scope="col" className={cell} key={label}>{label}</th>)}</tr></thead><tbody>{records.map(row => <tr key={row.domain}><th scope="row" className={cell}><button className="text-nw-primary-ink underline break-all" onClick={() => setDomain(row.domain)}>{row.domain}</button></th><td className={cell}>{number(row.uptime_pct, "%")}</td><td className={cell}>{number(row.availability_time_pct, "%")}</td><td className={cell}>{number(row.coverage_pct, "%")}<span className="block text-xs text-nw-text-secondary">{row.completeness === "partial" ? "Riwayat parsial" : "Riwayat lengkap"}</span>{row.incident_metrics_complete === false && <span className="block text-xs text-nw-text-secondary">Incident perlu rekonsiliasi</span>}{row.sample_identity_complete === false && <span className="block text-xs text-nw-text-secondary">Timestamp sampel ganda</span>}</td><td className={cell}>{number(row.downtime_secs)}</td><td className={cell}>{number(row.mttr_secs)}</td><td className={cell}>{number(row.mtbf_secs)}</td></tr>)}</tbody></table></div>{records.length === 0 && <p className="p-5">Belum ada domain terkelola.</p>}</section>}
    <p className="text-xs text-nw-text-secondary">Uptime = rasio sampel up terhadap sampel known. Availability = rasio waktu known-up terhadap waktu known. Coverage = waktu known terhadap waktu eligible. MTTR hanya incident resolved yang dipotong ke periode; MTBF memakai known-up dibagi jumlah incident yang dimulai pada periode. Data historis yang tidak lengkap ditandai pada detail.</p>
    <section className="space-y-4" aria-label="Time-series domain"><div className="flex flex-wrap gap-4"><label className="text-sm min-w-0">Domain time-series<select aria-label="Domain time-series" className="nw-input block mt-2 max-w-full" value={domain} onChange={e => setDomain(e.target.value)}><option value="">Pilih domain</option>{domains.map(d => <option key={d.domain} value={d.domain}>{d.domain}</option>)}</select></label><label className="text-sm">Sumber bucket<select aria-label="Sumber bucket" className="nw-input block mt-2" value={source} onChange={e => setSource(e.target.value)}><option value="raw">Raw</option><option value="hourly">Continuous aggregate hourly</option></select></label></div>
      {!domain ? <p className="text-nw-text-secondary text-sm">Pilih domain untuk melihat latency 24 jam, anomaly dan uptime window.</p> : seriesError ? <p role="alert">{seriesError} <button className="underline" onClick={() => setReload(v => v + 1)}>Coba lagi</button></p> : series?.domain !== domain ? <p role="status">Memuat time-series…</p> : <>
        <div className="nw-card p-4 text-sm space-y-2"><h2 className="font-semibold break-all">{domain} · 24 jam</h2><p>Latency rata-rata {number(series.latency.avg_ms, " ms")} · p95 {number(series.latency.p95_ms, " ms")} · anomaly {number(series.latency.spike_count)}</p><p className="text-nw-text-secondary">Anomaly tampilan memakai baseline sampel online sebelumnya dengan median/MAD, multiplier dan floor; status alert memakai evaluator tersendiri.</p>{series.latency.anomalies?.length > 0 && <ul className="list-disc pl-5 text-nw-text-secondary">{series.latency.anomalies.map(item => <li key={item}>{item}</li>)}</ul>}</div>
        <div className="nw-card overflow-x-auto"><table className="w-full text-sm"><caption className="text-left p-4 font-semibold">Uptime window</caption><thead><tr>{["Window", "Uptime sampel", "Coverage", "Availability waktu"].map(s => <th scope="col" className={cell} key={s}>{s}</th>)}</tr></thead><tbody>{series.uptime.windows.map(w => <tr key={w.window}><th scope="row" className={cell}>{w.window}</th><td className={cell}>{number(w.uptime_pct, "%")}</td><td className={cell}>{number(w.coverage_pct, "%")}</td><td className={cell}>{number(w.availability_time_pct, "%")}</td></tr>)}</tbody></table></div>
        <div className="nw-card overflow-x-auto"><p className="px-4 pt-4 text-sm text-nw-text-secondary">Kelengkapan bucket: {series.aggregate.completeness === "complete" ? "lengkap untuk observasi tersedia" : series.aggregate.completeness === "partial" ? "parsial" : "belum dapat dipastikan"}.{source === "hourly" && " Aggregate historis bergantung pada refresh; bandingkan Raw bila masih tersedia."}{series.aggregate.quality_reasons?.includes("raw_retention_boundary") && " Sebagian raw pada rentang ini dapat sudah dihapus oleh retention."}</p><table className="w-full text-sm"><caption className="text-left p-4">Bucket 60 menit · {series.aggregate.source} · jumlah observasi, bukan SLA lifecycle</caption><thead><tr>{["Waktu WIB", "Sampel", "Up", "Down", "Rata-rata (ms)"].map(s => <th scope="col" className={cell} key={s}>{s}</th>)}</tr></thead><tbody>{series.aggregate.buckets.map(b => <tr key={b.bucket}><th scope="row" className={cell}>{new Date(b.bucket).toLocaleString("id-ID", { timeZone: "Asia/Jakarta" })}</th><td className={cell}>{b.total}</td><td className={cell}>{b.online}</td><td className={cell}>{b.offline}</td><td className={cell}>{number(b.avg_ms)}</td></tr>)}</tbody></table>{series.aggregate.buckets.length === 0 && <p className="p-4">Tidak ada bucket yang tersedia untuk sumber ini.</p>}</div>
      </>}
    </section>
  </div>;
}
