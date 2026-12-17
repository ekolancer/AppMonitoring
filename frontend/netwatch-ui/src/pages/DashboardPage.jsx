import { useMemo, useState, useEffect } from "react";
import {
  ShieldAlert, RefreshCw, Satellite, Activity, Zap, ArrowDownAZ, ArrowUpAZ, LayoutGrid, List, SlidersHorizontal
} from "lucide-react";
import {
  AreaChart, Area, XAxis, YAxis, CartesianGrid,
  Tooltip, ResponsiveContainer
} from "recharts";
import { ScrollArea } from "@/components/ui/scroll-area";
import { cn } from "@/lib/utils";
import { T } from "../lib/i18n";
import { api } from "../lib/api";
import { StatCard } from "../components/ui/StatCard";
import { MonitorRow } from "../components/MonitorRow";
import { LivePulseRing } from "../components/LivePulse";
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
  const [animatedUptime, setAnimatedUptime] = useState(0);

  useEffect(() => {
    let start = 0;
    const end = uptime ?? 0;
    const duration = 800; // 800ms
    const startTime = performance.now();

    let frameId;
    const animate = (now) => {
      const elapsed = now - startTime;
      const progress = Math.min(elapsed / duration, 1);
      const easeProgress = progress * (2 - progress);
      setAnimatedUptime(start + (end - start) * easeProgress);

      if (progress < 1) {
        frameId = requestAnimationFrame(animate);
      }
    };

    frameId = requestAnimationFrame(animate);
    return () => cancelAnimationFrame(frameId);
  }, [uptime]);

  const uptimeDisplay = uptime === null ? "—" : `${uptime.toFixed(2)}%`;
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
          .filter((r) => r.http?.latency_ms != null)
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
          const b = buckets.get(idx) || { sum: 0, count: 0, ts: minTs + idx * bucketMs };
          b.sum += lat;
          b.count += 1;
          buckets.set(idx, b);
        }
        const points = [...buckets.values()]
          .sort((a, b) => a.ts - b.ts)
          .map((b) => ({ ts: b.ts, latency_ms: Math.round(b.sum / b.count) }));
        setTrend(points);
      } catch (error) {
        if (!dead) { setTrendError(error.message); setTrend([]); }
      }
    })();
    return () => { dead = true; controller.abort(); };
  }, []);

  const chartData = trend || [];
  const hasTrend = Array.isArray(trend) && trend.length > 0;

  // Real min/avg/peak derived from the fleet trend series (replaces fabricated multipliers)
  const latStats = useMemo(() => {
    if (!trend || !trend.length) return null;
    const vals = trend.map((p) => p.latency_ms);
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

        {/* ── Combined Grid Layout (matches the reference image) ── */}
        {stats.total > 0 && (
          <div className="grid grid-cols-1 lg:grid-cols-3 gap-4">

            {/* Left Column (spans 2 columns on lg, containing Stat Cards and Average Latency Card) */}
            <div className="lg:col-span-2 flex flex-col gap-4 animate-in fade-in slide-in-from-left-4 duration-500">

              {/* Row 1: Stat Cards */}
              <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
                <StatCard
                  label={t.autoScanCard || "Auto Scanner"}
                  value={schedStatus == null ? "Belum diketahui" : schedStatus.enabled ? "Jadwal aktif" : "Jadwal dijeda"}
                  icon={RefreshCw}
                  iconBg="bg-purple-500/15"
                  iconColor="text-purple-400"
                  badge={{ text: "Konfigurasi jadwal", type: "muted" }}
                  subtext={schedStatus ? `Interval: ${schedStatus.interval_label} · Worker: ${schedStatus.worker?.responsive ? (schedStatus.worker.error_code ? `${schedStatus.worker.failure_stage}: ${schedStatus.worker.error_code}` : "berjalan") : "belum terkonfirmasi"}` : "Status jadwal belum tersedia"}
                />
                <StatCard
                  label={t.sslCritical || "SSL Warning"}
                  value={stats.sslWarn}
                  icon={ShieldAlert}
                  iconBg="bg-nw-warning/15"
                  iconColor="text-nw-warning"
                  badge={stats.sslWarn > 0 ? { text: t.needsAction, type: "warning" } : stats.sslOk === stats.total ? { text: t.secured, type: "success" } : { text: "Data belum lengkap", type: "muted" }}
                  subtext={t.requireRenewal}
                />
              </div>

              {/* Row 2: Average Latency Card */}
              <div className="bg-[#24303F] border border-[#2E3A47] p-6 rounded-sm text-[#DEE4EE] flex flex-col justify-between min-h-[280px] flex-1">
                <div className="flex items-start justify-between">
                  <div>
                    <h3 className="text-sm font-bold uppercase tracking-widest text-[#DEE4EE]">{t.avgLatency}</h3>
                  </div>
                  {/* Legend */}
                  <div className="flex items-center gap-3 text-[9px] font-bold uppercase tracking-wider text-[#8A99AF] mt-1 select-none">
                    <div className="flex items-center gap-1.5">
                      <span className="w-2.5 h-1.5 bg-[#3C50E0] rounded-sm" />
                      <span>{t.latencyLegend}</span>
                    </div>
                    <div className="flex items-center gap-1.5">
                      <span className="w-2.5 h-1.5 bg-nw-success/60 rounded-sm" />
                      <span>{"Histori sampel"}</span>
                    </div>
                  </div>
                </div>

                {/* Value display */}
                <div className="flex items-center mt-3">
                  <div className="relative flex h-3 w-3 mr-3">
                    <span className="animate-ping absolute inline-flex h-full w-full rounded-full bg-nw-success opacity-75"></span>
                    <span className="relative inline-flex rounded-full h-3 w-3 bg-nw-success"></span>
                  </div>
                  <span className="text-3xl font-bold text-[#DEE4EE] tracking-tight">{avgLat ?? "—"}</span>
                  <span className="text-xs text-[#8A99AF] ml-1.5 font-medium">ms <span className="text-nw-text-secondary ml-1.5 font-bold uppercase tracking-wider text-[9px]">• hasil tersimpan</span></span>
                </div>

                {/* Spline Chart using Recharts — real fleet trend only */}
                <div className="w-full h-[140px] my-3 relative z-10">
                  {hasTrend ? (
                  <ResponsiveContainer width="100%" height="100%">
                    <AreaChart data={chartData} margin={{ top: 5, right: 5, left: -25, bottom: 0 }}>
                      <defs>
                        <linearGradient id="dashboardLatencyGradient" x1="0" y1="0" x2="0" y2="1">
                          <stop offset="5%" stopColor="#3C50E0" stopOpacity="0.3" />
                          <stop offset="95%" stopColor="#3C50E0" stopOpacity="0" />
                        </linearGradient>
                      </defs>

                      <XAxis
                        dataKey="ts"
                        fontSize={8}
                        fontFamily="'Outfit', sans-serif"
                        fontWeight={600}
                        tick={{ fill: "#8A99AF" }}
                        axisLine={{ stroke: "#2E3A47" }}
                        tickLine={false}
                        tickFormatter={(v) => {
                          try {
                            const d = new Date(v);
                            return d.toLocaleTimeString([], { timeZone: 'Asia/Jakarta', hour: '2-digit', minute: '2-digit', hour12: false });
                          } catch { return "" }
                        }}
                        minTickGap={40}
                        dy={10}
                      />

                      <YAxis
                        fontSize={8}
                        fontFamily="'Outfit', sans-serif"
                        fontWeight={600}
                        tick={{ fill: "#8A99AF" }}
                        axisLine={false}
                        tickLine={false}
                        tickFormatter={(v) => `${v}ms`}
                      />

                      <CartesianGrid strokeDasharray="3 3" vertical={false} stroke="#2E3A47" />

                      <Tooltip
                        cursor={{ stroke: '#3C50E0', strokeWidth: 1, strokeDasharray: '2 2' }}
                        content={({ active, payload }) => {
                          if (active && payload && payload.length) {
                            const val = payload[0].value;
                            if (val == null) return null;

                            const ts = payload[0].payload.ts;
                            const timeStr = new Date(ts).toLocaleTimeString([], { timeZone: 'Asia/Jakarta', hour: '2-digit', minute: '2-digit', hour12: false });
                            const dateStr = new Date(ts).toLocaleString([], { timeZone: 'Asia/Jakarta', month: 'short', day: '2-digit' });

                            return (
                              <div className="nw-card p-3 shadow-xl bg-[#24303F] border border-[#2E3A47] flex flex-col gap-2 min-w-[140px]">
                                <div className="flex items-center justify-between border-b border-[#2E3A47] pb-1.5">
                                  <span className="text-[9px] font-bold text-[#8A99AF] uppercase tracking-widest">{dateStr} {timeStr}</span>
                                  <div className="w-1.5 h-1.5 rounded-full bg-[#3C50E0]/20" />
                                </div>
                                <div className="flex items-end justify-between">
                                  <div className="flex flex-col">
                                    <span className="text-[8px] font-bold text-[#8A99AF] uppercase tracking-widest">{t.avgLatency}</span>
                                    <span className="text-base font-bold tabular-nums mt-0.5 text-[#DEE4EE]">
                                      {val}ms
                                    </span>
                                  </div>
                                </div>
                              </div>
                            );
                          }
                          return null;
                        }}
                      />



                      <Area
                        type="monotone"
                        dataKey="latency_ms"
                        stroke="#3C50E0"
                        strokeWidth={2}
                        fillOpacity={1}
                        fill="url(#dashboardLatencyGradient)"
                        animationDuration={800}
                        activeDot={{ r: 4, strokeWidth: 0, fill: '#3C50E0' }}
                      />
                    </AreaChart>
                  </ResponsiveContainer>
                  ) : (
                    <div className="w-full h-full flex items-center justify-center">
                      <span className="text-[10px] font-bold text-[#8A99AF] uppercase tracking-widest">
                        {trendError ? `Histori gagal dimuat: ${trendError}` : trend === null ? (t.loadingLabel || "Loading…") : (t.noTrendData || "No trend data yet")}
                      </span>
                    </div>
                  )}
                </div>

                {/* Footer 3 columns — real min/avg/peak from the fleet trend */}
                <div className="border-t border-[#2E3A47] pt-4 grid grid-cols-3 text-center">
                  <div className="border-r border-[#2E3A47]">
                    <span className="block text-base font-bold text-[#DEE4EE]">{latStats ? `${latStats.min} ms` : "—"}</span>
                    <span className="block text-[9px] font-bold text-[#8A99AF] uppercase tracking-wider mt-1">{t.latMin}</span>
                  </div>
                  <div className="border-r border-[#2E3A47]">
                    <span className="block text-base font-bold text-[#DEE4EE]">{latStats ? `${latStats.avg} ms` : "—"}</span>
                    <span className="block text-[9px] font-bold text-[#8A99AF] uppercase tracking-wider mt-1">{t.latAvg}</span>
                  </div>
                  <div>
                    <span className="block text-base font-bold text-[#DEE4EE]">{latStats ? `${latStats.peak} ms` : "—"}</span>
                    <span className="block text-[9px] font-bold text-[#8A99AF] uppercase tracking-wider mt-1">{t.latPeak}</span>
                  </div>
                </div>
              </div>
            </div>

            {/* Right Column: Availability Gauge Card */}
            <div className="lg:col-span-1 bg-[#24303F] border border-[#2E3A47] p-6 rounded-sm text-[#DEE4EE] flex flex-col justify-between h-full min-h-[430px] animate-in fade-in slide-in-from-right-4 duration-500">
              <div>
                <h3 className="text-sm font-bold uppercase tracking-widest text-[#DEE4EE]">{"Status online terkini"}</h3>
                <p className="text-[10px] font-bold text-[#8A99AF] uppercase tracking-[0.2em] mt-1">Persentase hasil terbaru yang masih berlaku; bukan SLA</p>
              </div>

              <div className="flex flex-col items-center justify-center relative my-8 flex-1">
                <div className="relative w-full max-w-[300px] aspect-[300/170] mx-auto">
                  <svg className="w-full h-auto" viewBox="0 0 200 115">
                    <path
                      d="M 15 105 A 85 85 0 0 1 185 105"
                      fill="none"
                      stroke="#2E3A47"
                      strokeWidth="8"
                      strokeLinecap="round"
                    />
                    <path
                      d="M 15 105 A 85 85 0 0 1 185 105"
                      fill="none"
                      stroke={uptime === null ? "#8A99AF" : uptime >= 95 ? "#10b981" : uptime >= 80 ? "#f59e0b" : "#ef4444"}
                      strokeWidth="8"
                      strokeLinecap="round"
                      strokeDasharray={`${(animatedUptime / 100) * (Math.PI * 85)} ${Math.PI * 85}`}
                      className="transition-all duration-1000 ease-out"
                    />
                  </svg>
                  <div className="absolute inset-0 flex flex-col items-center justify-end pb-4">
                    <span className="text-4xl font-bold text-[#DEE4EE] tracking-tight">{uptimeDisplay}</span>
                    <span className={cn(
                      "text-[10px] font-extrabold px-3 py-1 rounded-full mt-2 tracking-wider border leading-none",
                      uptime === 100 ? "bg-nw-success/15 text-nw-success-ink border-nw-success/20"
                        : uptime >= 90 ? "bg-nw-warning/15 text-nw-warning border-nw-warning/20"
                          : "bg-nw-danger/15 text-nw-danger-ink border-nw-danger/20"
                    )}>
                      {uptime === null ? "Belum ada observasi" : "Hasil tersimpan"}
                    </span>
                  </div>
                </div>
              </div>

              <p className="text-xs text-[#8A99AF] text-center max-w-[260px] mx-auto leading-relaxed mt-2 mb-6">
                {`${unknown} domain belum memiliki hasil terkini. SLA berbasis waktu tersedia di menu SLA & time-series.`}
              </p>

              <div className="border-t border-[#2E3A47] pt-4 grid grid-cols-3 text-center">
                <div className="border-r border-[#2E3A47]">
                  <span className="block text-[9px] font-bold text-[#8A99AF] uppercase tracking-wider">{t.total}</span>
                  <span className="block text-sm font-bold text-[#DEE4EE] mt-0.5">{stats.total}</span>
                </div>
                <div className="border-r border-[#2E3A47]">
                  <span className="block text-[9px] font-bold text-[#8A99AF] uppercase tracking-wider">{t.activeLabel}</span>
                  <span className="block text-sm font-bold text-nw-success-ink mt-0.5">{stats.online}</span>
                </div>
                <div>
                  <span className="block text-[9px] font-bold text-[#8A99AF] uppercase tracking-wider">{t.downLabel}</span>
                  <span className={cn("block text-sm font-bold mt-0.5", stats.offline > 0 ? "text-nw-danger-ink" : "text-[#8A99AF]")}>{stats.offline}</span>
                </div>
              </div>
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
