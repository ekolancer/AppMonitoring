import { Archive as OverlayIcon } from "lucide-react";
import { EndpointResults } from "../components/EndpointResults";
import * as Tabs from "@radix-ui/react-tabs";
import { Activity, History, Settings2, RadioTower } from "lucide-react";
import { DomainIncidents } from "../components/DomainIncidents";
import { DomainDetailPanel } from "./DomainManagementPage";
import { NetworkStageTrend } from "./AnalyticsPage";
import { jakartaMonth } from "../lib/period";
import { useDiagnostics, useObservationPage } from "../components/useDomainChecks";
import { useState, useEffect, useRef } from "react";
import {
  Database,
  Server,
  Globe,
  LockKeyhole,
  Shield,
  ArrowLeft,
  ChevronRight,
  ChevronDown,
  TrendingUp,
  Download,
  RefreshCw,
  Archive,
  Clock,
  Layers,
  ExternalLink,
  PauseCircle,
  X,
  AlertCircle,
} from "lucide-react";
import { ScrollArea } from "@/components/ui/scroll-area";
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
  DialogDescription,
  DialogFooter,
} from "@/components/ui/dialog";
import { cn } from "@/lib/utils";
import { T } from "../lib/i18n";
import { saveDownload } from "../lib/download";
import { api } from "../lib/api";
import {
  statusOf,
  domainHealth,
  domainHealthLabels,
  domainHealthTones,
  sslDaysV,
  gradeV,
  fmtDt,
  monitoringFailure,
} from "../lib/helpers";
import { Pill } from "../components/ui/Pill";
import { PBar } from "../components/ui/PBar";
import { DomainTimeline } from "../components/DomainTimeline";
import { HealthMatrix } from "../components/HealthMatrix";
import { LatencyChart } from "../components/LatencyChart";
import "./monitoring-detail.css";
import "./noc-detail.css";

const DNS_COMPARISON_LABELS = {
  baseline: "Acuan awal",
  unchanged: "Sama",
  rotation: "Rotasi dengan alamat yang masih sama",
  pending: "Menunggu konfirmasi",
  changed: "Perubahan terkonfirmasi",
};
function dnsRecordSummary(record) {
  return record
    ? (DNS_COMPARISON_LABELS[record.status] ?? "Tidak diketahui") + " · " + record.count + " alamat"
    : "Tidak diukur";
}

function titleComparisonRows(comparison) {
  if (!comparison) return [];
  const label = {
    baseline: "Acuan judul tersimpan",
    unchanged: "Judul tetap sama",
    changed: "Judul berubah",
    observed: "Judul berhasil dibaca",
    incomplete: "Respons belum lengkap",
    missing: "Judul tidak ditemukan",
    not_html: "Respons bukan HTML",
    invalid_encoding: "Encoding tidak valid",
    too_long: "Judul melebihi batas",
    excluded: "Seluruh judul dikecualikan",
  }[comparison.status];
  return [
    { label: "Perubahan judul", value: label },
    ...(comparison.last_changed_at ? [{
      label: "Perubahan judul terakhir", value: `${fmtDt(comparison.last_changed_at)} WIB`,
    }] : []),
  ];
}

function contentElementRows(elements) {
  return (elements ?? []).map(element => {
    const status = {
      baseline: "Acuan tersimpan",
      observed: "Teks terbaca",
      unchanged: "Teks tetap sama",
      changed: "Teks berubah",
      missing: "Elemen tidak ditemukan",
      ambiguous: "Lebih dari satu elemen cocok",
      empty: "Teks kosong",
      incomplete: "Respons belum lengkap",
      not_html: "Respons bukan HTML",
      invalid_encoding: "Encoding tidak valid",
      too_long: "Teks melebihi batas",
    }[element.status];
    return {
      label: `Elemen ${element.selector}`,
      value: element.last_changed_at
        ? `${status} · Perubahan terakhir ${fmtDt(element.last_changed_at)} WIB`
        : status,
    };
  });
}

const responseSizeFlags = {
  increased: "Ukuran naik signifikan",
  decreased: "Ukuran turun signifikan",
};

function responseSizeRows(http) {
  if (!http) return [];
  const rows = [];
  const bytes = value => `${displayNumber(value)} byte`;
  if (Number.isFinite(http.response_size_actual_bytes)) {
    rows.push({ label: "Ukuran aktual respons", value: bytes(http.response_size_actual_bytes) });
  } else if (Number.isFinite(http.response_size_read_bytes)) {
    rows.push({ label: "Respons terpotong", value: `${bytes(http.response_size_read_bytes)} terbaca` });
  } else if (http.response_size_bytes > 0) {
    rows.push({ label: "Ukuran tercatat", value: `${bytes(http.response_size_bytes)} · kelengkapan tidak diketahui` });
  }
  if (http.response_size_validation) {
    rows.push({ label: "Validasi ukuran", value: {
      matched: "Sesuai batas",
      below_minimum: "Di bawah minimum",
      above_maximum: "Di atas maksimum",
      incomplete: "Ukuran lengkap belum diketahui",
    }[http.response_size_validation] });
    if (Number.isFinite(http.min_response_size_bytes)) rows.push({
      label: "Minimum respons", value: bytes(http.min_response_size_bytes),
    });
    if (Number.isFinite(http.max_response_size_bytes)) rows.push({
      label: "Maksimum respons", value: bytes(http.max_response_size_bytes),
    });
  }
  const comparison = http.response_size_comparison;
  if (comparison?.status === "warming_up") {
    rows.push({ label: "Acuan ukuran", value: `Menyiapkan acuan · ${comparison.sample_count}/3 sampel` });
  } else if (comparison) {
    rows.push({ label: "Perubahan ukuran", value: responseSizeFlags[comparison.status] ?? "Dalam variasi wajar" });
    rows.push({ label: "Median ukuran sebelumnya", value: bytes(comparison.baseline_bytes) });
    const sign = comparison.delta_bytes > 0 ? "+" : "";
    rows.push({ label: "Selisih ukuran", value: sign + bytes(comparison.delta_bytes) });
  }
  return rows;
}

const NETWORK_STAGES = [
  ["dns_ms", "DNS"],
  ["tcp_ms", "TCP"],
  ["tls_ms", "TLS"],
  ["ttfb_ms", "TTFB"],
  ["download_ms", "Unduh"],
  ["total_ms", "Total pemeriksaan"],
];

const numberFormat = new Intl.NumberFormat("id-ID", {
  maximumFractionDigits: 20,
});
function displayNumber(value) {
  return value == null ? "—" : numberFormat.format(value);
}

function MonitoringBadge({ tone = "neutral", dot = true, children }) {
  return (
    <Pill v={tone} className={`monitoring-badge tone-${tone}`}>
      {dot && <span className="monitoring-status-dot" aria-hidden="true" />}
      {children}
    </Pill>
  );
}

function MonitoringFields({ rows }) {
  return (
    <dl className="monitoring-fields">
      {rows
        .filter(
          (row) =>
            row.value !== null && row.value !== undefined && row.value !== "",
        )
        .map((row) => (
          <div
            key={row.label}
            className={cn(
              "monitoring-field",
              row.spacious && "monitoring-field-wide",
            )}
          >
            <dt>{row.label}</dt>
            <dd className={cn(row.warn && "monitoring-value-warning")}>
              {row.url ? (
                <a href={row.value} target="_blank" rel="noreferrer">
                  {row.value}
                  <ExternalLink size={13} aria-label="Buka di tab baru" />
                </a>
              ) : (
                row.value
              )}
            </dd>
          </div>
        ))}
    </dl>
  );
}

function NetworkTimings({ timings }) {
  const stages = NETWORK_STAGES.filter(([key]) => key !== "total_ms");
  const peak = Math.max(0, ...stages.map(([key]) => Number.isFinite(timings?.[key]) ? timings[key] : 0));
  const format = value => Number.isFinite(value)
    ? `${displayNumber(Number(value.toFixed(2)))} ms` : "Tidak diukur";
  return (
    <section className="monitoring-panel noc-timing">
      <header className="monitoring-panel-heading">
        <h2><Activity size={18} aria-hidden="true" />Waktu jaringan</h2>
        <strong title="Total pemeriksaan">{format(timings?.total_ms)}</strong>
      </header>
      <dl>
        {stages.map(([key, label]) => {
          const value = timings?.[key];
          const ratio = peak && Number.isFinite(value) ? Math.max(0, value / peak) : 0;
          return <div key={key}>
            <dt>{label}</dt>
            <dd>
              <span aria-hidden="true"><i data-peak={ratio === 1} style={{ width: `${ratio * 100}%` }} /></span>
              {format(value)}
            </dd>
          </div>;
        })}
      </dl>
    </section>
  );
}

function MetricSparkline({ values, tone, label, percent = false }) {
  const samples = values.filter((value) => value !== null);
  if (samples.length < 2) return null;

  const minimum = percent ? 0 : Math.min(...samples);
  const maximum = percent ? 100 : Math.max(...samples);
  const points = values.map((value, index) => {
    if (value === null) return null;
    const ratio = maximum === minimum ? 0.5 : (value - minimum) / (maximum - minimum);
    return [3 + (index / (values.length - 1)) * 58, 24 - ratio * 20];
  });
  const path = points
    .map((point, index) =>
      point ? `${points[index - 1] ? "L" : "M"}${point.join(" ")}` : "",
    )
    .join(" ");

  return (
    <svg
      className={`monitoring-sparkline tone-${tone}`}
      viewBox="0 0 64 28" preserveAspectRatio="none"
      role="img"
      aria-label={label}
    >
      <title>{label}</title>
      <path
        d={path}
        fill="none"
        stroke="currentColor"
        strokeWidth="1.7"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      {points.map((point, index) =>
        point && !points[index - 1] && !points[index + 1] ? (
          <circle key={index} cx={point[0]} cy={point[1]} r="1.6" fill="currentColor" />
        ) : null,
      )}
    </svg>
  );
}

const sections = [
  ["overview", "Overview", Globe], ["performance", "Performa", Activity],
  ["timeline", "Timeline", History], ["incidents", "Insiden", AlertCircle],
  ["dns", "DNS", RadioTower], ["ssl", "SSL", LockKeyhole],
  ["security", "Keamanan", Shield], ["config", "Konfigurasi", Settings2],
];

export function DetailPage({ metadata, isAdmin, serviceTypes, onMetadataSaved, onIncident, entry, onBack, onOpenAnalytics, onRecheck, canDiagnose, onRemove, config }) {
  const t = T.ID;
  const [section, setSection] = useState("overview");
  const [configVisited, setConfigVisited] = useState(false);
  const [scanAttempt, setScanAttempt] = useState(0);
  const [statsSnapshot, setStatsSnapshot] = useState(null);
  const [pagination, setPagination] = useState({ domain: null, offset: 0 });
  const pageSize = 30;
  const [fullDetail, setFullDetail] = useState(null);
  const [hdrsOpen, setHdrsOpen] = useState(false);
  const chartRef = useRef(null);
  const [chartOpen, setChartOpen] = useState(true);
  const [deleteOpen, setDeleteOpen] = useState(false);
  const [deleteState, setDeleteState] = useState({ busy: false, error: "" });
  const [pdfState, setPdfState] = useState({ pending: false, error: "" });

  const { domain, ssl, checked_at } = entry;
  const { diagnostic, runDiagnostics } = useDiagnostics(domain);

  const [securitySnapshot, setSecuritySnapshot] = useState(null);
  const security = securitySnapshot?.domain === domain && securitySnapshot.attempt === scanAttempt
    && securitySnapshot.grade === entry.security_grade ? securitySnapshot : null;
  useEffect(() => {
    const controller = new AbortController();
    const key = { domain, attempt: scanAttempt, grade: entry.security_grade };
    api.securityLatest(domain, { signal: controller.signal })
      .then((data) => {
        if (!controller.signal.aborted)
          setSecuritySnapshot({ ...key, data });
      })
      .catch((error) => {
        if (!controller.signal.aborted)
          setSecuritySnapshot({ ...key, missing: error.status === 404 });
      });
    return () => controller.abort();
  }, [domain, entry.security_grade, scanAttempt]);
  const offset = pagination.domain === domain ? pagination.offset : 0;
  const setOffset = (update) =>
    setPagination((previous) => ({
      domain,
      offset:
        typeof update === "function"
          ? update(previous.domain === domain ? previous.offset : 0)
          : update,
    }));
  const latestHistory = useObservationPage(domain, checked_at, 0, pageSize);
  const olderHistory = useObservationPage(domain, checked_at, section === "performance" && offset ? offset : null, pageSize);
  const currentHistory = offset === 0 ? latestHistory : olderHistory;
  const historyError = currentHistory?.error;
  const currentStats =
    statsSnapshot?.domain === domain && statsSnapshot?.checkedAt === checked_at
      ? statsSnapshot
      : null;
  const statsError = currentStats?.error;
  const currentDetail =
    fullDetail?.domain === domain && fullDetail?.checkedAt === checked_at
      ? fullDetail
      : null;
  const detailError = currentDetail?.error;
  const detailLoading = currentDetail === null;
  const histData = currentHistory?.data || null;
  const histStats = currentStats?.data;
  const status = statusOf(entry);
  const paused = entry.monitoring_paused === true;
  const sslV = sslDaysV(ssl?.days_remaining, ssl?.warn_days, ssl?.critical_days);
  const health = domainHealth(entry);
  const statusLabel = domainHealthLabels[health];
  const statusPill = domainHealthTones[health] ?? "neutral";
  const securityLabel = security?.data
    ? security.data.completeness === "partial" ? "Pemindaian parsial"
      : security.data.overall_grade ? `Grade ${security.data.overall_grade}`
        : "Hasil tersedia"
    : security?.missing ? "Belum dipindai"
      : security ? "Hasil tidak tersedia" : "Memuat hasil";

  useEffect(() => {
    const controller = new AbortController();
    api
      .getStats(domain, { signal: controller.signal })
      .then((data) => {
        if (!controller.signal.aborted)
          setStatsSnapshot({ domain, checkedAt: checked_at, data });
      })
      .catch((error) => {
        if (!controller.signal.aborted)
          setStatsSnapshot({
            domain,
            checkedAt: checked_at,
            data: null,
            error: error.message,
          });
      });
    return () => controller.abort();
  }, [domain, checked_at]);
  useEffect(() => {
    const controller = new AbortController();
    api
      .getResultDetail(domain, { signal: controller.signal })
      .then((data) => {
        if (!controller.signal.aborted)
          setFullDetail({ domain, checkedAt: checked_at, data });
      })
      .catch((error) => {
        if (!controller.signal.aborted)
          setFullDetail({
            domain,
            checkedAt: checked_at,
            data: null,
            error:
              error.status === 404
                ? "Belum ada hasil pemeriksaan untuk domain ini."
                : error.message,
          });
      });
    return () => controller.abort();
  }, [domain, checked_at]);

  // Heavy sections read from the full object when it belongs to the current
  // domain, else fall back to the light summary (which hides fields it lacks).
  const detail = currentDetail?.data || entry;
  const dHttp = detail.http;
  const dSsl = detail.ssl;
  const failure = detail.evidence?.error_code || detail.error || dHttp?.error;

  /* ── helpers ── */
  const latColor = (ms) =>
    ms == null
      ? "text-nw-text-secondary"
      : ms < 200
        ? "text-nw-success-ink"
        : ms < 600
          ? "text-nw-warning"
          : "text-nw-danger-ink";

  async function exportPdf() {
    setPdfState({ pending: true, error: "" });
    try {
      const blob = await api.exportPdf(domain);
      saveDownload(blob, "AppMon-Monitoring.pdf");
      setPdfState({ pending: false, error: "" });
    } catch (error) {
      setPdfState({ pending: false, error: error.message });
    }
  }

  async function confirmRemove() {
    if (deleteState.busy || !onRemove) return;
    setDeleteState({ busy: true, error: "" });
    try {
      await onRemove();
      setDeleteOpen(false);
      setDeleteState({ busy: false, error: "" });
    } catch (error) {
      setDeleteState({ busy: false, error: error.message });
    }
  }

  const chronologicalHistory = (latestHistory?.data || [])
    .filter((sample) => Number.isFinite(Date.parse(sample.checked_at)))
    .sort((a, b) => Date.parse(a.checked_at) - Date.parse(b.checked_at));
  const onlineChecks = chronologicalHistory.map((sample) => sample.http?.online);
  const onlineTrend = onlineChecks.map((online, index) => {
    if (typeof online !== "boolean") return null;
    const window = onlineChecks
      .slice(Math.max(0, index - 4), index + 1)
      .filter((value) => typeof value === "boolean");
    return (100 * window.filter(Boolean).length) / window.length;
  });
  const latencyTrend = chronologicalHistory.map((sample) => {
    const latency = sample.http?.latency_ms;
    return Number.isFinite(latency) && latency >= 0 ? latency : null;
  });

  const totalHistory = currentHistory?.total;
  const metrics = [
    {
      label: "SLA",
      note: "Observasi tersimpan",
      sparkline: (
        <MetricSparkline
          values={onlineTrend}
          tone="green"
          percent
          label="Tren online dari 30 pemeriksaan terbaru, rata-rata hingga lima pemeriksaan"
        />
      ),
      value:
        histStats?.uptime_pct == null
          ? "—"
          : `${displayNumber(histStats.uptime_pct)}%`,
    },
    {
      label: "Latensi rata-rata",
      note: "Rata-rata waktu respons",
      sparkline: (
        <MetricSparkline
          values={latencyTrend}
          tone="cyan"
          label="Tren latency dari 30 pemeriksaan terbaru"
        />
      ),
      value:
        histStats?.avg_latency == null
          ? "—"
          : `${displayNumber(histStats.avg_latency)} ms`,
    },
    { label: "Total observasi", value: displayNumber(histStats?.total), note: "Observasi tersimpan" },
  ];

  const paginationControls = (
    <nav
      className="monitoring-pagination"
      aria-label="Halaman histori pemeriksaan"
    >
      <button
        className="monitoring-button"
        disabled={offset === 0 || histData === null}
        onClick={() => setOffset((value) => Math.max(0, value - pageSize))}
      >
        <ArrowLeft size={20} />
        Sebelumnya
      </button>
      <span>
        Halaman {Math.floor(offset / pageSize) + 1}
        {Number.isFinite(totalHistory)
          ? ` · ${displayNumber(totalHistory)} hasil`
          : ""}
      </span>
      <button
        className="monitoring-button"
        disabled={
          histData === null ||
          histData.length < pageSize ||
          offset + pageSize > 100000 ||
          (Number.isFinite(totalHistory) && offset + pageSize >= totalHistory)
        }
        onClick={() => setOffset((value) => value + pageSize)}
      >
        Berikutnya
        <ChevronRight size={20} />
      </button>
    </nav>
  );

  return (
    <div className="monitoring-detail">
      <ScrollArea className="h-full">
        <div className="monitoring-detail-content">
          <div className="monitoring-toolbar">
            <nav className="monitoring-breadcrumb" aria-label="Breadcrumb">
              <button onClick={onBack} className="monitoring-button">
                <ArrowLeft size={20} />
                Dashboard
              </button>
              <ChevronRight size={20} aria-hidden="true" />
              <span>Detail monitoring</span>
            </nav>
            <div className="monitoring-identity">
              <div className="monitoring-domain-heading">
                <h1>{domain}</h1>
              </div>
              <div className="monitoring-identity-meta">
                <div className="monitoring-identity-badges">
                  <MonitoringBadge tone={statusPill}>
                    {statusLabel}
                  </MonitoringBadge>
                  {paused && (
                    <MonitoringBadge dot={false}>
                      <PauseCircle size={14} />
                      {t.paused}
                    </MonitoringBadge>
                  )}
                  {ssl?.valid != null && (
                    <MonitoringBadge tone={ssl.valid ? "green" : "red"} dot={false}>
                      <LockKeyhole size={13} aria-hidden="true" />
                      {ssl.valid ? t.sslValidLabel : t.sslWarningLabel}
                    </MonitoringBadge>
                  )}
                  <MonitoringBadge dot={false}>
                    <Shield size={13} aria-hidden="true" />
                    Keamanan · {securityLabel}
                  </MonitoringBadge>
                  {dHttp?.server && (
                    <MonitoringBadge dot={false}>
                      {dHttp.server}
                    </MonitoringBadge>
                  )}
                </div>
                <p className="monitoring-checked-at">
                  <Clock size={13} aria-hidden="true" />
                  <span>
                    {status === "never" ? (
                      t.neverChecked
                    ) : (
                      <>
                        {paused ? t.lastCheckedBeforePause : "Diperiksa"}{" "}
                        {fmtDt(checked_at)} WIB{entry.ageLabel && ` · ${entry.ageLabel}`}
                      </>
                    )}
                  </span>
                </p>
              </div>
            </div>
            <div className="monitoring-actions">
              <button
                className="monitoring-button"
                onClick={onOpenAnalytics}
              >
                <TrendingUp size={20} />
                <span><span className="detail-long">Buka </span>Analitik</span>
              </button>
              <button
                className="monitoring-button"
                disabled={pdfState.pending}
                title="100 observasi terbaru untuk domain ini"
                onClick={exportPdf}
              >
                {pdfState.pending ? (
                  <RefreshCw size={20} className="animate-spin" />
                ) : (
                  <Download size={20} />
                )}
                {pdfState.pending ? "Menyiapkan…" : <span><span className="detail-long">Ekspor </span>PDF</span>}
              </button>
              {onRecheck && (
                <button
                  className="monitoring-button monitoring-button-primary"
                  disabled={status === "checking" || paused || !entry.is_active}
                  onClick={onRecheck}
                >
                  <RefreshCw
                    size={20}
                    className={cn(status === "checking" && "animate-spin")}
                  />
                  {status === "checking" ? t.checking : <span>Periksa<span className="detail-long"> ulang</span></span>}
                </button>
              )}
              {canDiagnose && (
                <button
                  className="monitoring-button"
                  disabled={diagnostic.busy || paused || entry._checking}
                  onClick={runDiagnostics}
                >
                  {diagnostic.busy ? "Menjalankan diagnostik…"
                    : diagnostic.resumeId ? "Muat status diagnostik" : <><span className="detail-long">Quick Diagnostics</span><span className="detail-short">Diagnostik</span></>}
                </button>
              )}
              {onRemove && (
                <button
                  className="monitoring-button monitoring-button-danger" aria-label="Arsipkan domain"
                  onClick={() => {
                    setDeleteState({ busy: false, error: "" });
                    setDeleteOpen(true);
                  }}
                >
                  <Archive size={20} />
                  <span className="detail-archive-label">Arsipkan domain</span>
                </button>
              )}
            </div>
          </div>

          {(diagnostic.busy || diagnostic.error || diagnostic.result) && (
            <section className="monitoring-panel" aria-label="Hasil Quick Diagnostics" aria-live="polite">
              <h2>Quick Diagnostics</h2>
              <p className="monitoring-section-description">Hasil manual di luar SLA rutin</p>
              {diagnostic.busy && <p>Menunggu hasil pemeriksaan…</p>}
              {diagnostic.error && <p className="monitoring-notice tone-red">{diagnostic.error}</p>}
              {diagnostic.result && <EndpointResults endpoints={diagnostic.result.endpoints} />}
              {diagnostic.result && (
                <MonitoringFields rows={[
                  { label: "Waktu pemeriksaan", value: `${fmtDt(diagnostic.result.checked_at)} WIB` },
                  { label: "Status HTTP", value: diagnostic.result.http?.status_code },
                  ...responseSizeRows(diagnostic.result.http),
                  ...titleComparisonRows(diagnostic.result.http?.title_comparison),
                  ...contentElementRows(diagnostic.result.http?.content_elements),
                  { label: "Hasil aplikasi", value: domainHealthLabels[domainHealth(diagnostic.result)] },
                  { label: "Origin respons terakhir", value: diagnostic.result.http?.final_url },
                  { label: "Rantai redirect", value: diagnostic.result.http?.redirect_chain?.join(" → ") },
                  { label: "SSL", value: diagnostic.result.ssl?.verified === true ? "Terverifikasi" : "Belum terverifikasi" },
                  { label: "Kesalahan pemeriksaan", value: diagnostic.result.http?.error },
                  ...[
                    ["Status HTTP yang diharapkan", diagnostic.result.http?.status_mismatch === true ? "Tidak sesuai" : null],
                    ["Tujuan akhir", diagnostic.result.http?.final_url_validation],
                    ["Keyword wajib", diagnostic.result.http?.keyword_validation],
                    ["Keyword terlarang", diagnostic.result.http?.forbidden_keyword_validation],
                    ["Judul HTML", diagnostic.result.http?.title_validation],
                  ].map(([label, value]) => ({ label, value })),
                  ...NETWORK_STAGES.map(([key, label]) => {
                    const value = diagnostic.result.evidence?.timings_ms?.[key];
                    return { label, value: Number.isFinite(value)
                      ? `${displayNumber(Number(value.toFixed(2)))} ms` : "Tidak diukur" };
                  }),
                ]} />
              )}
            </section>
          )}
          <div className="monitoring-notices" aria-live="polite">
            {entry.observationState === "stale" && !paused && (
              <p className="monitoring-notice tone-amber">
                Hasil tersimpan sudah lama atau berasal dari konfigurasi pemeriksaan sebelumnya.
              </p>
            )}
            {entry.refreshFailed && (
              <p className="monitoring-notice tone-amber">Pembaruan gagal. Hasil terakhir tetap ditampilkan.</p>
            )}
            {typeof failure === "string" && failure && (
              <p role="status" className="monitoring-notice tone-red">
                {monitoringFailure(detail) || failure} · {failure}
                {detail.evidence?.failure_stage
                  ? ` · ${detail.evidence.failure_stage}`
                  : ""}
              </p>
            )}
            {entry._checking && (
              <p role="status" className="monitoring-notice tone-blue">
                Pemeriksaan diterima dan sedang menunggu hasil tersimpan.
              </p>
            )}
            {detailLoading && (
              <p role="status" className="monitoring-notice">
                Memuat detail…
              </p>
            )}
            {detailError && (
              <p role="alert" className="monitoring-notice tone-red">
                {detailError}
              </p>
            )}
            {statsError && (
              <p role="alert" className="monitoring-notice tone-red">
                Statistik tidak tersedia: {statsError}
              </p>
            )}
            {pdfState.error && (
              <p role="alert" className="monitoring-notice tone-red">
                {pdfState.error}
              </p>
            )}
          </div>

          <section
            className="monitoring-summary"
            aria-label="Identitas dan ringkasan monitoring"
          >
            <div
              className="monitoring-summary-stats"
              aria-busy={currentStats === null}
            >
              <dl>
                {metrics.map((metric) => (
                  <div key={metric.label}>
                    <dt>{metric.label}</dt>
                    <dd className="monitoring-metric-value">
                      <span>{metric.value}</span>
                      {metric.sparkline}
                      {metric.label === "Total observasi" && <Database size={28} aria-hidden="true" />}
                    </dd>
                    <dd className="monitoring-summary-note">{metric.note}</dd>
                  </div>
                ))}
              </dl>
            </div>
          </section>

          <Tabs.Root className="domain-workspace" value={section} activationMode="manual"
            onValueChange={value => {
              if (value === "config") setConfigVisited(true);
              setSection(value);
            }}>
            <Tabs.List className="domain-sections" aria-label="Bagian detail domain">
              {sections.map(([key, label, Icon]) =>
                <Tabs.Trigger value={key} key={key}>
                  <Icon size={16} aria-hidden="true" />{label}
                </Tabs.Trigger>
              )}
            </Tabs.List>
            <Tabs.Content value="overview" className="noc-overview">
            <section
              className="monitoring-panel monitoring-technical-panel"
              aria-label="Respons HTTP"
            >
              <div className="monitoring-panel-heading">
                <div className="monitoring-panel-title">
                  <Globe size={20} />
                  <h2>Respons HTTP</h2>
                </div>
              </div>
              <div className="noc-http-reading">
                {dHttp && (
                  <MonitoringBadge
                    tone={
                      dHttp.online === true
                        ? "green"
                        : dHttp.online === false
                          ? "red"
                          : "neutral"
                    }
                  >
                    {dHttp.status_code ??
                      (dHttp.online === false ? "OFFLINE" : "Unknown")}
                    {dHttp.status_mismatch === true
                      ? ` · di luar daftar (${dHttp.accepted_status_codes?.join(", ")})`
                      : dHttp.status_code === 200 && dHttp.online ? " OK" : ""}
                  </MonitoringBadge>
                )}
                {dHttp?.latency_ms != null && (
                  <strong className={latColor(dHttp.latency_ms)}>
                    {displayNumber(dHttp.latency_ms)} ms
                  </strong>
                )}
              </div>
              {!dHttp ? (
                <p className="monitoring-empty">
                  {detailLoading ? "Memuat respons HTTP…" : t.noData}
                </p>
              ) : (
                <>
                  <MonitoringFields
                    rows={[
                      { label: "Versi HTTP", value: dHttp.http_version },
                      {
                        label: "Timeout pemeriksaan",
                        value: detail.evidence?.timeout_seconds != null
                          ? `${detail.evidence.timeout_seconds} detik`
                          : null,
                      },
                      { label: "Server web", value: dHttp.server },
                      {
                        label: "Tipe MIME",
                        value: dHttp.content_type,
                        spacious: true,
                      },
                      {
                        label: "Ambang latensi",
                        value: dHttp.latency_threshold_ms == null ? null :
                          `${dHttp.latency_threshold_ms} ms${dHttp.latency_threshold_exceeded ? " (tercapai)" : ""}`,
                        warn: dHttp.latency_threshold_exceeded,
                      },
                    ]}
                  />
                </>
              )}
            </section>
            {dHttp && <>
              <NetworkTimings timings={detail.evidence?.timings_ms} />
              <section className="monitoring-panel monitoring-technical-panel">
                <h2><ExternalLink size={18} aria-hidden="true" />Tujuan &amp; konten</h2>
                  {dHttp.keyword_validation && (
                    <p className="monitoring-section-description">
                      {{
                        matched: "Keyword wajib ditemukan.",
                        missing: "Keyword wajib tidak ditemukan.",
                        incomplete: "Keyword wajib belum dapat diverifikasi karena respons tidak lengkap.",
                      }[dHttp.keyword_validation]}
                    </p>
                  )}
                  {dHttp.forbidden_keyword_validation && (
                    <p className="monitoring-section-description">
                      {{
                        detected: "Keyword terlarang terdeteksi.",
                        clear: "Keyword terlarang tidak ditemukan.",
                        incomplete: "Keyword terlarang belum dapat diperiksa sepenuhnya karena respons tidak lengkap.",
                      }[dHttp.forbidden_keyword_validation]}
                    </p>
                  )}
                  {dHttp.title_validation && (
                    <p className="monitoring-section-description">
                      {{
                        matched: "Judul halaman sesuai.",
                        mismatch: "Judul halaman berbeda dari yang diharapkan.",
                        missing: "Judul halaman tidak ditemukan.",
                        not_html: "Tipe respons bukan HTML.",
                        invalid_encoding: "Encoding respons tidak dapat dibaca.",
                        incomplete: "Judul belum dapat dipastikan karena respons tidak lengkap.",
                      }[dHttp.title_validation]}
                    </p>
                  )}
                  <MonitoringFields
                    rows={[
                      ...responseSizeRows(dHttp),
                      ...titleComparisonRows(dHttp.title_comparison),
                      ...contentElementRows(dHttp.content_elements),
                      {
                        label: "Jumlah pengalihan",
                        value:
                          dHttp.redirect_count === 0 ? "Tidak ada" : dHttp.redirect_count,
                      },
                      {
                        label: "Rantai redirect",
                        value: dHttp.redirect_chain?.join(" → ") || null,
                        spacious: true,
                      },
                      {
                        label: "Origin respons terakhir",
                        value: dHttp.final_url,
                        url: true,
                        spacious: true,
                      },
                    ]}
                  />
                  {detail.redirect_change && (
                    <p className="monitoring-section-description">
                      {{
                        added: "Redirect ditambahkan",
                        removed: "Redirect dihapus",
                        destination_changed: "Tujuan redirect berubah",
                      }[detail.redirect_change.kind]}
                      {" · "}
                      <time dateTime={detail.redirect_change.observed_at}>
                        {fmtDt(detail.redirect_change.observed_at)} WIB
                      </time>
                      {detail.redirect_change.previous_origin !== detail.redirect_change.current_origin
                        && <> · {detail.redirect_change.previous_origin} → {detail.redirect_change.current_origin}</>}
                      {detail.redirect_change.path_changed && " · Path berubah"}
                    </p>
                  )}
                  {dHttp.final_url_validation && (
                    <p className="monitoring-section-description">
                      {{
                        matched: "Tujuan akhir sesuai.",
                        mismatch: "Tujuan akhir berbeda dari yang diharapkan.",
                        incomplete: "Tujuan akhir belum dapat dipastikan.",
                      }[dHttp.final_url_validation]}
                    </p>
                  )}
                  {(dHttp.note || dHttp.error) && (
                    <div className="monitoring-technical-notes">
                      {dHttp.note && (
                        <p className="monitoring-notice">{dHttp.note}</p>
                      )}
                      {dHttp.error && (
                        <p className="monitoring-notice tone-red">
                          {dHttp.error}
                        </p>
                      )}
                    </div>
                  )}
              </section>
              <section className="monitoring-panel monitoring-technical-panel">
                <h2><Server size={18} aria-hidden="true" />Endpoint &amp; perubahan</h2>
                  <EndpointResults endpoints={detail.endpoints} />
                  {detail.http_header_change && (
                    <div className="monitoring-technical-notes">
                      <p className="monitoring-section-description">
                        Perubahan header HTTP terakhir ·{" "}
                        <time dateTime={detail.http_header_change.observed_at}>
                          {fmtDt(detail.http_header_change.observed_at)} WIB
                        </time>
                      </p>
                      <MonitoringFields rows={detail.http_header_change.changes.map(change => ({
                        label: change.field,
                        value: change.redacted ? "Nilai berubah" :
                          [change.before, change.after].map(value =>
                            value == null ? "Tidak ada" : value === "present" ? "Ada" : value
                          ).join(" → "),
                      }))} />
                    </div>
                  )}
                {!detail.endpoints?.length && !detail.http_header_change &&
                  <p className="monitoring-empty">Belum ada hasil endpoint tambahan atau perubahan header.</p>}
              </section>
            </>}
          {dHttp?.headers && Object.keys(dHttp.headers).length > 0 && (
            <section className="monitoring-panel monitoring-headers">
              <button
                className="monitoring-disclosure"
                aria-expanded={hdrsOpen}
                aria-controls="domain-response-headers"
                onClick={() => setHdrsOpen((value) => !value)}
              >
                <Layers size={20} aria-hidden="true" />
                <span>
                  <span className="monitoring-disclosure-title">
                    Header respons HTTP
                  </span>
                  <span className="monitoring-section-description">
                    {Object.keys(dHttp.headers).length} header diterima dari
                    respons terakhir
                  </span>
                </span>
                <span className="monitoring-disclosure-icon">
                  {hdrsOpen ? <X size={20} /> : <ChevronDown size={20} />}
                </span>
              </button>
              {hdrsOpen && (
                <dl
                  id="domain-response-headers"
                  className="monitoring-header-fields"
                >
                  {Object.entries(dHttp.headers).map(([name, value]) => (
                    <div key={name}>
                      <dt>{name}</dt>
                      <dd>{value}</dd>
                    </div>
                  ))}
                </dl>
              )}
            </section>
          )}

            </Tabs.Content>
            <Tabs.Content value="performance">
          <HealthMatrix entry={entry} config={config} />

            <div
              id="domain-latency-chart"
              ref={chartRef}
              tabIndex={-1}
              className="monitoring-chart-anchor"
            >
              {!chartOpen && <button className="monitoring-button" onClick={() => setChartOpen(true)}>
                <TrendingUp size={16} />Tampilkan tren latency
              </button>}
              <div hidden={!chartOpen}>
              <LatencyChart
                key={domain}
                onClose={() => setChartOpen(false)}
                domain={domain}
                checkedAt={checked_at}
                baseline={histStats?.avg_latency}
                config={config}
              />
              </div>
            </div>

          {historyError && (
            <p role="alert" className="monitoring-notice tone-red">
              Histori gagal dimuat: {historyError}
            </p>
          )}
          {!historyError && histData === null && (
            <p role="status" className="monitoring-notice">
              Memuat histori…
            </p>
          )}
          {!historyError && histData?.length === 0 && (
            <p className="monitoring-notice">
              Belum ada histori pada halaman ini.
            </p>
          )}
          {histData && histData.length > 0 && (
            <section
              className="monitoring-panel monitoring-history"
              aria-label="Histori pemeriksaan"
            >
              <div className="monitoring-history-heading">
                <div>
                  <div className="monitoring-panel-title">
                    <Clock size={20} />
                    <h2>Histori pemeriksaan</h2>
                  </div>
                  <p className="monitoring-section-description">
                    {histData.length} observasi tersimpan · Terbaru lebih dahulu
                  </p>
                </div>
                <button
                  className="monitoring-button"
                  aria-controls="domain-latency-chart"
                  onClick={() => {
                    setChartOpen(true);
                    chartRef.current?.scrollIntoView({ block: "start" });
                    chartRef.current?.focus({ preventScroll: true });
                  }}
                >
                  <TrendingUp size={20} />
                  Lihat tren latency
                </button>
              </div>
              <div className="monitoring-history-columns" aria-hidden="true">
                <span>Waktu (WIB)</span>
                <span>HTTP</span>
                <span>Latency</span>
                <span>SSL</span>
                <span>Grade</span>
                <span>Sisa hari</span>
              </div>
              <ol className="monitoring-history-list">
                {histData.map((sample, index) => (
                  <li key={`${sample.checked_at}-${index}`}>
                    <time dateTime={sample.checked_at}>
                      {fmtDt(sample.checked_at)}
                    </time>
                    <div className="monitoring-history-http">
                      <span className="sr-only">HTTP </span>
                      <MonitoringBadge
                        tone={
                          sample.http?.online === true
                            ? "green"
                            : sample.http?.online === false
                              ? "red"
                              : "neutral"
                        }
                      >
                        {sample.http?.online === true
                          ? "Online"
                          : sample.http?.online === false
                            ? "Offline"
                            : "Unknown"}
                      </MonitoringBadge>
                      {responseSizeFlags[sample.http?.response_size_comparison?.status] && (
                        <MonitoringBadge tone="amber" dot={false}>
                          {responseSizeFlags[sample.http.response_size_comparison.status]}
                        </MonitoringBadge>
                      )}
                    </div>
                    <span
                      className={cn(
                        "monitoring-history-latency",
                        latColor(sample.http?.latency_ms),
                      )}
                    >
                      <span className="sr-only">Latency </span>
                      {sample.http?.latency_ms == null
                        ? "—"
                        : `${displayNumber(sample.http.latency_ms)} ms`}
                    </span>
                    <div className="monitoring-history-ssl">
                      <span className="monitoring-mobile-label">SSL </span>
                      <MonitoringBadge
                        tone={
                          sample.ssl?.valid === true
                            ? "green"
                            : sample.ssl?.valid === false
                              ? "red"
                              : "neutral"
                        }
                      >
                        {sample.ssl?.valid === true
                          ? "Valid"
                          : sample.ssl?.valid === false
                            ? "Invalid"
                            : "Unknown"}
                      </MonitoringBadge>
                    </div>
                    <span className="monitoring-history-grade">
                      <span className="monitoring-mobile-label">Grade </span>
                      <Pill
                        v={gradeV(sample.ssl?.grade)}
                        className="monitoring-grade-value"
                      >
                        {sample.ssl?.grade || "—"}
                      </Pill>
                    </span>
                    <span
                      className={cn(
                        "monitoring-history-days",
                        sample.ssl?.days_remaining < 30
                          ? "text-nw-danger-ink"
                          : "text-nw-text-secondary",
                      )}
                    >
                      <span className="sr-only">Sisa masa berlaku SSL </span>
                      {sample.ssl?.days_remaining == null
                        ? "—"
                        : `${sample.ssl.days_remaining} hari`}
                    </span>
                  </li>
                ))}
              </ol>
              {paginationControls}
            </section>
          )}
          {(!histData || histData.length === 0) && paginationControls}
            </Tabs.Content>
            <Tabs.Content value="timeline">
          <DomainTimeline key={domain} domain={domain} checkedAt={checked_at} />

            </Tabs.Content>
            <Tabs.Content value="incidents">
              <DomainIncidents domain={domain} checkedAt={checked_at} onIncident={onIncident} />
            </Tabs.Content>
            <Tabs.Content value="dns">
              <div className="noc-pair">
                <section className="monitoring-panel domain-data">
                  <h2>Resolusi DNS</h2>
                  <MonitoringFields rows={[
                    { label: "IP respons", value: dHttp?.resolved_ip || "Tidak tersedia" },
                    { label: "Durasi resolusi", value: Number.isFinite(detail.evidence?.timings_ms?.dns_ms)
                      ? displayNumber(detail.evidence.timings_ms.dns_ms) + " ms" : "Tidak diukur" },
                  ]} />
                </section>
                <section className="monitoring-panel domain-data">
                  <h2>Rekaman DNS</h2>
                  <MonitoringFields rows={[
                    { label: "DNS A", value: dnsRecordSummary(detail.dns_comparison?.a) },
                    { label: "DNS AAAA", value: dnsRecordSummary(detail.dns_comparison?.aaaa) },
                  ]} />
                </section>
              </div>
              <div className="sla-page domain-dns">
                <NetworkStageTrend domain={domain} period={jakartaMonth()} dnsOnly />
              </div>
            </Tabs.Content>
            <Tabs.Content value="ssl">
            <section
              className="monitoring-panel monitoring-technical-panel"
              aria-label="Sertifikat SSL dan TLS"
            >
              <div className="monitoring-panel-heading">
                <div className="monitoring-panel-title">
                  <Shield size={20} />
                  <h2>SSL / TLS</h2>
                </div>
                {dSsl?.grade && (
                  <MonitoringBadge tone={gradeV(dSsl.grade)}>
                    Grade {dSsl.grade}
                  </MonitoringBadge>
                )}
              </div>
              <p className="monitoring-section-description">
                Identitas dan enkripsi sertifikat
              </p>
              {!dSsl ? (
                <p className="monitoring-empty">
                  {detailLoading ? "Memuat sertifikat SSL…" : t.noData}
                </p>
              ) : (
                <>
                  {dSsl.warn_days != null && (
                    <p className="monitoring-section-description">
                      Peringatan SSL ≤ {dSsl.warn_days} hari · Kritis ≤ {dSsl.critical_days} hari
                    </p>
                  )}
                  {dSsl.days_remaining != null && (
                    <div className="monitoring-measure">
                      <div>
                        <span>Masa aktif sertifikat</span>
                        <strong
                          className={
                            sslV === "green"
                              ? "text-nw-success-ink"
                              : sslV === "amber"
                                ? "text-nw-warning"
                                : "text-nw-danger-ink"
                          }
                        >
                          {dSsl.days_remaining > 0
                            ? `${displayNumber(dSsl.days_remaining)} hari`
                            : t.daysLeft(dSsl.days_remaining)}
                        </strong>
                      </div>
                      <PBar
                        value={dSsl.days_remaining}
                        max={365}
                        v={sslV === "neutral" ? "blue" : sslV}
                      />
                    </div>
                  )}
                  <div className="noc-pair noc-certificate">
                    <section>
                      <h3>Identitas sertifikat</h3>
                      <MonitoringFields
                        rows={[
                          { label: "Nama umum (CN)", value: dSsl.subject },
                          { label: "Penerbit", value: dSsl.issuer },
                          {
                            label: "Berlaku hingga",
                            value: dSsl.expiry_date,
                            warn: sslV === "red" || sslV === "amber",
                          },
                          {
                            label: "Wildcard",
                            value: dSsl.wildcard ? t.statusActive : t.disabledLabel,
                          },
                        ]}
                      />
                    </section>
                    <section>
                      <h3>Enkripsi TLS</h3>
                      <MonitoringFields
                        rows={[
                          { label: "Protokol TLS", value: dSsl.tls_version },
                          {
                            label: "Cipher suite",
                            value: dSsl.cipher_suite,
                            spacious: true,
                          },
                          {
                            label: "Kekuatan cipher",
                            value: dSsl.cipher_bits
                              ? `${dSsl.cipher_bits} bit`
                              : null,
                          },
                        ]}
                      />
                      {dSsl.san_domains?.length > 0 && (
                        <div className="monitoring-san">
                          <h3>Nama alternatif subjek (SAN)</h3>
                          <div>
                            {dSsl.san_domains.map((name, index) => (
                              <MonitoringBadge
                                key={`${name}-${index}`}
                                tone="blue"
                                dot={false}
                              >
                                {name}
                              </MonitoringBadge>
                            ))}
                          </div>
                        </div>
                      )}
                    </section>
                  </div>
                  {dSsl.error && (
                    <p className="monitoring-notice tone-red">{dSsl.error}</p>
                  )}
                </>
              )}
            </section>
            </Tabs.Content>
            <Tabs.Content value="security">
              <section className="monitoring-panel domain-data">
                <div className="monitoring-panel-heading">
                  <h2>Pemindaian keamanan terakhir</h2>
                  <button className="monitoring-button" disabled={!security} onClick={() => setScanAttempt(value => value + 1)}>
                    <RefreshCw size={16} />Muat ulang
                  </button>
                </div>
                <p className="monitoring-section-description" role="status">{securityLabel}</p>
                {security?.data && <>
                  {security.data.completeness !== "complete" && <p className="monitoring-notice tone-amber">
                    Cakupan belum lengkap. Sebagian pemeriksaan belum dapat dipastikan.
                  </p>}
                  <MonitoringFields rows={[
                    { label: "Waktu pemindaian", value: security.data.scanned_at ? fmtDt(security.data.scanned_at) + " WIB" : "—" },
                    { label: "Skor", value: security.data.overall_score ?? "—" },
                  ]} />
                  <MonitoringFields rows={[
                    { label: "Header HTTP", value: security.data.headers?.grade ?? "—" },
                    { label: "Port terbuka", value: Array.isArray(security.data.ports?.open)
                      ? security.data.ports.open.map(item => item?.port ?? item).join(", ") || "Tidak teramati" : "—" },
                    { label: "Path diperiksa", value: security.data.paths?.scanned ?? "—" },
                    { label: "Temuan", value: security.data.summary?.total ?? security.data.issues?.length ?? "—" },
                  ]} />
                  {Array.isArray(security.data.issues) && <ul className="domain-findings">
                    {security.data.issues.map((issue, index) =>
                      <li key={index}><strong>{issue?.severity || "Info"}</strong>{issue?.message || issue?.category || "Tanpa keterangan"}</li>)}
                  </ul>}
                </>}
              </section>
            </Tabs.Content>
            <Tabs.Content value="config" forceMount={configVisited || undefined} hidden={section !== "config"}>
              {metadata ? <div className="dm-page domain-config">
                <DomainDetailPanel key={isAdmin ? "admin" : "viewer"} domain={metadata} entry={entry}
                  isAdmin={isAdmin} onSaved={onMetadataSaved} serviceTypeOptions={serviceTypes} />
              </div> : <p role="status">Konfigurasi domain tidak tersedia.</p>}
            </Tabs.Content>
          </Tabs.Root>
          <footer className="monitoring-footer">
            Badan Nasional Penanggulangan Bencana · AppMon v2.4.0
          </footer>
        </div>
      </ScrollArea>
      {onRemove && (
        <Dialog
          open={deleteOpen}
          onOpenChange={(open) => {
            if (!deleteState.busy) setDeleteOpen(open);
          }}
        >
          <DialogContent
            className="monitoring-delete-dialog"
            onEscapeKeyDown={(event) => {
              if (deleteState.busy) event.preventDefault();
            }}
            onPointerDownOutside={(event) => {
              if (deleteState.busy) event.preventDefault();
            }}
          >
            <DialogHeader className="monitoring-delete-heading">
              <DialogTitle><OverlayIcon size={19} aria-hidden="true" />Arsipkan domain?</DialogTitle>
              <DialogDescription>
                <strong>{domain}</strong> akan dikeluarkan dari pemantauan.
                Histori tetap tersimpan. Pemantauan dapat diaktifkan kembali dari Arsip Domain.
              </DialogDescription>
            </DialogHeader>
            {deleteState.error && (
              <p role="alert" className="monitoring-notice tone-red">
                <AlertCircle size={16} />
                {deleteState.error}
              </p>
            )}
            <DialogFooter className="monitoring-delete-actions">
              <button
                className="monitoring-button"
                disabled={deleteState.busy}
                onClick={() => setDeleteOpen(false)}
              >
                Batal
              </button>
              <button
                className="monitoring-button monitoring-button-danger"
                disabled={deleteState.busy}
                onClick={confirmRemove}
              >
                {deleteState.busy ? (
                  <RefreshCw size={18} className="animate-spin" />
                ) : (
                  <Archive size={18} />
                )}
                {deleteState.busy ? "Mengarsipkan…" : "Arsipkan domain"}
              </button>
            </DialogFooter>
          </DialogContent>
        </Dialog>
      )}
    </div>
  );
}
