import { apiRequest } from "./api.js";
const base = "/v1/webshield";
const enc = encodeURIComponent;
const send = (path, method, body, options = {}) => apiRequest(base + path, { ...options, method, ...(body !== undefined ? { body } : {}) });
export const wsApi = {
  getDashboardStats: options => apiRequest(base + "/dashboard/stats", options),
  getAgents: options => apiRequest(base + "/agents", options),
  registerAgent: (body, options) => send("/agents/register", "POST", body, options),
  deleteAgent: (id, options) => send(`/agents/${enc(id)}`, "DELETE", undefined, options),
  rotateAgent: (id, options) => send(`/agents/${enc(id)}/rotate`, "POST", {}, options),
  getResults: (filters = {}, options) => {
    const params = new URLSearchParams({ limit: "100" });
    for (const key of ["risk_level", "agent_id", "threat_type"]) if (filters[key]) params.set(key, filters[key]);
    return apiRequest(`${base}/results?${params}`, options);
  },
  getResultDetail: (id, options) => apiRequest(`${base}/results/${enc(id)}`, options),
  updateResultAction: (id, action, reason, options) => send(`/results/${enc(id)}/action`, "PATCH", { action, reason }, options),
  getRules: options => apiRequest(base + "/rules", options),
  createRule: (body, options) => send("/rules", "POST", body, options),
  updateRule: (id, body, options) => send(`/rules/${enc(id)}`, "PUT", body, options),
  deleteRule: (id, options) => send(`/rules/${enc(id)}`, "DELETE", undefined, options),
  triggerBlackboxScan: (url, options) => send("/scan/blackbox", "POST", { url }, { ...options, expectedStatus: 202 }),
  generateReport: (agentId, options) => send(`/reports/generate${agentId ? `?agent_id=${enc(agentId)}` : ""}`, "POST", {}, { ...options, responseType: "pdf", timeoutMs: 30000 }),
};
