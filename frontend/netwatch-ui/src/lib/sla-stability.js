export const MIN_STABILITY_COVERAGE = 95;
export const MIN_STABILITY_LATENCY_SAMPLES = 20;

function exclusion(row) {
  if (!Number.isFinite(row.coverage_pct) || row.coverage_pct < MIN_STABILITY_COVERAGE) return "coverage";
  if (row.completeness !== "complete" || row.incident_metrics_complete !== true
      || !Number.isSafeInteger(row.started_incident_count) || !Number.isSafeInteger(row.incident_count)) return "history";
  if (!Number.isFinite(row.p95_latency_ms) || !Number.isSafeInteger(row.latency_sample_count)
      || row.latency_sample_count < MIN_STABILITY_LATENCY_SAMPLES) return "latency";
  if (!Number.isFinite(row.downtime_secs) || (row.incident_count > 0 && !Number.isFinite(row.mttr_secs))) return "duration";
  return null;
}

function byDomain(a, b) {
  return a.row.domain.localeCompare(b.row.domain, "en");
}

function recoveryOrder(a, b) {
  if (a.incident_count === 0 || b.incident_count === 0) {
    return Number(a.incident_count > 0) - Number(b.incident_count > 0);
  }
  return a.mttr_secs - b.mttr_secs;
}

export function rankSlaStability(records) {
  const ranked = [];
  const excluded = [];
  for (const row of records) {
    const reason = exclusion(row);
    (reason ? excluded : ranked).push({ row, reason });
  }
  ranked.sort((a, b) =>
    a.row.downtime_secs - b.row.downtime_secs ||
    a.row.started_incident_count - b.row.started_incident_count ||
    a.row.p95_latency_ms - b.row.p95_latency_ms ||
    recoveryOrder(a.row, b.row) ||
    byDomain(a, b)
  );
  return [
    ...ranked.map((entry, index) => ({ ...entry, rank: index + 1 })),
    ...excluded.sort(byDomain),
  ];
}
