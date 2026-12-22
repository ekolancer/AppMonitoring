export const ENVIRONMENT_LABELS = {
  production: "Production",
  staging: "Staging",
  internal: "Internal",
  development: "Development",
};

export function environmentLabel(value) {
  return Object.hasOwn(ENVIRONMENT_LABELS, value) ? ENVIRONMENT_LABELS[value] : value || "Tanpa lingkungan";
}

export function groupDomains(entries, field) {
  if (field === "none") return [{ key: "", label: null, entries }];

  const groups = new Map();
  for (const entry of entries) {
    const value = entry[field]?.trim() ?? "";
    const key = value.normalize("NFC").toLowerCase();
    if (!groups.has(key)) {
      const label = field === "environment"
        ? environmentLabel(key)
        : value || "Tanpa kategori";
      groups.set(key, { key, label, entries: [] });
    }
    groups.get(key).entries.push(entry);
  }
  return [...groups.values()].sort((a, b) => {
    if (!a.key) return 1;
    if (!b.key) return -1;
    return a.label.localeCompare(b.label);
  });
}
