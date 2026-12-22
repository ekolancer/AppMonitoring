import test from "node:test";
import assert from "node:assert/strict";
import { dashboardTags, parseDomainTags, tagKey, tagOptions } from "./domain-tags.js";

test("legacy comma-separated tags retain display case and ignore blanks or duplicates", () => {
  assert.deepEqual(parseDomainTags(" API, portal layanan, , api, Café, Cafe\u0301 "), [
    "API", "portal layanan", "Café",
  ]);
  assert.deepEqual(parseDomainTags(["monitor-critical", "Monitor-Critical"]), ["monitor-critical"]);
  assert.deepEqual(parseDomainTags(null), []);
});

test("tag options match whole case-insensitive tags and count each domain once", () => {
  const domains = [
    { tags: "API, api, All", environment: "production" },
    { tags: "Api, API internal" },
    { tags: "", environment: "staging" },
  ];
  const options = tagOptions(domains);
  assert.equal(options.find(({ value }) => value === "api").count, 2);
  assert.equal(options.find(({ value }) => value === "api internal").count, 1);
  assert.equal(options.find(({ value }) => value === "all").label, "All");
  assert.equal(options.some(({ value }) => value === "staging"), false);
  assert.deepEqual(dashboardTags(domains[0]), ["API", "All"]);
  assert.deepEqual(dashboardTags(domains[2]), ["staging"]);
  assert.equal(tagKey("Cafe\u0301"), tagKey("Café"));
});
