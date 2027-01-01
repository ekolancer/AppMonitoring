import { latencyFormat } from "../lib/latency-format";
import { ContentState } from "@/components/ContentState";
import { useEffect, useState } from "react";
import { X } from "lucide-react";
import { api } from "../lib/api";
import { AnalyticsSelect, ReportDateRangePicker } from "./AnalyticsFilters";

const LIMIT = 8;
const formatNumber = new Intl.NumberFormat("id-ID", { maximumFractionDigits: 4 });
const formatTime = new Intl.DateTimeFormat("id-ID", {
  timeZone: "Asia/Jakarta", dateStyle: "medium", timeStyle: "medium",
});
const metric = (value, suffix = "") => value == null ? "Tidak ada data" : (suffix === " ms" ? latencyFormat : formatNumber).format(value) + suffix;

function ComparisonTable({ result }) {
  return <>
    <p className="sla-muted">
      {formatTime.format(new Date(result.period_start))} – {formatTime.format(new Date(result.period_end))} WIB
    </p>
    <div className="sla-table-scroll" role="region" aria-label="Tabel perbandingan domain" tabIndex={0}>
      <table className="sla-monthly-table">
        <thead><tr>
          {["Domain", "Availability", "Latensi rata-rata", "Latensi P95", "Insiden", "MTTR", "Cakupan"].map(label =>
            <th key={label} scope="col">{label}</th>)}
        </tr></thead>
        <tbody>{result.domains.map(row => <tr key={row.domain}>
          <th scope="row">{row.domain}
            {row.completeness === "partial" && <small className="sla-quality-note">Riwayat parsial</small>}
          </th>
          <td>{metric(row.availability_time_pct, "%")}</td>
          <td>{metric(row.avg_latency_ms, " ms")}
            <small className="sla-quality-note">{metric(row.latency_sample_count)} sampel latensi</small>
          </td>
          <td>{metric(row.p95_latency_ms, " ms")}</td>
          <td>{metric(row.incident_count)}
            {row.incident_metrics_complete === false && <small className="sla-quality-note">
              {metric(row.incident_record_count)} catatan perlu rekonsiliasi
            </small>}
          </td>
          <td>{metric(row.mttr_secs, " s")}
            {row.mttr_sample_count != null && <small className="sla-quality-note">{metric(row.mttr_sample_count)} pemulihan</small>}
          </td>
          <td>{metric(row.coverage_pct, "%")}
            <small className="sla-quality-note">{metric(row.observed_secs)} / {metric(row.eligible_secs)} detik teramati</small>
          </td>
        </tr>)}</tbody>
      </table>
    </div>
    <p className="sla-muted">Insiden mencakup kejadian yang beririsan dengan periode. MTTR memakai durasi pemulihan dalam periode.</p>
  </>;
}

export function DomainSlaComparison({ domains, month }) {
  const [selected, setSelected] = useState([]);
  const [range, setRange] = useState(null);
  const [requested, setRequested] = useState(null);
  const [snapshot, setSnapshot] = useState(null);
  const available = new Set(domains.map(item => item.domain).filter(Boolean));
  const selection = selected.filter(domain => available.has(domain));
  const key = JSON.stringify([range ?? month, selection]);
  const active = requested?.key === key ? requested : null;

  useEffect(() => {
    if (!active) return;
    const controller = new AbortController();
    api.compareDomains(active.domains, active.year, active.month, { range: active.range, signal: controller.signal })
      .then(data => { if (!controller.signal.aborted) setSnapshot({ request: active, data }); })
      .catch(error => { if (!controller.signal.aborted) setSnapshot({ request: active, error: error.message }); });
    return () => controller.abort();
  }, [active]);

  const output = active && snapshot?.request === active ? snapshot : null;
  const loading = active && !output;
  const options = [...available].filter(domain => !selection.includes(domain))
    .sort((a, b) => a.localeCompare(b)).map(domain => ({ value: domain, label: domain }));

  function compare() {
    const [year, monthNumber] = month.split("-").map(Number);
    setRequested({ key, domains: selection, year, month: monthNumber, range });
  }

  return <section className="sla-panel sla-domain-comparison" aria-labelledby="sla-domain-comparison-title">
    <h2 id="sla-domain-comparison-title">Bandingkan domain</h2>
    <div className="sla-domain-comparison-form">
      <div className="sla-series-filters">
        {selection.length < LIMIT && options.length > 0 && <AnalyticsSelect label="Tambahkan domain" value="" placeholder="Pilih domain"
          onChange={domain => setSelected([...selection, domain])} options={options} />}
        <ReportDateRangePicker value={range} onChange={setRange} />
        <button type="button" className="nw-btn-secondary" onClick={compare}
          disabled={selection.length < 2 || Boolean(loading)}>Bandingkan</button>
      </div>
      {selection.length > 0 && <ul className="sla-domain-selection" aria-label="Domain terpilih">
        {selection.map(domain => <li key={domain}>
          <span>{domain}</span>
          <button type="button" aria-label={`Hapus ${domain} dari perbandingan`}
            onClick={() => setSelected(selection.filter(item => item !== domain))}><X size={15} aria-hidden="true" /></button>
        </li>)}
      </ul>}
      {!active && <p className="sla-muted">Pilih 2–{LIMIT} domain. {range ? "Periode mengikuti rentang yang dipilih." : `Periode mengikuti bulan laporan ${month} WIB.`}</p>}
    </div>
    {loading && <ContentState compact kind="loading" title="Memuat perbandingan domain…" />}
    {output?.error && <ContentState compact kind="error" title={output.error} />}
    {output?.data && <ComparisonTable result={output.data} />}
  </section>;
}
