import test from "node:test";
import assert from "node:assert/strict";
import { setTimeout as delay } from "node:timers/promises";
import { startMonitoringUpdates } from "./monitoring-stream.js";

const id = (revision) => `00000000-0000-0000-0000-000000000001:${revision}`;
const frame = (event, revision) => `event: ${event}\r\nid: ${id(revision)}\r\ndata: {}\r\n\r\n`;
const encoder = new TextEncoder();

function openStream(signal) {
  let writer;
  const body = new ReadableStream({
    start(controller) {
      writer = controller;
      signal.addEventListener("abort", () => controller.error(new DOMException("Aborted", "AbortError")), { once: true });
    },
  });
  return {
    response: new Response(body, { headers: { "content-type": "text/event-stream" } }),
    send: (chunk) => writer.enqueue(encoder.encode(chunk)),
    close: () => writer.close(),
  };
}

async function until(condition) {
  const deadline = Date.now() + 1500;
  while (!condition() && Date.now() < deadline) await delay(5);
  assert.ok(condition(), "condition should become true");
}

test("stream resumes from the applied cursor and refreshes on a resync frame", async (t) => {
  const stop = new AbortController();
  t.after(() => stop.abort());
  const connections = [];
  const live = [];
  const streams = [];
  const refreshes = [];
  let applied = id(1);
  startMonitoringUpdates({
    signal: stop.signal,
    getRevision: () => applied,
    onLiveChange: value => live.push(value),
    isVisible: () => true,
    refresh: async ({ includeResults, includeStatus }) => {
      refreshes.push({ includeResults, includeStatus });
      if (includeResults && connections.length === 2) applied = id(8);
    },
    open: async ({ signal, since }) => {
      connections.push(since);
      const stream = openStream(signal);
      streams.push(stream);
      return stream.response;
    },
    reconnectMs: 15, pollMs: 200,
  });
  const notification = frame("revision", 4);
  streams[0].send(notification.slice(0, 21));
  streams[0].send(notification.slice(21));
  await until(() => refreshes.length === 1);
  assert.deepEqual(refreshes[0], { includeResults: true, includeStatus: false });
  streams[0].close();
  await until(() => streams.length === 2);
  assert.deepEqual(connections, [id(1), id(1)]);
  assert.deepEqual(live, [true, false]);
  streams[1].send(frame("resync", 8));
  await until(() => applied === id(8));
  assert.deepEqual(live, [true, false, true]);
  await until(() => refreshes.some(({ includeResults, includeStatus }) => !includeResults && includeStatus));
  assert.ok(refreshes.filter(({ includeResults }) => includeResults).length >= 2);
});

test("polls results when streaming is unavailable or goes idle, then stops on abort", async (t) => {
  const stop = new AbortController();
  t.after(() => stop.abort());
  let attempts = 0;
  const refreshes = [];
  let idleSignal;
  startMonitoringUpdates({
    signal: stop.signal,
    getRevision: () => id(1),
    isVisible: () => true,
    refresh: async ({ includeResults, includeStatus }) => { refreshes.push({ includeResults, includeStatus }); },
    open: async ({ signal }) => {
      attempts++;
      if (attempts === 1) return new Response(null, { status: 503 });
      idleSignal = signal;
      const stream = openStream(signal);
      stream.send(frame("revision", 1));
      return stream.response;
    },
    pollMs: 10, reconnectMs: 30, idleMs: 60,
  });
  await until(() => refreshes.some(({ includeResults, includeStatus }) => includeResults && includeStatus));
  await until(() => refreshes.some(({ includeResults, includeStatus }) => !includeResults && includeStatus));
  await until(() => idleSignal?.aborted);
  const last = refreshes.length;
  stop.abort();
  await delay(40);
  assert.equal(refreshes.length, last);
  assert.equal(attempts, 2);
});
