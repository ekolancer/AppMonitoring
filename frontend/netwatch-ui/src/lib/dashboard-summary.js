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
  if (!isCurrentObservation(entry) || !ssl) return "unknown";
  if (!Number.isFinite(ssl.days_remaining)) return "unknown";
  if (ssl.days_remaining <= criticalDays) return "critical";
  if (ssl.valid === false) return "invalid";
  if (ssl.days_remaining <= warnDays) return "warning";
  return ssl.valid === true ? "valid" : "unknown";
}

export function dashboardSummary(results, warnDays, criticalDays) {
  const entries = uniqueDomains(results);
  const health = Object.fromEntries(Object.keys(domainHealthLabels).map(key => [key, 0]));
  const ssl = { valid: 0, warning: 0, critical: 0, invalid: 0, unknown: 0 };
  const security = { A: 0, B: 0, C: 0, partial: 0, unknown: 0 };
  const coverage = { current: 0, stale: 0, missing: 0, unknown: 0 };
  let online = 0, offline = 0;
  for (const entry of entries) {
    health[domainHealth(entry)]++;
    ssl[sslStatus(entry, warnDays, criticalDays)]++;
    // Security scans have their own schedule, independent of HTTP freshness.
    const grade = entry.security_grade;
    security[Object.hasOwn(security, grade) ? grade : "unknown"]++;
    if (isCurrentObservation(entry) && typeof entry.http?.online === "boolean") {
      coverage.current++;
      if (entry.http.online) online++;
      else offline++;
    } else if (entry.observationState === "missing") coverage.missing++;
    else if (entry.observationState === "stale") coverage.stale++;
    else coverage.unknown++;
  }
  return { entries, total: entries.length, health, ssl, security, coverage, online, offline };
}
