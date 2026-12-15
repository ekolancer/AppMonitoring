import test from "node:test";
import assert from "node:assert/strict";
import { copyText } from "./clipboard.js";

async function fixture(clipboard, command, run) {
  const nav = Object.getOwnPropertyDescriptor(globalThis, "navigator");
  const doc = Object.getOwnPropertyDescriptor(globalThis, "document");
  const state = { appended: 0, removed: 0, selected: 0, focused: 0, commands: 0 };
  Object.defineProperty(globalThis, "navigator", { configurable: true, value: { clipboard } });
  Object.defineProperty(globalThis, "document", { configurable: true, value: {
    activeElement: { focus() { state.focused++; } }, getSelection: () => null,
    body: { appendChild(field) { state.appended++; state.field = field; } },
    createElement: () => ({ style: {}, select() { state.selected++; }, remove() { state.removed++; } }),
    execCommand(name) { assert.equal(name, "copy"); state.commands++; return command(); },
  } });
  try { await run(state); } finally {
    if (nav) Object.defineProperty(globalThis, "navigator", nav); else delete globalThis.navigator;
    if (doc) Object.defineProperty(globalThis, "document", doc); else delete globalThis.document;
  }
}
test("HTTP clipboard absent: fallback copies exact text and restores focus", async () => {
  await fixture(undefined, () => true, async state => {
    await copyText("synthetic credential");
    assert.equal(state.field.value, "synthetic credential");
    assert.deepEqual([state.appended, state.selected, state.removed, state.focused, state.commands], [1, 1, 1, 1, 1]);
  });
});
test("native clipboard success skips fallback", async () => {
  const copied = [];
  await fixture({ writeText: async text => copied.push(text) }, () => { throw Error("unexpected fallback"); }, async state => {
    await copyText("fixture"); assert.deepEqual(copied, ["fixture"]); assert.equal(state.appended, 0);
  });
});
test("denied native clipboard falls back without an unhandled rejection", async () => {
  await fixture({ writeText: async () => { throw Error("denied"); } }, () => true, async state => {
    await copyText("fixture"); assert.equal(state.commands, 1); assert.equal(state.removed, 1);
  });
});
test("failed fallback reports manual copy and still removes temporary credential", async () => {
  await fixture(undefined, () => false, async state => {
    await assert.rejects(copyText("fixture"), /salin secara manual/);
    assert.equal(state.removed, 1); assert.equal(state.focused, 1);
  });
});
