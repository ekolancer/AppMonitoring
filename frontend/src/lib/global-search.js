import { parseDomainTags, tagKey, tagOptions } from "./domain-tags.js";
import { uniqueDomains } from "./dashboard-summary.js";
import { incidentIdFromPath } from "./incident-navigation.js";
import { failureLabels, severityLabels } from "./incident-labels.js";

export function searchInventory(entries, needle) {
  const domains = uniqueDomains(entries);
  const matches = domains.filter(entry => tagKey(entry.domain).includes(needle)
    || parseDomainTags(entry.tags).some(tag => tagKey(tag).includes(needle)));
  matches.sort((a, b) => Number(tagKey(b.domain) === needle) - Number(tagKey(a.domain) === needle));
  const tags = needle ? tagOptions(domains.filter(entry => entry.is_active))
    .filter(tag => tag.value.includes(needle))
    .sort((a, b) => Number(b.value === needle) - Number(a.value === needle)) : [];
  return { domains: matches, tags };
}

const date = new Intl.DateTimeFormat("id-ID", {
  timeZone: "Asia/Jakarta", day: "numeric", month: "short", year: "numeric", hour: "2-digit", minute: "2-digit",
});

export function incidentMatches(page) {
  if (!Array.isArray(page?.incidents) || !Number.isSafeInteger(page.total)
    || page.total < page.incidents.length) throw new Error("Respons insiden tidak lengkap.");
  return page.incidents.map(item => {
    const id = item?.incident_id;
    const opened = Date.parse(item?.opened_at);
    if (!incidentIdFromPath(`/incidents/${id}`) || !Number.isFinite(opened)
      || typeof item.domain !== "string" || typeof item.resolved !== "boolean") {
      throw new Error("Data insiden tidak lengkap.");
    }
    return {
      id, label: item.domain,
      status: item.resolved ? "Pulih" : item.acknowledged_at ? "Diakui" : "Aktif",
      detail: [severityLabels[item.severity], failureLabels[item.failure_kind],
        date.format(opened) + " WIB", id.slice(0, 8)].filter(Boolean).join(" · "),
    };
  });
}
