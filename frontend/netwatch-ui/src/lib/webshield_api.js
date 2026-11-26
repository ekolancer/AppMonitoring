const API_BASE = "/api/v1/webshield";

let _token = null;
export function setWsApiToken(token) { _token = token; }

function authHeaders(extra = {}) {
  return {
    ...extra,
    ...(_token ? { Authorization: `Bearer ${_token}` } : {}),
  };
}

function j(r) {
  if (r.status === 401) {
    window.dispatchEvent(new CustomEvent("netwatch:unauthorized"));
    throw new Error("Unauthorized");
  }
  if (!r.ok) {
    return r.json().then(data => { throw new Error(data.detail || r.statusText); }).catch(() => { throw new Error(r.statusText); });
  }
  return r.json();
}

const get = (url) => fetch(url, { headers: authHeaders() }).then(j);
const post = (url, body) => fetch(url, {
  method: "POST",
  headers: authHeaders({ "Content-Type": "application/json" }),
  body: body ? JSON.stringify(body) : undefined,
}).then(j);
const del = (url) => fetch(url, { method: "DELETE", headers: authHeaders() }).then(j);
const put = (url, body) => fetch(url, {
  method: "PUT",
  headers: authHeaders({ "Content-Type": "application/json" }),
  body: body ? JSON.stringify(body) : undefined,
}).then(j);

export const wsApi = {
  // Stats
  getDashboardStats: () => get(`${API_BASE}/dashboard/stats`),

  // Agents
  getAgents: () => get(`${API_BASE}/agents`),
  registerAgent: (data) => post(`${API_BASE}/agents/register`, data),
  deleteAgent: (id) => del(`${API_BASE}/agents/${id}`),

  // Results
  getResults: (riskLevel) => get(`${API_BASE}/results${riskLevel ? `?risk_level=${riskLevel}` : ""}`),
  getResultDetail: (id) => get(`${API_BASE}/results/${id}`),
  updateResultAction: (id, action) => put(`${API_BASE}/results/${id}`, { action }),

  // Rules
  getRules: () => get(`${API_BASE}/rules`),
  createRule: (data) => post(`${API_BASE}/rules`, data),
  updateRule: (id, data) => put(`${API_BASE}/rules/${id}`, data),
  deleteRule: (id) => del(`${API_BASE}/rules/${id}`),

  // Blackbox
  triggerBlackboxScan: (url) => post(`${API_BASE}/scan/blackbox`, { url }),

  // Reports
  generateReport: (agentId) => fetch(`${API_BASE}/reports/generate${agentId ? `?agent_id=${agentId}` : ""}`, {
    method: "POST",
    headers: authHeaders(),
  }).then(async r => {
    if (!r.ok) throw new Error("Report generation failed");
    const contentDisposition = r.headers.get("content-disposition") || "";
    const match = contentDisposition.match(/filename="?([^"]+)"?/i);
    return {
      blob: await r.blob(),
      filename: match?.[1],
    };
  })
};
