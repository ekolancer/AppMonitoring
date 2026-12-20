export function mergeMonitoringResults(previous, response) {
  if (!Array.isArray(response?.results)) return null;
  if (response.mode === "full" || response.mode === undefined) {
    return {
      revision: response.revision ?? null,
      results: response.results,
      refreshDomains: response.mode === "full",
    };
  }
  if (response.mode !== "delta" || !previous.revision || response.base_revision !== previous.revision
      || typeof response.revision !== "string" || !Array.isArray(response.removed_domains)) return null;

  if (response.results.length === 0 && response.removed_domains.length === 0) {
    return { revision: response.revision, results: previous.results, refreshDomains: false };
  }

  const byDomain = new Map(previous.results.map((entry) => [entry.domain, entry]));
  for (const domain of response.removed_domains) byDomain.delete(domain);
  let refreshDomains = response.removed_domains.length > 0;
  for (const result of response.results) {
    const existing = byDomain.get(result.domain);
    refreshDomains ||= !existing || existing.monitoring_paused !== result.monitoring_paused;
    byDomain.set(result.domain, result);
  }
  const results = [...byDomain.values()].sort((a, b) => a.domain < b.domain ? -1 : a.domain > b.domain ? 1 : 0);
  return { revision: response.revision, results, refreshDomains };
}
