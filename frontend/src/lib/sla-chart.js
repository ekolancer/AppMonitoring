const hour = 3600000;

// Both sources return hourly buckets. Missing hours must break the area.
export function latencyBuckets(buckets) {
  const points = buckets.filter(b => b.bucket != null).map(b => ({
    at: new Date(b.bucket).getTime(),
    avg_ms: b.total > 0 && Number.isFinite(b.avg_ms) ? b.avg_ms : null,
  })).filter(p => Number.isFinite(p.at)).sort((a, b) => a.at - b.at);
  const result = [];
  for (const point of points) {
    const previous = result.at(-1);
    if (previous && point.at - previous.at > hour) {
      result.push({ at: previous.at + hour, avg_ms: null });
    }
    result.push(point);
  }
  return result;
}
