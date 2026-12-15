import { useState, useEffect, useRef } from "react";
import {
  Globe,
  Shield,
  ShieldCheck,
  ShieldX,
  Award,
  ArrowLeft,
  ChevronRight,
  ChevronDown,
  TrendingUp,
  FileDown,
  RefreshCw,
  Trash2,
  Clock,
  Layers,
  Activity,
  Zap,
  ExternalLink,
  CheckCircle,
  AlertCircle,
  AlertTriangle,
  XCircle,
  PauseCircle,
} from "lucide-react";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { ScrollArea } from "@/components/ui/scroll-area";
import { cn } from "@/lib/utils";

import { T } from "../lib/i18n";
import { saveDownload } from "../lib/download";
import { api } from "../lib/api";
import { statusOf, sslDaysV, gradeV, fmtShort, fmtDt, monitoringFailure } from "../lib/helpers";
import { Pill } from "../components/ui/Pill";
import { PBar } from "../components/ui/PBar";
import { Sparkline } from "../components/ui/Sparkline";
import { LatencyChart } from "../components/LatencyChart";


export function DetailPage({
  entry,
  onBack,
  onRecheck,
  onRemove,
  config,
  lang,
}) {
  const t = T[lang] || T.EN || {};
  const [history, setHistory] = useState(null);
  const [statsSnapshot, setStatsSnapshot] = useState(null);
  const [pagination, setPagination] = useState({ domain: null, offset: 0 });
  const pageSize = 30;
  const [fullDetail, setFullDetail] = useState(null);
  const [hdrsOpen, setHdrsOpen] = useState(false);
  const [showTs, setShowTs] = useState(false);
  const [timelineDomain, setTimelineDomain] = useState(null);
  const timelineRef = useRef(null);
  useEffect(() => {
    if (timelineDomain === entry.domain && timelineRef.current) {
      timelineRef.current.scrollIntoView({ block: "start" });
      timelineRef.current.focus({ preventScroll: true });
    }
  }, [timelineDomain, entry.domain]);
  const [pdfState, setPdfState] = useState({ pending: false, error: "" });

  const { domain, ssl, checked_at } = entry;
  const offset = pagination.domain === domain ? pagination.offset : 0;
  const setOffset = update => setPagination(previous => ({ domain, offset: typeof update === "function" ? update(previous.domain === domain ? previous.offset : 0) : update }));
  const currentHistory = history?.domain === domain && history?.offset === offset && history?.checkedAt === checked_at ? history : null;
  const historyError = currentHistory?.error;
  const currentStats = statsSnapshot?.domain === domain && statsSnapshot?.checkedAt === checked_at ? statsSnapshot : null;
  const statsError = currentStats?.error;
  const currentDetail = fullDetail?.domain === domain && fullDetail?.checkedAt === checked_at ? fullDetail : null;
  const detailError = currentDetail?.error;
  const detailLoading = currentDetail === null;
  const histData = currentHistory?.data || null;
  const histStats = currentStats?.data;
  const status = entry._checking ? "checking" : entry.checked_at == null ? "never" : typeof entry.http?.online === "boolean" ? statusOf(entry) : "unknown";
  const paused = entry.monitoring_paused === true;
  const sslV = sslDaysV(ssl?.days_remaining);
  const statusLabel = {
    online: t.online,
    offline: t.offline,
    checking: t.checking,
    never: t.neverChecked,
    unknown: lang === "ID" ? "Belum diketahui" : "Unknown",
  }[status];
  const statusPill = {
    online: "green",
    offline: "red",
    checking: "blue",
    never: "neutral",
    unknown: "neutral",
  }[status];

  useEffect(() => {
    const controller = new AbortController();
    api.getHistory(domain, pageSize, { offset, with_total: true, signal: controller.signal })
      .then(data => { if (!controller.signal.aborted) setHistory({ domain, offset, checkedAt: checked_at, data: data.results || [], total: data.total }); })
      .catch(error => { if (!controller.signal.aborted) setHistory({ domain, offset, checkedAt: checked_at, data: null, error: error.message }); });
    return () => controller.abort();
  }, [domain, checked_at, offset]);
  useEffect(() => {
    const controller = new AbortController();
    api.getStats(domain, { signal: controller.signal })
      .then(data => { if (!controller.signal.aborted) setStatsSnapshot({ domain, checkedAt: checked_at, data }); })
      .catch(error => { if (!controller.signal.aborted) setStatsSnapshot({ domain, checkedAt: checked_at, data: null, error: error.message }); });
    return () => controller.abort();
  }, [domain, checked_at]);
  useEffect(() => {
    const controller = new AbortController();
    api.getResultDetail(domain, { signal: controller.signal })
      .then(data => { if (!controller.signal.aborted) setFullDetail({ domain, checkedAt: checked_at, data }); })
      .catch(error => { if (!controller.signal.aborted) setFullDetail({ domain, checkedAt: checked_at, data: null, error: error.status === 404 ? "Belum ada hasil pemeriksaan untuk domain ini." : error.message }); });
    return () => controller.abort();
  }, [domain, checked_at]);

  // Heavy sections read from the full object when it belongs to the current
  // domain, else fall back to the light summary (which hides fields it lacks).
  const detail = currentDetail?.data || entry;
  const dHttp = detail.http;
  const dSsl = detail.ssl;
  const failure = detail.evidence?.error_code || detail.error || dHttp?.error;

  const chartData = (histData || [])
    .filter((h) => h.http?.latency_ms != null)
    .map((h) => ({ ts: h.checked_at, latency_ms: h.http.latency_ms }))
    .slice(0, 50)
    .reverse();

  /* ── helpers ── */
  const latColor = (ms) =>
    ms == null
      ? "text-nw-text-secondary"
      : ms < 200
        ? "text-nw-success-ink"
        : ms < 600
          ? "text-nw-warning"
          : "text-nw-danger-ink";

  return (
    <ScrollArea className="h-full custom-scrollbar">
      <div className="p-4 sm:p-8 space-y-6">
        {/* ── Breadcrumb & Actions ── */}
        <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4">
          <div className="flex items-center gap-3">
            <button
              onClick={onBack}
              aria-label={t.back || "Back to dashboard"}
              className="w-9 h-9 flex items-center justify-center rounded-sm border border-nw-border text-nw-text-secondary hover:text-nw-primary-ink hover:border-nw-primary transition-all"
              style={{ background: "rgba(255,255,255,0.03)" }}
            >
              <ArrowLeft size={16} />
            </button>
            <div className="flex items-center gap-1.5">
              <span className="text-sm text-nw-text-secondary">
                {t.dashboard}
              </span>
              <ChevronRight size={13} className="text-nw-border-strong" />
              <span className="text-sm font-semibold text-nw-text truncate max-w-xs">
                {domain}
              </span>
            </div>
          </div>

          <div className="flex items-center gap-2 flex-wrap">
            <button
              onClick={() => setShowTs((p) => !p)}
              className={cn(
                "flex items-center gap-2 px-3 py-2 rounded-sm text-xs font-medium transition-all border",
                showTs
                  ? "bg-nw-primary/15 border-nw-primary/30 text-nw-primary-ink"
                  : "border-nw-border text-nw-text-secondary hover:text-nw-text hover:border-nw-border-strong",
              )}
              style={{
                background: showTs ? undefined : "rgba(255,255,255,0.03)",
              }}
            >
              <TrendingUp size={13} />
              {showTs ? t.closeAnalytics : t.openAnalytics}
            </button>

            <button
              disabled={pdfState.pending} title="100 observasi terbaru untuk domain ini"
              onClick={async () => { setPdfState({ pending: true, error: "" }); try { const blob = await api.exportPdf(domain); saveDownload(blob, "AppMon-Monitoring.pdf"); setPdfState({ pending: false, error: "" }); } catch (e) { setPdfState({ pending: false, error: e.message }); } }}
              className="flex items-center gap-2 px-3 py-2 rounded-sm border border-nw-border text-xs font-medium text-nw-text-secondary hover:text-nw-text hover:border-nw-border-strong transition-all"
              style={{ background: "rgba(255,255,255,0.03)" }}
            >
              <FileDown size={13} />
              {pdfState.pending ? "Menyiapkan…" : t.exportPdfBtn}
            </button>

            {onRecheck && (
              <button
                onClick={onRecheck}
                disabled={status === "checking"}
                className={cn(
                  "flex items-center gap-2 px-3 py-2 rounded-sm text-xs font-medium border transition-all",
                  status === "checking"
                    ? "opacity-40 cursor-not-allowed border-nw-border text-nw-text-muted"
                    : "bg-nw-success/10 border-nw-success/20 text-nw-success-ink hover:bg-nw-success/20",
                )}
              >
                <RefreshCw
                  size={13}
                  className={cn(status === "checking" && "animate-spin")}
                />
                {status === "checking" ? t.checking : t.recheckBtn}
              </button>
            )}

            {onRemove && (
              <button
                onClick={onRemove}
                className="flex items-center gap-2 px-3 py-2 rounded-sm bg-nw-danger/10 border border-nw-danger/20 text-nw-danger-ink text-xs font-medium hover:bg-nw-danger/20 transition-all"
              >
                <Trash2 size={13} />
                {t.deleteBtn}
              </button>
            )}
          </div>
        </div>

        {entry.stale && <Alert><AlertDescription>Hasil tersimpan sudah lama; menunggu pemeriksaan terbaru.</AlertDescription></Alert>}
        {typeof failure === "string" && failure && <p role="status" className="text-sm text-nw-danger-ink">{monitoringFailure(detail) || failure} · {failure}{detail.evidence?.failure_stage ? ` · ${detail.evidence.failure_stage}` : ""}</p>}
        {entry._checking && <p role="status" className="text-sm text-nw-primary-ink">Pemeriksaan diterima dan sedang menunggu hasil tersimpan.</p>}
        {detailLoading && <p role="status" className="text-sm text-nw-text-secondary">Memuat detail…</p>}
        {detailError && <Alert role="alert"><AlertDescription>{detailError}</AlertDescription></Alert>}
        {statsError && <p role="alert" className="text-sm text-nw-danger-ink">Statistik tidak tersedia: {statsError}</p>}
        {/* ── Identity Hero ── */}
        <div className="nw-card p-6 sm:p-8 relative overflow-hidden">
          <div
            className="absolute top-0 right-0 w-80 h-80 pointer-events-none"
            style={{
              background:
                "radial-gradient(circle, rgba(60,80,224,0.06) 0%, transparent 70%)",
            }}
          />

          <div className="flex flex-col lg:flex-row items-start lg:items-center gap-8 relative z-10">
            <div
              className={cn(
                "w-16 h-16 rounded-md flex items-center justify-center flex-shrink-0 transition-all duration-300",
                status === "online"
                  ? "bg-nw-success/15 border border-nw-success/25 text-nw-success-ink"
                  : status === "offline"
                    ? "bg-nw-danger/15 border border-nw-danger/25 text-nw-danger-ink"
                    : "bg-nw-primary/15 border border-nw-primary/25 text-nw-primary-ink",
              )}
            >
              <Globe size={28} />
            </div>

            <div className="flex-1 min-w-0 space-y-3">
              <div>
                <h1 className="text-2xl font-bold text-nw-text tracking-tight mb-2">
                  {domain}
                </h1>
                <div className="flex flex-wrap items-center gap-2">
                  <Pill v={statusPill} className="gap-1.5">
                    <span
                      className={cn(
                        "w-1.5 h-1.5 rounded-full",
                        status === "online"
                          ? "bg-nw-success animate-pulse"
                          : status === "never"
                            ? "bg-nw-text-muted"
                            : "bg-nw-danger",
                      )}
                    />
                    {statusLabel}
                  </Pill>
                  {paused && (
                    <Pill v="neutral" className="gap-1.5">
                      <PauseCircle size={12} />
                      {t.paused}
                    </Pill>
                  )}
                  {ssl?.valid != null && (
                    <Pill v={ssl.valid ? "green" : "red"}>
                      {ssl.valid ? (
                        <ShieldCheck size={12} />
                      ) : (
                        <ShieldX size={12} />
                      )}
                      {ssl.valid ? t.sslValidLabel : t.sslWarningLabel}
                    </Pill>
                  )}
                  {dHttp?.server && (
                    <Pill v="neutral">
                      <Layers size={12} />
                      {dHttp.server}
                    </Pill>
                  )}
                </div>
              </div>
              <p className="text-xs text-nw-text-muted">
                {status === "never" ? (
                  <span className="text-nw-text-secondary font-medium">
                    {t.neverChecked}
                  </span>
                ) : (
                  <>
                    {paused ? t.lastCheckedBeforePause : t.lastCheckLabel} ·{" "}
                    <span className="text-nw-text-secondary font-medium">
                      {fmtShort(checked_at)} WIB
                    </span>
                  </>
                )}
              </p>
            </div>

            {histStats && (
              <div className="flex gap-8 lg:border-l lg:border-nw-border lg:pl-8">
                {[
                  {
                    val: histStats.uptime_pct == null ? "—" : `${histStats.uptime_pct}%`,
                    lbl: "Sampel online",
                    col:
                      histStats.uptime_pct >= 90
                        ? "text-nw-success-ink"
                        : histStats.uptime_pct >= 70
                          ? "text-nw-warning"
                          : "text-nw-danger-ink",
                    icon: Activity,
                  },
                  {
                    val: histStats.avg_latency == null ? "—" : `${histStats.avg_latency}ms`,
                    lbl: t.avgLatency,
                    col: "text-nw-primary-ink",
                    icon: Zap,
                  },
                  {
                    val: histStats.total ?? 0,
                    lbl: t.total,
                    col: "text-nw-text",
                    icon: RefreshCw,
                  },
                ].map(({ val, lbl, col, ...item }) => { const Icon = item.icon; return (
                  <div key={lbl} className="text-center">
                    <div className={cn("text-2xl font-bold tabular-nums", col)}>
                      {val}
                    </div>
                    <div className="flex items-center justify-center gap-1 mt-1">
                      <Icon size={10} className="text-nw-text-muted" />
                      <span className="text-[10px] text-nw-text-muted uppercase tracking-wider">
                        {lbl}
                      </span>
                    </div>
                  </div>
                ); })}
              </div>
            )}
          </div>
        </div>

        {/* ── Analytics Chart ── */}
        {showTs && (
          <div className="animate-in fade-in slide-in-from-top-2 duration-300">
            <LatencyChart
              data={chartData}
              lang={lang}
              baseline={histStats?.avg_latency}
              config={config}
            />
          </div>
        )}

        {pdfState.error && <p role="alert" className="nw-card p-4 text-sm">{pdfState.error}</p>}
        {timelineDomain === domain && <section ref={timelineRef} tabIndex={-1} id="history-timeline" aria-label={t.visualTimeline} className="nw-card p-5 space-y-4 scroll-mt-4 focus:outline focus:outline-2 focus:outline-nw-primary">
          <div className="flex flex-wrap items-center justify-between gap-3"><h2 className="font-semibold">{t.visualTimeline}</h2><button className="nw-btn-secondary" onClick={() => setTimelineDomain(null)}>{lang === "ID" ? "Tutup timeline" : "Close timeline"}</button></div>
          <p className="text-sm text-nw-text-secondary">{lang === "ID" ? "Sampel pada halaman histori ini, dari terlama ke terbaru. Celah antar sampel tidak membuktikan uptime." : "Samples on this history page, oldest to newest. Gaps between samples do not establish uptime."}</p>
          {historyError ? <p role="alert">{historyError}</p> : histData == null ? <p role="status">{lang === "ID" ? "Memuat timeline…" : "Loading timeline…"}</p> : histData.length === 0 ? <p>{lang === "ID" ? "Belum ada sampel pada halaman ini." : "No samples on this page."}</p> : <ol className="flex gap-3 overflow-x-auto pb-3" aria-label={lang === "ID" ? "Sampel histori" : "History samples"}>
            {[...histData].reverse().map((sample, index) => <li key={`${sample.checked_at}-${index}`} className="shrink-0 border border-nw-border rounded-md p-3 space-y-2 text-xs">
              <time dateTime={sample.checked_at} className="block">{fmtDt(sample.checked_at)}</time>
              <Pill v={sample.http?.online === true ? "green" : sample.http?.online === false ? "red" : "neutral"}>{sample.http?.online === true ? "Online" : sample.http?.online === false ? "Offline" : "Unknown"}</Pill>
              <p>{sample.http?.latency_ms == null ? "—" : `${sample.http.latency_ms} ms`}</p>
            </li>)}
          </ol>}
        </section>}

        {/* ── Detail Grid — HTTP + SSL ── */}
        <div className="grid grid-cols-1 md:grid-cols-2 gap-5">
          {/* HTTP Card */}
          <div className="nw-card p-6 flex flex-col h-full">
            <div className="flex items-center justify-between mb-5">
              <div className="flex items-center gap-3">
                <div className="w-9 h-9 rounded-sm bg-nw-primary/15 border border-nw-primary/20 flex items-center justify-center">
                  <Globe size={16} className="text-nw-primary-ink" />
                </div>
                <div>
                  <h3 className="text-sm font-semibold text-nw-text">
                    {t.httpSection}
                  </h3>
                  <p className="text-[12px] text-nw-text-muted">
                    {t.httpSectionSub}
                  </p>
                </div>
              </div>
              {dHttp && (
                <Pill v={dHttp.online === true ? "green" : dHttp.online === false ? "red" : "neutral"}>
                  {dHttp.status_code ?? (dHttp.online === false ? "OFFLINE" : "Unknown")}
                </Pill>
              )}
            </div>

            {!dHttp ? (
              <div className="flex-1 flex flex-col items-center justify-center py-10 ">
                <div className="w-10 h-10 rounded-full border-2 border-dashed border-nw-border-strong animate-spin" />
                <p className="text-xs text-nw-text-muted mt-3 uppercase tracking-wider">
                  {t.noData}
                </p>
              </div>
            ) : (
              <div className="space-y-4 flex-1">
                {dHttp.latency_ms != null && (
                  <div
                    className="p-4 rounded-sm border border-nw-border"
                    style={{ background: "rgba(255,255,255,0.02)" }}
                  >
                    <div className="flex justify-between items-center mb-2">
                      <span className="text-xs text-nw-text-secondary">
                        {t.transLatency}
                      </span>
                      <span
                        className={cn(
                          "text-xs font-semibold tabular-nums",
                          latColor(dHttp.latency_ms),
                        )}
                      >
                        {dHttp.latency_ms}ms
                      </span>
                    </div>
                    <PBar
                      value={dHttp.latency_ms}
                      max={1000}
                      v={
                        dHttp.latency_ms < 200
                          ? "green"
                          : dHttp.latency_ms < 600
                            ? "amber"
                            : "red"
                      }
                    />
                  </div>
                )}

                <div className="divide-y divide-nw-border">
                  {[
                    {
                      label: t.httpVersion,
                      value: dHttp.http_version,
                      hl: true,
                    },
                    { label: t.webServer, value: dHttp.server },
                    { label: t.mimeType, value: dHttp.content_type },
                    {
                      label: t.payloadSize,
                      value: dHttp.response_size_bytes
                        ? `${(dHttp.response_size_bytes / 1024).toFixed(1)} KB`
                        : null,
                    },
                    {
                      label: t.hopCount,
                      value:
                        dHttp.redirect_count !== 0 ? dHttp.redirect_count : null,
                    },
                    { label: t.finalTarget, value: dHttp.final_url, url: true },
                  ].map(
                    (row, i) =>
                      row.value !== null &&
                      row.value !== undefined &&
                      row.value !== "" && (
                        <div
                          key={i}
                          className="flex justify-between items-center py-2.5"
                        >
                          <span className="text-[12px] text-nw-text-secondary">
                            {row.label}
                          </span>
                          {row.url ? (
                            <a
                              href={row.value}
                              target="_blank"
                              rel="noreferrer"
                              className="flex items-center gap-1 text-xs text-nw-primary-ink hover:underline truncate max-w-[180px]"
                            >
                              {row.value} <ExternalLink size={10} />
                            </a>
                          ) : (
                            <span
                              className={cn(
                                "text-[12px] font-medium text-right truncate max-w-[180px]",
                                row.hl
                                  ? "text-nw-primary-ink"
                                  : "text-nw-text-tertiary",
                              )}
                            >
                              {row.value}
                            </span>
                          )}
                        </div>
                      ),
                  )}
                </div>

                {dHttp.note && (
                  <div
                    className="p-3 rounded-sm text-xs text-nw-warning border border-nw-warning/20"
                    style={{ background: "rgba(245,158,11,0.06)" }}
                  >
                    {dHttp.note}
                  </div>
                )}
                {dHttp.error && (
                  <div
                    className="p-3 rounded-sm text-xs text-nw-danger-ink border border-nw-danger/20"
                    style={{ background: "rgba(239,68,68,0.06)" }}
                  >
                    {dHttp.error}
                  </div>
                )}
              </div>
            )}
          </div>

          {/* SSL Card */}
          <div className="nw-card p-6 flex flex-col h-full">
            <div className="flex items-center justify-between mb-5">
              <div className="flex items-center gap-3">
                <div className="w-9 h-9 rounded-sm bg-nw-success/15 border border-nw-success/20 flex items-center justify-center">
                  <Shield size={16} className="text-nw-success-ink" />
                </div>
                <div>
                  <h3 className="text-sm font-semibold text-nw-text">
                    {t.sslSection}
                  </h3>
                  <p className="text-[12px] text-nw-text-muted">
                    {t.sslSectionSub}
                  </p>
                </div>
              </div>
              {dSsl?.grade && (
                <Pill v={gradeV(dSsl.grade)}>Grade {dSsl.grade}</Pill>
              )}
            </div>

            {!dSsl ? (
              <div className="flex-1 flex flex-col items-center justify-center py-10 ">
                <div className="w-10 h-10 rounded-full border-2 border-dashed border-nw-border-strong animate-spin" />
                <p className="text-xs text-nw-text-muted mt-3 uppercase tracking-wider">
                  {t.noData}
                </p>
              </div>
            ) : (
              <div className="space-y-4 flex-1">
                {dSsl.days_remaining != null && (
                  <div
                    className="p-4 rounded-sm border border-nw-border"
                    style={{ background: "rgba(255,255,255,0.02)" }}
                  >
                    <div className="flex justify-between items-center mb-2">
                      <span className="text-xs text-nw-text-secondary">
                        {t.certLifetime}
                      </span>
                      <span
                        className={cn(
                          "text-xs font-semibold tabular-nums",
                          sslV === "green"
                            ? "text-nw-success-ink"
                            : sslV === "amber"
                              ? "text-nw-warning"
                              : "text-nw-danger-ink",
                        )}
                      >
                        {t.daysLeft(dSsl.days_remaining)}
                      </span>
                    </div>
                    <PBar
                      value={dSsl.days_remaining}
                      max={365}
                      v={sslV === "neutral" ? "blue" : sslV}
                    />
                  </div>
                )}

                <div className="divide-y divide-nw-border">
                  {[
                    { label: t.commonName, value: dSsl.subject, hl: true },
                    { label: t.issuerAuthority, value: dSsl.issuer },
                    {
                      label: t.validUntil,
                      value: dSsl.expiry_date,
                      warn: sslV === "red" || sslV === "amber",
                    },
                    { label: t.protoEngine, value: dSsl.tls_version, hl: true },
                    { label: t.cipherSuite, value: dSsl.cipher_suite },
                    {
                      label: t.bitStrength,
                      value: dSsl.cipher_bits ? `${dSsl.cipher_bits} bit` : null,
                    },
                    {
                      label: t.wildcardLabel,
                      value: dSsl.wildcard ? t.statusActive : t.disabledLabel,
                    },
                  ].map(
                    (row, i) =>
                      row.value && (
                        <div
                          key={i}
                          className="flex justify-between items-center py-2.5"
                        >
                          <span className="text-[12px] text-nw-text-secondary">
                            {row.label}
                          </span>
                          <span
                            className={cn(
                              "text-[12px] font-medium text-right truncate max-w-[180px]",
                              row.hl
                                ? "text-nw-success-ink"
                                : row.warn
                                  ? "text-nw-danger-ink"
                                  : "text-nw-text-tertiary",
                            )}
                          >
                            {row.value}
                          </span>
                        </div>
                      ),
                  )}
                </div>

                {dSsl.san_domains?.length > 0 && (
                  <div>
                    <p className="text-[10px] text-nw-text-muted uppercase tracking-wider mb-2">
                      {t.sanLabel}
                    </p>
                    <div className="flex flex-wrap gap-1.5 max-h-24 overflow-y-auto">
                      {dSsl.san_domains.map((d) => (
                        <span
                          key={d}
                          className="text-[10px] px-2 py-0.5 rounded-sm font-medium"
                          style={{
                            background: "rgba(60,80,224,0.1)",
                            color: "rgb(var(--nw-primary-ink-rgb))",
                          }}
                        >
                          {d}
                        </span>
                      ))}
                    </div>
                  </div>
                )}

                {dSsl.error && (
                  <div
                    className="p-3 rounded-sm text-xs text-nw-danger-ink border border-nw-danger/20"
                    style={{ background: "rgba(239,68,68,0.06)" }}
                  >
                    {dSsl.error}
                  </div>
                )}
              </div>
            )}
          </div>
        </div>

        {/* ── Response Headers ── */}
        {dHttp?.headers && Object.keys(dHttp.headers).length > 0 && (
          <div className="nw-card overflow-hidden">
            <button
              onClick={() => setHdrsOpen((p) => !p)}
              className="w-full flex items-center justify-between p-5 hover:bg-white/[0.03] transition-colors"
            >
              <div className="flex items-center gap-3">
                <div className="w-9 h-9 rounded-sm bg-nw-primary/10 border border-nw-primary/20 flex items-center justify-center">
                  <Layers size={15} className="text-nw-primary-ink" />
                </div>
                <div className="text-left">
                  <span className="text-sm font-semibold text-nw-text">
                    {t.securityHeadersTitle}
                  </span>
                  <p className="text-[12px] text-nw-text-muted mt-0.5">
                    {t.responseHeadersCount
                      ? t.responseHeadersCount(Object.keys(dHttp.headers).length)
                      : `Response headers (${Object.keys(dHttp.headers).length})`}
                  </p>
                </div>
              </div>
              <div
                className={cn(
                  "w-8 h-8 rounded-sm flex items-center justify-center border border-nw-border transition-transform duration-300",
                  hdrsOpen && "rotate-180",
                )}
                style={{ background: "rgba(255,255,255,0.04)" }}
              >
                <ChevronDown size={15} className="text-nw-text-muted" />
              </div>
            </button>

            <div
              className={cn(
                "transition-all duration-300 overflow-hidden border-t border-nw-border",
                hdrsOpen ? "max-h-[2000px] opacity-100" : "max-h-0 opacity-0",
              )}
            >
              <div className="p-5 grid grid-cols-1 lg:grid-cols-2 gap-x-10 gap-y-0">
                {Object.entries(dHttp.headers).map(([k, v]) => (
                  <div
                    key={k}
                    className="flex justify-between items-start gap-4 py-2.5 border-b border-nw-border last:border-0"
                  >
                    <span className="text-[14px] font-medium text-nw-primary-ink shrink-0">
                      {k}
                    </span>
                    <span className="text-[12px] text-nw-text-secondary text-right leading-relaxed break-all max-w-[60%]">
                      {v}
                    </span>
                  </div>
                ))}
              </div>
            </div>
          </div>
        )}

        {/* ── History Log ── */}
        {historyError && <Alert role="alert"><AlertDescription>Histori gagal dimuat: {historyError}</AlertDescription></Alert>}
        {!historyError && histData === null && <p role="status" className="text-sm text-nw-text-secondary">Memuat histori…</p>}
        {!historyError && histData?.length === 0 && <p className="nw-card p-4 text-sm text-nw-text-secondary">Belum ada histori pada halaman ini.</p>}
        {histData && histData.length > 0 && (
          <div className="nw-card overflow-hidden">
            <div
              className="p-5 border-b border-nw-border flex items-center justify-between"
              style={{ background: "rgba(255,255,255,0.02)" }}
            >
              <div className="flex items-center gap-3">
                <div
                  className="w-9 h-9 rounded-sm border border-nw-border flex items-center justify-center"
                  style={{ background: "rgba(255,255,255,0.04)" }}
                >
                  <Clock size={15} className="text-nw-text-secondary" />
                </div>
                <div>
                  <h3 className="text-sm font-semibold text-nw-text">
                    {t.history}
                  </h3>
                  <p className="text-[10px] text-nw-text-muted mt-0.5">
                    {t.lastRecords(histData.length)}
                  </p>
                </div>
              </div>
              <button
                aria-controls="history-timeline"
                aria-expanded={timelineDomain === domain}
                onClick={() => setTimelineDomain(domain)}
                className="text-xs text-nw-primary-ink hover:underline flex items-center gap-1"
              >
                {t.visualTimeline}{" "}
                <ArrowLeft size={11} className="rotate-180" />
              </button>
            </div>

            <div className="overflow-x-auto custom-scrollbar">
              <div className="min-w-0 sm:min-w-[760px]">
                <div
                  className="grid grid-cols-[1fr,100px] sm:grid-cols-[1fr,90px,110px,90px,90px,90px] gap-3 px-4 sm:px-5 py-3 border-b border-nw-border text-[10px] font-medium text-nw-text-muted uppercase tracking-wider"
                  style={{ background: "rgba(255,255,255,0.02)" }}
                >
                  <span>{t.time}</span>
                  <span className="hidden sm:inline text-center">HTTP</span>
                  <span className="text-center">{t.latency}</span>
                  <span className="hidden sm:inline text-center">SSL</span>
                  <span className="hidden sm:inline text-center">
                    {t.grade}
                  </span>
                  <span className="hidden sm:inline text-center">
                    {t.daysRemaining}
                  </span>
                </div>
                <div className="divide-y divide-nw-border">
                  {histData.map((h, i) => (
                    <div
                      key={i}
                      className="grid grid-cols-[1fr,100px] sm:grid-cols-[1fr,90px,110px,90px,90px,90px] gap-3 px-4 sm:px-5 py-3 items-center hover:bg-white/[0.02] transition-colors"
                    >
                      <span className="text-xs text-nw-text-secondary font-mono truncate">
                        {fmtDt(h.checked_at)}
                      </span>
                      <div className="hidden sm:flex justify-center">
                        <Pill
                          v={h.http?.online === true ? "green" : h.http?.online === false ? "red" : "neutral"}
                          className="text-[10px] py-0"
                        >
                          {h.http?.online === true ? "OK" : h.http?.online === false ? "ERR" : "Unknown"}
                        </Pill>
                      </div>
                      <span
                        className={cn(
                          "text-xs tabular-nums text-center font-medium",
                          latColor(h.http?.latency_ms),
                        )}
                      >
                        {h.http?.latency_ms != null ? `${h.http.latency_ms}ms` : "—"}
                      </span>
                      <div className="hidden sm:flex justify-center">
                        <Pill
                          v={h.ssl?.valid === true ? "green" : h.ssl?.valid === false ? "red" : "neutral"}
                          className="text-[10px] py-0"
                        >
                          {h.ssl?.valid === true ? "VLD" : h.ssl?.valid === false ? "INV" : "Unknown"}
                        </Pill>
                      </div>
                      <div className="hidden sm:flex justify-center">
                        <Pill
                          v={gradeV(h.ssl?.grade)}
                          className="text-[10px] py-0 font-mono"
                        >
                          {h.ssl?.grade || "—"}
                        </Pill>
                      </div>
                      <span
                        className={cn(
                          "hidden sm:inline text-xs tabular-nums text-center",
                          h.ssl?.days_remaining < 30
                            ? "text-nw-danger-ink"
                            : "text-nw-text-secondary",
                        )}
                      >
                        {h.ssl?.days_remaining ?? "—"}d
                      </span>
                    </div>
                  ))}
                </div>
              </div>
            </div>
          </div>
        )}

        <div className="flex items-center gap-3 text-sm">
          <button className="nw-btn-secondary disabled:opacity-40" disabled={offset === 0 || histData === null} onClick={() => setOffset(value => Math.max(0, value - pageSize))}>Sebelumnya</button>
          <span>Halaman {Math.floor(offset / pageSize) + 1}{Number.isFinite(currentHistory?.total) ? ` · ${currentHistory.total} hasil` : ""}</span>
          <button className="nw-btn-secondary disabled:opacity-40" disabled={histData === null || histData.length < pageSize || offset + pageSize > 100000 || (Number.isFinite(currentHistory?.total) && offset + pageSize >= currentHistory.total)} onClick={() => setOffset(value => value + pageSize)}>Berikutnya</button>
        </div>
        {/* Footer */}
        <div className="py-8 border-t border-nw-border flex flex-col items-center gap-3">
          <div className="flex gap-2">
            {["bg-nw-primary/30", "bg-nw-success/30", "bg-purple-500/30"].map(
              (c, i) => (
                <div key={i} className={`w-1 h-3 rounded-full ${c}`} />
              ),
            )}
          </div>
          <div className="text-center space-y-1">
            <p className="text-[10px] text-nw-text-muted uppercase tracking-widest">
              Badan Nasional Penanggulangan Bencana
            </p>
            <div className="flex items-center justify-center gap-2 mt-1">
              <span
                className="text-[10px] px-2 py-0.5 rounded-sm"
                style={{ background: "rgba(16,185,129,0.1)", color: "rgb(var(--nw-success-ink-rgb))" }}
              >
                NetWatch v2.4.0
              </span>
            </div>
          </div>
        </div>
      </div>
    </ScrollArea>
  );
}
