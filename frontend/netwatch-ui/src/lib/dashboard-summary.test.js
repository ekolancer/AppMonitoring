import test from "node:test";
import assert from "node:assert/strict";
import { dashboardSummary } from "./dashboard-summary.js";

const up = {
  domain: "app.example", checked_at: "2026-01-02T00:00:00Z", observationState: "current",
  http: { online: true }, ssl: { valid: true, days_remaining: 31 }, security_grade: "A",
};
const summary = rows => dashboardSummary(rows, 30, 7);

test("latest domain wins before counting overlapping application, SSL and scan issues", () => {
  const failed = { ...up, domain: "APP.example.", http: { online: false, status_code: 500 },
    ssl: { valid: false, days_remaining: -1 }, security_grade: "C" };
  const old = { ...up, checked_at: "2026-01-01T00:00:00Z" };
  for (const rows of [[old, failed], [failed, old]]) {
    const s = summary(rows);
    assert.equal(s.total, 1);
    assert.equal(s.health.application_error, 1);
    assert.equal(s.ssl.critical, 1);
    assert.equal(s.security.C, 1);
    assert.equal(s.offline, 1);
    assert.equal(s.online, 0);
  }
});

test("HTTP freshness excludes stale and failed refreshes independently of saved scans", () => {
  const s = summary([
    { ...up, observationState: "stale" },
    { ...up, domain: "b", refreshFailed: true, security_grade: "partial" },
    { domain: "c", observationState: "missing" },
    { ...up, domain: "d", http: null, security_grade: null },
  ]);
  assert.deepEqual(s.coverage, { current: 0, stale: 1, missing: 1, unknown: 2 });
  assert.equal(s.ssl.unknown, 3);
  assert.deepEqual(s.security, { A: 1, B: 0, C: 0, partial: 1, unknown: 2 });
  assert.equal(s.online + s.offline, 0);
});

test("SSL thresholds and placeholder results are exclusive", () => {
  const s = summary([7, 30, 31, 40, null].map((days_remaining, i) =>
    ({ ...up, domain: String(i), ssl: { valid: i < 3, days_remaining } })));
  assert.deepEqual(s.ssl, { valid: 1, warning: 1, critical: 1, invalid: 1, unknown: 1 });
});

test("each dimension accounts for the entire unique fleet including empty input", () => {
  for (const size of [0, 1000]) {
    const rows = Array.from({ length: size }, (_, i) =>
      ({ ...up, domain: i + ".example", flapping: i % 2 === 0, latency_anomaly: true }));
    const s = summary([...rows, ...rows]);
    assert.equal(s.total, size);
    assert.equal(s.health.unstable, size / 2);
    assert.equal(s.health.degraded, size / 2);
    for (const group of [s.health, s.ssl, s.security, s.coverage]) {
      assert.equal(Object.values(group).reduce((a, b) => a + b), size);
    }
  }
});

test("one primary health per domain even during flapping and an outage", () => {
  const s = summary([{}, { latency_anomaly: true }, { flapping: true, http: { online: false } },
    { http: { online: false } }, { http: { online: false, status_code: 503 } },
    { monitoring_paused: true, observationState: "stale" },
    { refreshFailed: true }, { observationState: "stale" },
  ].map((changes, index) => ({ ...up, domain: String(index), ...changes })));
  assert.deepEqual(s.health, { healthy: 1, degraded: 1, unstable: 1, down: 1,
    application_error: 1, maintenance: 1, unknown: 1, stale: 1 });
});
