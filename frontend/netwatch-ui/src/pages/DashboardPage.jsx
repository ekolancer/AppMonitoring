import { useMemo, useState, useEffect } from "react";
import { IncidentSummary } from "../components/IncidentSummary";
import { MonitoringEngineHealth } from "../components/MonitoringEngineHealth";
import {
  RefreshCw, Satellite, Zap, LayoutGrid, List, SlidersHorizontal,
  CircleCheck, CircleX, Info, TriangleAlert
} from "lucide-react";
import {
  AreaChart, Area, XAxis, YAxis, CartesianGrid,
  Tooltip, ResponsiveContainer
} from "recharts";
import { ScrollArea } from "@/components/ui/scroll-area";
import { cn } from "@/lib/utils";
import { T } from "../lib/i18n";
import { api } from "../lib/api";
import { isCurrentObservation } from "../lib/observation-freshness.js";
import { dashboardSummary, sslStatus } from "../lib/dashboard-summary.js";
import { domainHealthLabels } from "../lib/helpers.js";
import { GlobalTrend } from "../components/GlobalTrend";
import { MonitorRow } from "../components/MonitorRow";
import { TagFilterBar } from "../components/TagFilter";
import { useTagFilter } from "../components/useTagFilter";
import { groupDomains } from "../lib/domain-groups";

function StatusBreakdown({ categories, label }) {
  return <>
    <dl className="dashboard-status-badges">
      {categories.map(({ name, count, tone, icon: Icon, range }) => (
        <div key={name} className="dashboard-status-badge" data-tone={tone}>
          <dt>{name}{range && <> · {range}</>}</dt>
          <dd><Icon size={15} aria-hidden="true" />{count}</dd>
        </div>
      ))}
    </dl>
    <div className="dashboard-status-bar" role="img" aria-label={label}>
      {categories.filter(({ count }) => count > 0).map(({ name, count, tone }) =>
        <span key={name} data-tone={tone} style={{ flexGrow: count }} />)}
    </div>
  </>;
}

function SummaryPanel({ title, counts, labels }) {
  return (
    <section className="dashboard-panel" aria-label={title}>
      <header className="dashboard-panel-heading"><h2>{title}</h2></header>
      <dl className="grid sm:grid-cols-2 gap-x-6 gap-y-2 px-5 py-4 text-sm">
        {Object.entries(counts).map(([key, count]) => (
          <div key={key} className="flex items-baseline justify-between gap-2">
            <dt className="text-nw-text-secondary">{labels[key]}</dt>
            <dd className="font-semibold tabular-nums">{count}</dd>
          </div>
        ))}
      </dl>
    </section>
  );
}

export function DashboardPage({
  entries: results, onIncident, onSelect, onRecheck, onRemove, recheckAll, onAddDomain,
  filter, schedStatus, config, }) {
  const t = T.ID;
  const warnDays = config?.ssl_warn_days ?? 30;
  const criticalDays = config?.ssl_critical_days ?? 7;
  const [activeTag, setActiveTag] = useState(null);
  const [groupBy, setGroupBy] = useState("none");
  const [layout, setLayout] = useState(() => { try { return localStorage.getItem("appmon-dashboard-layout") === "list" ? "list" : "cards"; } catch { return "cards"; } });
  const [sortOrder, setSortOrder] = useState(() => { try { return localStorage.getItem("appmon-dashboard-sort") === "desc" ? "desc" : "asc"; } catch { return "asc"; } });
  const [trendError, setTrendError] = useState(null);
  const [trend, setTrend] = useState(null); // null = loading, [] = no data, [...] = real points

  const stats = useMemo(() => dashboardSummary(results, warnDays, criticalDays), [results, warnDays, criticalDays]);
  const { entries, ssl, coverage, security } = stats;
  const statusFiltered = useMemo(() => {
    let list = entries;
    if (filter === "online") list = list.filter((e) => e.http?.online === true && isCurrentObservation(e));
    if (filter === "offline") list = list.filter((e) => e.http?.online === false && isCurrentObservation(e));
    if (filter === "ssl-warn") list = list.filter(e => ["critical", "invalid", "warning"].includes(sslStatus(e, warnDays, criticalDays)));
    return list;
  }, [entries, filter, warnDays, criticalDays]);

  const { filtered: tagFiltered } = useTagFilter(statusFiltered, activeTag);
  const filtered = useMemo(() => [...tagFiltered].sort((a, b) => {
    const result = a.domain.localeCompare(b.domain, undefined, { numeric: true, sensitivity: "base" });
    return sortOrder === "asc" ? result : -result;
  }), [tagFiltered, sortOrder]);
  const groups = useMemo(() => groupDomains(filtered, groupBy), [filtered, groupBy]);
  const setDashboardLayout = (value) => { setLayout(value); try { localStorage.setItem("appmon-dashboard-layout", value); } catch { /* Layout still works for this session. */ } };
  const setDashboardSort = (value) => { setSortOrder(value); try { localStorage.setItem("appmon-dashboard-sort", value); } catch { /* Sort still works for this session. */ } };

  const sslWarn = ssl.warning + ssl.critical + ssl.invalid;
  const observed = stats.online + stats.offline;
  const refreshFailed = entries.some((entry) => entry.refreshFailed);
  const uptime = observed > 0 ? (stats.online / observed) * 100 : null;
  const [healthLabel, healthTone] = uptime === null ? [refreshFailed ? "Gagal memperbarui" : "Status belum diketahui", "unknown"]
    : uptime > 90 ? ["Healthy", "healthy"]
    : uptime > 75 ? ["Degraded", "degraded"]
    : uptime > 50 ? ["Unstable", "unstable"]
    : ["Critical / Major Outage", "critical"];
  const autoScanStatus = schedStatus?.enabled == null ? "Belum diketahui"
    : schedStatus.enabled ? "Aktif" : "Dijeda";
  const uptimeDisplay = uptime === null ? "—" : `${uptime.toLocaleString("id-ID", { maximumFractionDigits: 1 })}%`;
  const avgLat = useMemo(() => {
    let sum = 0;
    let count = 0;
    for (const e of entries) {
      if (isCurrentObservation(e) && Number.isFinite(e.http?.latency_ms)) {
        sum += e.http.latency_ms;
        count += 1;
      }
    }
    return count ? Math.round(sum / count) : null;
  }, [entries]);

  // OPT-010: real fleet latency trend from /history (no synthetic data).
  // Downsamples the most recent cross-domain checks into up to 12 time buckets.
  useEffect(() => {
    let dead = false;
    const controller = new AbortController();
    (async () => {
      try {
        const res = await api.getHistory(null, 500, { signal: controller.signal });
        if (dead) return;
        const stamped = (res?.results || [])
          .filter((r) => Number.isFinite(r.http?.latency_ms))
          .map((r) => ({ ts: new Date(r.checked_at).getTime(), lat: r.http.latency_ms }))
          .filter((x) => Number.isFinite(x.ts));
        if (!stamped.length) { setTrend([]); return; }
        const minTs = Math.min(...stamped.map((x) => x.ts));
        const maxTs = Math.max(...stamped.map((x) => x.ts));
        const span = maxTs - minTs;
        const NB = 12;
        const bucketMs = span > 0 ? Math.ceil(span / NB) : 1;
        const buckets = new Map();
        for (const { ts, lat } of stamped) {
          const idx = span > 0 ? Math.min(NB - 1, Math.floor((ts - minTs) / bucketMs)) : 0;
          const b = buckets.get(idx) || { sum: 0, count: 0 };
          b.sum += lat;
          b.count += 1;
          buckets.set(idx, b);
        }
        const lastBucket = Math.max(...buckets.keys());
        const points = Array.from({ length: lastBucket + 1 }, (_, index) => {
          const bucket = buckets.get(index);
          return {
            ts: minTs + index * bucketMs,
            latency_ms: bucket ? Math.round(bucket.sum / bucket.count) : null,
          };
        });
        setTrend(points);
      } catch (error) {
        if (!dead) { setTrendError(error.message); setTrend([]); }
      }
    })();
    return () => { dead = true; controller.abort(); };
  }, []);

  const chartData = trend || [];
  const hasTrend = chartData.some((point) => Number.isFinite(point.latency_ms));
  const singleTime = chartData.length === 1 ? chartData[0].ts : null;
  const axisTime = new Intl.DateTimeFormat("id-ID", {
    timeZone: "Asia/Jakarta", day: "numeric", month: "short",
    hour: "2-digit", minute: "2-digit",
  });

  // Real min/avg/peak derived from the fleet trend series (replaces fabricated multipliers)
  const latStats = useMemo(() => {
    if (!trend || !trend.length) return null;
    const vals = trend.map((p) => p.latency_ms).filter(Number.isFinite);
    if (!vals.length) return null;
    const sum = vals.reduce((a, b) => a + b, 0);
    return {
      min: Math.min(...vals),
      avg: Math.round(sum / vals.length),
      peak: Math.max(...vals),
    };
  }, [trend]);

  return (
    <ScrollArea className="h-full custom-scrollbar">
      <div className="p-4 sm:p-6 space-y-6">

        {/* ── Page Header ── */}
        <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4 animate-in fade-in slide-in-from-top-3 duration-500">
          <div>
            <h1 className="text-xl font-semibold text-nw-text">{t.dashboard || "Dashboard"}</h1>
            <p className="text-sm text-nw-text-secondary mt-0.5">{t.dashboardSub}</p>
          </div>
          {entries.length > 0 && recheckAll && (
            <button
              onClick={recheckAll}
              className="nw-btn-secondary flex items-center gap-2 text-sm self-start sm:self-auto hover:scale-102 transition-transform"
            >
              <RefreshCw size={14} />
              {t.recheckAll || "Recheck All"}
            </button>
          )}
        </div>

        <IncidentSummary observedAt={schedStatus?.observed_at} onIncident={onIncident} />
        <MonitoringEngineHealth engine={schedStatus?.engine} />

        {stats.total > 0 && (
          <div className="dashboard-overview">
            <div className="dashboard-spotlight">
              <section className="dashboard-panel dashboard-spotlight-domains" aria-labelledby="dashboard-total-title">
                <header className="dashboard-panel-heading"><h2 id="dashboard-total-title">Total Domain</h2></header>
                <div className="dashboard-count-body">
                  <div className="dashboard-count"><strong>{stats.total}</strong><p>Domain dipantau</p></div>
                  <StatusBreakdown label={`Proporsi hasil terkini: ${stats.online} online, ${stats.offline} offline`}
                    categories={[
                      { name: "Online", count: stats.online, tone: "online", icon: CircleCheck },
                      { name: "Offline", count: stats.offline, tone: "offline", icon: CircleX },
                    ]} />
                  <p className="dashboard-count-note">Cakupan observasi terkini · {coverage.current}/{stats.total} domain</p>
                  <p className="dashboard-count-note">{coverage.stale} lama · {coverage.missing} belum diperiksa · {coverage.unknown} tidak diketahui</p>
                </div>
              </section>
              <section className="dashboard-panel dashboard-spotlight-gauge" aria-labelledby="dashboard-gauge-title">
                <header className="dashboard-panel-heading"><h2 id="dashboard-gauge-title">Ketersediaan Domain</h2></header>
                <div className="dashboard-gauge-body">
                  <div className="dashboard-gauge-figure">
                    <svg viewBox="0 0 372 166" aria-hidden="true">
                      {Array.from({ length: 47 }, (_, index) => {
                        const angle = Math.PI * index / 46;
                        const filled = uptime > 0 && index / 46 <= uptime / 100;
                        return [178, 171, 164].map(radius => (
                          <circle key={`${index}-${radius}`}
                            cx={186 - radius * Math.cos(angle)} cy={160 - radius * .86 * Math.sin(angle)}
                            r={2.35} className={filled ? "dashboard-gauge-filled" : "dashboard-gauge-track"} />
                        ));
                      })}
                    </svg>
                    <div className="dashboard-gauge-reading">
                      <strong aria-label={uptime === null ? "Persentase online belum tersedia" : `${uptimeDisplay} online dari hasil pemeriksaan yang masih berlaku`}>{uptimeDisplay}</strong>
                      <p>Ketersediaan domain</p>
                      <span className="dashboard-gauge-status" data-health={healthTone}>{healthLabel}</span>
                    </div>
                    <div className="dashboard-gauge-scale" aria-hidden="true"><span>0%</span><span>100%</span></div>
                  </div>
                  <p className="dashboard-gauge-scan">Auto Scan · {autoScanStatus}</p>
                  {schedStatus && <p className="dashboard-worker">
                    Interval: {schedStatus.interval_label} · Worker: {schedStatus.worker?.responsive
                      ? (schedStatus.worker.error_code ? `${schedStatus.worker.failure_stage}: ${schedStatus.worker.error_code}` : "berjalan")
                      : "belum terkonfirmasi"}
                  </p>}
                </div>
              </section>
              <section className="dashboard-panel dashboard-spotlight-schedule" aria-labelledby="dashboard-ssl-title">
                <header className="dashboard-panel-heading"><h2 id="dashboard-ssl-title">Peringatan SSL</h2></header>
                <div className="dashboard-count-body">
                  <div className="dashboard-count"><strong>{sslWarn}</strong><p>Domain dengan peringatan</p></div>
                  <StatusBreakdown label={`Proporsi peringatan SSL: ${ssl.warning} informasi, ${ssl.critical} kritis, ${ssl.invalid} tidak valid`}
                    categories={[
                      { name: "Tidak valid", count: ssl.invalid, tone: "offline", icon: CircleX },
                      { name: "Informasi", count: ssl.warning, tone: "info", icon: Info,
                        range: warnDays > criticalDays ? `${criticalDays + 1}–${warnDays} hari` : undefined },
                      { name: "Kritis", count: ssl.critical, tone: "critical", icon: TriangleAlert, range: `≤ ${criticalDays} hari` },
                    ]} />
                  <p className="dashboard-count-note">{ssl.valid} valid di luar ambang · {ssl.unknown} tidak diketahui</p>
                </div>
              </section>
            </div>

            <div className="grid gap-4 lg:grid-cols-2">
              <SummaryPanel title="Kesehatan aplikasi" counts={stats.health} labels={domainHealthLabels} />
              <SummaryPanel title={refreshFailed ? "Keamanan · gagal memperbarui, hasil terakhir" : "Keamanan · pemindaian terakhir"} counts={security}
                labels={{ A: "Grade A", B: "Grade B", C: "Grade C", partial: "Parsial", unknown: "Tanpa nilai" }} />
            </div>

            <div className="dashboard-insights">
              <section className="dashboard-panel dashboard-latency" aria-label="Latensi domain">
                <header className="dashboard-latency-header">
                  <div>
                    <h2>Latensi rata-rata</h2>
                    <div className="dashboard-latency-reading">
                      <strong className="dashboard-latency-current">{avgLat === null ? "—" : `${avgLat} ms`}</strong>
                      <p>Pemeriksaan terkini</p>
                    </div>
                  </div>
                  <div className="dashboard-latency-history">
                    <p>Histori pemeriksaan{hasTrend ? ` · ${chartData.length} interval` : ""}</p>
                  </div>
                </header>
                {hasTrend ? (
                  <div className="dashboard-latency-chart">
                    <ResponsiveContainer width="100%" height="100%">
                      <AreaChart data={chartData} margin={{ top: 8, right: 12, left: 0, bottom: 0 }}>
                        <CartesianGrid syncWithTicks stroke="var(--dashboard-chart-grid)" />
                        <XAxis dataKey="ts" type="number" scale="time"
                          domain={singleTime == null ? ["dataMin", "dataMax"] : [singleTime - 60000, singleTime + 60000]}
                          ticks={singleTime == null ? undefined : [singleTime]} tickCount={5}
                          tickFormatter={value => axisTime.format(value)} axisLine={false}
                          tickLine={false} minTickGap={32} tick={{ fill: "var(--nw-text-secondary)", fontSize: 11 }} />
                        <YAxis width={58} domain={[0, "auto"]} tickFormatter={value => `${value} ms`}
                          axisLine={false} tickLine={false} tick={{ fill: "var(--nw-text-secondary)", fontSize: 11 }} />
                        <Tooltip
                          contentStyle={{ background: "#172638", border: "1px solid #42627f", borderRadius: 8 }}
                          labelStyle={{ color: "#e8f3ff" }} itemStyle={{ color: "#aacbff" }}
                          formatter={value => [`${value} ms`, "Rata-rata interval"]}
                          labelFormatter={value => `${new Date(value).toLocaleString("id-ID", { timeZone: "Asia/Jakarta" })} WIB`} />
                        <Area type="linear" dataKey="latency_ms"
                          stroke="var(--dashboard-latency-series)" strokeWidth={2.5}
                          fill="var(--dashboard-latency-series)" fillOpacity={0.15}
                          baseValue={0} connectNulls={false}
                          dot={({ cx, cy, index }) => {
                            if (!Number.isFinite(cx) || !Number.isFinite(cy) ||
                              !Number.isFinite(chartData[index]?.latency_ms) ||
                              Number.isFinite(chartData[index - 1]?.latency_ms) ||
                              Number.isFinite(chartData[index + 1]?.latency_ms)) return null;
                            return <circle cx={cx} cy={cy} r={2.5} fill="var(--dashboard-latency-series)" />;
                          }}
                          isAnimationActive={false} />
                      </AreaChart>
                    </ResponsiveContainer>
                  </div>
                ) : (
                  <p className="dashboard-latency-message" role="status">
                    {trendError ? `Histori gagal dimuat: ${trendError}` : trend === null ? t.loadingLabel : t.noTrendData}
                  </p>
                )}
                <dl className="dashboard-latency-stats">
                  {[["Minimum", latStats?.min], ["Rata-rata", latStats?.avg], ["Puncak", latStats?.peak]].map(([label, value]) => (
                    <div key={label}><dt>{label}</dt><dd>{value == null ? "—" : `${value} ms`}</dd></div>
                  ))}
                </dl>
              </section>
              <GlobalTrend />
            </div>
          </div>
        )}

        {/* ── Filter & Discovery ── */}
        <div className="space-y-4 animate-in fade-in slide-in-from-bottom-3 duration-500">
          <div className="dashboard-toolbar">
            <div className="dashboard-toolbar-tags"><TagFilterBar entries={statusFiltered} activeTag={activeTag} onTagChange={setActiveTag} /></div>
            <div className="dashboard-toolbar-actions">
              <label className="dashboard-sort"><SlidersHorizontal size={15} aria-hidden="true" /><span>{t.sortLabel || "Urutkan"}</span><select aria-label="Urutkan domain" value={sortOrder} onChange={(event) => setDashboardSort(event.target.value)}><option value="asc">Nama domain A–Z</option><option value="desc">Nama domain Z–A</option></select></label>
              <label className="dashboard-sort">
                <span>Kelompokkan</span>
                <select aria-label="Kelompokkan domain" value={groupBy} onChange={(event) => setGroupBy(event.target.value)}>
                  <option value="none">Tanpa pengelompokan</option>
                  <option value="environment">Lingkungan</option>
                  <option value="service_type">Kategori layanan</option>
                </select>
              </label>
              <div className="dashboard-layout-toggle" role="group" aria-label="Layout domain">
                <button type="button" aria-pressed={layout === "cards"} onClick={() => setDashboardLayout("cards")}><LayoutGrid size={16} aria-hidden="true" /><span>Kartu</span></button>
                <button type="button" aria-pressed={layout === "list"} onClick={() => setDashboardLayout("list")}><List size={16} aria-hidden="true" /><span>List</span></button>
              </div>
            </div>
          </div>

          {/* ── Monitor Grid ── */}
          {filtered.length === 0 ? (
            <div className="flex flex-col items-center justify-center p-20 nw-card relative overflow-hidden">
              <div className="w-16 h-16 rounded-xl bg-nw-primary/10 border border-nw-primary/20 flex items-center justify-center mb-6 transition-all duration-700 group-hover:scale-110">
                <Satellite size={30} className="text-nw-primary-ink" />
              </div>
              <div className="text-center space-y-2">
                <h3 className="text-lg font-semibold text-nw-text">
                  {entries.length === 0 ? (t.noDomainTitle || "No domains added") : (t.noResultTitle || "No results")}
                </h3>
                <p className="text-sm text-nw-text-secondary max-w-xs mx-auto">
                  {entries.length === 0 ? (t.noDomainSub || "Add a domain to start monitoring") : (t.noResultSub || "Try adjusting your filters")}
                </p>
              </div>
              {entries.length === 0 && onAddDomain && (
                <button
                  onClick={onAddDomain}
                  className="mt-6 flex items-center gap-2 px-5 py-2.5 text-[11px] font-semibold uppercase tracking-widest rounded-sm bg-[#3C50E0] text-white hover:bg-[#3C50E0]/90 active:scale-95 transition-all"
                >
                  <Zap size={14} />
                  {t.addDomain || "Add Domain"}
                </button>
              )}
              <div className="mt-6 flex gap-1.5">
                {[0, 1, 2].map(i => (
                  <div key={i} className="w-1.5 h-1.5 bg-nw-primary/40 rounded-full animate-bounce" style={{ animationDelay: `${i * 0.2}s` }} />
                ))}
              </div>
            </div>
          ) : (
            groups.map((group) => (
              <section key={group.key} aria-label={group.label ?? "Semua domain"}>
                {group.label && (
                  <h2 className="mb-2 text-sm font-semibold text-nw-text">
                    {group.label} <span className="text-nw-text-secondary">· {group.entries.length} domain</span>
                  </h2>
                )}
                <div className={cn("dashboard-domain-results", layout === "list" ? "is-list" : "is-cards")}>
                  {group.entries.map((entry, index) => (
                    <MonitorRow
                      key={entry.domain}
                      entry={entry}
                      layout={layout}
                      index={index}
                      onSelect={onSelect}
                      onRecheck={onRecheck}
                      onRemove={onRemove}
                    />
                  ))}
                </div>
              </section>
            ))
          )}
        </div>

      </div>
    </ScrollArea>
  );
}
