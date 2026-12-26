import test from "node:test";
import assert from "node:assert/strict";
import { scheduleLag, duration, storageState, backupState } from "./engine-health.js";

test("schedule lag uses server time, independent of queue age and browser time", () => {
  const status = { enabled: true, observed_at: "2026-03-01T07:01:12+07:00",
    next_due_at: "2026-03-01T00:00:00Z", queue: { oldest_pending_seconds: 5 } };
  assert.equal(duration(scheduleLag(status)), "1 m 12 dtk");
  assert.equal(scheduleLag({ ...status, next_due_at: "2026-03-02T00:00:00Z" }), 0);
  assert.equal(scheduleLag({ ...status, enabled: false }), null);
  assert.equal(scheduleLag({ ...status, next_due_at: null }), null);
  assert.equal(duration(scheduleLag({ ...status, observed_at: "invalid" })), "—");
  assert.equal(duration(0.5), "<1 dtk");
});

test("latest failure overrides an earlier successful backup", () => {
  const last_backup = "2026-03-01T00:00:00Z";
  assert.equal(backupState({ last_backup, last_error_present: true }), "Gagal");
  assert.equal(backupState({ last_backup, last_error_present: false }), "Berhasil");
  assert.equal(backupState({ last_backup: null, last_error_present: false }), "Belum ada");
  assert.equal(backupState(), "—");
});

test("storage includes backup volume and never treats missing telemetry as healthy", () => {
  const system = { storage_state: "healthy" };
  assert.equal(storageState({ system }), "Normal");
  assert.equal(storageState({ system, storage: [{ storage_state: "critical" }] }), "Kritis");
  assert.equal(storageState({ system, storage: [{ storage_state: "unavailable" }] }), "—");
  assert.equal(storageState(), "—");
});
