import assert from "node:assert/strict";
import test from "node:test";
import { checkAvailability, operationalNote } from "./domain-actions.js";

const active = { is_active: true, in_use: true };

test("manual and diagnostic actions require admin and active, unpaused monitoring", () => {
  assert.equal(checkAvailability(active, true), null);
  assert.ok(checkAvailability(active, false));
  for (const state of [{ is_active: false }, { in_use: false }, { monitoring_paused: true }, { _checking: true }]) {
    assert.ok(checkAvailability({ ...active, ...state }, true));
  }
});

test("note payload only changes operational_note and allows explicit clearing", () => {
  assert.deepEqual(operationalNote("  Catatan shift\n  "), { operational_note: "Catatan shift" });
  assert.deepEqual(operationalNote("   "), { operational_note: null });
  assert.throws(() => operationalNote("a\0b"));
});

test("note enforces the API byte boundary for multibyte text", () => {
  assert.equal(operationalNote("é".repeat(2000)).operational_note.length, 2000);
  assert.throws(() => operationalNote("é".repeat(2001)));
});
