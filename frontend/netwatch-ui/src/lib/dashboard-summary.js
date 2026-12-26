import { domainHealth, domainHealthLabels } from "./helpers.js";
import { isCurrentObservation } from "./observation-freshness.js";

export function uniqueDomains(entries) {
  const latest = new Map();
  for (const entry of entries) {
    const key = entry.domain.trim().toLowerCase().replace(/\.$/, "");
    const previous = latest.get(key);
    if (!previous || !Number.isFinite(Date.parse(previous.checked_at))
        || Date.parse(entry.checked_at) >= Date.parse(previous.checked_at)) {
      latest.set(key, entry);
    }
  }
  return [...latest.values()];
}

export function sslStatus(entry, warnDays, criticalDays) {
  const ssl = entry.ssl;
  if (entry.monitoring_paused || !isCurrentObservation(entry) || !ssl) return "unknown";
  if (!Number.isFinite(ssl.days_remaining)) return "unknown";
  if (ssl.days_remaining <= criticalDays) return "critical";
  if (ssl.valid === false) return "invalid";
  if (ssl.days_remaining <= warnDays) return "warning";
  return ssl.valid === true ? "valid" : "unknown";
}

export const dashboardFilters = {
  all: "Semua domain", ...domainHealthLabels,
  online: "Online", offline: "Offline", "ssl-warn": "Peringatan SSL",
};

export function dashboardSummary(results, warnDays, criticalDays) {
  return summarizeDomains(uniqueDomains(results), warnDays, criticalDays);
}

export function summarizeDomains(entries, warnDays, criticalDays) {
  const rows = Object.fromEntries(Object.keys(dashboardFilters).map(key => [key, []]));
  rows.all = entries;
  const ssl = { valid: 0, warning: 0, critical: 0, invalid: 0, unknown: 0 };
  const security = { A: 0, B: 0, C: 0, partial: 0, unknown: 0 };
  const coverage = { paused: 0, current: 0, stale: 0, missing: 0, unknown: 0 };

  for (const entry of entries) {
    rows[domainHealth(entry)].push(entry);
    const certificate = sslStatus(entry, warnDays, criticalDays);
    ssl[certificate]++;
    if (["critical", "invalid", "warning"].includes(certificate)) rows["ssl-warn"].push(entry);
    // Security scans have their own schedule, independent of HTTP freshness.
    const grade = entry.security_grade;
    security[Object.hasOwn(security, grade) ? grade : "unknown"]++;
    if (entry.monitoring_paused) coverage.paused++;
    else if (isCurrentObservation(entry) && typeof entry.http?.online === "boolean") {
      coverage.current++;
      rows[entry.http.online ? "online" : "offline"].push(entry);
    } else if (entry.observationState === "missing") coverage.missing++;
    else if (entry.observationState === "stale") coverage.stale++;
    else coverage.unknown++;
  }
  const counts = Object.fromEntries(Object.entries(rows).map(([key, list]) => [key, list.length]));
  const health = Object.fromEntries(Object.keys(domainHealthLabels).map(key => [key, counts[key]]));
  return { entries, rows, counts, total: counts.all, health, ssl, security, coverage,
    online: counts.online, offline: counts.offline };
}
