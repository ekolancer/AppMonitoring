import test from "node:test";
import assert from "node:assert/strict";
import { groupDomains } from "./domain-groups.js";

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
