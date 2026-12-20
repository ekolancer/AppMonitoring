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
