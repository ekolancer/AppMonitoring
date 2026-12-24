import { domainHealth } from "./helpers.js";

export const HEALTH_MIN_COVERAGE = 80;
export const HEALTH_MIN_LATENCY_SAMPLES = 20;
export const HEALTH_P95_REFERENCE_MS = 500;

export function domainHealthScore(report) {
  const availability = report.availability_time_pct;
  const coverage = report.coverage_pct;
  const p95 = report.p95_latency_ms;
  const components = [
    { id: "availability", label: "Availability", weight: 60, score: availability },
    { id: "coverage", label: "Cakupan observasi", weight: 25, score: coverage },
    { id: "latency", label: "Latensi P95", weight: 15,
      score: Number.isFinite(p95) && p95 >= 0 ? (p95 <= HEALTH_P95_REFERENCE_MS ? 100 : 100 * HEALTH_P95_REFERENCE_MS / p95) : null },
  ].map(component => ({
    ...component,
    contribution: Number.isFinite(component.score) ? component.score * component.weight / 100 : null,
  }));
  let reason = null;
  if (report.completeness !== "complete") reason = "history";
  else if (!Number.isFinite(coverage) || coverage < HEALTH_MIN_COVERAGE) reason = "coverage";
  else if (!Number.isFinite(availability)) reason = "availability";
  else if (!Number.isSafeInteger(report.latency_sample_count) || report.latency_sample_count < HEALTH_MIN_LATENCY_SAMPLES
    || components[2].contribution == null) reason = "latency";

  return {
    components,
    reason,
    score: reason ? null : components.reduce((sum, component) => sum + component.contribution, 0),
  };
}

export function healthIndicators(observation) {
  if (!observation) return ["unknown"];
  const status = domainHealth(observation);
  if (status === "unstable" && domainHealth({ ...observation, flapping: false }) === "down") {
    return ["down", status];
  }
  return [status];
}
