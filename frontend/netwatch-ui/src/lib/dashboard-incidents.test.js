import test from "node:test";
import assert from "node:assert/strict";
import { loadDashboardIncidents } from "./dashboard-incidents.js";
import { incidentIdFromPath } from "./incident-navigation.js";

const end = Date.parse("2026-01-01T00:00:00+07:00");
const incident = {
  domain: "app.example", opened_at: "2025-12-31T15:00:00Z", resolved: false,
  incident_id: "f494fb4e-0a48-4492-8a02-9d5083404595",
};

test("active includes older acknowledged incidents, recent includes recoveries and keeps its own total", async () => {
  const older = { ...incident, opened_at: "2025-12-01T00:00:00Z", acknowledged_at: "2025-12-02T00:00:00Z",
    incident_id: "f494fb4e-0a48-4492-8a02-9d5083404596" };
  const recovered = { ...incident, resolved: true, incident_id: "f494fb4e-0a48-4492-8a02-9d5083404597" };
  const calls = [];
  const { signal } = new AbortController();
  const result = await loadDashboardIncidents(async (domain, options) => {
    assert.equal(domain, null);
    calls.push(options);
    return options.status ? { total: 2, incidents: [incident, older] }
      : { total: 1001, incidents: [incident, recovered, { ...incident, incident_id: "f494fb4e-0a48-4492-8a02-9d5083404598" }] };
  }, end, signal);
  assert.deepEqual(calls, [{ status: "open", limit: 3, signal },
    { from: "2025-12-30T17:00:00.000Z", to: "2025-12-31T17:00:00.000Z", limit: 3, signal }]);
  assert.equal(result.active.total, 2);
  assert.equal(result.recent.total, 1001);
  assert.equal(incidentIdFromPath(`/incidents/${result.recent.incidents[1].incident_id}`), recovered.incident_id);
});

test("empty pages are distinct from incomplete data or invalid detail links", async () => {
  const empty = { incidents: [], total: 0 };
  assert.equal((await loadDashboardIncidents(async () => empty, end)).active.total, 0);
  for (const bad of [null, { total: 2, incidents: [] }, { total: 1, incidents: [{ ...incident, incident_id: "bad" }] }]) {
    await assert.rejects(loadDashboardIncidents(async (_, opts) => opts.status ? empty : bad, end));
  }
});
