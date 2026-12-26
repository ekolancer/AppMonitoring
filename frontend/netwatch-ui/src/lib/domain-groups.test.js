import test from "node:test";
import assert from "node:assert/strict";
import { groupDomains, dashboardGroups } from "./domain-groups.js";

const domains = [
  { domain: "a.example", environment: "staging", service_type: "Portal" },
  { domain: "b.example", environment: "production", service_type: " portal " },
  { domain: "c.example", environment: "internal", service_type: "API" },
  { domain: "d.example", environment: null, service_type: null },
  { domain: "e.example", environment: "production", service_type: "Portal" },
];

test("environment grouping retains each domain and the order within each group", () => {
  const groups = groupDomains(domains, "environment");
  assert.deepEqual(groups.map(({ label }) => label), [
    "Internal", "Production", "Staging", "Tanpa lingkungan",
  ]);
  assert.deepEqual(groups[1].entries.map(({ domain }) => domain), ["b.example", "e.example"]);
  assert.equal(groups.flatMap(({ entries }) => entries).length, domains.length);
  assert.deepEqual(groupDomains(domains, "none"), [{ key: "", label: null, entries: domains }]);
});

test("service category grouping works independently of environment and existing filters", () => {
  const filtered = domains.filter(({ environment }) => environment !== "internal");
  const groups = groupDomains(filtered, "service_type");
  assert.deepEqual(groups.map(({ label }) => label), ["Portal", "Tanpa kategori"]);
  assert.deepEqual(groups[0].entries.map(({ domain }) => domain), ["a.example", "b.example", "e.example"]);
  assert.deepEqual(groups[1].entries, [domains[3]]);
});

test("favorites come first without changing sort order, filter scope or group membership of others", () => {
  const selected = domains.slice(1).reverse().map(entry => ({
    ...entry, favorite: entry.environment === "production",
  }));
  for (const field of ["none", "environment", "service_type"]) {
    const groups = dashboardGroups(selected, field);
    assert.deepEqual(groups[0].entries.map(item => item.domain), ["e.example", "b.example"]);
    assert.equal(groups[0].label, "Favorit");
    assert.deepEqual(groups.flatMap(group => group.entries).map(item => item.domain).sort(),
      ["b.example", "c.example", "d.example", "e.example"]);
  }
  assert.deepEqual(dashboardGroups(domains, "none"), groupDomains(domains, "none"));
  assert.equal(dashboardGroups(selected.filter(entry => entry.favorite), "none").length, 1);
});

test("favorite partition keeps 1000 unique rows and never collides with named groups", () => {
  const rows = Array.from({ length: 1000 }, (_, id) => ({
    domain: id + ".example", favorite: id % 4 === 0, service_type: "favorites",
  }));
  const groups = dashboardGroups(rows, "service_type");
  assert.equal(groups[0].entries.length, 250);
  assert.equal(groups[1].entries.length, 750);
  assert.notEqual(groups[0].key, groups[1].key);
  assert.equal(new Set(groups.flatMap(group => group.entries)).size, rows.length);
});
