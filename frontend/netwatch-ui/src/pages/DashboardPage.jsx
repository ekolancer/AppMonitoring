import { useMemo, useState, useEffect } from "react";
import {
  RefreshCw, Satellite, Zap, LayoutGrid, List, SlidersHorizontal
} from "lucide-react";
import {
  AreaChart, Area, XAxis, YAxis, CartesianGrid,
  Tooltip, ResponsiveContainer
} from "recharts";
import { ScrollArea } from "@/components/ui/scroll-area";
import { cn } from "@/lib/utils";
import { T } from "../lib/i18n";
import { api } from "../lib/api";
import { GlobalTrend } from "../components/GlobalTrend";
import { MonitorRow } from "../components/MonitorRow";
import { TagFilterBar } from "../components/TagFilter";
import { useTagFilter } from "../components/useTagFilter";

export function DashboardPage({
  entries, onSelect, onRecheck, onRemove, recheckAll, onAddDomain,
  filter, schedStatus, config, }) {
  const t = T.ID;
  const warnDays = config?.ssl_warn_days || 30;
  const [activeTag, setActiveTag] = useState(null);
  const [layout, setLayout] = useState(() => { try { return localStorage.getItem("appmon-dashboard-layout") === "list" ? "list" : "cards"; } catch { return "cards"; } });
  const [sortOrder, setSortOrder] = useState(() => { try { return localStorage.getItem("appmon-dashboard-sort") === "desc" ? "desc" : "asc"; } catch { return "asc"; } });
  const [trendError, setTrendError] = useState(null);
  const [trend, setTrend] = useState(null); // null = loading, [] = no data, [...] = real points

  const statusFiltered = useMemo(() => {
    let list = entries;
    if (filter === "online") list = list.filter((e) => e.http?.online === true && !e.stale);
    if (filter === "offline") list = list.filter((e) => e.http?.online === false && !e.stale);
    if (filter === "ssl-warn") list = list.filter((e) => e.ssl?.days_remaining != null && e.ssl.days_remaining <= warnDays);
    return list;
  }, [entries, filter, warnDays]);

  const { filtered: tagFiltered } = useTagFilter(statusFiltered, activeTag);
  const filtered = useMemo(() => [...tagFiltered].sort((a, b) => {
    const result = a.domain.localeCompare(b.domain, undefined, { numeric: true, sensitivity: "base" });
    return sortOrder === "asc" ? result : -result;
  }), [tagFiltered, sortOrder]);
  const setDashboardLayout = (value) => { setLayout(value); try { localStorage.setItem("appmon-dashboard-layout", value); } catch { /* Layout still works for this session. */ } };
  const setDashboardSort = (value) => { setSortOrder(value); try { localStorage.setItem("appmon-dashboard-sort", value); } catch { /* Sort still works for this session. */ } };

  const stats = useMemo(() => {
    const next = { total: entries.length, online: 0, offline: 0, sslWarn: 0, sslOk: 0 };
    for (const e of entries) {
      if (!e.stale && e.http?.online === true) next.online += 1;
      else if (!e.stale && e.http?.online === false) next.offline += 1;
      if (!e.stale && e.ssl?.days_remaining != null && e.ssl.days_remaining <= warnDays) next.sslWarn += 1;
      if (!e.stale && e.ssl?.valid === true && e.ssl.days_remaining != null && e.ssl.days_remaining > warnDays) next.sslOk += 1;
    }
    return next;
  }, [entries, warnDays]);

  const observed = stats.online + stats.offline;
  const unknown = stats.total - observed;
  const uptime = observed > 0 ? (stats.online / observed) * 100 : null;
  const [healthLabel, healthTone] = uptime === null ? ["Belum ada data", "unknown"]
    : uptime > 90 ? ["Healthy", "healthy"]
    : uptime > 75 ? ["Degraded", "degraded"]
    : uptime > 50 ? ["Unstable", "unstable"]
    : ["Critical / Major Outage", "critical"];
  const autoScanStatus = schedStatus?.enabled == null ? "Status belum diketahui"
    : schedStatus.enabled ? "Jadwal aktif" : "Jadwal dijeda";
  const uptimeDisplay = uptime === null ? "—" : `${uptime.toLocaleString("id-ID", { maximumFractionDigits: 1 })}%`;
  const avgLat = useMemo(() => {
    let sum = 0;
    let count = 0;
    for (const e of entries) {
      if (!e.stale && Number.isFinite(e.http?.latency_ms)) {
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

        {stats.total > 0 && (
          <div className="dashboard-overview">
            <section className="dashboard-spotlight" aria-label="Status monitoring domain">
              <div className="dashboard-spotlight-domains">
                <p>Domain dipantau</p>
                <strong>{stats.total}</strong>
                <div className="dashboard-domain-statuses">
                  <span>{stats.online} Online</span><span>{stats.offline} Offline</span>
                </div>
                {unknown > 0 && <p>{unknown} tanpa hasil terkini</p>}
              </div>
              <div className="dashboard-spotlight-gauge">
                <svg viewBox="0 0 520 270" aria-hidden="true">
                  {Array.from({ length: 47 }, (_, index) => {
                    const angle = Math.PI * index / 46;
                    const filled = uptime !== null && uptime > 0 && index / 46 <= uptime / 100;
                    return (index % 5 === 0 ? [252, 242, 232, 222] : [252, 242, 232]).map(radius => (
                      <circle key={`${index}-${radius}`}
                        cx={260 - radius * Math.cos(angle)} cy={259 - radius * Math.sin(angle)}
                        r={radius === 222 ? 2.4 : 3}
                        className={filled ? "dashboard-gauge-filled" : "dashboard-gauge-track"} />
                    ));
                  })}
                </svg>
                <div className="dashboard-gauge-reading">
                  <h2 className="dashboard-gauge-status" data-health={healthTone}>{healthLabel}</h2>
                  <strong aria-label={uptime === null ? "Persentase online belum tersedia" : `${uptimeDisplay} online dari hasil pemeriksaan yang masih berlaku`}>{uptimeDisplay}</strong>
                  <p className="dashboard-gauge-scan" data-running={schedStatus?.enabled === true}>Auto Scan · {autoScanStatus}</p>
                </div>
                <div className="dashboard-gauge-scale" aria-hidden="true"><span>0%</span><span>100%</span></div>
              </div>
              <div className="dashboard-spotlight-schedule">
                <p>Peringatan SSL</p>
                <strong className={stats.sslWarn > 0 ? "dashboard-ssl-warning" : undefined}>{stats.sslWarn}</strong>
                <p>{stats.sslWarn > 0 ? `Masa berlaku ≤ ${warnDays} hari` : stats.sslOk === stats.total ? t.secured : "Data SSL belum lengkap"}</p>
                {schedStatus && <p className="dashboard-worker mt-3">
                  Interval: {schedStatus.interval_label} · Worker: {schedStatus.worker?.responsive
                    ? (schedStatus.worker.error_code ? `${schedStatus.worker.failure_stage}: ${schedStatus.worker.error_code}` : "berjalan")
                    : "belum terkonfirmasi"}
                </p>}
              </div>
            </section>

            <div className="dashboard-insights">
              <section className="dashboard-latency" aria-label="Latensi domain">
                <header className="dashboard-latency-header">
                  <div>
                    <h2>Latensi rata-rata</h2>
                    <strong className="dashboard-latency-current">{avgLat === null ? "—" : `${avgLat} ms`}</strong>
                    <p>Hasil terakhir tersimpan</p>
                  </div>
                  <div className="dashboard-latency-history">
                    <p>Histori pemeriksaan{hasTrend ? ` · ${chartData.length} interval` : ""}</p>
                  </div>
                </header>
                {hasTrend ? (
                  <div className="dashboard-latency-chart">
                    <ResponsiveContainer width="100%" height="100%">
                      <AreaChart data={chartData} margin={{ top: 8, right: 12, left: 0, bottom: 0 }}>
                        <CartesianGrid syncWithTicks stroke="#a6bbda26" />
                        <XAxis dataKey="ts" type="number" scale="time"
                          domain={singleTime == null ? ["dataMin", "dataMax"] : [singleTime - 60000, singleTime + 60000]}
                          ticks={singleTime == null ? undefined : [singleTime]} tickCount={5}
                          tickFormatter={value => axisTime.format(value)} axisLine={false}
                          tickLine={false} minTickGap={32} tick={{ fill: "#bed0e3", fontSize: 11 }} />
                        <YAxis width={58} domain={[0, "auto"]} tickFormatter={value => `${value} ms`}
                          axisLine={false} tickLine={false} tick={{ fill: "#bed0e3", fontSize: 11 }} />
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
                    <p className="dashboard-chart-timezone">Waktu pemeriksaan (WIB)</p>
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
            <div className={cn("dashboard-domain-results", layout === "list" ? "is-list" : "is-cards")}>
              {filtered.map((e, i) => (
                <MonitorRow
                  key={e.domain}
                  entry={e}
                  layout={layout}
                  index={i}
                  onSelect={onSelect}
                  onRecheck={onRecheck}
                  onRemove={onRemove}
                />
              ))}
            </div>
          )}
        </div>

      </div>
    </ScrollArea>
  );
}
