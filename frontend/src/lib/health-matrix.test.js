import { jakartaDate, jakartaMonth } from "./period.js";
import test from "node:test";
import assert from "node:assert/strict";
import {
  dayHealth,
  jakartaDateKey,
  monthLength,
  summarizeHealth,
} from "./health-matrix.js";

test("Health Matrix uses WIB at the year boundary and respects leap days", () => {
  assert.equal(jakartaDateKey(new Date("2026-12-31T17:00:00Z")), "2027-01-01");
  assert.equal(jakartaDateKey(new Date("2026-12-31T16:59:59Z")), "2026-12-31");
  const leapDay = new Date("2024-02-28T17:00:00Z");
  assert.equal(jakartaDate(leapDay), "2024-02-29");
  assert.equal(jakartaMonth(leapDay), "2024-02");
  assert.equal(monthLength(2024, 1), 29);
  assert.equal(monthLength(2026, 1), 28);
});

test("annual uptime is the weighted sample ratio, excludes invalid/future days, and preserves missing latency", () => {
  const result = summarizeHealth(
    [
      { date: "2026-01-01", total: 1, online: 1, avg_latency_ms: 0 },
      { date: "2026-01-02", total: 9, online: 1, avg_latency_ms: 124 },
      { date: "2026-02-29", total: 100, online: 100 },
      { date: "2025-12-31", total: 100, online: 100 },
      { date: "2026-12-18", total: 100, online: 100 },
      { date: "2026-03-01", total: 0, online: 0 },
      { date: "2026-03-02", total: 1, online: 2 },
    ],
    2026,
    "2026-12-17",
  );
  assert.deepEqual(
    [result.total, result.online, result.uptime, result.activeDays],
    [10, 2, 20, 2],
  );
  assert.equal(result.byDate.get("2026-01-01").avgLat, 0);
  assert.equal(result.byDate.get("2026-01-02").offline, 8);
  const offline = summarizeHealth(
    [{ date: "2026-01-01", total: 10, online: 0, avg_latency_ms: 0 }],
    2026,
    "2026-12-17",
  );
  assert.equal(offline.byDate.get("2026-01-01").avgLat, null);
  assert.equal(dayHealth(offline.byDate.get("2026-01-01")).key, "offline");
  assert.equal(summarizeHealth([], 2026, "2026-12-17").uptime, null);
});

test("day classification retains NetWatch uptime, latency multiplier, and opacity boundaries", () => {
  const key = (uptimePct, avgLat = 100, config) =>
    dayHealth({ total: 100, uptimePct, avgLat }, config).key;
  assert.equal(dayHealth(null).key, "empty");
  for (const [uptime, expected] of [
    [0, "offline"],
    [49, "critical"],
    [50, "degraded"],
    [75, "slow"],
    [90, "stable"],
    [95, "good"],
    [99, "healthy"],
  ])
    assert.equal(key(uptime), expected);
  assert.equal(key(100, 600), "healthy");
  assert.equal(key(100, 601), "good");
  assert.equal(key(100, 1200), "good");
  assert.equal(key(100, 1201), "stable");
  assert.equal(key(100, 401, { latency_spike_multiplier: 2 }), "good");
  assert.equal(
    dayHealth({ total: 1, uptimePct: 100, avgLat: 1801 }).opacity,
    0.65,
  );
  assert.equal(
    dayHealth({ total: 1, uptimePct: 100, avgLat: 901 }).opacity,
    0.8,
  );
});
