/** @typedef {import('./api-types').ConfigEnvelope} ConfigEnvelope */
/** @typedef {import('./api-types').Job} Job */
const API_BASE = "/api";
let token = null;
export function setApiToken(value) { token = value || null; }

export class ApiError extends Error {
  constructor(message, { status = 0, code = "REQUEST_FAILED", request_id = null, job = null } = {}) {
    super(message);
    this.name = "ApiError";
    this.status = status;
    this.code = code;
    this.request_id = request_id;
    this.job = job;
    this.pending = code === "JOB_PENDING";
  }
}
export class NotMigratedError extends ApiError {
  constructor(feature) {
    super(`${feature} belum tersedia pada pilot Rust.`, { code: "NOT_MIGRATED" });
    this.name = "NotMigratedError";
  }
}

function abortError() { return new DOMException("Request dibatalkan", "AbortError"); }
async function request(path, { method = "GET", body, signal, headers = {}, auth = true, timeoutMs = 15000, expectedStatus, responseType = "json", token: explicitToken } = {}) {
  if (signal?.aborted) throw abortError();
  const bearer = auth ? (explicitToken ?? token) : null;
  const controller = new AbortController();
  const cancel = () => controller.abort();
  signal?.addEventListener("abort", cancel, { once: true });
  let timedOut = false;
  const timer = setTimeout(() => { timedOut = true; controller.abort(); }, timeoutMs);
  try {
    const response = await fetch(`${API_BASE}${path}`, {
      method, signal: controller.signal, credentials: "same-origin", cache: "no-store",
      headers: { Accept: "application/json", ...headers, ...(body !== undefined ? { "Content-Type": "application/json" } : {}), ...(bearer ? { Authorization: `Bearer ${bearer}` } : {}) },
      ...(body !== undefined ? { body: JSON.stringify(body) } : {}),
    });
    let data;
    try {
      if (response.ok && responseType === "pdf") {
        if (!(response.headers.get("content-type") || "").startsWith("application/pdf")) throw new ApiError("Format laporan tidak valid.", { code: "INVALID_RESPONSE" });
        data = await response.blob();
        if (data.size > 2 * 1024 * 1024) throw new ApiError("Laporan terlalu besar.", { code: "REPORT_TOO_LARGE" });
      } else data = response.status === 204 ? null : await response.json();
    }
    catch (error) {
      if (controller.signal.aborted || error instanceof ApiError) throw error;
      if (response.ok) throw new ApiError("Respons server tidak valid.", { status: response.status, code: "INVALID_RESPONSE", request_id: response.headers.get("x-request-id") });
      data = null;
    }
    if (!response.ok) {
      if (response.status === 401 && bearer && bearer === token && typeof window !== "undefined") {
        window.dispatchEvent(new Event("netwatch:unauthorized"));
      }
      throw new ApiError(typeof data?.detail === "string" ? data.detail : `Request gagal (${response.status}).`, {
        status: response.status, code: data?.code || "HTTP_ERROR", request_id: data?.request_id || response.headers.get("x-request-id"),
      });
    }
    if (expectedStatus !== undefined && response.status !== expectedStatus) {
      throw new ApiError("Status respons tidak sesuai kontrak pekerjaan.", { status: response.status, code: "INVALID_JOB_RESPONSE" });
    }
    return data;
  } catch (error) {
    if (signal?.aborted) throw abortError();
    if (timedOut) throw new ApiError("Batas waktu request terlampaui.", { code: "REQUEST_TIMEOUT" });
    if (error instanceof ApiError || error?.name === "AbortError") throw error;
    throw new ApiError("Tidak dapat terhubung ke backend.", { code: "NETWORK_ERROR" });
  } finally {
    clearTimeout(timer);
    signal?.removeEventListener("abort", cancel);
  }
}
const enc = encodeURIComponent;
function query(values) {
  const params = new URLSearchParams();
  for (const [key, value] of Object.entries(values)) {
    if (value !== undefined && value !== null && value !== "") params.set(key, String(value));
  }
  return params.size ? `?${params}` : "";
}
function idempotencyKey() { return globalThis.crypto.randomUUID(); }
async function submit(path, body, options = {}) {
  const result = await request(path, { method: "POST", body, signal: options.signal, expectedStatus: 202, headers: { "Idempotency-Key": options.idempotencyKey || idempotencyKey() } });
  if (!result?.job_id || !["pending", "running", "completed", "failed", "cancelled"].includes(result.status)) {
    throw new ApiError("Respons pekerjaan tidak valid.", { code: "INVALID_JOB_RESPONSE" });
  }
  return result;
}
function sleep(ms, signal) {
  if (signal?.aborted) return Promise.reject(abortError());
  return new Promise((resolve, reject) => {
    const cancel = () => { clearTimeout(timer); reject(abortError()); };
    const timer = setTimeout(() => { signal?.removeEventListener("abort", cancel); resolve(); }, ms);
    signal?.addEventListener("abort", cancel, { once: true });
  });
}
/** Poll until terminal state. JOB_PENDING retains the latest job for a later resume. */
async function waitForJob(id, { signal, timeoutMs = 30000, pollIntervalMs = 1000, onUpdate } = {}) {
  const budget = Math.max(1, Math.min(timeoutMs, 30000));
  const until = Date.now() + budget;
  let latest = null;
  do {
    latest = await api.getJob(id, { signal, timeoutMs: Math.max(1, Math.min(15000, until - Date.now())) });
    onUpdate?.(latest);
    if (latest.status === "completed") return latest;
    if (latest.status === "failed" || latest.status === "cancelled") {
      throw new ApiError(latest.status === "cancelled" ? "Pekerjaan dibatalkan." : "Pekerjaan gagal.", { code: latest.status === "cancelled" ? "JOB_CANCELLED" : "JOB_FAILED", job: latest });
    }
    if (!["pending", "running"].includes(latest.status)) throw new ApiError("Status pekerjaan tidak valid.", { code: "INVALID_JOB_RESPONSE", job: latest });
    const remaining = until - Date.now();
    if (remaining <= 0) break;
    await sleep(Math.min(Math.max(10, pollIntervalMs), remaining), signal);
  } while (Date.now() < until);
  throw new ApiError("Pekerjaan masih berjalan; status dapat dimuat kembali.", { code: "JOB_PENDING", job: latest });
}
const unavailable = (feature) => async () => { throw new NotMigratedError(feature); };

export const api = {
  login: (username, password, options = {}) => request("/auth/login", { ...options, method: "POST", body: { username, password }, auth: false }),
  me: (options) => request("/auth/me", options),
  listUsers: (options) => request("/auth/users", options),
  createUser: (body, options = {}) => request("/auth/users", { ...options, method: "POST", body }),
  updateUser: (name, body, options = {}) => request(`/auth/users/${enc(name)}`, { ...options, method: "PUT", body }),
  deleteUser: (name, options = {}) => request(`/auth/users/${enc(name)}`, { ...options, method: "DELETE" }),
  health: (options = {}) => request("/health/ready", { ...options, auth: false }),
  getDomains: (options) => request("/monitor/domains", options),
  getDomainDetail: (domain, options) => request(`/monitor/domains/${enc(domain)}`, options),
  updateDomainMeta: (domain, body, options = {}) => request(`/monitor/domains/${enc(domain)}`, { ...options, method: "PUT", body }),
  getResults: (options) => request("/monitor/results/summary", options),
  getResultDetail: (domain, options) => request(`/monitor/results/${enc(domain)}`, options),
  addDomains: (domains, options = {}) => request("/monitor/domains", { ...options, method: "POST", body: { domains } }),
  removeDomain: (domain, purgeData = false, options = {}) => request(`/monitor/domains/${enc(domain)}${query({ purge_data: purgeData })}`, { ...options, method: "DELETE" }),
  submitMonitoring: (domains, options = {}) => submit("/jobs/monitoring", { domains, ...(options.timeout_seconds !== undefined ? { timeout_seconds: options.timeout_seconds } : {}), ...(options.tls_port !== undefined ? { tls_port: options.tls_port } : {}), ...(options.override_pause !== undefined ? { override_pause: options.override_pause } : {}) }, options),
  checkOne: (domain, options) => api.submitMonitoring([domain], options),
  triggerNow: (options) => submit("/monitor/trigger", {}, options),
  getStatus: (options) => request("/monitor/status", options),
  getJob: (id, options) => request(`/jobs/${enc(id)}`, options),
  waitForJob,
  getConfig: (options) => request("/config", options),
  getIntervals: (options) => request("/config/intervals", options),
  /** @param {Partial<ConfigEnvelope> & {secrets?: object}} patch */
  saveConfig: async (patch, revision = patch?.revision, options = {}) => {
    if (!Number.isSafeInteger(revision) || revision < 1) throw new ApiError("Muat ulang konfigurasi sebelum menyimpan.", { status: 428, code: "CONFIG_REVISION_REQUIRED" });
    if (!patch || (!patch.settings && !patch.secrets)) throw new ApiError("Perubahan konfigurasi tidak valid.", { status: 422, code: "VALIDATION_FAILED" });
    return request("/config", { ...options, method: "PATCH", headers: { "If-Match": `"${revision}"` }, body: { ...(patch.settings ? { settings: patch.settings } : {}), ...(patch.secrets ? { secrets: patch.secrets } : {}) } });
  },
  getHistory: (domain, limit = 100, options = {}) => request(`/history${query({ domain, limit, offset: options.offset, with_total: options.with_total ?? true, job_id: options.job_id })}`, options),
  getStats: (domain, options) => request(`/history/stats${query({ domain })}`, options),
  getDailySummary: (domain, year, options) => request(`/history/daily-summary${query({ domain, year })}`, options),
  getIncidents: (domain, options = {}) => request(`/incidents${query({ domain, limit: options.limit ?? 100, offset: options.offset ?? 0, resolved: options.resolved, status: options.status })}`, options),
  getAlertState: (domain, options) => request(`/alerts/state${query({ domain })}`, options),
  getOutbox: (options) => request("/alerts/outbox", options),
  retryAlert: (id, options = {}) => request(`/alerts/outbox/${enc(id)}/retry`, { ...options, method: "POST", body: {} }),
  resetAlert: (domain, options = {}) => request(`/alerts/state/${enc(domain)}`, { ...options, method: "DELETE" }),
  testTelegram: async (body = {}, options = {}) => {
    if (!body || Object.keys(body).length) throw new ApiError("Tes Telegram memakai credential tersimpan; simpan konfigurasi terlebih dahulu.", { status: 422, code: "VALIDATION_FAILED" });
    return submit("/alerts/test", {}, options);
  },
  triggerSslDigest: (options) => submit("/alerts/ssl-digest/trigger", {}, options),
  getSLA: (domain, year, month, options = {}) => request(`/sla/${enc(domain)}${query({ year, month })}`, options),
  getAllSLA: (year, month, options = {}) => request(`/sla${query({ year, month })}`, options),
  exportSlaPdf: (year, month, domain, options = {}) => request(`/report/sla/pdf${query({ year, month, domain })}`, { ...options, responseType: "pdf", timeoutMs: 30000 }),
  exportIncidentsPdf: unavailable("PDF incident"),
  getLatencyTrend: (domain, options = {}) => request(`/timeseries/${enc(domain)}/latency${query({ start: options.start, end: options.end, bucket_minutes: options.bucket_minutes, hours: options.hours })}`, options),
  getUptimeWindows: (domain, options = {}) => request(`/timeseries/${enc(domain)}/uptime${query({ start: options.start, end: options.end })}`, options),
  getAggregated: (domain, options = {}) => request(`/timeseries/${enc(domain)}/aggregated${query({ start: options.start, end: options.end, bucket_minutes: options.bucket_minutes, hours: options.hours, source: options.source })}`, options),
  securityScan: unavailable("Security scan"), securityLatest: unavailable("Security scan"), securityScanAll: unavailable("Security scan"), securityBatchStatus: unavailable("Security scan"), securityBulkScan: unavailable("Security scan"), securityClearBatch: unavailable("Security scan"),
  listBackups: (options) => request("/backup", options),
  backupStatus: (options) => request("/backup/status", options),
  createBackup: (options = {}) => submit("/backup", {}, options),
  restoreBackup: (filename, options = {}) => request(`/backup/restore/${enc(filename)}`, { ...options, method: "POST", body: {} }),
  deleteBackup: (filename, options = {}) => request(`/backup/${enc(filename)}`, { ...options, method: "DELETE" }),
  uploadBackup: (body, options = {}) => request("/backup/upload", { ...options, method: "POST", body, timeoutMs: 30000 }),
  exportPdf: (domain, options = {}) => request(`/report/pdf${query({ domain, limit: options.limit ?? 100 })}`, { ...options, responseType: "pdf", timeoutMs: 30000 }),
  exportSslCriticalPdf: (options = {}) => request("/report/ssl-critical/pdf", { ...options, responseType: "pdf", timeoutMs: 30000 }),
};
