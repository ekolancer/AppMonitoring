import { latencyFormat } from "../lib/latency-format";
import { HealthBadge, StatusBadge } from "@/components/StatusBadge";
import { LockKeyhole, ShieldCheck } from "lucide-react";
import { memo } from "react";
import { RefreshCw, Ellipsis, Activity, Clock, Satellite, Star, LoaderCircle, GlobeOff, PauseCircle } from "lucide-react";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";
import { statusOf, fmtShort, sslDaysV, gradeV, monitoringFailure, monitoringStatusLabels, domainHealth } from "../lib/helpers";
import { DomainLatency } from "./DomainLatency";

function MonitorRowBase({ entry, onFavorite, savingFavorite, onSelect, onRecheck, onActions, index = 0, layout = "cards" }) {
  const st = statusOf(entry);
  const health = domainHealth(entry);
  const paused = entry.monitoring_paused === true;
  const neverChecked = st === "never";
  const latency = entry.http?.latency_ms;
  const failure = monitoringFailure(entry);

  const borderColor = {
    online: "border-nw-border hover:border-nw-success/50",
    offline: "border-nw-border hover:border-nw-danger/50",
    checking: "border-nw-border hover:border-nw-primary/50",
    unknown: "border-nw-border border-dashed",
  }[st] || "border-nw-border";

  const sslTone = sslDaysV(entry.ssl?.days_remaining, entry.ssl?.warn_days, entry.ssl?.critical_days);
  const latencyThreshold = entry.http?.latency_threshold_exceeded;
  const latencyColor =
    latency == null ? "text-nw-text-secondary"
      : latencyThreshold === true ? "text-nw-warning"
      : latencyThreshold === false || latency < 200 ? "text-nw-success-ink"
        : latency < 600 ? "text-nw-warning"
          : "text-nw-danger-ink";

  const httpBadge = paused ? (
    <StatusBadge compact tone="pause" icon={PauseCircle}>Dijeda</StatusBadge>
  ) : entry.http && (
    <StatusBadge compact icon={null}
      className={entry.http.status_code ? "" : "monitor-domain-http-empty"}
      tone={st === "online" ? "ok" : st === "offline" ? "bad" : "idle"}>
      {entry.http.status_code || "—"}
      {entry.http.status_mismatch === true && " · tidak sesuai"}
    </StatusBadge>
  );

  return (
    <div
      onClick={() => onSelect(entry.domain)}
      role="group"
      aria-label={entry.domain}
      data-domain-status={paused ? "paused" : st}
      data-domain-health={health}
      className={cn(
        "monitor-domain-card group relative flex flex-col p-4 rounded-md border bg-nw-surface h-[200px] cursor-pointer overflow-hidden transition-colors duration-150 animate-in fade-in slide-in-from-bottom-3 fill-mode-both",
        "hover:border-nw-primary/30",
        borderColor,
        entry._checking && "border-nw-primary",
        paused && "border-dashed"
      )}
      style={{ animationDelay: `${index * 45}ms` }}
    >
      {/* Header */}
      <div className="monitor-domain-identity flex justify-between items-start mb-1.5 relative z-10">
        <div className="monitor-domain-name flex-1 min-w-0 pr-2">
          <button type="button" className="monitor-domain-icon domain-star" id={`favorite-${entry.domain}`}
            aria-label={`Favorit ${entry.domain}`} aria-pressed={entry.favorite}
            aria-busy={savingFavorite} aria-disabled={savingFavorite}
            onClick={event => {
              event.stopPropagation();
              if (!savingFavorite) onFavorite(entry, event.currentTarget);
            }}>
            {savingFavorite ? <LoaderCircle size={17} className="motion-safe:animate-spin" aria-hidden="true" />
              : <Star size={17} fill={entry.favorite ? "currentColor" : "none"} aria-hidden="true" />}
          </button>
          <button type="button" onClick={(event)=>{event.stopPropagation();onSelect(entry.domain);}} className="text-left max-w-full text-[13.5px] font-semibold text-nw-text truncate group-hover:text-nw-primary-ink transition-colors duration-150 leading-tight mb-0.5">{entry.domain}</button>
          <div className="monitor-domain-status flex items-center gap-1">
            <HealthBadge compact health={health} checking={st === "checking"} />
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
              {Number.isFinite(latency) ? latencyFormat.format(latency) : "—"}
              <span className="text-[11px] ml-1 font-semibold text-nw-text-muted">ms</span>
            </span>
          </div>
        ) : (
          <div className="monitor-domain-unavailable flex flex-col items-center justify-center">
            {st === "offline" ? (
              <GlobeOff size={22} className="mb-1.5 text-nw-danger-ink" />
            ) : neverChecked ? (
              <Satellite size={22} className="mb-1.5" />
            ) : (
              <Satellite size={22} className={cn("mb-1.5", entry._checking && "animate-pulse")} />
            )}
            <span className="text-xs text-center text-nw-text-secondary" data-tip-detail="" tabIndex={failure ? 0 : undefined} data-noc-tip={failure || undefined}>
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

      </div>
      <DomainLatency samples={entry.latency_samples} interval={entry.interval}
        paused={paused} stale={entry.observationState === "stale"} />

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
                <StatusBadge compact tone={gradeV(entry.ssl.grade)} icon={ShieldCheck}>
                  Grade {entry.ssl.grade}
                </StatusBadge>
              )}
              {entry.ssl.days_remaining != null && (
                <StatusBadge compact tone={sslTone === "amber" ? "info" : sslTone} icon={LockKeyhole}>
                  {entry.ssl.days_remaining} Hari
                </StatusBadge>
              )}
            </div>
          )}
        </div>

        <div className="monitor-domain-actions flex items-center">
          <div className="flex items-center gap-0.5">
            {onRecheck && (
              <Button
                variant="ghost"
                size="icon"
                className="h-8 w-8 min-h-0 lg:h-7 lg:w-7 lg:min-h-0 rounded-sm text-nw-text-secondary hover:text-nw-primary-ink hover:bg-nw-primary/10"
                aria-label={`Periksa ulang ${entry.domain}`}
                disabled={entry._checking || paused}
                onClick={e => { e.stopPropagation(); onRecheck(entry.domain); }}
              >
                <RefreshCw size={12} className={cn(entry._checking && "animate-spin")} />
              </Button>
            )}
            <button type="button" className="domain-actions-trigger" aria-haspopup="dialog"
              aria-label={`Aksi cepat ${entry.domain}`}
              onClick={event => {
                event.stopPropagation();
                onActions({ domain: entry.domain, trigger: event.currentTarget });
              }}>
              <Ellipsis size={18} aria-hidden="true" />
            </button>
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
    prev.onFavorite === next.onFavorite &&
    prev.savingFavorite === next.savingFavorite &&
    a.favorite === b.favorite &&
    prev.index === next.index &&
    prev.layout === next.layout &&
    prev.onSelect === next.onSelect &&
    prev.onRecheck === next.onRecheck &&
    prev.onActions === next.onActions &&
    a.domain === b.domain &&
    domainHealth(a) === domainHealth(b) &&
    a.latency_samples === b.latency_samples &&
    a.interval === b.interval &&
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
