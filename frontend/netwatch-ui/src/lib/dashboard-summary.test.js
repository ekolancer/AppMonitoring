import { resolveFilter, sameFilter, defaultFilter } from "./dashboard-preferences.js";
import { groupDomains } from "./domain-groups.js";
import { domainHealth } from "./helpers.js";
import { dashboardTags, tagKey } from "./domain-tags.js";
import { isCurrentObservation } from "./observation-freshness.js";
import test from "node:test";
import assert from "node:assert/strict";
import { dashboardFilters, dashboardSummary } from "./dashboard-summary.js";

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
  assert.deepEqual(s.coverage, { paused: 0, current: 0, stale: 1, missing: 1, unknown: 2 });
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

test("every health filter count matches unique rows across tags, groups and operational filters", () => {
  const states = [{}, { latency_anomaly: true }, { flapping: true }, { http: { online: false } },
    { http: { online: false, status_code: 503 } }, { monitoring_paused: true, observationState: "stale" },
    { refreshFailed: true }, { observationState: "stale" }];
  const rows = Array.from({ length: 1000 }, (_, i) => ({
    ...up, ...states[i % states.length], domain: i + ".example", tags: i % 3 ? "West" : "East",
    environment: i % 5 ? "production" : "staging", ssl: { valid: false, days_remaining: 60 },
  }));
  const fleet = summary([...rows, ...rows]);
  for (const tag of [null, "west", "east", "deleted"]) {
    const subset = summary(fleet.entries.filter(e => !tag || dashboardTags(e).some(t => tagKey(t) === tag)));
    for (const key of Object.keys(dashboardFilters)) {
      const visible = subset.rows[key];
      const groups = groupDomains(visible, "environment");
      assert.equal(groups.flatMap(g => g.entries).length, subset.counts[key]);
      const expected = subset.entries.filter(e => {
        if (key === "all") return true;
        if (key === "ssl-warn") return isCurrentObservation(e);
        if (key === "online" || key === "offline") return isCurrentObservation(e) && e.http.online === (key === "online");
        return domainHealth(e) === key;
      });
      assert.deepEqual(visible, expected);
    }
  }
  assert.equal(fleet.counts.maintenance, 125);
  assert.equal(fleet.counts["ssl-warn"], 625);
});

test("refresh moves the same domain between rows and never reports paused HTTP as current", () => {
  const before = summary([up]);
  const paused = summary([{ ...up, monitoring_paused: true }]);
  const after = summary([{ ...up, http: { online: false } }]);
  assert.equal(before.counts.healthy, 1);
  assert.equal(paused.counts.healthy, 0);
  assert.equal(paused.counts.maintenance, 1);
  assert.equal(paused.coverage.paused, 1);
  assert.equal(paused.coverage.current, 0);
  assert.equal(paused.counts.online, 0);
  assert.equal(after.counts.maintenance, 0);
  assert.equal(after.counts.down, 1);
  assert.equal(after.counts.offline, 1);
});

test("saved filters discard deleted references independently of current health results", () => {
  const filter = { status: "down", tag: "portal", domain_id: "a" };
  const domain = { domain_id: "a", tags: "Portal, Ops" };
  assert.deepEqual(resolveFilter(filter, [domain]), { filter, missing: [] });
  assert.deepEqual(resolveFilter(filter, [{ ...domain, tags: "Ops" }]), {
    filter: { ...filter, tag: null }, missing: ["Tag"],
  });
  assert.deepEqual(resolveFilter(filter, [{ ...domain, domain_id: "new" }]), {
    filter: { ...filter, domain_id: null }, missing: ["Domain"],
  });
  assert.deepEqual(resolveFilter(filter, []), {
    filter: { ...defaultFilter, status: "down" }, missing: ["Domain", "Tag"],
  });
});

test("stored filter defaults and normalized tag matching handle old preferences", () => {
  const inventory = [{ domain_id: "a", environment: "Production" }];
  assert.ok(sameFilter(resolveFilter(null, inventory).filter, defaultFilter));
  assert.equal(resolveFilter({ status: "toString" }, inventory).filter.status, "all");
  assert.equal(resolveFilter({ status: "all", tag: "PRODUCTION" }, inventory).filter.tag, "production");
});
