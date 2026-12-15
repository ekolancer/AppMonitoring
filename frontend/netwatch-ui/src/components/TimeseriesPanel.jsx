import { useState, useEffect } from "react";
import { TrendingUp, Zap, Clock, Activity } from "lucide-react";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { cn } from "@/lib/utils";

import { T } from "../lib/i18n";
import { api } from "../lib/api";
import { Sparkline } from "./ui/Sparkline";
import { Spinner } from "./ui/Spinner";

export function TimeseriesPanel({ domain, lang }) {
  const t = T[lang];
  const [hours, setHours] = useState(24);
  const [result, setResult] = useState(null);
  const current = result?.domain === domain && result?.hours === hours;
  const loading = !current;
  const trend = current ? result.trend : null;
  const uptime = current ? result.uptime : null;
  const error = current && result.error;

  useEffect(() => {
    let active = true;
    Promise.all([
      api.getLatencyTrend(domain, hours),
      api.getUptimeWindows(domain),
    ])
      .then(([trend, uptime]) => {
        if (active) setResult({ domain, hours, trend, uptime, error: false });
      })
      .catch(() => {
        if (active) setResult({ domain, hours, trend: null, uptime: null, error: true });
      });
    return () => { active = false; };
  }, [domain, hours]);

  const latencies = (trend?.points || []).map((p) => p.latency_ms).filter((value) => value != null);

  return (
    <div className="glass-card rounded-[2.5rem] p-8 border border-white/60 shadow-2xl relative overflow-hidden mt-8 animate-in fade-in slide-in-from-bottom-4 duration-700">
      <div className="absolute top-0 right-0 w-64 h-64 bg-indigo-500/5 blur-[100px] pointer-events-none rounded-full" />
      
      <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-6 mb-10">
        <div className="flex items-center gap-5">
          <div className="w-12 h-12 rounded-[1.25rem] bg-indigo-500/10 border border-indigo-400/20 flex items-center justify-center shadow-lg">
            <TrendingUp size={20} className="text-indigo-600" />
          </div>
          <div>
            <h3 className="text-base font-black text-slate-900 uppercase tracking-[0.2em]">{t.tsTitle}</h3>
            <p className="text-[9px] font-bold text-slate-600 uppercase tracking-widest mt-1.5">Network Latency Timeframe Analytics</p>
          </div>
        </div>

        <div className="flex items-center gap-2 p-1.5 rounded-2xl glass-card border border-white/60 bg-white/30">
          {[[6,"6H"],[24,"24H"],[72,"3D"],[168,"7D"]].map(([h, lbl]) => (
            <button
              key={h}
              onClick={() => setHours(h)}
              className={cn(
                "px-5 py-2 rounded-xl text-[10px] font-black tracking-widest transition-all",
                hours === h
                  ? "bg-indigo-600 text-slate-900 shadow-lg shadow-indigo-600/20"
                  : "text-slate-600 hover:text-slate-900"
              )}
            >
              {lbl}
            </button>
          ))}
        </div>
      </div>

      <div className="relative min-h-[200px]">
        {loading ? (
          <div className="absolute inset-0 flex flex-col items-center justify-center space-y-4 opacity-40">
             <div className="w-12 h-12 rounded-full border-2 border-dashed border-indigo-400 animate-spin" />
             <p className="text-[10px] font-black text-slate-600 uppercase tracking-widest animate-pulse">Requesting Telemetry Feed...</p>
          </div>
        ) : error ? (
          <p role="alert">{lang === "ID" ? "Data time-series gagal dimuat. Pilih rentang waktu untuk mencoba kembali." : "Unable to load time-series data. Select a time range to retry."}</p>
        ) : (
          <div className="space-y-10">
            {trend && (
              <div className="space-y-8">
                {/* ── Statistical Distribution Tiles ── */}
                <div className="grid grid-cols-2 md:grid-cols-4 gap-4">
                  {[
                    { lbl: "P50 MEDIAN", val: trend.p50_ms, col: "text-emerald-400", sub: "Standard Latency" },
                    { lbl: "P95 PEAK",   val: trend.p95_ms, col: "text-amber-400",   sub: "95th Percentile" },
                    { lbl: "P99 CRIT",   val: trend.p99_ms, col: "text-red-400",     sub: "Critical Jitter" },
                    { lbl: "BASELINE",   val: trend.baseline_ms, col: "text-indigo-600", sub: "Historical Normal" },
                  ].map(({ lbl, val, col, sub }) => (
                    <div key={lbl} className="glass-card p-5 rounded-[1.5rem] border border-white/60 relative overflow-hidden group/tile">
                      <p className="text-[9px] font-black text-slate-600 uppercase tracking-widest mb-3 opacity-60 leading-none">{lbl}</p>
                      <p className={cn("text-2xl font-heading font-black tracking-tight tabular-nums mb-1", col)}>
                        {val != null ? `${val.toFixed(1)}MS` : "—"}
                      </p>
                      <p className="text-[8px] font-bold text-slate-700 uppercase tracking-tighter opacity-80">{sub}</p>
                    </div>
                  ))}
                </div>

                {/* ── Visual Stream Monitor (Sparkline) ── */}
                {latencies.length > 2 && (
                  <div className="space-y-4">
                    <div className="flex items-center justify-between px-2">
                       <p className="text-[9px] font-black text-slate-600 uppercase tracking-[0.2em]">{t.latencyTrend} · {trend.window}</p>
                       <div className="flex items-center gap-2">
                          <span className="text-[9px] font-black text-indigo-600 uppercase tracking-tighter">Live Aggregate</span>
                          <div className="w-1 h-1 rounded-full bg-indigo-500 animate-pulse" />
                       </div>
                    </div>
                    <div className="glass-card p-6 rounded-[2rem] border border-white/60 bg-white/30 shadow-inner relative group">
                       <div className="absolute inset-x-0 bottom-0 h-px bg-gradient-to-r from-transparent via-blue-500/20 to-transparent opacity-0 group-hover:opacity-100 transition-opacity duration-1000" />
                       <Sparkline values={latencies} color="#3b82f6" h={70} w="100%" />
                    </div>
                  </div>
                )}

                {/* ── Anomalous Spike Alerts ── */}
                {trend.spike_count > 0 && (
                  <div className="animate-in fade-in zoom-in-95 duration-500">
                    <Alert className="bg-red-500/5 border border-red-500/20 rounded-[1.5rem] p-5">
                      <div className="flex items-start gap-4">
                        <div className="w-10 h-10 rounded-xl bg-red-500/10 border border-red-500/20 flex items-center justify-center flex-shrink-0">
                           <Zap size={18} className="text-red-400" />
                        </div>
                        <div className="flex-1 min-w-0">
                          <AlertDescription className="text-xs font-bold text-red-400/80 uppercase tracking-widest leading-relaxed">
                            <b className="text-red-400 text-sm">{trend.spike_count} {t.spikes}</b> DETECTED IN MONITORING WINDOW
                            <div className="flex flex-wrap gap-2 mt-4">
                              {trend.anomalies.slice(0, 8).map((a, i) => (
                                <span key={i} className="bg-red-500/10 text-[9px] font-black px-2.5 py-1 rounded-lg border border-red-500/10 tracking-tight">{a}</span>
                              ))}
                            </div>
                          </AlertDescription>
                        </div>
                      </div>
                    </Alert>
                  </div>
                )}
              </div>
            )}

            {/* ── Performance Node Windows (Uptime) ── */}
            {uptime && (
              <div className="pt-4 border-t border-white/60 mt-10">
                <div className="flex items-center gap-3 mb-6">
                   <div className="w-8 h-8 rounded-lg bg-emerald-500/5 border border-emerald-500/10 flex items-center justify-center">
                      <Activity size={14} className="text-emerald-400" />
                   </div>
                   <h4 className="text-[10px] font-black text-slate-600 uppercase tracking-[0.3em]">{t.uptimeWindows} Compliance Monitor</h4>
                </div>
                
                <div className="grid grid-cols-2 sm:grid-cols-5 gap-4">
                  {(uptime.windows || []).map((w, idx) => {
                    const col = w.uptime_pct >= 99 ? "text-emerald-400" : w.uptime_pct >= 90 ? "text-amber-400" : "text-red-400";
                    const bar = w.uptime_pct >= 99 ? "bg-emerald-500 shadow-[0_0_8px_rgba(16,185,129,0.5)]" : w.uptime_pct >= 90 ? "bg-amber-500 shadow-[0_0_8px_rgba(245,158,11,0.5)]" : "bg-red-500 shadow-[0_0_8px_rgba(239,68,68,0.5)]";
                    return (
                      <div key={idx} className="glass-card p-4 rounded-[1.25rem] border border-white/60 bg-white/30 items-center text-center group/win">
                        <p className="text-[9px] font-black text-slate-600 uppercase tracking-widest mb-3 opacity-60 group-hover/win:opacity-100 transition-opacity leading-none">{w.window}</p>
                        <p className={cn("text-lg font-heading font-black tabular-nums mb-3 tracking-tighter", col)}>{w.uptime_pct.toFixed(2)}%</p>
                        <div className="h-[3px] rounded-full bg-white/60 relative overflow-hidden">
                          <div className={cn("absolute inset-y-0 left-0 rounded-full transition-all duration-1000", bar)} style={{ width: `${w.uptime_pct}%` }} />
                        </div>
                      </div>
                    );
                  })}
                </div>
              </div>
            )}
          </div>
        )}
      </div>
    </div>
  );
}
