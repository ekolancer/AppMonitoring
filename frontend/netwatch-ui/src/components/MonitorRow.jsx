import { memo, useState } from "react";
import { RefreshCw, Trash2, ArrowUpRight, Activity, Satellite, GlobeOff, PauseCircle } from "lucide-react";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";
import { statusOf, fmtShort, sslDaysV, gradeV } from "../lib/helpers";
import { Sparkline } from "./ui/Sparkline";
import { Pill } from "./ui/Pill";
import { PulseDot } from "./LivePulse";

function MonitorRowBase({ entry, onSelect, onRecheck, onRemove, index = 0 }) {
  const [showConfirm, setShowConfirm] = useState(false);
  const st = statusOf(entry);
  const paused = entry.monitoring_paused === true;
  const neverChecked = st === "never";
  const latency = entry.http?.latency_ms;
  const latSeries = entry._latSeries || [];

  const borderColor = {
    online: "border-nw-border hover:border-nw-success/50",
    offline: "border-nw-border hover:border-nw-danger/50",
    checking: "border-nw-border hover:border-nw-primary/50",
    unknown: "border-nw-border opacity-50",
  }[st] || "border-nw-border";

  const glowColor = {
    online: "bg-nw-success/10",
    offline: "bg-nw-danger/10",
    checking: "bg-nw-primary/10",
    unknown: "bg-transparent",
  }[st] || "bg-transparent";

  const latencyColor =
    latency == null ? "text-nw-text-secondary"
      : latency < 200 ? "text-nw-success"
        : latency < 600 ? "text-nw-warning"
          : "text-nw-danger";

  return (
    <div
      onClick={() => onSelect(entry.domain)}
      className={cn(
        "group relative flex flex-col p-4 rounded-md border bg-nw-surface h-[200px] cursor-pointer overflow-hidden transition-all duration-300 animate-in fade-in slide-in-from-bottom-3 fill-mode-both",
        "hover:-translate-y-1 hover:shadow-lg hover:border-nw-primary/30",
        borderColor,
        entry._checking && "opacity-70",
        paused && "opacity-60"
      )}
      style={{ animationDelay: `${index * 45}ms` }}
    >
      {/* Confirmation Overlay */}
      {showConfirm && (
        <div
          className="absolute inset-0 bg-nw-surface/95 backdrop-blur-sm z-50 flex flex-col items-center justify-center p-4 transition-all duration-200 animate-fadeInUp"
          onClick={e => e.stopPropagation()}
        >
          <div className="text-[10px] font-bold text-nw-danger uppercase tracking-wider mb-1">
            Hapus Domain?
          </div>
          <div className="text-[12px] font-semibold text-nw-text mb-4 max-w-full truncate px-2">
            {entry.domain}
          </div>
          <div className="flex items-center gap-2 w-full max-w-[180px]">
            <Button
              variant="outline"
              size="sm"
              className="flex-1 h-8 min-h-0 text-[11px] font-bold"
              onClick={e => { e.stopPropagation(); setShowConfirm(false); }}
            >
              Batal
            </Button>
            <Button
              variant="destructive"
              size="sm"
              className="flex-1 h-8 min-h-0 text-[11px] font-bold"
              onClick={e => { e.stopPropagation(); setShowConfirm(false); onRemove(entry.domain); }}
            >
              Hapus
            </Button>
          </div>
        </div>
      )}
      {/* Glow corner */}
      <div className={cn(
        "absolute -top-10 -right-10 w-24 h-24 blur-[40px] rounded-full opacity-0 group-hover:opacity-100 transition-opacity duration-500",
        glowColor
      )} />

      {/* Header */}
      <div className="flex justify-between items-start mb-1.5 relative z-10">
        <div className="flex-1 min-w-0 pr-2">
          <div className="text-[13.5px] font-bold text-nw-text truncate group-hover:text-nw-primary transition-colors duration-150 leading-tight mb-0.5">
            {entry.domain}
          </div>
          <div className="flex items-center gap-1">
            <PulseDot status={st} size={6} />
            <span className={cn(
              "text-[9.5px] font-semibold uppercase tracking-wider",
              paused || neverChecked ? "text-nw-text-muted"
                : st === "online" ? "text-nw-success"
                  : st === "offline" ? "text-nw-danger"
                    : "text-nw-primary"
            )}>
              {paused ? "Dijeda"
                : st === "online" ? "Online"
                  : st === "offline" ? "Offline"
                    : neverChecked ? "Belum pernah dicek"
                      : "Checking..."}
            </span>
          </div>
        </div>
        {paused ? (
          <Pill v="neutral" className="gap-1 px-1.5 py-0.5 text-[10px]">
            <PauseCircle size={10} />
            Dijeda
          </Pill>
        ) : entry.http && (
          <span className={cn(
            "px-1.5 py-0.5 text-[10px] font-semibold rounded-sm tabular-nums",
            entry.http.online
              ? "bg-nw-success/15 text-nw-success"
              : "bg-nw-danger/15 text-nw-danger"
          )}>
            {entry.http.status_code || "—"}
          </span>
        )}
      </div>

      {/* Center — Latency */}
      <div className="flex-1 flex flex-col items-center justify-center my-1 relative z-10">
        {latency != null ? (
          <div className="flex flex-col items-center justify-center">
            <span className={cn(
              "text-[28px] font-extrabold tabular-nums tracking-tight leading-none transition-colors duration-300",
              latencyColor
            )}>
              {latency}
              <span className="text-[11px] ml-1 font-semibold text-nw-text-muted">ms</span>
            </span>
            <div className="flex items-center gap-1 mt-1">
              <Activity size={9} className="text-nw-text-muted" />
              <span className="text-[9px] font-medium text-nw-text-muted uppercase tracking-wider">Last Check: {fmtShort(entry.checked_at)}{paused ? " (dijeda)" : ""}</span>
            </div>
          </div>
        ) : (
          <div className="flex flex-col items-center justify-center opacity-40">
            {st === "offline" ? (
              <GlobeOff size={22} className="mb-1.5 text-nw-danger animate-pulse" />
            ) : neverChecked ? (
              <Satellite size={22} className="mb-1.5" />
            ) : (
              <Satellite size={22} className="mb-1.5 animate-bounce" />
            )}
            <span className="text-[9px] font-semibold text-nw-text-muted uppercase tracking-wider">
              {st === "offline" ? "Offline" : neverChecked ? "Belum pernah dicek" : "Pinging..."}
            </span>
          </div>
        )}

        {latSeries.length > 3 && (
          <div className="absolute inset-x-0 bottom-0 py-1 opacity-20 group-hover:opacity-50 transition-opacity pointer-events-none">
            <Sparkline values={latSeries} color={st === "online" ? "#10b981" : "#ef4444"} h={24} w={180} />
          </div>
        )}
      </div>

      {/* Footer */}
      <div className="mt-auto pt-2.5 border-t border-nw-border flex items-center justify-between relative z-10">
        <div className="flex items-center gap-1.5">
          {entry.ssl && (
            <div className="flex items-center gap-1.5">
              {entry.ssl.grade && (
                <div className={cn(
                  "h-6 px-1.5 flex items-center justify-center rounded-sm font-bold text-[9px] uppercase tracking-wider",
                  gradeV(entry.ssl.grade) === "green" ? "bg-nw-success/20 text-nw-success"
                    : gradeV(entry.ssl.grade) === "blue" ? "bg-nw-primary/20 text-nw-primary"
                      : "bg-nw-warning/20 text-nw-warning"
                )}>
                  Grade {entry.ssl.grade}
                </div>
              )}
              {entry.ssl.days_remaining != null && (
                <span className={cn(
                  "h-6 px-1.5 flex items-center justify-center rounded-sm font-bold text-[9px] tabular-nums uppercase tracking-wider",
                  sslDaysV(entry.ssl.days_remaining) === "green" ? "bg-nw-success/20 text-nw-success"
                    : sslDaysV(entry.ssl.days_remaining) === "amber" ? "bg-nw-warning/20 text-nw-warning"
                      : "bg-nw-danger/20 text-nw-danger"
                )}>
                  {entry.ssl.days_remaining} Hari
                </span>
              )}
            </div>
          )}
        </div>

        {/* Action reveal */}
        <div className="flex items-center opacity-100 lg:opacity-0 lg:group-hover:opacity-100 transition-all duration-200">
          <div className="flex items-center gap-0.5">
            {onRecheck && (
              <Button
                variant="ghost"
                size="icon"
                className="h-8 w-8 min-h-0 lg:h-7 lg:w-7 lg:min-h-0 rounded-sm text-nw-text-secondary hover:text-nw-primary hover:bg-nw-primary/10"
                onClick={e => { e.stopPropagation(); onRecheck(entry.domain); }}
              >
                <RefreshCw size={12} className={cn(entry._checking && "animate-spin")} />
              </Button>
            )}
            {onRemove && (
              <Button
                variant="ghost"
                size="icon"
                className="h-8 w-8 min-h-0 lg:h-7 lg:w-7 lg:min-h-0 rounded-sm text-nw-text-secondary hover:text-nw-danger hover:bg-nw-danger/10"
                onClick={e => { e.stopPropagation(); setShowConfirm(true); }}
              >
                <Trash2 size={12} />
              </Button>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}

export const MonitorRow = memo(MonitorRowBase, (prev, next) => {
  const a = prev.entry;
  const b = next.entry;
  return (
    prev.index === next.index &&
    prev.onSelect === next.onSelect &&
    prev.onRecheck === next.onRecheck &&
    prev.onRemove === next.onRemove &&
    a.domain === b.domain &&
    a.checked_at === b.checked_at &&
    a._checking === b._checking &&
    a.monitoring_paused === b.monitoring_paused &&
    a.http?.online === b.http?.online &&
    a.http?.status_code === b.http?.status_code &&
    a.http?.latency_ms === b.http?.latency_ms &&
    a.ssl?.valid === b.ssl?.valid &&
    a.ssl?.grade === b.ssl?.grade &&
    a.ssl?.days_remaining === b.ssl?.days_remaining
  );
});
