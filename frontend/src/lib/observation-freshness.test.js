import test from "node:test";
import assert from "node:assert/strict";
import { observationState, isCurrentObservation, monitoringNow, observationAge, newestObservation } from "./observation-freshness.js";
import { domainHealth, statusOf } from "./helpers.js";

const checked_at = "2025-03-01T00:00:00Z";
const observation = { checked_at, http: { online: true }, stale: false };
const timeAtAge = (seconds) => Date.parse(checked_at) + seconds * 1000;

test("interval plus tolerance is inclusive and a per-domain override takes priority", () => {
  assert.equal(observationState(observation, null, 60, timeAtAge(89.999)), "current");
  assert.equal(observationState(observation, null, 60, timeAtAge(90)), "current");
  assert.equal(observationState(observation, null, 60, timeAtAge(90.001)), "stale");
  assert.equal(observationState(observation, 300, 60, timeAtAge(330)), "current");
  assert.equal(observationState(observation, 300, 60, timeAtAge(330.001)), "stale");
  assert.equal(observationState(observation, null, 300, timeAtAge(91)), "current");
  assert.equal(observationState(observation, 0, null, timeAtAge(91)), "stale");
});

test("no observation and invalid time are independent of retained history and pauses", () => {
  assert.equal(observationState({ stale: true }, 60, 60, timeAtAge(90)), "missing");
  assert.equal(observationState({ checked_at: "invalid" }, 60, 60, timeAtAge(90)), "unknown");
  assert.equal(observationState({ ...observation, stale: true }, 60, 60, timeAtAge(1)), "stale");
  const paused = { ...observation, monitoring_paused: true };
  assert.equal(observationState(paused, 60, 60, timeAtAge(1)), "stale");
  assert.equal(statusOf(paused), "paused");
  assert.equal(statusOf({ ...observation, http: { online: null } }), "unknown");
});

test("refresh failure suppresses live status independently of observation age", () => {
  const fresh = { ...observation, observationState: "current" };
  const failed = { ...fresh, refreshFailed: true };
  assert.equal(statusOf(fresh), "online");
  assert.equal(isCurrentObservation(fresh), true);
  assert.equal(isCurrentObservation(failed), false);
  assert.equal(statusOf(failed), "refresh_failed");
  assert.equal(statusOf({ ...failed, observationState: "stale" }), "stale");
  assert.equal(statusOf({ ...failed, observationState: "missing", checked_at: null }), "never");
  assert.equal(statusOf({ ...failed, refreshFailed: false, http: { online: false } }), "offline");
});

test("domain health distinguishes application failures, outages, latency, and flapping", () => {
  const up = { ...observation, http: { online: true, status_code: 200 } };
  assert.equal(domainHealth(up), "healthy");
  assert.equal(domainHealth({ ...up, http: { ...up.http, latency_threshold_exceeded: true } }), "degraded");
  assert.equal(domainHealth({ ...up, latency_anomaly: true }), "degraded");
  assert.equal(domainHealth({ ...up, flapping: true }), "unstable");
  const down = { ...up, http: { online: false, error: "CONNECT_FAILED" } };
  assert.equal(domainHealth({ ...down, flapping: true }), "unstable");
  assert.equal(domainHealth({ ...down, flapping: false }), "down");
  assert.equal(domainHealth({ ...up, http: { online: false, error: "CONNECT_FAILED" } }), "down");
  assert.equal(domainHealth({ ...up, http: { online: false, status_code: 503 } }), "application_error");
  assert.equal(domainHealth({ ...up, http: { online: false, required_endpoint_failed: true, status_code: 200 } }), "application_error");
  assert.equal(domainHealth({ ...up, http: { online: false, response_size_validation: "above_maximum", status_code: 200 } }), "application_error");
  assert.equal(domainHealth({ ...up, http: { online: true, response_size_validation: "incomplete", status_code: 200 } }), "degraded");
  assert.equal(domainHealth({ ...up, http: { online: false, status_code: 200, title_validation: "mismatch" } }), "application_error");
  assert.equal(domainHealth({ ...up, http: { online: false, status_code: 200, keyword_validation: "incomplete" } }), "degraded");
  assert.equal(domainHealth({ ...up, http: { online: false, status_code: 200, forbidden_keyword_validation: "detected" } }), "application_error");
});

test("maintenance, stale and unknown suppress outdated observations independently of SSL and security", () => {
  const up = { ...observation, ssl: { valid: false }, security: { overall_grade: "C" } };
  assert.equal(domainHealth(up), "healthy");
  assert.equal(domainHealth({ ...up, stale: true, flapping: true }), "stale");
  assert.equal(domainHealth({ ...up, monitoring_paused: true, stale: true }), "maintenance");
  assert.equal(domainHealth({ ...up, refreshFailed: true }), "unknown");
  assert.equal(domainHealth({ ...up, checked_at: null, stale: true }), "unknown");
  assert.equal(domainHealth({ ...up, observationState: "unknown" }), "unknown");
  assert.equal(domainHealth({ ...up, _checking: true }), "healthy");
});

test("server clock advances through failed refreshes without relying on the device clock", () => {
  const reference = { time: timeAtAge(85), receivedAt: 1200 };
  assert.equal(monitoringNow(null, 0, 12), 12);
  const now = monitoringNow(reference, 11200, 12);
  assert.equal(observationAge(checked_at, now), "1 mnt 35 dtk");
  assert.equal(observationState(observation, null, 60, now), "stale");
  assert.equal(reference.time, timeAtAge(85));
});

test("ages distinguish missing, malformed and future timestamps and roll over in WIB", () => {
  assert.equal(observationAge(null, 0), "Belum ada observasi");
  assert.equal(observationAge("invalid", 0), "Waktu tidak valid");
  assert.equal(observationAge(checked_at, timeAtAge(-1)), "Waktu di masa depan");
  for (const [offset, label] of [[0, "0 dtk"], [59.9, "59 dtk"], [60, "1 mnt 0 dtk"],
    [3600, "1 jam 0 mnt"], [90000, "1 hari 1 jam"]]) {
    assert.equal(observationAge("2025-03-01T07:00:00+07:00", timeAtAge(offset)), label);
  }
});

test("newest observation is independent of response order, latency and missing checks", () => {
  assert.equal(newestObservation([]), null);
  assert.equal(newestObservation([{ checked_at: null }, { checked_at: "invalid" }]), null);
  assert.equal(newestObservation([observation, { checked_at: "2024-01-01T00:00:00Z" }, {}]), checked_at);
});
