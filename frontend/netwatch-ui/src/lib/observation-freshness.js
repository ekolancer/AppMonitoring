export const OBSERVATION_TOLERANCE_SECONDS = 30;
const DEFAULT_INTERVAL_SECONDS = 60;

export function observationInterval(domainInterval, schedulerInterval) {
  const validInterval = (value) => Number.isInteger(value) && value >= 60 && value <= 86400;
  return validInterval(domainInterval) ? domainInterval
    : validInterval(schedulerInterval) ? schedulerInterval : DEFAULT_INTERVAL_SECONDS;
}

export function observationState(entry, domainInterval, schedulerInterval, now) {
  if (entry.checked_at == null) return "missing";
  const checkedAt = Date.parse(entry.checked_at);
  if (!Number.isFinite(checkedAt)) return "unknown";

  const interval = observationInterval(domainInterval, schedulerInterval);
  return entry.stale || entry.monitoring_paused
    || now - checkedAt > (interval + OBSERVATION_TOLERANCE_SECONDS) * 1000 ? "stale" : "current";
}

export const isCurrentObservation = (entry) =>
  entry.observationState === "current" && !entry.refreshFailed;

export function monitoringNow(reference, elapsed, fallback) {
  return reference ? reference.time + Math.max(0, elapsed - reference.receivedAt) : fallback;
}

export function observationAge(checkedAt, now) {
  if (checkedAt == null) return "Belum ada observasi";
  const seconds = Math.floor((now - Date.parse(checkedAt)) / 1000);
  if (!Number.isFinite(seconds)) return "Waktu tidak valid";
  if (seconds < 0) return "Waktu di masa depan";
  if (seconds < 60) return `${seconds} dtk`;
  if (seconds < 3600) return `${Math.floor(seconds / 60)} mnt ${seconds % 60} dtk`;
  if (seconds < 86400) return `${Math.floor(seconds / 3600)} jam ${Math.floor(seconds / 60) % 60} mnt`;
  return `${Math.floor(seconds / 86400)} hari ${Math.floor(seconds / 3600) % 24} jam`;
}

export function newestObservation(entries) {
  let latest = -Infinity;
  let checkedAt = null;
  for (const entry of entries) {
    const time = Date.parse(entry.checked_at);
    if (time > latest) {
      latest = time;
      checkedAt = entry.checked_at;
    }
  }
  return checkedAt;
}
