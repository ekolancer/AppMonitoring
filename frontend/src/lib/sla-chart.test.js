import test from "node:test";
import assert from "node:assert/strict";
import { latencyBuckets } from "./sla-chart.js";

test("orders hourly SLA buckets and breaks the trace over omitted hours", () => {
  const row = { bucket: "2026-01-01T07:00:00+07:00", total: 1, avg_ms: 0 };
  const start = Date.parse(row.bucket);
  assert.deepEqual(latencyBuckets([{ ...row, bucket: start + 7200000, avg_ms: 45 }, row]), [
    { at: start, avg_ms: 0 }, { at: start + 3600000, avg_ms: null }, { at: start + 7200000, avg_ms: 45 },
  ]);
});

test("ignores invalid dates and leaves unavailable measurements empty", () => {
  assert.deepEqual(latencyBuckets([{ bucket: "bad" }, { bucket: 0, total: 0, avg_ms: 0 },
    { bucket: 3600000, total: 2, avg_ms: null }]).map(p => p.avg_ms), [null, null]);
});
