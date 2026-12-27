import { latencyTrace } from "./domain-latency.js";
import assert from "node:assert/strict";
import test from "node:test";
import { mergeMonitoringResults } from "./monitoring-results.js";

const previous = {
  revision: "epoch:1",
  results: [
    { domain: "a.example", http: { online: true } },
    { domain: "b.example", http: { online: true } },
  ],
};
const delta = (fields = {}) => ({
  mode: "delta", base_revision: previous.revision, revision: "epoch:4", results: [], removed_domains: [], ...fields,
});

test("delta replaces changed entries, removes domains, and includes newly managed domains", () => {
  const merged = mergeMonitoringResults(previous, delta({
    results: [{ domain: "b.example", http: { online: false } }, { domain: "c.example" }],
    removed_domains: ["a.example"],
  }));
  assert.deepEqual(merged, {
    revision: "epoch:4",
    results: [{ domain: "b.example", http: { online: false } }, { domain: "c.example" }],
    refreshDomains: true,
  });
  assert.equal(previous.results.length, 2);
});

test("empty delta advances cursor without replacing the result array", () => {
  const merged = mergeMonitoringResults(previous, delta());
  assert.equal(merged.results, previous.results);
  assert.equal(merged.revision, "epoch:4");
  assert.equal(merged.refreshDomains, false);
});

test("full snapshots replace local results and are compatible with an older API", () => {
  assert.deepEqual(mergeMonitoringResults(previous, {
    mode: "full", revision: "other:0", results: [],
  }), { revision: "other:0", results: [], refreshDomains: true });
  assert.deepEqual(mergeMonitoringResults(previous, { results: [] }), {
    revision: null, results: [], refreshDomains: false,
  });
});

test("a delta with an unexpected base requests a full reload", () => {
  assert.equal(mergeMonitoringResults(previous, delta({ base_revision: "epoch:0" })), null);
  assert.equal(mergeMonitoringResults(previous, delta({ removed_domains: null })), null);
});

test("latency trace preserves zero and separates missing measurements from actual samples", () => {
  const trace = latencyTrace([[120000, 5], [60000, null], [0, 0]], 60);
  assert.equal(trace.min, 0);
  assert.equal(trace.count, 2);
  assert.deepEqual(trace.segments.map(line => line.length), [1, 1]);
  assert.equal(trace.gaps.length, 1);
  assert.equal(latencyTrace([[0, null], [5, -1], [6, Infinity]], 60), null);
  assert.equal(latencyTrace([], 60), null);
});

test("latency trace uses effective cadence and only breaks beyond tolerance", () => {
  const samples = [[0, 10], [90000, 10], [180001, 10]];
  assert.deepEqual(latencyTrace(samples, 60).segments.map(line => line.length), [2, 1]);
  assert.equal(latencyTrace(samples, 300).gaps.length, 0);
  assert.equal(latencyTrace(samples, 300, true).gaps.length, 1);
});

test("latency trace bounds point count, ignores duplicate timestamps and updates via delta", () => {
  const samples = Array.from({ length: 20 }, (_, i) => [i * 60000, i]);
  const result = { domain: "a.example", latency_samples: [[19 * 60000, 50], ...samples] };
  const next = mergeMonitoringResults(previous, { mode: "delta", base_revision: previous.revision,
    revision: "epoch:2", results: [result], removed_domains: [] });
  const trace = latencyTrace(next.results[0].latency_samples, 60);
  assert.equal(trace.count, 16);
  assert.equal(trace.max, 50);
  assert.equal(trace.min, 4);
  assert.equal(trace.gaps.length, 0);
});
