export const tagKey = (tag) => tag.normalize("NFC").toLowerCase();

export function parseDomainTags(raw) {
  const parts = Array.isArray(raw) ? raw : typeof raw === "string" ? raw.split(",") : [];
  const tags = new Map();
  for (const part of parts) {
    if (typeof part !== "string") continue;
    const label = part.trim();
    const key = tagKey(label);
    if (label && !tags.has(key)) tags.set(key, label);
  }
  return [...tags.values()];
}

export function dashboardTags(entry) {
  const tags = parseDomainTags(entry.tags);
  return tags.length > 0 ? tags : [entry.environment || "Unspecified"];
}

export function tagOptions(domains, readTags = (domain) => parseDomainTags(domain.tags)) {
  const options = new Map();
  for (const domain of domains) {
    for (const label of readTags(domain)) {
      const value = tagKey(label);
      const existing = options.get(value);
      if (existing) existing.count += 1;
      else options.set(value, { value, label, count: 1 });
    }
  }
  return [...options.values()].sort((a, b) => a.label.localeCompare(b.label));
}
