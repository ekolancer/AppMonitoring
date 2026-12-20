export const OBSERVATION_TOLERANCE_SECONDS = 30;
const DEFAULT_INTERVAL_SECONDS = 60;

export function observationState(entry, domainInterval, schedulerInterval, now) {
  if (entry.checked_at == null) return "missing";
  const checkedAt = Date.parse(entry.checked_at);
  if (!Number.isFinite(checkedAt)) return "unknown";

  const validInterval = (value) => Number.isInteger(value) && value >= 60 && value <= 86400;
  const interval = validInterval(domainInterval) ? domainInterval
    : validInterval(schedulerInterval) ? schedulerInterval : DEFAULT_INTERVAL_SECONDS;
  return entry.stale || entry.monitoring_paused
    || now - checkedAt > (interval + OBSERVATION_TOLERANCE_SECONDS) * 1000 ? "stale" : "current";
}

export const isCurrentObservation = (entry) =>
  entry.observationState === "current" && !entry.refreshFailed;
