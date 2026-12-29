import { OBSERVATION_TOLERANCE_SECONDS } from "./observation-freshness.js";

// Input is newest first. Retain the newest row when timestamps coincide.
export function latencyTrace(samples, interval, stale = false) {
  const history = new Map();
  for (const pair of Array.isArray(samples) ? samples : []) {
    if (!Array.isArray(pair)) continue;
    const [time, ms] = pair;
    if (!Number.isSafeInteger(time) || history.has(time)) continue;
    history.set(time, Number.isFinite(ms) && ms >= 0 ? ms : null);
  }
  const rows = [...history].sort(([a], [b]) => a - b).slice(-16);
  const values = rows.map(([, value]) => value).filter(Number.isFinite);
  if (!values.length) return null;
  const min = Math.min(...values);
  const max = Math.max(...values);
  const start = rows[0][0];
  const span = rows.at(-1)[0] - start;
  const right = stale ? 144 : 156;
  const gaps = [];
  const segments = [];
  let previous;
  let current;
  for (const [time, ms] of rows) {
    const x = span ? 4 + (right - 4) * (time - start) / span : right;
    if (previous && time - previous.time > (interval + OBSERVATION_TOLERANCE_SECONDS) * 1000) {
      gaps.push((previous.x + x) / 2);
      current = null;
    }
    if (ms == null) {
      gaps.push(x);
      current = null;
    } else {
      const y = max === min ? 14 : 24 - 20 * (ms - min) / (max - min);
      if (!current) {
        current = [];
        segments.push(current);
      }
      current.push([x, y]);
    }
    previous = { x, time };
  }
  if (stale) gaps.push(156);
  return { gaps, segments, min, max, count: values.length };
}
