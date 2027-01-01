import { latencyFormat } from "../lib/latency-format";
import { PageScope } from "../components/PageScope";
import { CalendarDays as HeaderIcon } from "lucide-react";
import { areaStyle, chartGrid, chartGuide, seriesStyle } from "../components/chart-style";
import { HealthBadge, StatusBadge } from "@/components/StatusBadge";
import { ContentState } from "@/components/ContentState";
import { useEffect, useRef, useState } from "react";
import { jakartaMonth, wibTimestamp } from "../lib/period";
import { api } from "../lib/api";
import { MIN_STABILITY_COVERAGE, MIN_STABILITY_LATENCY_SAMPLES, rankSlaStability } from "../lib/sla-stability";
import { useRole } from "../context/AuthContext";
import { Activity, AlertCircle, ArrowDownUp, ChevronLeft, ChevronRight, Clock3, Globe, TriangleAlert } from "lucide-react";
import { Area, Bar, CartesianGrid, ComposedChart, Legend, Line, ResponsiveContainer, Tooltip, XAxis, YAxis } from "recharts";
import { AnalyticsMonthPicker, AnalyticsSelect } from "../components/AnalyticsFilters";
import SlaCalendar from "../components/SlaCalendar";
import { DomainSlaComparison } from "../components/DomainSlaComparison";
import "../analytics.css";
import "./noc-dashboard.css";
import "./noc-sla.css";
import { latencyBuckets } from "../lib/sla-chart";

import { domainHealthScore, healthIndicators, HEALTH_MIN_COVERAGE, HEALTH_MIN_LATENCY_SAMPLES, HEALTH_P95_REFERENCE_MS } from "../lib/domain-health-score";

const number = (value, suffix = "") => value == null ? "Tidak ada data" : `${suffix === " ms" ? latencyFormat.format(value) : Number(value).toLocaleString("id-ID", { maximumFractionDigits: 4 })}${suffix}`;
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
      <div><strong>{number(value, "%")}</strong>{partial && <StatusBadge compact tone="warn">Parsial</StatusBadge>}</div>
      <span className="sla-meter-track" aria-hidden="true">
        <span style={{ width: `${Math.max(0, Math.min(100, value))}%` }} />
      </span>
    </div>
  );
}

const toleranceLabels = {
  exceeded: "Melebihi target",
  at_limit: "Toleransi habis",
  within: "Dalam batas",
  uncertain: "Belum pasti",
  unavailable: "Belum dapat dihitung",
};
const toleranceReasons = {
  missing_sla_target: "Sebagian waktu yang memenuhi syarat belum memiliki target.",
  lifecycle_history_incomplete: "Riwayat status domain belum lengkap.",
  no_eligible_time: "Tidak ada waktu yang memenuhi syarat SLA.",
  conflicting_observation_timestamps: "Ada observasi dengan waktu sama dan hasil berbeda.",
  incomplete_observations: "Sebagian waktu belum teramati.",
};

function DowntimeTolerance({ value, detail = false }) {
  if (!value) return <span className="sla-muted">Belum dapat dihitung</span>;
  const partial = value.reason === "incomplete_observations";
  return <div className="sla-tolerance">
    <StatusBadge tone={value.status === "exceeded" ? "bad" :
      ["at_limit", "uncertain"].includes(value.status) ? "warn" : value.status === "within" ? "ok" : "idle"}>
      {toleranceLabels[value.status]}
    </StatusBadge>
    {detail && value.allowed_secs != null && <span>Toleransi {number(value.allowed_secs, " s")}</span>}
    {value.remaining_secs != null && value.status !== "exceeded" && <span>
      {partial ? "Sisa maksimum" : "Sisa"} {number(value.remaining_secs, " s")}
    </span>}
    {value.status === "exceeded" && <span>
      {partial ? "Kelebihan minimum" : "Kelebihan"} {number(value.excess_secs, " s")}
    </span>}
    {detail && toleranceReasons[value.reason] && <small className="sla-muted">{toleranceReasons[value.reason]}</small>}
  </div>;
}

const slaSortOptions = [
  { value: "domain", label: "Nama domain" },
  { value: "stability", label: "Stabilitas" },
];

const stabilityExclusions = {
  coverage: "Cakupan belum memadai",
  history: "Riwayat belum lengkap",
  latency: "Sampel P95 belum cukup",
  duration: "Durasi belum diketahui",
};

const healthScoreReasons = {
  history: "Riwayat belum lengkap",
  coverage: "Cakupan belum memadai",
  availability: "Availability belum tersedia",
  latency: "Sampel latensi belum memadai",
};

function CurrentHealth({ observation }) {
  return <span className="sla-status-group">{healthIndicators(observation).map(status =>
    <HealthBadge key={status} health={status} />,
  )}</span>;
}

function Summary({ items }) {
  return <dl className="sla-overview">{items.map(([Icon, label, value, detail, tone]) =>
    <div key={label} data-tone={tone}>
      <dt><Icon size={17} aria-hidden="true" />{label}</dt>
      <dd>{value}</dd>
      <dd>{detail}</dd>
    </div>
  )}</dl>;
}

function Sections({ label, items, current, onChange }) {
  return <nav className="sla-sections" data-noc-tabs="" aria-label={label}>
    {items.map(([key, text]) => <button key={key} type="button" aria-pressed={key === current}
      onClick={() => onChange(key)}>{text}</button>)}
  </nav>;
}

function ServiceHealth({ row, observation, period }) {
  const { score, reason } = domainHealthScore(row);
  return <>
    <Summary items={[
      [Activity, "Kesehatan", score == null ? "—" : number(score), score == null ? healthScoreReasons[reason] : "Skor dari 100", "mint"],
      [Globe, "Status terkini", <CurrentHealth observation={observation} />, "Pemeriksaan terakhir", "mint"],
      [Clock3, "Downtime", number(row.downtime_secs, " s"), "Dalam periode laporan", row.downtime_secs > 0 ? "rose" : "mint"],
    ]} />
    <div className="sla-pair">
      <section className="sla-panel">
        <h2>Ketersediaan</h2>
        <dl className="sla-values">
          <div><dt>Availability</dt><dd>{number(row.availability_time_pct, "%")}</dd></div>
          <div><dt>Cakupan</dt><dd>{number(row.coverage_pct, "%")}</dd></div>
          <div><dt>Uptime sampel</dt><dd>{number(row.uptime_pct, "%")}</dd></div>
          <div><dt>Target SLA</dt><dd>{targetLabel(row)}</dd></div>
          <div><dt>Toleransi</dt><dd><DowntimeTolerance value={row.downtime_tolerance} /></dd></div>
        </dl>
      </section>
      <section className="sla-panel">
        <h2>Respons insiden</h2>
        <dl className="sla-values">
          <div><dt>Insiden baru</dt><dd>{number(row.started_incident_count)}</dd></div>
          <div><dt>MTTR</dt><dd>{number(row.mttr_secs, " s")}</dd></div>
          <div><dt>MTTA</dt><dd>{number(row.mtta_secs, " s")}</dd></div>
          <div><dt>Belum diakui</dt><dd><Unacknowledged row={row} /></dd></div>
          <div><dt>MTBF</dt><dd>{number(row.mtbf_secs, " s")}</dd></div>
        </dl>
      </section>
    </div>
    <DomainHealthScore row={row} period={period} />
  </>;
}

function DomainHealthScore({ row, period }) {
  const { score, components, reason } = domainHealthScore(row);
  return <section className="sla-panel" aria-labelledby="sla-health-title">
    <div className="sla-panel-heading">
      <h2 id="sla-health-title">Komponen skor kesehatan</h2>
    </div>
    <p>Bulan {period} WIB · <strong>{score == null ? healthScoreReasons[reason] : number(score, " / 100")}</strong></p>
    <div className="sla-table-scroll" role="region" aria-label="Kontribusi skor kesehatan" tabIndex={0}>
      <table className="w-full text-sm table-metrics">
        <thead><tr>{["Komponen", "Bobot", "Nilai komponen", "Kontribusi"].map(label =>
          <th scope="col" className={cell} key={label}>{label}</th>,
        )}</tr></thead>
        <tbody>{components.map(component => <tr key={component.id}>
          <th scope="row" className={cell}>{component.label}</th>
          <td className={cell}>{number(component.weight, "%")}<span className="sla-meter-track"><span style={{width: component.weight + "%"}} /></span></td>
          <td className={cell}>{number(component.score, " / 100")}</td>
          <td className={cell}>{number(component.contribution, " poin")}</td>
        </tr>)}</tbody>
      </table>
    </div>
    <p className="sla-muted">Skor menjumlahkan kontribusi berbobot. Komponen P95 bernilai 100 hingga {HEALTH_P95_REFERENCE_MS} ms,
      lalu turun sebanding dengan {HEALTH_P95_REFERENCE_MS} dibagi P95.
      Skor memerlukan riwayat lengkap, cakupan minimal {HEALTH_MIN_COVERAGE}%, dan {HEALTH_MIN_LATENCY_SAMPLES} sampel latensi.</p>
  </section>;
}

function Unacknowledged({ row }) {
  return <>{number(row.unacknowledged_incident_count)}
    {row.unknown_acknowledgement_count > 0 && <small className="sla-quality-note">{row.unknown_acknowledgement_count} tidak diketahui</small>}
  </>;
}

const targetLabel = row => row.sla_target_periods?.length > 1 ? "Bervariasi" : slaTargetLabel(row.sla_target_pct);
const metricGroups = [
  ["monthly", "SLA bulanan"], ["recovery", "Pemulihan"], ["latency", "Latensi"],
];
const domainSections = [
  ["health", "Kesehatan"], ["target", "Target SLA"], ["coverage", "Cakupan"],
  ["series", "Time-series"], ["network", "Jaringan"], ["period", "Periode"],
];

function monthlyCells(row, group, rank, reason) {
  if (group === "stability") return {
    Peringkat: rank ?? <span className="sla-muted">{stabilityExclusions[reason]}</span>,
    "Insiden baru": number(row.started_incident_count),
    Downtime: number(row.downtime_secs, " s"),
    P95: number(row.p95_latency_ms, " ms"),
    MTTR: number(row.mttr_secs, " s"),
  };
  if (group === "recovery") return {
    Downtime: <span className={row.downtime_secs > 0 ? "sla-downtime" : undefined}>{number(row.downtime_secs, " s")}</span>,
    MTTR: number(row.mttr_secs, " s"),
    MTTA: number(row.mtta_secs, " s"),
    "Belum diakui": <Unacknowledged row={row} />,
    MTBF: number(row.mtbf_secs, " s"),
  };
  if (group === "latency") return {
    P50: number(row.p50_latency_ms, " ms"),
    P95: number(row.p95_latency_ms, " ms"),
    P99: number(row.p99_latency_ms, " ms"),
    Sampel: number(row.latency_sample_count),
    Riwayat: row.completeness === "partial" ? "Parsial" : "Lengkap",
  };
  return {
    "Skor / 100": <strong className="sla-score">{number(domainHealthScore(row).score)}</strong>,
    "Target SLA": targetLabel(row),
    Availability: <MetricBar value={row.availability_time_pct} />,
    Coverage: <>
      <MetricBar coverage value={row.coverage_pct} partial={row.completeness === "partial"} />
      <span className={row.coverage_pct == null ? "sla-quality-note" : "sr-only"}>
        {row.completeness === "partial" ? "Riwayat parsial" : "Riwayat lengkap"}
      </span>
      {row.unknown_secs > 0 && <span className="sla-quality-note">Tanpa data {number(row.unknown_secs, " s")}</span>}
      {row.incident_metrics_complete === false && <span className="sla-quality-note">Insiden perlu rekonsiliasi</span>}
      {row.sample_identity_complete === false && <span className="sla-quality-note">Timestamp sampel ganda</span>}
    </>,
    "Uptime sampel": number(row.uptime_pct, "%"),
  };
}

function MonthlySla({ records, domain, onDomainChange, sort, onSortChange, observations, picker }) {
  const [metric, setMetric] = useState("monthly");
  const byStability = sort === "stability";
  const group = byStability && metric === "monthly" ? "stability" : metric;
  const rows = byStability ? rankSlaStability(records) : records.map(row => ({ row }));
  const headings = rows.length ? Object.keys(monthlyCells(rows[0].row, group, rows[0].rank, rows[0].reason)) : [];
  return (
    <section className="sla-inventory" aria-labelledby="sla-monthly-title">
      <Summary items={[
        [Globe, "Domain", number(records.length), "Dalam laporan"],
        [TriangleAlert, "Downtime", number(records.filter(row => row.downtime_secs > 0).length), "Domain terdampak", "rose"],
        [Clock3, "Riwayat parsial", number(records.filter(row => row.completeness === "partial").length), "Periksa cakupan sebelum membandingkan", "amber"],
      ]} />
      <Sections label="Metrik laporan" current={metric} items={metricGroups} onChange={setMetric} />
      <div className="sla-panel-heading">
        <h2 id="sla-monthly-title">SLA bulanan per domain</h2>
        {picker}
        <AnalyticsSelect label="Urutan domain SLA" value={sort} onChange={value => {
          onSortChange(value);
          if (value === "stability") setMetric("monthly");
        }} options={slaSortOptions} />
      </div>
      {byStability && <p className="sla-muted">
        Urutan dari terkecil berdasarkan downtime, jumlah insiden baru, P95, lalu MTTR.
        Peringkat mensyaratkan cakupan minimal {MIN_STABILITY_COVERAGE}%, riwayat lengkap, dan minimal {MIN_STABILITY_LATENCY_SAMPLES} sampel latency.
        Domain tanpa insiden tidak memerlukan MTTR.
      </p>}
      {records.length === 0 ? <ContentState compact kind="empty" title="Belum ada domain terkelola." /> : (
        <div className="sla-table-scroll" role="region" aria-label="Tabel perbandingan SLA" tabIndex={0}>
          <table className="sla-monthly-table">
            <thead><tr>{["Domain", "Status terkini", ...headings, "Detail"].map(label =>
              <th scope="col" key={label}>{label === "Detail" ? <span className="sr-only">{label}</span> : label}</th>
            )}</tr></thead>
            <tbody>{rows.map(({ row, rank, reason }) => (
              <tr key={row.domain} data-state={row.downtime_tolerance?.status} className={row.domain === domain ? "is-selected" : undefined}>
                <th scope="row">
                  <button type="button" aria-pressed={row.domain === domain} onClick={() => onDomainChange(row.domain)}>
                    {row.domain}
                  </button>
                  <DowntimeTolerance value={row.downtime_tolerance} />
                </th>
                <td><CurrentHealth observation={observations.get(row.domain)} /></td>
                {Object.entries(monthlyCells(row, group, rank, reason)).map(([label, value]) =>
                  <td key={label} data-label={label}>{value}</td>
                )}
                <td><button type="button" aria-label={`Detail SLA ${row.domain}`} onClick={() => onDomainChange(row.domain)}>
                  <ChevronRight size={17} />
                </button></td>
              </tr>
            ))}</tbody>
          </table>
        </div>
      )}
      <p className="sla-muted">Pilih domain untuk melihat target, toleransi downtime, dan time-series 24 jam. Status terkini dapat berbeda dari laporan bulanan.</p>
    </section>
  );
}

const slaTargetLabel = value => value == null ? "Belum ditetapkan" : number(value, "%");
const targetTime = new Intl.DateTimeFormat("id-ID", {
  dateStyle: "medium", timeStyle: "medium", timeZone: "Asia/Jakarta",
});
const fmtTargetTime = value => targetTime.format(new Date(value));

function SlaTargetEditor({ domain, onSaved }) {
  const [current, setCurrent] = useState(undefined);
  const [target, setTarget] = useState("");
  const [attempt, setAttempt] = useState(0);
  const [error, setError] = useState(null);
  const [saved, setSaved] = useState(false);
  const [saving, setSaving] = useState(false);
  const inFlight = useRef(false);
  useEffect(() => {
    const controller = new AbortController();
    api.getSlaTarget(domain, { signal: controller.signal }).then(response => {
      if (controller.signal.aborted) return;
      setCurrent(response.current);
      setTarget(response.current?.target_pct ?? "");
    }).catch(failure => {
      if (!controller.signal.aborted) setError(failure.message);
    });
    return () => controller.abort();
  }, [attempt, domain]);

  async function save(event) {
    event.preventDefault();
    if (inFlight.current || current === undefined) return;
    inFlight.current = true;
    setSaving(true);
    setSaved(false);
    setError(null);
    try {
      const response = await api.updateSlaTarget(domain, {
        target_pct: Number(target), expected_revision: current?.revision ?? null,
      });
      setCurrent(response.current);
      setTarget(response.current.target_pct);
      setSaved(true);
      onSaved();
    } catch (failure) {
      setError(failure.message);
      if (failure.code === "SLA_TARGET_CHANGED") {
        setCurrent(undefined);
      }
    } finally {
      inFlight.current = false;
      setSaving(false);
    }
  }

  return (
    <form className="sla-target-form" onSubmit={save}>
      {current !== undefined && <>
        <p>Target saat ini <strong>{slaTargetLabel(current?.target_pct)}</strong>
          {current && <> · Berlaku sejak {fmtTargetTime(current.effective_from)} WIB</>}</p>
        <label>Target baru (%)
          <input className="sla-target-input" type="number" min="0.0001" max="100" step="0.0001"
            value={target} required disabled={saving} onChange={event => setTarget(event.target.value)} />
        </label>
        <button type="submit" data-action="primary" aria-busy={saving} className="nw-btn-secondary" disabled={saving || Number(target) === current?.target_pct}>
          {saving ? "Menyimpan…" : "Simpan target"}
        </button>
        <small className="sla-muted">Target baru berlaku sejak disimpan.</small>
      </>}
      {current === undefined && !error && <ContentState compact kind="loading" title="Memuat target saat ini…" />}
      {error && <p role="alert">{error} {current === undefined && <button type="button" className="underline" onClick={() => {
        setError(null);
        setAttempt(value => value + 1);
      }}>Muat ulang target</button>}</p>}
      {saved && <p role="status">Target SLA tersimpan.</p>}
    </form>
  );
}

function ErrorBudgetProjection({ projection }) {
  if (!projection || projection.status === "period_closed") return null;
  const { status, projected_exhaustion_at: exhaustion } = projection;
  const warning = ["at_risk", "exceeded", "at_limit"].includes(status);
  return <div role={warning ? "status" : undefined}>
    {status === "at_risk" && <p><strong className="sla-tag is-warning">Risiko pelampauan SLA</strong>{" "}
      Dengan laju saat ini, error budget diperkirakan habis pada{" "}
      <time dateTime={exhaustion}>{fmtTargetTime(exhaustion)} WIB</time>.</p>}
    {status === "exceeded" && <p><strong className="sla-tag is-danger">Downtime teramati sudah melampaui proyeksi budget akhir bulan</strong></p>}
    {status === "at_limit" && <p><strong className="sla-tag is-warning">Budget akhir bulan berada di batas</strong>{" "}Tambahan downtime akan melampauinya.</p>}
    {status === "within_period" && <p>Error budget diperkirakan cukup hingga akhir bulan.</p>}
    {status === "unavailable"
      ? <p className="sla-muted">{projection.reason === "insufficient_observations"
        ? "Proyeksi membutuhkan observasi lengkap selama minimal satu jam dan dua pemeriksaan."
        : "Proyeksi membutuhkan SLA aktif dan data pemakaian yang dapat dihitung."}</p>
      : <p className="sla-muted">Estimasi berlaku hingga {fmtTargetTime(projection.period_end)} WIB.
        Proyeksi mengasumsikan domain tetap aktif dengan laju downtime dan target SLA saat ini. Kalender SLA dan pengecualian maintenance tetap berlaku.</p>}
  </div>;
}

function ErrorBudget({ budget, projection }) {
  if (!budget) return null;
  const partial = budget.partial_observations;
  return <section className="sla-target-periods" aria-labelledby="sla-error-budget-title">
    <h3 id="sla-error-budget-title">Error budget periode SLA</h3>
    {budget.used_pct != null && <span className="sla-meter-track sla-budget-bar">
      <span style={{width: Math.min(100, Math.max(0, budget.used_pct)) + "%"}} />
    </span>}
    <dl className="sla-latency-metrics">
      <div><dt>{partial ? "Terpakai minimum" : "Terpakai"}</dt><dd>{number(budget.used_secs, " s")}
        {budget.used_pct != null && <> · {number(budget.used_pct, "%")}</>}</dd></div>
      <div><dt>{partial ? "Sisa maksimum" : "Sisa"}</dt><dd>{number(budget.remaining_secs, " s")}</dd></div>
      <div><dt>{partial ? "Burn rate minimum" : "Burn rate"}</dt><dd>{number(budget.burn_rate, "×")}</dd></div>
      <div><dt>{partial ? "Laju downtime minimum" : "Laju downtime"}</dt><dd>{number(budget.used_secs_per_eligible_hour, " s/jam")}</dd></div>
    </dl>
    <p className="sla-muted">Burn rate membagi downtime teramati dengan toleransi yang berlaku hingga akhir periode laporan.
      Laju downtime memakai jam yang memenuhi syarat SLA sebagai penyebut.</p>
    {budget.allowed_secs === 0 && <p className="sla-muted">Target memberi toleransi nol sehingga burn rate tidak tersedia.</p>}
    {partial && <p className="sla-muted">Sebagian waktu belum teramati. Pemakaian dan laju adalah batas minimum, sedangkan sisa adalah batas maksimum.</p>}
    <ErrorBudgetProjection projection={projection} />
  </section>;
}

function SlaTargetPeriods({ domain, period, row, isAdmin, onSaved }) {
  return (
    <section className="sla-panel" aria-labelledby="sla-target-title">
      <h2 id="sla-target-title">Target SLA · {domain}</h2>
      {row && <dl className="sla-target-periods">
        <dt>Periode laporan {period} WIB</dt>
        {row.sla_target_periods?.map(item => <dd key={item.period_start}>
          <strong>{slaTargetLabel(item.target_pct)}</strong>
          <span>{fmtTargetTime(item.period_start)} – {fmtTargetTime(item.period_end)} WIB</span>
        </dd>)}
      </dl>}
      {row && <DowntimeTolerance value={row.downtime_tolerance} detail />}
      {row && <ErrorBudget budget={row.error_budget} projection={row.error_budget_projection} />}
      {isAdmin && <details key={domain}><summary>Edit target</summary>
        <SlaTargetEditor domain={domain} onSaved={onSaved} />
      </details>}
      <SlaCalendar domain={domain} row={row} isAdmin={isAdmin} onSaved={onSaved} formatTime={fmtTargetTime} />
    </section>
  );
}

function ObservationCoverage({ row, period }) {
  const gaps = row.no_data_periods ?? [];
  const maintenance = row.sla_maintenance_policy;
  return <section className="sla-panel" aria-labelledby="sla-coverage-title">
    <h2 id="sla-coverage-title">Cakupan observasi · {row.domain}</h2>
    <p className="sla-muted">Periode laporan {period} WIB</p>
    <dl className="sla-latency-metrics">
      <div><dt>Tercakup</dt><dd>{number(row.coverage_pct, "%")}</dd></div>
      <div><dt>Waktu sehat</dt><dd>{number(row.known_up_secs, " s")}</dd></div>
      <div><dt>Waktu down</dt><dd>{number(row.known_down_secs, " s")}</dd></div>
      <div><dt>Waktu tanpa data</dt><dd>{number(row.unknown_secs, " s")}</dd></div>
    </dl>
    {row.quality_reasons?.includes("lifecycle_history_incomplete") &&
      <p className="sla-muted">Cakupan memakai rentang dengan riwayat status domain yang tersedia.</p>}
    {gaps.length > 0 && <details>
      <summary>Rentang tanpa data ({number(row.no_data_period_count)})</summary>
      {row.no_data_periods_truncated && <p className="sla-muted">Menampilkan {gaps.length} rentang pertama.</p>}
      <div className="sla-table-scroll" role="region" aria-label="Rentang tanpa data" tabIndex={0}>
        <table className="w-full text-sm">
          <thead><tr>{["Awal (WIB)", "Akhir (WIB)", "Durasi"].map(label =>
            <th scope="col" className={cell} key={label}>{label}</th>,
          )}</tr></thead>
          <tbody>{gaps.map(gap => <tr key={gap.period_start}>
            <td className={cell}><time dateTime={gap.period_start}>{fmtTargetTime(gap.period_start)}</time></td>
            <td className={cell}><time dateTime={gap.period_end}>{fmtTargetTime(gap.period_end)}</time></td>
            <td className={cell}>{number(gap.duration_secs, " s")}</td>
          </tr>)}</tbody>
        </table>
      </div>
    </details>}
    {maintenance?.source_count > 0 && <details>
      <summary>Jejak kebijakan maintenance · {number(row.maintenance_excluded_secs, " s")} dikecualikan</summary>
      <p className="sla-muted">{number(maintenance.excluded_source_count)} kejadian maintenance ditandai untuk SLA.
        Interval bertumpang tindih dihitung sekali.</p>
      {maintenance.sources_truncated && <p className="sla-muted">Menampilkan {maintenance.sources.length} kejadian pertama.</p>}
      <div className="sla-table-scroll" role="region" aria-label="Jejak maintenance SLA" tabIndex={0}>
        <table className="w-full text-sm">
          <thead><tr>{["Kejadian", "Awal dalam periode (WIB)", "Akhir dalam periode (WIB)", "Kebijakan SLA", "Dibuat oleh"].map(label =>
            <th scope="col" className={cell} key={label}>{label}</th>,
          )}</tr></thead>
          <tbody>{maintenance.sources.map(source => <tr key={source.window_id}>
            <th scope="row" className={cell}>#{source.window_id}</th>
            <td className={cell}>{fmtTargetTime(source.period_start)}</td>
            <td className={cell}>{fmtTargetTime(source.period_end)}</td>
            <td className={cell}>{source.exclude_sla ? "Dikecualikan" : "Tetap dihitung"}</td>
            <td className={cell}>{source.created_by}</td>
          </tr>)}</tbody>
        </table>
      </div>
    </details>}
  </section>;
}

function previousMonth(period) {
  const [year, month] = period.split("-").map(Number);
  if (month > 1) return `${year}-${String(month - 1).padStart(2, "0")}`;
  return year > 1970 ? `${year - 1}-12` : period;
}

function SlaComparison({ domain, period, reload }) {
  const [open, setOpen] = useState(false);
  const [equalDuration, setEqualDuration] = useState(false);
  const [chosenBaseline, setBaseline] = useState(null);
  const [attempt, setAttempt] = useState(0);
  const [result, setResult] = useState(null);
  const baseline = chosenBaseline ?? previousMonth(period);
  useEffect(() => {
    if (!open || baseline === period) return;
    const controller = new AbortController();
    api.compareSla(domain, baseline, period, { signal: controller.signal, equalDuration }).then(data => {
      if (!controller.signal.aborted) setResult({ domain, baseline, period, reload, attempt, equalDuration, data });
    }).catch(error => {
      if (!controller.signal.aborted) setResult({ domain, baseline, period, reload, attempt, equalDuration, error: error.message });
    });
    return () => controller.abort();
  }, [domain, baseline, period, reload, attempt, equalDuration, open]);

  const active = result?.domain === domain && result.baseline === baseline && result.period === period
    && result.equalDuration === equalDuration && result.reload === reload && result.attempt === attempt ? result : null;
  const data = active?.data;
  const windows = data ? [data.baseline, data.period] : [];
  const metrics = [
    ["Availability", "availability_time_pct", "%", data?.delta.availability_pp],
    ["Cakupan observasi", "coverage_pct", "%", data?.delta.coverage_pp],
    ["Waktu teramati", "observed_secs", " s"],
    ["Waktu memenuhi syarat", "eligible_secs", " s"],
    ["Waktu tanpa data", "unknown_secs", " s"],
    ["Downtime teramati", "known_down_secs", " s"],
    ["Maintenance dikecualikan", "maintenance_excluded_secs", " s"],
    ["Di luar jam operasional", "calendar_excluded_secs", " s"],
    ...(equalDuration ? [
      ["P50 latency", "p50_latency_ms", " ms"],
      ["P95 latency", "p95_latency_ms", " ms"],
      ["P99 latency", "p99_latency_ms", " ms"],
      ["Sampel latency", "latency_sample_count", ""],
      ["Insiden baru", "started_incident_count", ""],
      ["MTTR", "mttr_secs", " s"],
    ] : []),
  ];
  const signed = (value, unit = "") => value == null ? "—" : `${value > 0 ? "+" : ""}${number(value, unit)}`;
  return <details className="sla-panel" onToggle={event => setOpen(event.currentTarget.open)}>
    <summary>Bandingkan periode SLA · {domain}</summary>
    <AnalyticsMonthPicker label="Bulan pembanding · WIB" value={baseline} onChange={setBaseline} />
    <label className="sla-muted">
      <input type="checkbox" checked={equalDuration} onChange={event => setEqualDuration(event.target.checked)} />
      {" "}Samakan durasi dari awal masing-masing bulan
    </label>
    {baseline === period ? <p className="sla-muted">Pilih bulan pembanding yang berbeda.</p>
      : active?.error ? <ContentState compact kind="error" title={active.error} action="Coba lagi" onAction={() => setAttempt(value => value + 1)} />
      : !data ? <ContentState compact kind="loading" title="Memuat perbandingan SLA…" />
      : <>
        {equalDuration && <p className="sla-muted">Durasi setiap periode {number(data.duration_secs / 3600, " jam")}.</p>}
        <div className="sla-table-scroll" role="region" aria-label="Perbandingan SLA antarperiode" tabIndex={0}>
          <table className="w-full text-sm table-metrics">
            <thead><tr>
              <th scope="col" className={cell}>Metrik</th>
              <th scope="col" className={cell}>Pembanding {baseline}</th>
              <th scope="col" className={cell}>Laporan {period}</th>
              <th scope="col" className={cell}>{equalDuration ? "Perubahan absolut" : "Selisih (poin persentase)"}</th>
              {equalDuration && <th scope="col" className={cell}>Perubahan relatif (%)</th>}
            </tr></thead>
            <tbody>
              <tr><th scope="row" className={cell}>Rentang WIB</th>{windows.map(window =>
                <td className={cell} key={window.period_start}>{fmtTargetTime(window.period_start)} – {fmtTargetTime(window.period_end)}</td>
              )}<td />{equalDuration && <td />}</tr>
              {metrics.map(([label, key, unit, delta]) => <tr key={key}>
                <th scope="row" className={cell}>{label}</th>
                {windows.map(window => <td className={cell} key={window.period_start}>{number(window[key], unit)}</td>)}
                <td className={cell}>{equalDuration
                  ? signed(data.changes[key]?.absolute, unit === "%" ? " pp" : unit)
                  : signed(delta)}</td>
                {equalDuration && <td className={cell}>{signed(data.changes[key]?.relative_pct, "%")}</td>}
              </tr>)}
              <tr><th scope="row" className={cell}>Target SLA</th>{windows.map(window =>
                <td className={cell} key={window.period_start}><ul>{window.sla_target_periods.map(target =>
                  <li key={target.period_start}>{slaTargetLabel(target.target_pct)}
                    {window.sla_target_periods.length > 1 && <> · {fmtTargetTime(target.period_start)} – {fmtTargetTime(target.period_end)} WIB</>}
                  </li>
                )}</ul></td>
              )}<td />{equalDuration && <td />}</tr>
              <tr><th scope="row" className={cell}>Kelengkapan riwayat</th>{windows.map(window =>
                <td className={cell} key={window.period_start}>{window.completeness === "partial" ? "Parsial" : "Lengkap"}</td>
              )}<td />{equalDuration && <td />}</tr>
            </tbody>
          </table>
        </div>
        <ul className="sla-muted">
          <li>Cakupan membagi waktu dengan status diketahui dengan waktu yang memenuhi syarat SLA.</li>
          <li>Availability membagi waktu sehat dengan waktu yang statusnya diketahui.</li>
          <li>Jeda dan maintenance yang ditandai untuk SLA dikeluarkan. Status observasi berlaku paling lama dua interval pemeriksaan.</li>
          {equalDuration && <li>Perubahan relatif membagi selisih dengan nilai pembanding. Hasil kosong jika nilai pembanding nol atau data tidak tersedia.</li>}
          <li>Batas akhir rentang tidak termasuk. Bulan berjalan dihitung sampai waktu laporan.</li>
        </ul>
      </>}
  </details>;
}

const baselineHour = new Intl.DateTimeFormat("id-ID", {
  weekday: "long", hour: "2-digit", minute: "2-digit", timeZone: "Asia/Jakarta",
});
const baselineMessages = {
  inactive: "Domain tidak aktif pada waktu acuan.",
  lifecycle_unknown: "Riwayat status domain pada waktu acuan belum tersedia.",
  insufficient: "Sampel dari hari dan jam yang sebanding belum cukup.",
};

function HistoricalLatencyBaseline({ domain }) {
  const [open, setOpen] = useState(false);
  const [input, setInput] = useState("");
  const [request, setRequest] = useState({ at: undefined });
  const [result, setResult] = useState(null);

  useEffect(() => {
    if (!open) return;
    const controller = new AbortController();
    api.getHistoricalLatencyBaseline(domain, request.at, { signal: controller.signal }).then(data => {
      if (!controller.signal.aborted) setResult({ domain, request, data });
    }).catch(error => {
      if (!controller.signal.aborted) setResult({ domain, request, error: error.message });
    });
    return () => controller.abort();
  }, [open, domain, request]);

  const current = result?.domain === domain && result.request === request ? result : null;
  const data = current?.data;
  return <details className="sla-panel" onToggle={event => setOpen(event.currentTarget.open)}>
    <summary>Baseline historis latency · {domain}</summary>
    <form className="sla-target-form" onSubmit={event => {
      event.preventDefault();
      setRequest({ at: wibTimestamp(input) });
    }}>
      <label>Waktu acuan (WIB)
        <input type="datetime-local" value={input} onChange={event => setInput(event.target.value)} />
      </label>
      <small className="sla-muted">Kosongkan untuk memakai waktu saat ini.</small>
      <button type="submit" className="nw-btn-secondary">Tampilkan baseline</button>
    </form>
    {open && (current?.error ? <ContentState compact kind="error" title={current.error} />
      : !data ? <ContentState compact kind="loading" title="Memuat baseline historis…" />
      : <>
        <p>{baselineHour.format(new Date(data.hour_start))} WIB · Acuan {fmtTargetTime(data.reference_at)} WIB</p>
        <dl className="sla-latency-metrics">
          <div><dt>Median latency historis</dt><dd>{number(data.median_ms, " ms")}</dd></div>
          <div><dt>Sampel dan hari sebanding</dt><dd>{data.sample_count} sampel · {data.comparable_days} hari</dd></div>
        </dl>
        {baselineMessages[data.status] && <p className="sla-muted">{baselineMessages[data.status]}</p>}
        <p className="sla-muted">Hari dan jam yang sama dalam {data.lookback_weeks} minggu sebelumnya.
          Diperlukan {data.minimum_samples} sampel online dari sedikitnya {data.minimum_comparable_days} hari dalam generasi pemantauan yang sama.</p>
      </>)}
  </details>;
}

const hourWib = new Intl.DateTimeFormat("id-ID", {
  hour: "2-digit", minute: "2-digit", hourCycle: "h23", timeZone: "Asia/Jakarta",
});

function LatencyBuckets({ aggregate }) {
  const points = latencyBuckets(aggregate.buckets);
  if (!points.some(p => p.avg_ms != null)) return <ContentState compact kind="empty" title="Tidak ada sampel latensi untuk sumber ini." />;
  const ticks = points.map(point => point.at);
  return <div className="sla-plot" aria-label="Latensi per jam dalam milidetik">
    <ResponsiveContainer width="100%" height="100%">
      <ComposedChart data={points} margin={{ top: 18, right: 22, bottom: 4 }}>
        <CartesianGrid {...chartGrid} syncWithTicks />
        <XAxis type="number" dataKey="at" domain={points.length === 1 ? [ticks[0] - 1800000, ticks[0] + 1800000] : ["dataMin", "dataMax"]}
          ticks={ticks} interval="preserveStartEnd" tickFormatter={hourWib.format}
          tickLine={false} axisLine={false} stroke="var(--nw-text-secondary)" minTickGap={24} />
        <YAxis width={60} unit=" ms" tickLine={false} axisLine={false} stroke="var(--nw-text-secondary)" />
        <Tooltip cursor={chartGuide} labelFormatter={at => wibDateTime.format(at) + " WIB"}
          formatter={ms => [number(ms, " ms"), "Rata-rata"]} />
        <Area {...areaStyle} type="linear" dataKey="avg_ms" dot={{ r: 2.5, fill: "var(--plot-series)", stroke: "var(--plot-surface)" }} />
      </ComposedChart>
    </ResponsiveContainer>
  </div>;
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
        {latency.anomaly_window_samples != null && <p className="sla-muted">
          {latency.anomaly_method === "multiplier" ? "Pengali median" : "Median bergerak dan MAD"} ·
          {" "}{latency.anomaly_evaluated_count} sampel dievaluasi. Baseline memakai hingga {latency.anomaly_window_samples}
          {" "}sampel online sebelumnya, minimal {latency.anomaly_minimum_samples}.
        </p>}
        {latency.anomaly_points?.length > 0 ? <ul className="sla-anomaly-list">
          {latency.anomaly_points.map((point, index) => <li key={`${point.at}-${index}`}>
            {fmtTargetTime(point.at)} WIB · {number(point.latency_ms, " ms")} · median {number(point.median_ms, " ms")}
            {point.mad_ms != null && <> · MAD {number(point.mad_ms, " ms")}</>} · ambang {number(point.threshold_ms, " ms")}
          </li>)}
        </ul> : latency.anomalies?.length > 0 && (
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
        ))}</ul> : <ContentState compact kind="empty" title="Belum ada jendela yang tersedia." />}
      </div>
    </section>
  );
}

const networkStages = {
  dns: { label: "Resolusi DNS", title: "Tren resolusi DNS", metric: "Rata-rata DNS",
    failure: "Kegagalan resolusi", getTrend: api.getDnsTrend },
  tcp: { label: "Koneksi TCP", title: "Tren koneksi TCP", metric: "Rata-rata TCP",
    failure: "Kegagalan koneksi", getTrend: api.getTcpTrend },
  tls: { label: "Handshake TLS (HTTPS)", title: "Tren handshake TLS", metric: "Rata-rata TLS",
    failure: "Kegagalan handshake", getTrend: api.getTlsTrend },
  ttfb: { label: "TTFB", title: "Tren TTFB", metric: "Rata-rata TTFB", getTrend: api.getTtfbTrend,
    definition: "Dari awal pengiriman permintaan HTTP, setelah koneksi siap, hingga byte pertama respons diterima. Durasi yang terukur dijumlahkan per pemeriksaan jika ada pengalihan, percobaan ulang, atau fallback." },
};
const networkStageOptions = Object.entries(networkStages).map(([value, { label }]) => ({ value, label }));

export function NetworkStageTrend({ domain, period, dnsOnly = false, visible = true }) {
  const [expanded, setExpanded] = useState(false);
  const [stage, setStage] = useState("dns");
  const metric = networkStages[stage];
  const [snapshot, setSnapshot] = useState(null);
  const [attempt, setAttempt] = useState(0);
  useEffect(() => {
    const controller = new AbortController();
    const [year, month] = period.split("-").map(Number);
    metric.getTrend(domain, year, month, { signal: controller.signal }).then(data => {
      if (!controller.signal.aborted) setSnapshot({ domain, period, stage, attempt, data });
    }).catch(error => {
      if (!controller.signal.aborted) setSnapshot({ domain, period, stage, attempt, error: error.message });
    });
    return () => controller.abort();
  }, [domain, period, stage, metric, attempt]);
  const current = snapshot?.domain === domain && snapshot?.period === period && snapshot?.stage === stage && snapshot?.attempt === attempt
    ? snapshot : null;
  const data = current?.data;
  return (
    <section className="sla-panel" aria-labelledby="network-stage-trend-title">
      <div className="sla-panel-heading">
        <h2 id="network-stage-trend-title">{metric.title}</h2>
        {!dnsOnly && <AnalyticsSelect label="Tahap jaringan" value={stage} onChange={setStage} options={networkStageOptions} />}
      </div>
      <p className="sla-muted break-all">{domain} · {period} WIB</p>
      {metric.definition && <p className="sla-muted">{metric.definition}</p>}
      {current?.error ? <ContentState compact kind="error" title={current.error} action="Coba lagi" onAction={() => setAttempt(value => value + 1)} />
        : !data ? <ContentState compact kind="loading" title={`Memuat tren ${metric.label}…`} />
        : <>
          <p>{metric.failure && <>Kegagalan tercatat <strong>{number(data.failure_count)}</strong> · </>}
            Sampel durasi <strong>{number(data.duration_count)}</strong></p>
          {data.raw_retention_partial && <p className="sla-muted">Riwayat mentah periode ini dapat terpotong oleh retensi.</p>}
          {data.evidence_count < data.observations && <p className="sla-muted">
            {number(data.observations - data.evidence_count)} observasi tanpa data tahap ini.
          </p>}
          {data.evidence_count === 0 ? <p className="sla-muted">Tidak ada data {metric.label} pada periode ini.</p> : <>
            {visible && <div className="sla-network-stage-chart" aria-hidden="true">
              <ResponsiveContainer width="100%" height="100%">
                <ComposedChart data={data.days}>
                  <CartesianGrid {...chartGrid} syncWithTicks />
                  <XAxis axisLine={false} tickLine={false} dataKey="day" minTickGap={22} tickFormatter={day => day.slice(8)} />
                  <YAxis stroke="var(--plot-series)" axisLine={false} tickLine={false} yAxisId="duration" width={55} unit=" ms" />
                  {metric.failure && <YAxis stroke="var(--plot-fail)" axisLine={false} tickLine={false} yAxisId="failures" orientation="right" width={38} allowDecimals={false} />}
                  <Tooltip cursor={chartGuide} formatter={(value, label) => [number(value, label === metric.metric ? " ms" : ""), label]} />
                  <Legend align="left" iconSize={10} />
                  {metric.failure && <Bar yAxisId="failures" dataKey="failure_count" name={metric.failure} fill="var(--plot-fail)" radius={[3, 3, 0, 0]} maxBarSize={18} isAnimationActive={false} />}
                  <Line yAxisId="duration" dataKey="avg_ms" name={metric.metric} {...seriesStyle} dot={{ r: 2 }} />
                </ComposedChart>
              </ResponsiveContainer>
            </div>}
            <button type="button" className="nw-btn-secondary" aria-expanded={expanded}
              onClick={() => setExpanded(value => !value)}>
              {expanded ? "Tutup" : "Lihat"} data {metric.label} per hari
            </button>
              <div hidden={!expanded} className="sla-table-scroll" role="region" aria-label={metric.title} tabIndex={0}>
                <table className="w-full text-sm table-metrics">
                  <thead><tr>{["Tanggal WIB", "Rata-rata (ms)", "Sampel durasi", ...(metric.failure ? [metric.failure] : [])].map(label =>
                    <th scope="col" className={cell} key={label}>{label}</th>,
                  )}</tr></thead>
                  <tbody>{data.days.map(day => <tr key={day.day}>
                    <th scope="row" className={cell}>{day.day}</th>
                    <td className={cell}>{number(day.avg_ms)}</td>
                    <td className={cell}>{number(day.duration_count)}</td>
                    {metric.failure && <td className={cell}>{number(day.failure_count)}</td>}
                  </tr>)}</tbody>
                </table>
              </div>

          </>}
        </>}
    </section>
  );
}

export function AnalyticsPage({ domains = [], observations = [] }) {
  const { isAdmin } = useRole();
  const [period, setPeriod] = useState(jakartaMonth);
  const [slaSort, setSlaSort] = useState("domain");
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
  const selectedReport = records.find(item => item.domain === domain);
  const currentObservations = new Map(observations.map(observation => [observation.domain, observation]));
  const domainOptions = [
    { value: "none", label: "Pilih domain" },
    ...domains.map(item => ({ value: `domain:${item.domain}`, label: item.domain })),
  ];
  if (domain && !domains.some(item => item.domain === domain)) {
    domainOptions.push({ value: `domain:${domain}`, label: domain });
  }

  const [comparing, setComparing] = useState(false);
  const [view, setView] = useState("overview");
  const [section, setSection] = useState("health");
  const pageRef = useRef(null);
  function changeView(next) {
    setView(next);
    pageRef.current?.scrollTo({ top: 0 });
  }
  function selectDomain(value) {
    setDomain(value);
    if (view === "overview") setSection("health");
    changeView(value ? "domain" : "overview");
  }
  const picker = <AnalyticsSelect label="Domain time-series"
    value={domain && view === "domain" ? `domain:${domain}` : "none"}
    onChange={value => selectDomain(value === "none" ? "" : value.slice("domain:".length))}
    options={domainOptions} />;
  const showDetail = !comparing && view === "domain";
  const missing = data && !selectedReport && <ContentState compact kind="empty" title="Tidak ada laporan domain untuk bulan ini." />;

  return <div className="sla-page sla-noc" ref={pageRef}>
    <header className="sla-page-header">
      <div>
        <PageScope icon={HeaderIcon}>Ketersediaan</PageScope>
        <h1>SLA &amp; time-series</h1>
        <p className="sla-muted">Ketersediaan, pemulihan insiden, dan latensi per domain.</p>
      </div>
      <button type="button" className="nw-btn-secondary" aria-pressed={comparing}
        onClick={() => {
          setComparing(!comparing);
          pageRef.current?.scrollTo({ top: 0 });
        }}>
        {comparing ? <ChevronLeft size={16} /> : <ArrowDownUp size={16} />}
        {comparing ? "Kembali ke SLA" : "Bandingkan"}
      </button>
      <AnalyticsMonthPicker value={period} onChange={setPeriod} />
    </header>
    <div hidden={!comparing}><DomainSlaComparison domains={domains} month={period} /></div>
    {!comparing && (error ? <ContentState kind="error" title="Perhitungan SLA gagal dimuat" action="Coba lagi"
      onAction={() => setReload(v => v + 1)}>{error}</ContentState>
      : !data && <ContentState kind="loading" title="Memuat perhitungan SLA…" />)}
    <div hidden={comparing || view !== "overview"}>
      {data ? <MonthlySla records={records} domain={domain} onDomainChange={selectDomain}
        sort={slaSort} onSortChange={setSlaSort} observations={currentObservations} picker={picker} /> : picker}
    </div>
    {domain && <section hidden={!showDetail} className="sla-detail" aria-label="Time-series domain">
      <div className="sla-panel-heading">
        <button className="nw-btn-secondary" onClick={() => changeView("overview")}><ChevronLeft size={16} /> SLA</button>
        <h2>{domain}</h2>
        {picker}
      </div>
      <Sections label="Detail SLA" items={domainSections} current={section} onChange={setSection} />
      {section === "health" && (selectedReport ? <ServiceHealth row={selectedReport}
        observation={currentObservations.get(domain)} period={period} /> : missing)}
      <div hidden={section !== "target"}>
        <SlaTargetPeriods domain={domain} period={period} row={selectedReport}
          isAdmin={isAdmin} onSaved={() => setReload(value => value + 1)} />
      </div>
      {section === "coverage" && (selectedReport ? <ObservationCoverage row={selectedReport} period={period} /> : missing)}
      <div hidden={section !== "series"} className="sla-detail">
        <div className="sla-panel">
          <div className="sla-panel-heading">
            <h2>Latensi rata-rata · 24 jam WIB</h2>
            <AnalyticsSelect label="Sumber bucket" value={source} onChange={setSource} options={sourceOptions} />
          </div>
          {seriesError ? <ContentState compact kind="error" title={seriesError} action="Coba lagi" onAction={() => setReload(v => v + 1)} />
            : !series ? <ContentState compact kind="loading" title="Memuat time-series…" />
            : section === "series" && showDetail && <LatencyBuckets aggregate={series.aggregate} />}
        </div>
        {series && !seriesError && <>
          <SeriesSummary domain={domain} latency={series.latency} windows={series.uptime.windows} />
          <details className="sla-panel">
            <summary>Bucket 60 menit · {series.aggregate.source} · {series.aggregate.completeness === "complete" ? "Lengkap" : series.aggregate.completeness === "partial" ? "Parsial" : "Belum diketahui"}</summary>
            <div className="nw-card overflow-x-auto"><p className="px-4 pt-4 text-sm text-nw-text-secondary">Kelengkapan bucket: {series.aggregate.completeness === "complete" ? "lengkap untuk observasi tersedia" : series.aggregate.completeness === "partial" ? "parsial" : "belum dapat dipastikan"}.{source === "hourly" && " Aggregate historis bergantung pada refresh; bandingkan Raw bila masih tersedia."}{series.aggregate.quality_reasons?.includes("raw_retention_boundary") && " Sebagian raw pada rentang ini dapat sudah dihapus oleh retention."}</p><table className="w-full text-sm"><caption className="text-left p-4">Bucket 60 menit · {series.aggregate.source} · jumlah observasi, bukan SLA lifecycle</caption><thead><tr>{["Waktu WIB", "Sampel", "Up", "Down", "Rata-rata (ms)"].map(s => <th scope="col" className={cell} key={s}>{s}</th>)}</tr></thead><tbody>{series.aggregate.buckets.map(b => <tr key={b.bucket}><th scope="row" className={cell}>{new Date(b.bucket).toLocaleString("id-ID", { timeZone: "Asia/Jakarta" })}</th><td className={cell}>{b.total}</td><td className={cell}>{b.online}</td><td className={cell}>{b.offline}</td><td className={cell}>{b.avg_ms == null ? "Tidak ada data" : latencyFormat.format(b.avg_ms)}</td></tr>)}</tbody></table>{series.aggregate.buckets.length === 0 && <ContentState compact kind="empty" title="Tidak ada bucket yang tersedia untuk sumber ini." />}</div>
          </details>
        </>}
        <HistoricalLatencyBaseline key={domain} domain={domain} />
      </div>
      <div hidden={section !== "network"}>
        <NetworkStageTrend domain={domain} period={period} visible={showDetail && section === "network"} />
      </div>
      <div hidden={section !== "period"}>
        <SlaComparison key={domain} domain={domain} period={period} reload={reload} />
      </div>
    </section>}
    <details className="sla-method">
      <summary>Cara metrik dihitung</summary>
      <ul>
        <li>Uptime adalah persentase sampel online di antara sampel yang statusnya diketahui. Sampel <i>unknown</i> dan waktu <i>paused</i> tidak dihitung sebagai uptime.</li>
        <li>Availability adalah persentase waktu online dari waktu terpantau. Coverage adalah persentase waktu terpantau dari waktu yang memenuhi syarat.</li>
        <li>Toleransi downtime adalah jumlah waktu yang memenuhi syarat di setiap rentang target dikalikan persentase downtime yang diizinkan. Pada bulan berjalan, hitungan memakai periode hingga waktu laporan dan mengurangi downtime yang sudah teramati.</li>
        <li>MTTR merata-ratakan waktu sejak konfirmasi hingga pulih pada insiden yang sudah selesai, dengan durasi dipotong pada batas laporan. Catatan impor memakai waktu mulai yang tercatat.</li>
        <li>MTTA merata-ratakan waktu sejak konfirmasi hingga acknowledge pertama untuk insiden terkonfirmasi pada bulan itu dan diakui sebelum batas akhirnya. Insiden tanpa acknowledge dan catatan yang statusnya belum diketahui dilaporkan terpisah.</li>
        <li>MTBF membagi waktu terpantau online dengan jumlah insiden yang dimulai dalam periode laporan.</li>
        <li>P50, P95, dan P99 dihitung dari sampel latency HTTP mentah yang memenuhi syarat, dengan interpolasi linear. Sampel harus memiliki status online atau offline yang diketahui dan durasi terukur yang valid. Ringkasan bulanan mengikuti pengecualian maintenance SLA.</li>
        <li>Tren DNS memakai durasi tahap DNS yang tercatat pada pemeriksaan HTTP, termasuk waktu yang terukur pada pemeriksaan gagal. Jumlah kegagalan menghitung satu kegagalan resolusi HTTP per observasi, termasuk timeout DNS.</li>
        <li>Tren TCP memakai durasi koneksi yang terukur, termasuk pada pemeriksaan gagal. Jumlah kegagalan menghitung satu kegagalan koneksi TCP per observasi, termasuk timeout koneksi.</li>
        <li>Tren TLS memakai durasi handshake HTTPS yang terukur. Kegagalan handshake tetap dihitung ketika pemeriksaan beralih ke HTTP, selama kegagalan tersebut tercatat.</li>
        <li>Anomali tampilan memakai baseline sampel online sebelumnya dengan median/MAD, multiplier, dan floor. Status alert memakai evaluator tersendiri.</li>
      </ul>
    </details>
  </div>;
}
