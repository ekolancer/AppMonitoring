import test from "node:test";
import assert from "node:assert/strict";
import { searchInventory, incidentMatches } from "./global-search.js";

test("global search scopes tags to unique active domains and keeps inactive detail accessible", () => {
  const domain = { domain: "api.example", tags: "East, EAST", is_active: true };
  const entries = [domain, domain, { ...domain, domain: "old.example", is_active: false }];
  const result = searchInventory(entries, "east");
  assert.deepEqual(result.tags, [{ value: "east", label: "East", count: 1 }]);
  assert.equal(result.domains.length, 2);
  assert.deepEqual(searchInventory(entries, "old").domains.map(d => d.domain), ["old.example"]);
  assert.equal(searchInventory([], "east").tags.length, 0);
});

test("exact domain matches survive large result lists", () => {
  const entries = Array.from({ length: 1000 }, (_, i) => ({ domain: i + ".app.example" }));
  const result = searchInventory([...entries, { domain: "app.example" }], "app.example");
  assert.equal(result.domains[0].domain, "app.example");
});

test("incident display only projects summary fields and validates detail routes", () => {
  const item = { domain: "app.example", incident_id: "e9335449-d071-40f2-94d7-5e47e94d6166",
    severity: "high", failure_kind: "dns", opened_at: "2026-01-01T00:00:00Z", resolved: true,
    trigger_reason: "hidden", acknowledged_by: "hidden" };
  const rows = incidentMatches({ incidents: [item], total: 80 });
  assert.equal(rows[0].status, "Pulih");
  assert.match(rows[0].detail, /Tinggi · Kegagalan DNS/);
  assert.doesNotMatch(JSON.stringify(rows), /hidden/);
  assert.throws(() => incidentMatches({ total: 1, incidents: [{ ...item, incident_id: "invalid" }] }));
});
