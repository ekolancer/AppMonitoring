export function incidentIdFromPath(path) {
  return /^\/incidents\/([\da-f]{8}-[\da-f]{4}-[\da-f]{4}-[\da-f]{4}-[\da-f]{12})\/?$/i.exec(path)?.[1] ?? null;
}

export function isDomainIncidentPage(page, domain) {
  return Array.isArray(page?.incidents) && Number.isSafeInteger(page.total)
    && page.total >= page.incidents.length
    && page.incidents.every(item => item?.domain === domain && typeof item.incident_id === "string"
      && incidentIdFromPath("/incidents/" + item.incident_id) === item.incident_id);
}
