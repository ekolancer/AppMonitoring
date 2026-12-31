import { StatusBadge } from "@/components/StatusBadge";
import { ContentState } from "@/components/ContentState";
import { TablePager } from "@/components/TablePager";
import { useEffect, useRef, useState } from "react";
import * as Dialog from "@radix-ui/react-dialog";
import { Activity, ArrowLeft, ArrowUpRight, Server, Radio, List, Clock3, Download, RefreshCw, ShieldCheck, X } from "lucide-react";
import { Area, AreaChart, CartesianGrid, ReferenceArea, ResponsiveContainer, Tooltip, XAxis, YAxis } from "recharts";
import { saveDownload } from "../lib/download";
import { DomainHourlyHeatmap } from "../components/DomainHourlyHeatmap";
import { AnalyticsMonthPicker, ReportDateRangePicker } from "../components/AnalyticsFilters";
import { api } from "../lib/api";
import { jakartaMonth } from "../lib/period";
import "./noc-dashboard.css";
import "../analytics.css";
import "./domain-analytics.css";

const dateFormat = new Intl.DateTimeFormat("id-ID", {
  timeZone: "Asia/Jakarta", day: "numeric", month: "short", hour: "2-digit", minute: "2-digit",
});
const numberFormat = new Intl.NumberFormat("id-ID", { maximumFractionDigits: 4 });
const time = value => value && Number.isFinite(Date.parse(value)) ? dateFormat.format(new Date(value)) : "—";
const percent = value => Number.isFinite(value) ? numberFormat.format(value) + "%" : "Tidak ada data";
const exactSeconds = value => Number.isFinite(value) ? numberFormat.format(value) + " s" : "Tidak ada data";
const pageSize = 15;

const calendarDay = new Intl.DateTimeFormat("sv-SE", { timeZone: "Asia/Jakarta", year: "numeric", month: "2-digit", day: "2-digit" });
const dayLabel = new Intl.DateTimeFormat("id-ID", { timeZone: "Asia/Jakarta", day: "numeric", month: "short" });
const dayMs = 86_400_000;
const dayKey = timestamp => Date.parse(calendarDay.format(new Date(timestamp)) + "T00:00:00+07:00");

function AvailabilityTrend({ domain, start, end, incidents, reportError }) {
  const [result, setResult] = useState(null);
  const [attempt, setAttempt] = useState(0);
  useEffect(() => {
    if (!start || !end) return;
    const controller = new AbortController();
    const first = Date.parse(start);
    const last = Date.parse(end);
    const ranges = [];
    for (let cursor = first; cursor < last; cursor += 29 * dayMs) {
      ranges.push([cursor, Math.min(last, cursor + 29 * dayMs)]);
    }
    Promise.all(ranges.map(([from, to]) => api.getAggregated(domain, {
      start: new Date(from).toISOString(), end: new Date(to).toISOString(), bucket_minutes: 60,
      source: "raw", signal: controller.signal,
    }))).then(payloads => {
      if (controller.signal.aborted) return;
      const totals = new Map();
      for (let day = dayKey(first); day < last; day += dayMs) totals.set(day, { online: 0, known: 0 });
      for (const { buckets } of payloads) {
        for (const sample of buckets) {
          const daily = totals.get(dayKey(Date.parse(sample.bucket)));
          if (daily) {
            daily.online += sample.online;
            daily.known += sample.online + sample.offline;
          }
        }
      }
      setResult({ attempt, partial: payloads.some(item => item.completeness === "partial"),
        points: [...totals].map(([day, counts]) => ({
          day, uptime: counts.known ? 100 * counts.online / counts.known : null,
        })) });
    }).catch(error => {
      if (!controller.signal.aborted) setResult({ attempt, error: error.message });
    });
    return () => controller.abort();
  }, [domain, start, end, attempt]);
  const current = result?.attempt === attempt ? result : null;
  const lastPoint = current?.points?.at(-1)?.day;
  const measured = current?.points?.map(point => point.uptime).filter(Number.isFinite) ?? [];
  const lowest = measured.length ? Math.min(...measured) : 0;
  const axisFloor = lowest >= 90 ? 90 : lowest >= 75 ? 75 : 0;
  const incidentDays = [...new Set(incidents
    .map(item => Date.parse(item.started_at))
    .filter(value => value >= Date.parse(start) && value < Date.parse(end))
    .map(dayKey))];
  return <section className="da-plot">
    <h2><Activity />Tren Ketersediaan & Insiden</h2>
    <p>Uptime sampel per hari · Arsiran menandai hari mulai gangguan</p>
    {reportError ? <p className="da-chart-message">Tren belum tersedia.</p> : !current ? <ContentState compact kind="loading" title="Memuat tren harian…" /> :
      current.error ? <ContentState compact kind="error" title="Tren gagal dimuat"
        action="Coba lagi" onAction={() => setAttempt(attempt + 1)}>{current.error}</ContentState> :
      !current.points.some(point => point.uptime !== null) ? <ContentState compact kind="empty" title="Belum ada sampel pada periode ini." /> :
      <div className="da-chart" role="img" aria-label="Grafik persentase sampel berhasil per hari dalam WIB">
        <ResponsiveContainer width="100%" height="100%">
          <AreaChart data={current.points} margin={{ top: 12, right: 10, bottom: 0, left: -18 }}>
            <defs><linearGradient id="da-uptime-fill" x1="0" x2="0" y1="0" y2="1">
              <stop offset="0%" stopColor="#55ceb3" stopOpacity=".3" /><stop offset="100%" stopColor="#55ceb3" stopOpacity=".03" />
            </linearGradient></defs>
            <CartesianGrid stroke="#2a394d" vertical={false} strokeDasharray="3 4" />
            <XAxis dataKey="day" type="number" domain={[current.points[0].day, lastPoint + dayMs]} ticks={current.points.map(point => point.day)} minTickGap={16}
              tickFormatter={value => dayLabel.format(new Date(value))} tick={{ fill: "#a8b9ce", fontSize: 11 }} />
            <YAxis domain={[axisFloor, 100]} ticks={axisFloor === 90 ? [90, 92.5, 95, 97.5, 100] : axisFloor === 75 ? [75, 80, 85, 90, 95, 100] : [0, 25, 50, 75, 100]} tickFormatter={value => value + "%"}
              tick={{ fill: "#a8b9ce", fontSize: 11 }} />
            {incidentDays.map(day => <ReferenceArea key={day} x1={day} x2={Math.min(day + dayMs, lastPoint + dayMs)}
              fill="#ffcd77" fillOpacity={0.08} stroke="none" />)}
            <Tooltip labelFormatter={value => dayLabel.format(new Date(value))} formatter={value => [percent(value), "Uptime sampel"]}
              contentStyle={{ background: "#172338", borderColor: "#394d64", borderRadius: 8, color: "#eef4fb" }}
              itemStyle={{ color: "#a7efdd" }} />
            <Area dataKey="uptime" type="linear" stroke="#66d8be" strokeWidth={2} fill="url(#da-uptime-fill)"
              connectNulls={false} dot={{ r: 3.5, fill: "#4cddba", stroke: "#141f2e" }} isAnimationActive={false} />
          </AreaChart>
        </ResponsiveContainer>
      </div>}
    {current?.partial && <ContentState compact kind="partial" title="Histori tidak lengkap">Tren memakai sampel yang masih tersedia.</ContentState>}
  </section>;
}

const incidentSeverity = {
  critical: "Kritis", high: "Tinggi", medium: "Sedang", low: "Rendah",
};
const severityLabel = value => incidentSeverity[value] ?? "Belum diketahui";

const httpResponseGroups = [
  ["http_2xx", "HTTP 2xx"],
  ["http_3xx", "HTTP 3xx"],
  ["http_4xx", "HTTP 4xx"],
  ["http_5xx", "HTTP 5xx"],
  ["timeout", "Timeout tanpa status"],
  ["no_response", "Kegagalan tanpa respons lain"],
  ["other_http_status", "Status HTTP lain"],
  ["unknown", "Hasil tidak diketahui"],
];

const httpColors = ["#4cddba", "#78bcff", "#ffcb76", "#ff818d", "#ffad66", "#a9bace", "#b7a4ff", "#839ab1"];

function HttpResponseDistribution({ data }) {
  const distribution = data?.http_response_distribution;
  if (!distribution) return null;
  return <section className="da-incidents" aria-labelledby="domain-http-distribution">
    <header className="da-table-title">
      <h2 id="domain-http-distribution"><Server />Distribusi respons HTTP</h2>
      <span>{numberFormat.format(distribution.sample_count)} sampel pemeriksaan</span>
    </header>
    {distribution.sample_count === 0 ? <ContentState compact kind="empty" title="Tidak ada sampel pemeriksaan pada periode ini." /> : <>
      <div className="da-stack" aria-hidden="true">
        {httpResponseGroups.map(([key], index) => <span key={key}
          style={{ flex: distribution.categories[key].count, background: httpColors[index] }} />)}
      </div>
      <table className="da-table">
        <thead><tr><th scope="col">Hasil pemeriksaan</th><th scope="col">Sampel</th><th scope="col">Persentase</th></tr></thead>
        <tbody>{httpResponseGroups.map(([key, label], index) => {
          const group = distribution.categories[key];
          return <tr key={key}>
            <td data-label="Hasil"><i style={{ background: httpColors[index] }} />{label}</td>
            <td data-label="Sampel">{numberFormat.format(group.count)}</td>
            <td data-label="Persentase">{percent(group.pct)}</td>
          </tr>;
        })}</tbody>
      </table>
      <p className="da-notice">Persentase dihitung dari seluruh sampel yang memenuhi syarat SLA.
        {distribution.timeouts_with_status > 0 && ` ${numberFormat.format(distribution.timeouts_with_status)} timeout dengan status tercatat sudah termasuk dalam kelompok status HTTP.`}
      </p>
    </>}
    {data.quality_reasons?.includes("raw_history_retention_boundary") &&
      <p className="da-notice">Retensi dapat membatasi riwayat mentah yang tersedia pada periode ini.</p>}
  </section>;
}

function MonthlyIncidentRecap({ groups, custom }) {
  if (!groups?.length) return null;
  return <section className="da-incidents" aria-labelledby="monthly-incident-recap">
    <header className="da-table-title"><h2 id="monthly-incident-recap"><Radio />{custom ? "Rekap insiden periode" : "Rekap insiden bulanan"}</h2></header>
    <p className="da-notice">Durasi dihitung per catatan dan dipotong pada batas periode WIB. Catatan yang tumpang tindih dapat mencakup waktu yang sama.</p>
    <ul className="da-recap">
      {groups.map(group => <li key={group.severity ?? "unknown"}>
        <strong data-severity={group.severity}><i />{severityLabel(group.severity)}</strong>
        <b>{group.count} insiden</b><b>{exactSeconds(group.duration_secs)}</b>
        <small>Durasi belum diketahui {group.unknown_duration_count} · Penyebab terverifikasi {group.with_known_cause}</small>
      </li>)}
    </ul>
  </section>;
}

function acknowledgementLabel(incident) {
  if (incident.acknowledgement_status === "acknowledged") return `${time(incident.acknowledged_at)} WIB`;
  if (incident.acknowledgement_status === "unacknowledged") return "Tanpa acknowledge pada periode ini";
  return "Belum diketahui";
}

function IncidentDrawer({ incident, open, onClose, onRestoreFocus, domain }) {
  return <Dialog.Root open={open} onOpenChange={open => { if (!open) onClose(); }}>
    <Dialog.Portal>
      <Dialog.Overlay className="da-scrim" />
      <Dialog.Content className="da-drawer" onCloseAutoFocus={onRestoreFocus}>
        <header className="da-drawer-head">
          <div><Dialog.Title>Detail insiden</Dialog.Title>
            <Dialog.Description>{domain} · Waktu dalam WIB</Dialog.Description></div>
          <Dialog.Close className="da-action"><X size={17} aria-hidden="true" />Tutup</Dialog.Close>
        </header>
        <div className="da-drawer-body">
          {incident && <>
            <StatusBadge tone={incident.resolved ? "ok" : "bad"}>{incident.resolved ? "Pulih" : "Aktif"}</StatusBadge>
            <strong data-severity={incident.severity}> {severityLabel(incident.severity)}</strong>
            <div className="da-drawer-duration"><span>Durasi dalam periode</span><strong>{exactSeconds(incident.monthly_duration_secs)}</strong></div>
            <section className="da-drawer-section"><h3>Kronologi</h3>
              <ol className="da-timeline">
                <li><strong>Gangguan mulai</strong><span>{time(incident.started_at)} WIB</span></li>
                <li><strong>Acknowledge</strong><span>{acknowledgementLabel(incident)}</span></li>
                <li><strong>{incident.resolved ? "Layanan pulih" : "Belum pulih"}</strong><span>{incident.resolved_at ? time(incident.resolved_at) + " WIB" : "Gangguan masih berlangsung"}</span></li>
              </ol>
            </section>
            <section className="da-evidence"><h3>Penyebab terverifikasi</h3><p>{incident.known_cause || "Belum diketahui"}</p></section>
            <section className="da-evidence"><h3>Pemicu teramati</h3><p>{incident.trigger_reason || "Belum tercatat"}</p></section>
          </>}
        </div>
      </Dialog.Content>
    </Dialog.Portal>
  </Dialog.Root>;
}

export function DomainAnalyticsPage({ domain, entry, onBack }) {
  const [month, setMonth] = useState(jakartaMonth);
  const [range, setRange] = useState(null);
  const selection = range ? `${range.startDate}-${range.endDate}` : month;
  const [reload, setReload] = useState(0);
  const [result, setResult] = useState(null);
  const [offset, setOffset] = useState(0);
  const [incident, setIncident] = useState(null);
  const [drawerOpen, setDrawerOpen] = useState(false);
  const [exporting, setExporting] = useState(false);
  const [exportError, setExportError] = useState("");
  async function exportReport() {
    const [year, monthNumber] = month.split("-").map(Number);
    setExporting(true);
    setExportError("");
    try {
      const exportRange = range ? { ...range, asOf: data.period_end } : null;
      const pdf = await api.exportSlaPdf(year, monthNumber, domain, { range: exportRange });
      saveDownload(pdf, domain + "-SLA-" + selection + ".pdf");
    } catch (error) {
      setExportError(error.message);
    } finally {
      setExporting(false);
    }
  }
  const triggerRef = useRef(null);
  function showIncident(item, event) {
    triggerRef.current = event.currentTarget;
    setIncident(item);
    setDrawerOpen(true);
  }
  useEffect(() => {
    const controller = new AbortController();
    const [year, monthNumber] = month.split("-").map(Number);
    api.getSLA(domain, year, monthNumber, { signal: controller.signal, range, heatmap: true }).then(
      data => { if (!controller.signal.aborted) setResult({ selection, reload, data }); },
      error => { if (!controller.signal.aborted) setResult({ selection, reload, error: error.message }); },
    );
    return () => controller.abort();
  }, [domain, month, range, selection, reload]);
  const current = result?.selection === selection && result.reload === reload ? result : null;
  const data = current?.data;
  const incidents = [...(data?.incidents ?? [])].sort((a, b) => Date.parse(b.started_at) - Date.parse(a.started_at));
  const plot = incidents.filter(item => item.monthly_duration_secs != null).slice(0, 6).reverse();
  const maxDuration = Math.max(1, ...plot.map(item => item.monthly_duration_secs ?? 0));
  function selectMonth(value) {
    setMonth(value);
    selectRange(null);
  }
  function selectRange(value) {
    setRange(value);
    setOffset(0);
    setDrawerOpen(false);
  }
  return <div className="da-page">
    <button type="button" className="da-back" onClick={onBack}><ArrowLeft size={16} aria-hidden="true" />Detail Domain</button>
    <header className="da-header">
      <div>
        <h1>Analitik Domain</h1>
        <div className="da-identity">
          <span>{domain}</span>
          {!entry?.stale && typeof entry?.http?.online === "boolean" && <StatusBadge tone={entry.http.online ? "ok" : "bad"}>{entry.http.online ? "Online" : "Offline"}</StatusBadge>}
          {entry?.ssl?.valid === true && <StatusBadge tone="ok" icon={null}><ShieldCheck size={13} aria-hidden="true" />SSL valid</StatusBadge>}
        </div>
        <p className="da-notice" role="status">{data
          ? "Data hingga " + time(data.period_end) + " WIB" + (data.completeness === "partial" ? " · Histori parsial" : "")
          : current?.error ? "Laporan gagal dimuat" : "Memuat SLA dan insiden…"}</p>
      </div>
      <div className="da-toolbar">
        <AnalyticsMonthPicker value={month} onChange={selectMonth} />
        <ReportDateRangePicker placeholder="Rentang WIB" value={range} onChange={selectRange} disabled={exporting} />
        <button type="button" className="da-action da-icon" title="Muat ulang laporan" aria-label="Muat ulang laporan"
          onClick={() => setReload(value => value + 1)} disabled={!current}><RefreshCw size={17} aria-hidden="true" /></button>
        <button type="button" className="da-action da-export" aria-busy={exporting} title="Unduh laporan PDF" aria-label={exporting ? "Menyiapkan PDF" : "Unduh laporan PDF"}
          onClick={exportReport} disabled={!data || exporting}><Download size={17} aria-hidden="true" />{exporting ? "Proses…" : <span><span>Unduh </span>PDF</span>}</button>
      </div>
    </header>
    {exportError && <ContentState compact kind="error" title={exportError} />}
    {current?.error && <ContentState compact kind="error" title={current.error}
      action="Coba lagi" onAction={() => setReload(value => value + 1)} />}
    <div aria-busy={!current}>
        <dl className="da-metrics" aria-label="Metrik SLA dan performa">
          {[
            ["Availability", percent(data?.availability_time_pct), "Waktu tersedia dari waktu yang diketahui"],
            ["Uptime sampel", percent(data?.uptime_pct), "Pemeriksaan berhasil"],
            ["Coverage", percent(data?.coverage_pct), "Cakupan waktu pemantauan"],
            ["Downtime", exactSeconds(data?.downtime_secs), "Total durasi gangguan"],
            ["MTTR", exactSeconds(data?.mttr_secs), "Konfirmasi sampai pulih, dipotong pada batas periode"],
            ["MTTA", exactSeconds(data?.mtta_secs), "Konfirmasi sampai acknowledge pertama dalam periode"],
            ["Tanpa acknowledge", data?.unacknowledged_incident_count ?? "—",
              data ? `${data.unknown_acknowledgement_count ?? 0} catatan dengan status belum diketahui` : ""],
            ["MTBF", exactSeconds(data?.mtbf_secs), "Rata-rata waktu antar gangguan"],
          ].map(([label, value, note]) => <div key={label} className="da-card">
            <dt>{label}</dt>
            <dd>{value}</dd>
            <dd className="da-note">{note}</dd>
            {label === "Coverage" && <div className="da-meter" aria-hidden="true">
              <span style={{ width: Math.min(100, Math.max(0, data?.coverage_pct ?? 0)) + "%" }} />
            </div>}
          </div>)}
        </dl>
        <div className="da-overview">
          <AvailabilityTrend key={selection + ":" + reload} domain={domain} start={data?.period_start} end={data?.period_end} incidents={incidents} reportError={current?.error} />
          <section className="da-plot">
            <h2><Clock3 />Kapan gangguan terjadi?</h2>
            {plot.length ? <><p>{plot.length + " insiden dengan durasi tercatat"} · Durasi per kejadian</p>
              <div className="da-bars">{plot.map(item => <button type="button" key={item.id}
                aria-label={"Buka insiden " + time(item.started_at) + " WIB"}
                className="da-bar" data-severity={item.severity} onClick={event => showIncident(item, event)}>
                <span>{exactSeconds(item.monthly_duration_secs)}</span><span aria-hidden="true" className="da-bar-track">
                  <span style={{ "--da-bar-size": 100 * (item.monthly_duration_secs ?? 0) / maxDuration + "%" }} />
                </span><span>{time(item.started_at)}</span>
              </button>)}</div><p>Pilih batang untuk membuka detail insiden.</p></> : <p className="da-chart-message">{!current ? "Memuat insiden…" : current.error ? "Insiden belum tersedia." : incidents.length ? "Durasi insiden belum diketahui." : "Tidak ada insiden tercatat pada periode ini."}</p>}
          </section>
        </div>
        <DomainHourlyHeatmap heatmap={data?.hourly_heatmap} />
        <div className="da-breakdown">
          <HttpResponseDistribution data={data} />
          <MonthlyIncidentRecap groups={data?.incident_summary_by_severity} custom={Boolean(range)} />
        </div>
        <section className="da-incidents">
          <header className="da-table-title"><h2><List />Rincian gangguan</h2><span>{!current ? "Memuat…" : current.error ? "Data belum tersedia" : incidents.length + " insiden tercatat"}</span></header>
          <table className="da-table">
            <thead><tr>{["Mulai", "Pulih", "Durasi dalam periode", "Status", "Severity", "Acknowledge", "Penyebab terverifikasi", "Rincian"].map(label => <th scope="col" key={label}>{label}</th>)}</tr></thead>
            <tbody>{!incidents.length && <tr><td colSpan={8}>{!current ? "Memuat daftar insiden…" : current.error ? "Daftar insiden gagal dimuat." : "Tidak ada insiden tercatat pada periode ini."}</td></tr>}{incidents.slice(offset, offset + pageSize).map(item => <tr key={item.id}>
              <td data-label="Mulai">{time(item.started_at)}</td><td data-label="Pulih">{time(item.resolved_at)}</td>
              <td data-label="Durasi">{exactSeconds(item.monthly_duration_secs)}</td>
              <td data-label="Status"><StatusBadge tone={item.resolved ? "ok" : "bad"}>{item.resolved ? "Pulih" : "Aktif"}</StatusBadge></td>
              <td data-label="Severity" data-severity={item.severity}>{severityLabel(item.severity)}</td>
              <td data-label="Acknowledge">{acknowledgementLabel(item)}</td>
              <td data-label="Penyebab terverifikasi">{item.known_cause || "Belum diketahui"}</td>
              <td><button type="button" className="da-action" aria-label={"Detail insiden " + time(item.started_at)} onClick={event => showIncident(item, event)}>Detail<ArrowUpRight size={15} aria-hidden="true" /></button></td>
            </tr>)}</tbody>
          </table>
          {incidents.length > pageSize && <TablePager
            label="Halaman insiden"
            previousDisabled={offset === 0}
            onPrevious={() => setOffset(offset - pageSize)}
            nextDisabled={offset + pageSize >= incidents.length}
            onNext={() => setOffset(offset + pageSize)}
          >
            Halaman {offset / pageSize + 1} dari {Math.ceil(incidents.length / pageSize)}
          </TablePager>}
        </section>
    </div>
    <IncidentDrawer incident={incident} open={drawerOpen} domain={domain} onClose={() => setDrawerOpen(false)}
      onRestoreFocus={event => {
        if (triggerRef.current?.isConnected) {
          event.preventDefault();
          triggerRef.current.focus();
        }
      }} />
  </div>;
}
