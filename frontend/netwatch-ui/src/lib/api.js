const API_BASE = "/api";

// ── Token store (set by AuthContext via setApiToken) ──────────────────────────
let _token = null;
export function setApiToken(token) { _token = token; }

// ── Base fetchers ─────────────────────────────────────────────────────────────
function authHeaders(extra = {}) {
  return {
    ...extra,
    ...(_token ? { Authorization: `Bearer ${_token}` } : {}),
  };
}

async function j(r) {
  if (r.status === 401) {
    window.dispatchEvent(new CustomEvent("netwatch:unauthorized"));
    throw new Error("Unauthorized");
  }
  if (!r.ok) {
    let msg = r.status.toString();
    try {
      const errBody = await r.json();
      if (errBody.detail) msg = errBody.detail;
      else if (errBody.message) msg = errBody.message;
    } catch {}
    throw new Error(msg);
  }
  return r.json();
}

const enc = encodeURIComponent;

function pdfDateStamp(date = new Date()) {
  return [
    String(date.getDate()).padStart(2, "0"),
    String(date.getMonth() + 1).padStart(2, "0"),
    date.getFullYear(),
  ].join("");
}

function pdfFilename(feature, domain = null) {
  if (domain) return `Appmon - ${domain} - ${pdfDateStamp()}.pdf`;
  return `Appmon - ${feature} - ${pdfDateStamp()}.pdf`;
}

function get(url)       { return fetch(url, { headers: authHeaders() }).then(j); }
function del(url)       { return fetch(url, { method: "DELETE", headers: authHeaders() }).then(j); }
function post(url, body) {
  return fetch(url, {
    method: "POST",
    headers: authHeaders({ "Content-Type": "application/json" }),
    body: body ? JSON.stringify(body) : undefined,
  }).then(j);
}
function put(url, body) {
  return fetch(url, {
    method: "PUT",
    headers: authHeaders({ "Content-Type": "application/json" }),
    body: JSON.stringify(body),
  }).then(j);
}

async function download(url, fallbackName) {
  const r = await fetch(url, { headers: authHeaders() });
  if (r.status === 401) {
    window.dispatchEvent(new CustomEvent("netwatch:unauthorized"));
    throw new Error("Unauthorized");
  }
  if (!r.ok) throw new Error(r.status);

  const blob = await r.blob();
  const objectUrl = URL.createObjectURL(blob);
  const contentDisposition = r.headers.get("content-disposition") || "";
  const match = contentDisposition.match(/filename="?([^"]+)"?/i);
  const filename = match?.[1] || fallbackName;

  const a = document.createElement("a");
  a.href = objectUrl;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  a.remove();
  // Revoke asynchronously so browsers finish reading the Blob first.
  setTimeout(() => URL.revokeObjectURL(objectUrl), 30_000);
}

// ── API surface ───────────────────────────────────────────────────────────────
export const api = {
  // Auth
  login:           (u, p)    => post(`${API_BASE}/auth/login`, { username: u, password: p }),
  me:              ()        => get(`${API_BASE}/auth/me`),
  listUsers:       ()        => get(`${API_BASE}/auth/users`),
  createUser:      (u)       => post(`${API_BASE}/auth/users`, u),
  updateUser:      (n, u)    => put(`${API_BASE}/auth/users/${enc(n)}`, u),
  deleteUser:      (n)       => del(`${API_BASE}/auth/users/${enc(n)}`),

  // Monitor
  health:          ()        => get(`${API_BASE}/health`),
  checkOne:        (d)       => get(`${API_BASE}/check/${enc(d)}`),
  getDomains:      ()        => get(`${API_BASE}/monitor/domains`),
  getDomainDetail: (d)       => get(`${API_BASE}/monitor/domains/${enc(d)}`),
  updateDomainMeta:(d, body) => put(`${API_BASE}/monitor/domains/${enc(d)}`, body),
  getResults:      ()        => get(`${API_BASE}/monitor/results/summary`),
  getResultDetail: (d)       => get(`${API_BASE}/monitor/results/${enc(d)}`),
  addDomains:      (ds)      => post(`${API_BASE}/monitor/domains`, { domains: ds }),
  removeDomain:    (d, purgeData = false) => del(`${API_BASE}/monitor/domains/${enc(d)}${purgeData ? '?purge_data=true' : ''}`),
  triggerNow:      ()        => post(`${API_BASE}/monitor/trigger`),
  getStatus:       ()        => get(`${API_BASE}/monitor/status`),

  // Config
  getConfig:       ()        => get(`${API_BASE}/config`),
  getIntervals:    ()        => get(`${API_BASE}/config/intervals`),
  saveConfig:      (c)       => put(`${API_BASE}/config`, { config: c }),

  // History
  getHistory:      (d, lim)  => get(`${API_BASE}/history?${d ? `domain=${enc(d)}&` : ""}limit=${lim || 100}`),
  getStats:        (d)       => get(`${API_BASE}/history/stats${d ? `?domain=${enc(d)}` : ""}`),
  getDailySummary: (d, y)    => get(`${API_BASE}/history/daily-summary?domain=${enc(d)}${y ? `&year=${y}` : ""}`),

  // SLA
  getSLA:          (d, y, m) => get(`${API_BASE}/sla/${enc(d)}${y ? `?year=${y}&month=${m}` : ""}`),
  getAllSLA:        (y, m)    => get(`${API_BASE}/sla${y ? `?year=${y}&month=${m}` : ""}`),
  getIncidents:    (d)       => get(`${API_BASE}/sla/${enc(d)}/incidents`),
  exportSlaPdf:        (d, y, m) => download(`${API_BASE}/report/sla/pdf?${d ? `domain=${enc(d)}&` : ""}${y ? `year=${y}&month=${m}` : ""}&include=sla`, pdfFilename("SLA", d)),
  exportIncidentsPdf:  (d, y, m) => download(`${API_BASE}/report/sla/pdf?${d ? `domain=${enc(d)}&` : ""}${y ? `year=${y}&month=${m}` : ""}&include=incidents`, pdfFilename("Incidents", d)),

  // Timeseries
  getLatencyTrend: (d, h)    => get(`${API_BASE}/timeseries/${enc(d)}/latency?hours=${h || 24}`),
  getUptimeWindows:(d)       => get(`${API_BASE}/timeseries/${enc(d)}/uptime`),
  getAggregated:   (d, h)    => get(`${API_BASE}/timeseries/${enc(d)}/aggregated?hours=${h || 24}`),

  // Security
  securityScan:    (d)       => get(`${API_BASE}/security/${enc(d)}`),
  securityLatest:  (d)       => get(`${API_BASE}/security/${enc(d)}/latest`),
  securityScanAll: ()        => post(`${API_BASE}/security/scan-all`, {}),
  securityBatchStatus: ()    => get(`${API_BASE}/security/batch-status`),
  securityBulkScan: (ds)     => post(`${API_BASE}/security/bulk-scan`, { domains: ds }),
  securityClearBatch: ()     => post(`${API_BASE}/security/clear-batch`, {}),

  // Alerts
  testTelegram:    (body)    => post(`${API_BASE}/alerts/test`, body),
  getAlertState:   ()        => get(`${API_BASE}/alerts/state`),
  resetAlert:      (d)       => del(`${API_BASE}/alerts/state/${enc(d)}`),

  // Backup
  listBackups:     ()        => get(`${API_BASE}/backup`),
  backupStatus:    ()        => get(`${API_BASE}/backup/status`),
  createBackup:    ()        => post(`${API_BASE}/backup`),
  restoreBackup:   (f)       => post(`${API_BASE}/backup/restore/${enc(f)}`),
  deleteBackup:    (f)       => del(`${API_BASE}/backup/${enc(f)}`),
  uploadBackup:    (fd)      => fetch(`${API_BASE}/backup/upload`, { method: "POST", headers: authHeaders(), body: fd }).then(j),
  exportPdf:       (d)       => download(`${API_BASE}/report/pdf${d ? `?domain=${enc(d)}` : ""}`, pdfFilename("Monitoring", d)),
  exportSslCriticalPdf: ()   => download(`${API_BASE}/report/ssl-critical/pdf`, pdfFilename("SSL Kritis")),
};
