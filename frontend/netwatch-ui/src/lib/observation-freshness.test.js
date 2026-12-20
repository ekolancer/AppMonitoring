import test from "node:test";
import assert from "node:assert/strict";
import { observationState, isCurrentObservation } from "./observation-freshness.js";
import { statusOf } from "./helpers.js";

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
