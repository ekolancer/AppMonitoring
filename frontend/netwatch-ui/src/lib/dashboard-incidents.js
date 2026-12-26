import { incidentIdFromPath } from "./incident-navigation.js";

const limit = 3;

function checkPage(page) {
  if (!Array.isArray(page?.incidents) || !Number.isSafeInteger(page.total)
      || page.total < 0 || page.incidents.length !== Math.min(limit, page.total)
      || page.incidents.some(item => !incidentIdFromPath(`/incidents/${item?.incident_id}`)
        || !Number.isFinite(Date.parse(item.opened_at)) || !item.domain
        || typeof item.resolved !== "boolean")) {
    throw new Error("Ringkasan insiden tidak lengkap.");
  }
  return page;
}

export async function loadDashboardIncidents(getIncidents, end, signal) {
  const from = new Date(end - 86400000).toISOString();
  const to = new Date(end).toISOString();
  const [active, recent] = await Promise.all([
    getIncidents(null, { status: "open", limit, signal }),
    getIncidents(null, { from, to, limit, signal }),
  ]);
  return { active: checkPage(active), recent: checkPage(recent), to };
}
