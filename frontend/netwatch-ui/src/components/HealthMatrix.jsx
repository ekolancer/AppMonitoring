import { useMemo, useState, useEffect } from "react";
import { createPortal } from "react-dom";
import { Activity } from "lucide-react";
import { api } from "../lib/api";
import { T } from "../lib/i18n";
import { cn } from "../lib/utils";

// ─── Aggregation ──────────────────────────────────────────────────────────────
/**
 * Transform daily-summary API response (array of per-day aggregates) into the
 * dayMap format consumed by the grid renderer.  This replaces the old
 * buildDayMap(rawRecords) approach that required fetching 50k+ raw rows.
 *
 * Input:  [{ date, total, online, offline, uptime_pct, avg_latency_ms }, ...]
 * Output: { 'YYYY-MM-DD': { online, offline, total, latSum, latCount, uptimePct, avgLat } }
 */
function buildDayMapFromSummary(days) {
  const map = {};
  for (const d of days) {
    if (!d.date) continue;
    map[d.date] = {
      online:    d.online,
      offline:   d.offline,
      total:     d.total,
      latSum:    d.avg_latency_ms * (d.total > 0 ? d.total : 0),
      latCount:  d.avg_latency_ms > 0 ? d.total : 0,
      uptimePct: d.uptime_pct,
      avgLat:    Math.round(d.avg_latency_ms),
    };
  }
  return map;
}

const COLOR_LEVELS = [
  { minUptime: 0, maxLat: Infinity, color: "#EF4444" },
  { minUptime: 0, maxLat: Infinity, color: "#F87171" },
  { minUptime: 50, maxLat: Infinity, color: "#FB923C" },
  { minUptime: 75, maxLat: Infinity, color: "#FBBF24" },
  { minUptime: 90, maxLat: 1200, color: "#A3E635" },
  { minUptime: 95, maxLat: 800, color: "#34D399" },
  { minUptime: 99, maxLat: 400, color: "#2EE5B5" },
];

function getDayColor(cell, config) {
  if (!cell || cell.total === 0) return "#2E3A47"; // Dark empty slot color matching border
  const { uptimePct, avgLat } = cell;

  // Dynamic threshold based on multiplier
  const multiplier = config?.latency_spike_multiplier || 3.0;
  const slowThreshold = 200 * multiplier;
  const criticalThreshold = 400 * multiplier;

  if (uptimePct === 0) return COLOR_LEVELS[0].color;
  if (uptimePct < 50) return COLOR_LEVELS[1].color;
  if (uptimePct < 75) return COLOR_LEVELS[2].color;
  if (uptimePct < 90) return COLOR_LEVELS[3].color;

  if (uptimePct < 95 || avgLat > criticalThreshold) return COLOR_LEVELS[4].color;
  if (uptimePct < 99 || avgLat > slowThreshold) return COLOR_LEVELS[5].color;

  return COLOR_LEVELS[6].color;
}

function getDayOpacity(cell, config) {
  if (!cell || cell.total === 0) return 0.3; // Make empty cells less prominent
  const multiplier = config?.latency_spike_multiplier || 3.0;
  const severeThreshold = 600 * multiplier;

  if (cell.avgLat > severeThreshold) return 0.65;
  if (cell.avgLat > (severeThreshold / 2)) return 0.80;
  return 1;
}

function isLeapYear(year) {
  return (year % 4 === 0 && year % 100 !== 0) || (year % 400 === 0);
}

function buildGrid() {
  const cols = [];
  const now = new Date();
  const jktTodayStr = now.toLocaleDateString("en-CA", { timeZone: "Asia/Jakarta" });
  const [currentYear, currentMonth, currentDay] = jktTodayStr.split("-").map(Number);
  
  const todayUTC = new Date(Date.UTC(currentYear, currentMonth - 1, currentDay, 12, 0, 0));

  for (let d = 1; d <= 31; d++) {
    const col = [];
    for (let m = 0; m < 12; m++) {
      let isValid = true;
      if (m === 1) { // February
        const maxFebDays = isLeapYear(currentYear) ? 29 : 28;
        if (d > maxFebDays) isValid = false;
      } else if ([3, 5, 8, 10].includes(m)) { // Apr, Jun, Sep, Nov
        if (d > 30) isValid = false;
      }

      const date = isValid ? new Date(Date.UTC(currentYear, m, d, 12, 0, 0)) : null;
      
      let isFuture = false;
      if (isValid && date) {
        isFuture = date > todayUTC;
      }

      const key = isValid && date ? date.toISOString().split("T")[0] : null;
      col.push({
        key,
        date,
        isValid,
        isFuture,
        month: m,
        day: d,
      });
    }
    cols.push(col);
  }
  return cols;
}

function Tooltip({ cell, data, x, y, config }) {
  const d = data[cell.key];
  const label = cell.date.toLocaleDateString("id-ID", {
    weekday: "short", day: "numeric", month: "short", year: "numeric",
    timeZone: "Asia/Jakarta",
  });
  const color = getDayColor(d, config);

  // Dynamic boundary-aware position calculation
  const tooltipWidth = 240;
  const tooltipHeight = 180;
  
  const isRightSide = window.innerWidth - x < tooltipWidth + 20;
  const isBottomSide = window.innerHeight - y < tooltipHeight + 20;

  const leftPos = isRightSide ? x - tooltipWidth - 15 : x + 15;
  const topPos = isBottomSide ? y - tooltipHeight - 15 : y + 15;

  return (
    <div
      className="fixed z-[9999] pointer-events-none animate-in fade-in zoom-in-95 duration-200"
      style={{
        left: leftPos,
        top: topPos
      }}
    >
      <div className="nw-card p-5 shadow-2xl bg-[#24303F] border border-[#2E3A47] w-[240px]">
        <p className="font-bold mb-4 text-[11px] text-[#8A99AF] uppercase tracking-widest border-b border-[#2E3A47] pb-2.5 flex items-center justify-between">
          <span>{label}</span>
          <div className="w-1.5 h-1.5 rounded-full bg-[#3C50E0]/20" />
        </p>
        {d && d.total > 0 ? (
          <div className="space-y-4">
            <div className="flex items-center justify-between">
              <span className="text-[10px] font-bold text-[#8A99AF] uppercase tracking-widest">Efficiency Rate</span>
              <span className="text-sm font-black tabular-nums" style={{ color }}>{d.uptimePct.toFixed(1)}%</span>
            </div>
            <div className="h-2 rounded-sm overflow-hidden bg-[#1C2434] border border-[#2E3A47] p-0.5">
              <div className="h-full rounded-full transition-all duration-700 shadow-sm" style={{ width: `${d.uptimePct}%`, background: color }} />
            </div>
            <div className="flex justify-between items-center bg-[#1C2434] p-2 rounded-sm border border-[#2E3A47]">
              <div className="flex flex-col">
                <span className="text-[8px] font-bold text-[#8A99AF] uppercase">Checks</span>
                <span className="text-[11px] font-semibold text-[#DEE4EE]">{d.total}</span>
              </div>
              {d.avgLat > 0 && (
                <div className="flex flex-col items-end">
                  <span className="text-[8px] font-bold text-[#8A99AF] uppercase">Latency</span>
                  <span className="text-[11px] font-semibold text-[#3C50E0] tabular-nums">{d.avgLat}ms</span>
                </div>
              )}
            </div>
            {d.offline > 0 && (
              <div className="flex items-center gap-2 px-1 text-red-500">
                <div className="w-1.5 h-1.5 rounded-full bg-red-500 animate-pulse" />
                <span className="text-[9px] font-bold uppercase tracking-widest">{d.offline} Drop Signals Detected</span>
              </div>
            )}
          </div>
        ) : (
          <div className="flex flex-col items-center py-4 gap-2">
            <div className="w-1 h-1 rounded-full bg-[#2E3A47]" />
            <p className="text-[10px] font-bold text-[#8A99AF] uppercase tracking-widest">Zero Telemetry Signal</p>
          </div>
        )}
      </div>
    </div>
  );
}

export function HealthMatrix({ entry, lang, days = 90, config }) {
  const t = T[lang] || T.EN || {};
  const [dayMap, setDayMap] = useState({});
  const [loading, setLoading] = useState(true);
  const [dataCount, setDataCount] = useState(0);
  const [tooltip, setTooltip] = useState({ visible: false, cell: null, x: 0, y: 0 });

  useEffect(() => {
    if (!entry?.domain) return;
    setLoading(true);

    const currentYear = new Date().getFullYear();

    api.getDailySummary(entry.domain, currentYear)
      .then((d) => {
        const summaryDays = d.days || [];
        const map = buildDayMapFromSummary(summaryDays);
        const totalChecks = summaryDays.reduce((acc, day) => acc + day.total, 0);
        setDayMap(map);
        setDataCount(totalChecks);
        setLoading(false);
      })
      .catch(() => {
        // Fallback: fetch raw history with a reasonable limit
        const intervalSecs = config?.scheduler_interval || 300;
        const checksPerDay = Math.ceil(86400 / intervalSecs);
        const fallbackLimit = Math.min(checksPerDay * 30 + 100, 10000); // 30 days fallback
        api.getHistory(entry.domain, fallbackLimit)
          .then((d) => {
            const results = d.results || [];
            // Build map from raw records using legacy approach
            const map = {};
            for (const h of results) {
              const dt = h.checked_at ? new Date(h.checked_at) : null;
              if (!dt) continue;
              const key = dt.toLocaleDateString("en-CA", { timeZone: "Asia/Jakarta" });
              if (!map[key]) map[key] = { online: 0, offline: 0, total: 0, latSum: 0, latCount: 0 };
              map[key].total++;
              if (h.http?.online) map[key].online++;
              else map[key].offline++;
              if (h.http?.latency_ms > 0) { map[key].latSum += h.http.latency_ms; map[key].latCount++; }
            }
            for (const k of Object.keys(map)) {
              const d = map[k];
              d.uptimePct = d.total > 0 ? (d.online / d.total) * 100 : 0;
              d.avgLat = d.latCount > 0 ? Math.round(d.latSum / d.latCount) : 0;
            }
            const totalChecks = results.length;
            setDayMap(map);
            setDataCount(totalChecks);
            setLoading(false);
          })
          .catch(() => setLoading(false));
      });
  }, [entry?.domain, entry?.checked_at, config?.scheduler_interval]);

  const cols = useMemo(() => buildGrid(), []);
  
  const daysWithData = useMemo(
    () => cols.flatMap((col) => col).filter((c) => c.isValid && !c.isFuture && dayMap[c.key]?.total > 0).length,
    [dayMap, cols],
  );

  const isID = lang === "ID";
  const monthNames = useMemo(() => isID ? [
    "Jan", "Feb", "Mar", "Apr", "Mei", "Jun",
    "Jul", "Agt", "Sep", "Okt", "Nov", "Des"
  ] : [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", 
    "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"
  ], [isID]);

  const { totalChecks, overallUptime } = useMemo(() => {
    let checks = 0;
    let online = 0;
    for (const d of Object.values(dayMap)) {
      checks += d.total;
      online += d.online;
    }
    return {
      totalChecks: checks,
      overallUptime: checks > 0 ? (online / checks * 100).toFixed(2) : "0.00",
    };
  }, [dayMap]);

  return (
    <div className="nw-card p-6 sm:p-8 relative overflow-hidden group/matrix animate-in fade-in slide-in-from-bottom-4 duration-700">
      <div className="absolute right-0 top-0 w-48 h-48 bg-[#3C50E0]/5 rounded-full blur-[80px] -mr-16 -mt-16 pointer-events-none" />

      <div className="flex flex-col sm:flex-row items-start sm:items-center justify-between mb-8 flex-wrap gap-6 relative z-10">
        <div className="flex items-center gap-4">
          <div className="w-10 h-10 rounded-sm bg-[#3C50E0]/15 border border-[#3C50E0]/30 flex items-center justify-center transition-transform duration-500">
            <Activity size={20} className="text-[#3C50E0]" />
          </div>
          <div className="flex flex-col">
            <div className="flex items-center gap-2.5">
              <span className="text-sm font-semibold tracking-wider text-[#DEE4EE] uppercase leading-none">
                {t.healthMatrix}
              </span>
            </div>
            <span className="text-[10px] font-semibold text-[#8A99AF] uppercase tracking-widest mt-2 flex items-center gap-1.5">
              Performance Persistence Map
            </span>
          </div>
        </div>

        <div className="flex items-center gap-2 p-1.5 bg-[#1C2434] rounded-sm border border-[#2E3A47]">
          {[
            { c: "#2EE5B5", l: "Healthy" },
            { c: "#A3E635", l: "Stable" },
            { c: "#FBBF24", l: "Slow" },
            { c: "#FB923C", l: "Degraded" },
            { c: "#EF4444", l: "Offline" },
          ].map(({ c, l }) => (
            <div key={l} className="group/leg flex items-center gap-1.5 px-2 py-1 rounded-sm hover:bg-white/5 transition-all cursor-default">
              <span className="w-2 h-2 rounded-full shadow-sm group-hover/leg:scale-125 transition-transform" style={{ background: c }} />
              <span className="text-[8px] font-bold text-[#8A99AF] group-hover/leg:text-[#DEE4EE] uppercase tracking-widest hidden lg:block transition-colors">{l}</span>
            </div>
          ))}
          <div className="w-px h-4 bg-[#2E3A47] mx-1" />
          <div className="flex items-center gap-1.5 px-2">
            <span className="w-2 h-2 rounded-full border border-[#2E3A47] bg-[#24303F]" />
            <span className="text-[8px] font-bold text-[#8A99AF] uppercase tracking-widest hidden lg:block">Empty</span>
          </div>
        </div>
      </div>

      {loading ? (
        <div className="flex flex-col items-center justify-center py-12 gap-4">
          <div className="flex gap-1.5">
            {[0, 1, 2].map((i) => (
              <div key={i} className="w-2 h-2 rounded-full animate-bounce bg-[#3C50E0]"
                style={{ animationDelay: `${i * 150}ms` }} />
            ))}
          </div>
          <span className="text-[9px] font-bold text-[#8A99AF] uppercase tracking-[0.4em]">Aggregating History...</span>
        </div>
      ) : dataCount === 0 ? (
        <div className="flex flex-col items-center justify-center py-12 px-6 rounded-sm border border-dashed border-[#2E3A47] bg-[#1C2434]">
          <Activity size={32} className="text-[#8A99AF] mb-4" />
          <p className="text-[11px] font-bold text-[#8A99AF] uppercase tracking-widest text-center">No telemetry data detected for this period</p>
          <p className="text-[9px] font-bold text-[#8A99AF] uppercase tracking-widest mt-2">{t.noData}</p>
        </div>
      ) : (
        <div className="relative">
          <div className="relative flex">
            {/* Months Labels (Vertical) */}
            <div className="flex flex-col gap-1.5 pr-2 pt-[22px] text-[9px] font-bold text-[#8A99AF] uppercase tracking-wider select-none justify-start">
              {monthNames.map((month, idx) => (
                <div key={idx} className="h-5 flex items-center justify-end min-w-[24px]">
                  {month}
                </div>
              ))}
            </div>

            {/* Scrollable Grid */}
            <div className="overflow-x-auto pb-4 custom-scrollbar flex-1 w-full">
              {/* Day numbers at the top (Horizontal) */}
              <div className="relative mb-1.5 flex justify-between w-full px-1 text-[9px] font-bold text-[#8A99AF] uppercase tracking-widest h-4">
                {cols.map((col, ci) => {
                  const dayNum = ci + 1;
                  const isLabel = true;
                  return (
                    <div key={ci} className="flex-1 relative flex items-center justify-center">
                      {isLabel && (
                        <span className="absolute bottom-0 text-[8px] font-bold text-[#8A99AF]">
                          {dayNum}
                        </span>
                      )}
                    </div>
                  );
                })}
              </div>

              {/* Grid of Dots */}
              <div className="flex justify-between w-full px-1">
                {cols.map((col, ci) => (
                  <div key={ci} className="flex flex-col gap-1.5 flex-1 items-center">
                    {col.map((cell) => {
                      const cellData = (!cell.isValid || cell.isFuture) ? null : dayMap[cell.key];
                      const color = cell.isValid ? getDayColor(cellData, config) : "transparent";
                      const opacity = cell.isValid ? (cell.isFuture ? 0.15 : getDayOpacity(cellData, config)) : 0;
                      const hasData = cell.isValid && !cell.isFuture && cellData?.total > 0;
                      const borderBg = cell.isFuture ? "rgba(255,255,255,0.03)" : "rgba(255,255,255,0.12)";
                      return (
                        <div
                          key={cell.month + "-" + cell.day}
                          className={cn(
                            "w-5 h-5 transition-all duration-300 relative group/cell",
                            cell.isValid ? "hover:scale-[1.3] hover:z-20 cursor-crosshair" : "pointer-events-none opacity-0"
                          )}
                          style={{
                            background: borderBg,
                            clipPath: cell.isValid ? "polygon(30% 0%, 70% 0%, 100% 30%, 100% 70%, 70% 100%, 30% 100%, 0% 70%, 0% 30%)" : "none",
                          }}
                          onMouseEnter={(e) => {
                            if (!cell.isValid || cell.isFuture) return;
                            setTooltip({ visible: true, cell, x: e.clientX, y: e.clientY });
                          }}
                          onMouseMove={(e) => {
                            if (!cell.isValid || cell.isFuture) return;
                            setTooltip((p) => ({ ...p, x: e.clientX, y: e.clientY }));
                          }}
                          onMouseLeave={() => setTooltip({ visible: false, cell: null, x: 0, y: 0 })}
                        >
                          {/* Inner Fill */}
                          {cell.isValid && (
                            <div
                              className="absolute inset-[1px] transition-all duration-300"
                              style={{
                                background: color,
                                opacity: cell.isFuture ? 0.15 : (hasData ? opacity : 0.25),
                                clipPath: "polygon(30% 0%, 70% 0%, 100% 30%, 100% 70%, 70% 100%, 30% 100%, 0% 70%, 0% 30%)"
                              }}
                            />
                          )}
                          {hasData && (
                            <div
                              className="absolute inset-[1px] bg-white opacity-0 group-hover/cell:opacity-20 transition-opacity"
                              style={{
                                clipPath: "polygon(30% 0%, 70% 0%, 100% 30%, 100% 70%, 70% 100%, 30% 100%, 0% 70%, 0% 30%)"
                              }}
                            />
                          )}
                        </div>
                      );
                    })}
                  </div>
                ))}
              </div>
            </div>
          </div>

          <div className="flex flex-col sm:flex-row items-center justify-between mt-8 pt-6 border-t border-[#2E3A47] gap-4">
            <div className="flex items-center gap-6">
              <div className="flex flex-col">
                <span className="text-[8px] font-bold text-[#8A99AF] uppercase tracking-widest mb-1">Total Observations</span>
                <span className="text-sm font-semibold text-[#DEE4EE] tabular-nums">{totalChecks.toLocaleString()} <span className="text-[9px] text-[#8A99AF]">Samples</span></span>
              </div>
              <div className="w-px h-8 bg-[#2E3A47]" />
              <div className="flex flex-col">
                <span className="text-[8px] font-bold text-[#8A99AF] uppercase tracking-widest mb-1">Period Uptime</span>
                <span className={cn(
                  "text-sm font-semibold tabular-nums transition-colors",
                  parseFloat(overallUptime) >= 99 ? "text-emerald-500" : "text-amber-500"
                )}>{overallUptime}%</span>
              </div>
            </div>

            <div className="flex items-center gap-4 bg-[#1C2434] px-4 py-2 rounded-sm border border-[#2E3A47]">
              <span className="text-[9px] font-bold text-[#8A99AF] uppercase tracking-widest">{daysWithData} Active Days Analyzed</span>
              <div className="flex gap-0.5">
                {[0, 1, 2, 3].map(i => <div key={i} className="w-1 h-1 rounded-full bg-[#2E3A47]" />)}
              </div>
            </div>
          </div>
        </div>
      )}

      {tooltip.visible && tooltip.cell && createPortal(
        <Tooltip cell={tooltip.cell} data={dayMap} x={tooltip.x} y={tooltip.y} config={config} />,
        document.body
      )}
    </div>
  );
}
