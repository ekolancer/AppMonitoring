import { dashboardFilters } from "./dashboard-summary.js";
import { dashboardTags, tagKey } from "./domain-tags.js";

export const defaultFilter = { status: "all", tag: null, domain_id: null };

export function resolveFilter(value, inventory) {
  const requested = value ?? defaultFilter;
  const missing = [];
  const status = Object.hasOwn(dashboardFilters, requested.status) ? requested.status : "all";
  if (status !== requested.status) missing.push("Status");
  const domain = requested.domain_id && inventory.find(item => item.domain_id === requested.domain_id);
  if (requested.domain_id && !domain) missing.push("Domain");
  const tag = typeof requested.tag === "string" ? tagKey(requested.tag) : null;
  const valid = tag && (domain ? [domain] : inventory).some(item =>
    dashboardTags(item).some(label => tagKey(label) === tag));
  if (requested.tag && !valid) missing.push("Tag");
  return { filter: { status, tag: valid ? tag : null, domain_id: domain?.domain_id ?? null }, missing };
}

export function sameFilter(a, b) {
  return a.status === b.status && a.tag === b.tag && a.domain_id === b.domain_id;
}
