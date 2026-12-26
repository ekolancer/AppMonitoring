import { memo, useState } from "react";
import { RefreshCw, Archive, ArrowUpRight, Activity, Clock, Satellite, Globe, GlobeOff, PauseCircle } from "lucide-react";
import { Dialog, DialogContent, DialogTitle, DialogDescription } from "./ui/dialog";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";
import { statusOf, fmtShort, sslDaysV, gradeV, monitoringFailure, monitoringStatusLabels, domainHealth, domainHealthLabels, domainHealthTones } from "../lib/helpers";
import { Sparkline } from "./ui/Sparkline";
import { Pill } from "./ui/Pill";
import { PulseDot } from "./LivePulse";

function MonitorRowBase({ entry, onSelect, onRecheck, onRemove, index = 0, layout = "cards" }) {
  const [showConfirm, setShowConfirm] = useState(false);
  const st = statusOf(entry);
  const health = domainHealth(entry);
  const healthTone = domainHealthTones[health];
  const paused = entry.monitoring_paused === true;
  const neverChecked = st === "never";
  const latency = entry.http?.latency_ms;
  const latSeries = entry._latSeries || [];
  const failure = monitoringFailure(entry);

  const borderColor = {
    online: "border-nw-border hover:border-nw-success/50",
    offline: "border-nw-border hover:border-nw-danger/50",
    checking: "border-nw-border hover:border-nw-primary/50",
    unknown: "border-nw-border border-dashed",
  }[st] || "border-nw-border";

  const glowColor = {
    online: "bg-nw-success/10",
    offline: "bg-nw-danger/10",
    checking: "bg-nw-primary/10",
    unknown: "bg-transparent",
  }[st] || "bg-transparent";

  const sslTone = sslDaysV(entry.ssl?.days_remaining, entry.ssl?.warn_days, entry.ssl?.critical_days);
  const latencyThreshold = entry.http?.latency_threshold_exceeded;
  const latencyColor =
    latency == null ? "text-nw-text-secondary"
      : latencyThreshold === true ? "text-nw-warning"
      : latencyThreshold === false || latency < 200 ? "text-nw-success-ink"
        : latency < 600 ? "text-nw-warning"
          : "text-nw-danger-ink";

  const httpBadge = paused ? (
          <Pill v="neutral" className="monitor-domain-http gap-1 px-1.5 py-0.5 text-[10px]">
            <PauseCircle size={10} />
            Dijeda
          </Pill>
        ) : entry.http && (
          <span className={cn(
            !entry.http.status_code && "monitor-domain-http-empty",
            "monitor-domain-http px-1.5 py-0.5 text-[10px] font-semibold rounded-sm tabular-nums",
            st === "online" ? "bg-nw-success/15 text-nw-success-ink"
              : st === "offline" ? "bg-nw-danger/15 text-nw-danger-ink"
                : "text-nw-text-secondary"
          )}>
            {entry.http.status_code || "—"}
            {entry.http.status_mismatch === true && " · tidak sesuai"}
          </span>
        );

  return (
    <div
      onClick={() => {if(!showConfirm)onSelect(entry.domain);}}
      role="group"
      aria-label={entry.domain}
      data-domain-status={paused ? "paused" : st}
      data-domain-health={health}
      className={cn(
        "monitor-domain-card group relative flex flex-col p-4 rounded-md border bg-nw-surface h-[200px] cursor-pointer overflow-hidden transition-all duration-300 animate-in fade-in slide-in-from-bottom-3 fill-mode-both",
        "hover:-translate-y-1 hover:shadow-lg hover:border-nw-primary/30",
        borderColor,
        entry._checking && "border-nw-primary",
        paused && "border-dashed"
      )}
      style={{ animationDelay: `${index * 45}ms` }}
    >
      <Dialog open={showConfirm} onOpenChange={setShowConfirm}><DialogContent onClick={(event)=>event.stopPropagation()} className="bg-nw-surface text-nw-text border-nw-border w-[calc(100%-2rem)]"><DialogTitle>Arsipkan domain?</DialogTitle><DialogDescription className="text-nw-text-secondary">{entry.domain}. Domain akan dihentikan dari monitoring; riwayat tetap disimpan.</DialogDescription><div className="flex gap-2"><Button variant="outline" onClick={(event)=>{event.stopPropagation();setShowConfirm(false);}}>Batal</Button><Button variant="destructive" onClick={(event)=>{event.stopPropagation();setShowConfirm(false);onRemove(entry.domain);}}>Arsipkan</Button></div></DialogContent></Dialog>
      {/* Glow corner */}
      <div className={cn(
        "absolute -top-10 -right-10 w-24 h-24 blur-[40px] rounded-full opacity-0 group-hover:opacity-100 transition-opacity duration-500",
        glowColor
      )} />

      {/* Header */}
      <div className="monitor-domain-identity flex justify-between items-start mb-1.5 relative z-10">
        <div className="monitor-domain-name flex-1 min-w-0 pr-2">
          <span className="monitor-domain-icon" aria-hidden="true"><Globe size={23} /></span>
          <button type="button" onClick={(event)=>{event.stopPropagation();onSelect(entry.domain);}} className="text-left max-w-full text-[13.5px] font-bold text-nw-text truncate group-hover:text-nw-primary-ink transition-colors duration-150 leading-tight mb-0.5">{entry.domain}</button>
          <div className="monitor-domain-status flex items-center gap-1">
            <PulseDot status={st === "checking" ? st : { green: "online", red: "offline" }[healthTone] ?? "unknown"} size={6} />
            <span className={cn(
              "text-[9.5px] font-semibold uppercase tracking-wider",
              {
                green: "text-nw-success-ink",
                amber: "text-nw-warning",
                red: "text-nw-danger-ink",
              }[healthTone] || "text-nw-text-muted"
            )}>
              {domainHealthLabels[health]}
            </span>
          </div>
        </div>
        {layout !== "list" && httpBadge}
      </div>

      {/* Center — Latency */}
      <div className="monitor-domain-latency flex-1 flex flex-col items-center justify-center my-1 relative z-10">
        {latency != null ? (
          <div className="flex flex-col items-center justify-center">
            <span className={cn(
              "text-[28px] font-extrabold tabular-nums tracking-tight leading-none transition-colors duration-300",
              latencyColor
            )}>
              {layout === "list" && <Activity size={13} aria-hidden="true" className="mr-1.5 inline-block text-nw-text-muted" />}
              {Number.isFinite(latency) ? latency.toFixed(1) : "—"}
              <span className="text-[11px] ml-1 font-semibold text-nw-text-muted">ms</span>
            </span>
          </div>
        ) : (
          <div className="monitor-domain-unavailable flex flex-col items-center justify-center">
            {st === "offline" ? (
              <GlobeOff size={22} className="mb-1.5 text-nw-danger-ink animate-pulse" />
            ) : neverChecked ? (
              <Satellite size={22} className="mb-1.5" />
            ) : (
              <Satellite size={22} className={cn("mb-1.5", entry._checking && "animate-pulse")} />
            )}
            <span className="text-xs text-center text-nw-text-secondary" title={failure || undefined}>
              {["stale", "refresh_failed", "never", "checking", "paused"].includes(st) ? monitoringStatusLabels[st] : failure || (st === "offline" ? "Target offline" : "Hasil belum tersedia")}
            </span>
          </div>
        )}

        {entry.checked_at != null && <div className="monitor-observation" data-expired={entry.observationState === "stale" || entry.refreshFailed}>
          <Clock size={12} aria-hidden="true" />
          <span>{entry.checked_at && entry.observationState !== "unknown" && (
            <time dateTime={entry.checked_at}>{fmtShort(entry.checked_at)} WIB</time>
          )}{entry.ageLabel}</span>
        </div>}

        {latSeries.length > 3 && (
          <div className="absolute inset-x-0 bottom-0 py-1 opacity-20 group-hover:opacity-50 transition-opacity pointer-events-none">
            <Sparkline values={latSeries} color={st === "online" ? "#10b981" : "#ef4444"} h={24} w={180} />
          </div>
        )}
      </div>

      {/* Footer */}
      <div className="monitor-domain-footer mt-auto pt-2.5 border-t border-nw-border flex items-center justify-between relative z-10">
        <div className="monitor-domain-ssl flex items-center gap-1.5">
          {layout === "list" && httpBadge}
          {entry.ssl && (
            <div className="flex items-center gap-1.5" aria-label="Indikator SSL">
              <span className={cn("text-[9px] font-semibold", entry.ssl.valid === false && "text-nw-danger-ink")}>
                {entry.ssl.valid === false ? "SSL bermasalah" : "SSL"}
              </span>
              {entry.ssl.grade && (
                <div className={cn(
                  "h-6 px-1.5 flex items-center justify-center rounded-sm font-bold text-[9px] uppercase tracking-wider",
                  gradeV(entry.ssl.grade) === "green" ? "bg-nw-success/20 text-nw-success-ink"
                    : gradeV(entry.ssl.grade) === "blue" ? "bg-nw-primary/20 text-nw-primary-ink"
                      : "bg-nw-warning/20 text-nw-warning"
                )}>
                  Grade {entry.ssl.grade}
                </div>
              )}
              {entry.ssl.days_remaining != null && (
                <span className={cn(
                  "h-6 px-1.5 flex items-center justify-center rounded-sm font-bold text-[9px] tabular-nums uppercase tracking-wider",
                  sslTone === "green" ? "bg-nw-success/20 text-nw-success-ink"
                    : sslTone === "amber" ? "bg-nw-warning/20 text-nw-warning"
                      : "bg-nw-danger/20 text-nw-danger-ink"
                )}>
                  {entry.ssl.days_remaining} Hari
                </span>
              )}
            </div>
          )}
        </div>

        {/* Action reveal */}
        <div className="monitor-domain-actions flex items-center opacity-100 lg:opacity-0 lg:group-hover:opacity-100 lg:group-focus-within:opacity-100 transition-all duration-200">
          <div className="flex items-center gap-0.5">
            {onRecheck && (
              <Button
                variant="ghost"
                size="icon"
                className="h-8 w-8 min-h-0 lg:h-7 lg:w-7 lg:min-h-0 rounded-sm text-nw-text-secondary hover:text-nw-primary-ink hover:bg-nw-primary/10"
                aria-label={`Recheck ${entry.domain}`}
                disabled={entry._checking || paused}
                onClick={e => { e.stopPropagation(); onRecheck(entry.domain); }}
              >
                <RefreshCw size={12} className={cn(entry._checking && "animate-spin")} />
              </Button>
            )}
            {onRemove && (
              <Button
                variant="ghost"
                size="icon"
                className="h-8 w-8 min-h-0 lg:h-7 lg:w-7 lg:min-h-0 rounded-sm text-nw-text-secondary hover:text-nw-danger-ink hover:bg-nw-danger/10"
                aria-label={`Arsipkan ${entry.domain}`}
                onClick={e => { e.stopPropagation(); setShowConfirm(true); }}
              >
                <Archive size={12} />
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
    prev.layout === next.layout &&
    prev.onSelect === next.onSelect &&
    prev.onRecheck === next.onRecheck &&
    prev.onRemove === next.onRemove &&
    a.domain === b.domain &&
    domainHealth(a) === domainHealth(b) &&
    a.checked_at === b.checked_at &&
    a.ageLabel === b.ageLabel &&
    a._checking === b._checking &&
    a.stale === b.stale &&
    a.observationState === b.observationState &&
    a.refreshFailed === b.refreshFailed &&
    a.environment === b.environment &&
    a.monitoring_paused === b.monitoring_paused &&
    a.http?.online === b.http?.online &&
    a.http?.status_code === b.http?.status_code &&
    a.http?.status_mismatch === b.http?.status_mismatch &&
    a.http?.latency_ms === b.http?.latency_ms &&
    a.http?.latency_threshold_exceeded === b.http?.latency_threshold_exceeded &&
    a.ssl?.valid === b.ssl?.valid &&
    a.ssl?.grade === b.ssl?.grade &&
    a.ssl?.warn_days === b.ssl?.warn_days &&
    a.ssl?.critical_days === b.ssl?.critical_days &&
    a.ssl?.days_remaining === b.ssl?.days_remaining
  );
});
