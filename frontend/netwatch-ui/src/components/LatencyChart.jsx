import { 
  AreaChart, Area, XAxis, YAxis, CartesianGrid, 
  Tooltip, ResponsiveContainer, ReferenceLine 
} from "recharts";
import { TrendingUp, Activity, Satellite } from "lucide-react";

import { T } from "../lib/i18n";
import { cn } from "@/lib/utils";

export function LatencyChart({ data = [], lang, baseline, config }) {
  const t = T[lang] || T.EN || {};
  
  const multiplier = config?.latency_spike_multiplier || 3.0;
  const spikeThreshold = baseline ? baseline * multiplier : null;

  return (
    <div className="nw-card p-6 sm:p-8 relative overflow-hidden group/chart animate-in fade-in slide-in-from-bottom-4 duration-700">
      <div className="absolute right-0 top-0 w-48 h-48 bg-[#3C50E0]/5 rounded-full blur-[80px] -mr-16 -mt-16 pointer-events-none" />
      
      <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4 mb-6 relative z-10">
        <div className="flex items-center gap-4">
           <div className="w-10 h-10 rounded-sm bg-[#3C50E0]/15 border border-[#3C50E0]/30 flex items-center justify-center transition-transform duration-500">
              <Activity size={20} className="text-[#3C50E0]" />
           </div>
           <div className="flex flex-col">
              <div className="flex items-center gap-2.5">
                <span className="text-sm font-semibold tracking-wider text-[#DEE4EE] uppercase leading-none">
                  {t.latencyTrend}
                </span>
                <span className="text-[9px] px-2 py-0.5 rounded-sm font-semibold bg-[#3C50E0]/15 text-[#3C50E0] uppercase tracking-widest border border-[#3C50E0]/30">
                  Live Analysis
                </span>
              </div>
              <span className="text-[10px] font-semibold text-[#8A99AF] uppercase tracking-widest mt-2 flex items-center gap-1.5">
                <span className="w-1.5 h-1.5 rounded-full bg-emerald-500 animate-pulse" />
                Real-time Response Telemetry
              </span>
           </div>
        </div>
        
        <div className="flex items-center gap-3">
           {baseline && (
              <div className="flex items-center gap-3 px-3 py-1.5 rounded-sm bg-[#1C2434] border border-[#2E3A47]">
                 <div className="flex flex-col items-end">
                    <span className="text-[8px] font-bold text-[#8A99AF] uppercase tracking-widest leading-none mb-1">Baseline</span>
                    <span className="text-xs font-semibold text-[#DEE4EE] tabular-nums leading-none">{baseline}ms</span>
                 </div>
                 <div className="w-px h-6 bg-[#2E3A47]" />
                 <div className="flex flex-col items-start">
                    <span className="text-[8px] font-bold text-amber-500 uppercase tracking-widest leading-none mb-1">Spike Limit</span>
                    <span className="text-xs font-semibold text-amber-500 tabular-nums leading-none">{spikeThreshold?.toFixed(0)}ms</span>
                 </div>
              </div>
           )}
           <div className="flex flex-col items-end px-3 py-1.5 rounded-sm bg-[#3C50E0]/10 border border-[#3C50E0]/20">
              <span className="text-[8px] font-bold text-[#8A99AF] uppercase tracking-widest leading-none mb-1">Signals</span>
              <span className="text-xs font-semibold text-[#DEE4EE] tabular-nums leading-none">{data.length} pts</span>
           </div>
        </div>
      </div>

      <div className="h-[220px] w-full mt-2 relative z-10">
        <ResponsiveContainer width="100%" height="100%">
          <AreaChart data={data} margin={{ top: 5, right: 5, left: -25, bottom: 0 }}>
            <defs>
              <linearGradient id="latencyGradient" x1="0" y1="0" x2="0" y2="1">
                <stop offset="5%" stopColor="#3C50E0" stopOpacity={0.3} />
                <stop offset="95%" stopColor="#3C50E0" stopOpacity={0} />
              </linearGradient>
            </defs>
            
            <XAxis 
              dataKey="ts" 
              fontSize={9} 
              fontFamily="'Outfit', sans-serif"
              fontWeight={600}
              tick={{ fill: "#8A99AF" }}
              axisLine={{ stroke: "#2E3A47" }}
              tickLine={false}
              tickFormatter={(v) => {
                try {
                  const d = new Date(v);
                  return d.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', hour12: false });
                } catch { return "" }
              }}
              minTickGap={50}
              dy={10}
            />
            
            <YAxis 
              fontSize={9}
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
                  const dateStr = new Date(ts).toLocaleString([], { month: 'short', day: '2-digit', hour: '2-digit', minute: '2-digit', hour12: false });
                  const diff = baseline ? val - baseline : 0;
                  const isSpike = spikeThreshold && val >= spikeThreshold;
                  
                  return (
                    <div className={cn(
                      "nw-card p-4 shadow-xl flex flex-col gap-3 min-w-[180px]",
                      isSpike ? "border-amber-500/50 bg-[#24303F]" : "bg-[#24303F]"
                    )}>
                      <div className="flex items-center justify-between border-b border-[#2E3A47] pb-2">
                        <span className="text-[10px] font-bold text-[#8A99AF] uppercase tracking-widest">{dateStr}</span>
                        {isSpike ? (
                          <span className="text-[8px] font-bold px-1.5 py-0.5 rounded-sm bg-amber-500 text-white animate-pulse uppercase tracking-widest">SPIKE</span>
                        ) : (
                          <div className="w-1.5 h-1.5 rounded-full bg-[#3C50E0]/20" />
                        )}
                      </div>
                      <div className="flex items-end justify-between">
                         <div className="flex flex-col">
                            <span className="text-[9px] font-bold text-[#8A99AF] uppercase tracking-widest">Latency</span>
                            <span className={cn("text-lg font-bold tabular-nums mt-0.5", isSpike ? "text-amber-500" : "text-[#DEE4EE]")}>
                               {val.toFixed(1)}<span className="text-xs ml-0.5 opacity-60">ms</span>
                            </span>
                         </div>
                         {baseline && (
                           <div className="flex flex-col items-end">
                              <span className={cn("text-xs font-bold tabular-nums flex items-center", diff > 0 ? "text-red-500" : "text-emerald-500")}>
                                 {diff > 0 ? "↑" : "↓"}{Math.abs(diff).toFixed(1)}ms
                              </span>
                              <span className="text-[8px] font-bold text-[#8A99AF] uppercase tracking-widest mt-0.5">vs Base</span>
                           </div>
                         )}
                      </div>
                    </div>
                  );
                }
                return null;
              }}
            />
            
            {baseline && (
              <ReferenceLine y={baseline} stroke="#10b981" strokeDasharray="4 4" strokeWidth={1} />
            )}
            
            {spikeThreshold && (
              <ReferenceLine y={spikeThreshold} stroke="#f59e0b" strokeDasharray="6 2" strokeWidth={1.5} label={{ position: 'right', value: 'SPIKE ZONE', fill: '#f59e0b', fontSize: 8, fontWeight: 700, fontFamily: 'Outfit, sans-serif' }} />
            )}
            
            <Area
              type="monotone"
              dataKey="latency_ms"
              stroke="#3C50E0"
              strokeWidth={2.5}
              fillOpacity={1}
              fill="url(#latencyGradient)"
              animationDuration={800}
              activeDot={{ r: 5, strokeWidth: 0, fill: '#3C50E0' }}
            />
          </AreaChart>
        </ResponsiveContainer>
      </div>
      
      <div className="flex items-center justify-between pt-4 mt-6 border-t border-[#2E3A47] opacity-60 group-hover/chart:opacity-100 transition-opacity">
         <div className="flex items-center gap-2">
           <Satellite size={14} className="text-[#3C50E0]" />
           <p className="text-[8px] font-bold text-[#8A99AF] uppercase tracking-widest">Signal Node 01 · Active Precision Map</p>
         </div>
         <div className="flex gap-1">
            {[0, 1, 2].map((i) => (
              <div key={i} className="w-1 h-1 rounded-full bg-[#2E3A47]" />
            ))}
         </div>
      </div>
    </div>
  );
}