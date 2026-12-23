export function incidentIdFromPath(path) {
  return /^\/incidents\/([\da-f]{8}-[\da-f]{4}-[\da-f]{4}-[\da-f]{4}-[\da-f]{12})\/?$/i.exec(path)?.[1] ?? null;
}
