/** @typedef {import('./api-types').ConfigEnvelope} ConfigEnvelope */
/** @typedef {import('./api-types').Job} Job */
const API_BASE = "/api";
let token = null;
const MAX_METADATA_ENTRIES = 64;
const newMetadataSession = () => ({ entries: new Map(), version: 0, sequence: 0 });
let metadataSession = newMetadataSession();

export function setApiToken(value) {
  token = value || null;
  metadataSession = newMetadataSession();
}

function invalidateMetadata(session, method, path) {
  const restore = method === "POST" && /^\/backup\/netwatch\/[^/]+\/activate$/.test(path);
  const resource = path.split("?", 1)[0];
  const editedConfig = resource === "/config" && ["PATCH", "PUT"].includes(method);
  const editedDomain = (["/monitor/domains", "/monitor/domains/bulk/apply"].includes(resource) && method === "POST")
    || (resource.startsWith("/monitor/domains/") && ["PUT", "DELETE"].includes(method));
  if (editedConfig || editedDomain || restore) session.version++;
  if (restore) session.entries.clear();
}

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
export async function apiRequest(path, { method = "GET", body, rawBody, signal, headers = {}, auth = true, timeoutMs = 15000, expectedStatus, responseType = "json", token: explicitToken, revalidate = false } = {}) {
  if (signal?.aborted) throw abortError();
  const bearer = auth ? (explicitToken ?? token) : null;
  const session = metadataSession;
  const version = session.version;
  const canRevalidate = revalidate && method === "GET" && bearer && bearer === token;
  const readId = canRevalidate ? ++session.sequence : 0;
  const cached = canRevalidate ? session.entries.get(path) : undefined;
  const currentRead = () => session === metadataSession && version === session.version;
  const controller = new AbortController();
  const cancel = () => controller.abort();
  signal?.addEventListener("abort", cancel, { once: true });
  let timedOut = false;
  const timer = setTimeout(() => { timedOut = true; controller.abort(); }, timeoutMs);
  try {
    const response = await fetch(`${API_BASE}${path}`, {
      method, signal: controller.signal, credentials: "same-origin", cache: "no-store",
      headers: { Accept: "application/json", ...headers, ...(body !== undefined ? { "Content-Type": "application/json" } : rawBody !== undefined ? { "Content-Type": "application/octet-stream" } : {}), ...(bearer ? { Authorization: `Bearer ${bearer}` } : {}), ...(cached ? { "If-None-Match": cached.etag } : {}) },
      ...(rawBody !== undefined ? { body: rawBody } : body !== undefined ? { body: JSON.stringify(body) } : {}),
    });
    const responseTag = canRevalidate ? response.headers.get("etag") : null;
    const verifyMetadataRead = () => {
      const newer = session.entries.get(path);
      const superseded = (response.ok || response.status === 304)
        && newer?.readId > readId && newer.etag !== responseTag;
      if (canRevalidate && (!currentRead() || controller.signal.aborted || superseded)) throw abortError();
    };
    verifyMetadataRead();
    if (response.status === 304 && canRevalidate) {
      if (cached && responseTag === cached.etag) {
        return structuredClone(cached.data);
      }
      if (session.entries.get(path) === cached) session.entries.delete(path);
      throw new ApiError("Validasi cache metadata gagal.", { status: 304, code: "INVALID_RESPONSE" });
    }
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
    verifyMetadataRead();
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
    if (canRevalidate) {
      const newer = session.entries.get(path);
      if (!newer || newer.readId <= readId) {
        session.entries.delete(path);
        if (responseTag && response.status === 200) {
          session.entries.set(path, { etag: responseTag, data: structuredClone(data), readId });
          if (session.entries.size > MAX_METADATA_ENTRIES) {
            session.entries.delete(session.entries.keys().next().value);
          }
        }
      }
    }
    if (method !== "GET" && bearer && bearer === token && session === metadataSession) {
      invalidateMetadata(session, method, path);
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

function reportQuery(year, month, range) {
  if (!range) return { year, month };
  return { start_date: range.startDate, end_date: range.endDate, as_of: range.asOf };
}

function idempotencyKey() {
  const crypto = globalThis.crypto;
  if (typeof crypto?.randomUUID === "function") return crypto.randomUUID();
  // getRandomValues also works on HTTP origins used by internal deployments.
  const bytes = crypto.getRandomValues(new Uint8Array(16));
  bytes[6] = (bytes[6] & 0x0f) | 0x40;
  bytes[8] = (bytes[8] & 0x3f) | 0x80;
  const hex = Array.from(bytes, byte => byte.toString(16).padStart(2, "0")).join("");
  return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
}
async function submit(path, body, options = {}) {
  const result = await apiRequest(path, { method: "POST", body, signal: options.signal, expectedStatus: 202, headers: { "Idempotency-Key": options.idempotencyKey || idempotencyKey() } });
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

export const api = {
  login: (username, password, { mfaCode, ...options } = {}) => apiRequest("/auth/login", {
    ...options, method: "POST", body: { username, password, ...(mfaCode ? { mfa_code: mfaCode } : {}) }, auth: false,
  }),
  me: (options) => apiRequest("/auth/me", options),
  listUsers: (options) => apiRequest("/auth/users", options),
  getSessions: (options = {}) => apiRequest("/auth/sessions", options),
  setupMfa: password => apiRequest("/auth/mfa/setup", { method: "POST", body: { password } }),
  confirmMfa: (challenge, mfa_code) => apiRequest("/auth/mfa/confirm", { method: "POST", body: { challenge, mfa_code } }),
  disableMfa: (password, mfa_code) => apiRequest("/auth/mfa/disable", { method: "POST", body: { password, mfa_code } }),
  reauthenticate: (password, mfaCode, options = {}) => apiRequest("/auth/reauthenticate", {
    ...options, method: "POST", body: { password, ...(mfaCode ? { mfa_code: mfaCode } : {}) },
  }),
  revokeAllSessions: (options = {}) => apiRequest("/auth/sessions/revoke-all", { ...options, method: "POST" }),
  logout: (options = {}) => apiRequest("/auth/logout", { ...options, method: "POST" }),
  createUser: (body, options = {}) => apiRequest("/auth/users", { ...options, method: "POST", body }),
  updateUser: (name, body, options = {}) => apiRequest(`/auth/users/${enc(name)}`, { ...options, method: "PUT", body }),
  deleteUser: (name, options = {}) => apiRequest(`/auth/users/${enc(name)}`, { ...options, method: "DELETE" }),
  getSystemHealth: (options) => apiRequest("/health", options),
  health: (options = {}) => apiRequest("/health/ready", { ...options, auth: false }),
  getArchivedDomains: ({ after, ...options } = {}) => apiRequest(`/monitor/domains/archive/list${query({ after })}`, options),
  getDomains: (options) => apiRequest("/monitor/domains", { ...options, revalidate: true }),
  getDashboardFilter: (options) => apiRequest("/monitor/dashboard-filter", options),
  saveDashboardFilter: (body) => apiRequest("/monitor/dashboard-filter", { method: "PUT", body }),
  setDomainFavorite: (domain, favorite) => apiRequest(`/monitor/domains/${enc(domain)}/favorite`, {
    method: "PUT", body: { favorite },
  }),
  getDomainDetail: (domain, options) => apiRequest(`/monitor/domains/${enc(domain)}`, { ...options, revalidate: true }),
  previewDomainCopy: (source, domains, options = {}) => apiRequest("/monitor/domains/bulk/copy-preview", { ...options, method: "POST", body: { source, domains } }),
  previewDomainBulk: (domains, changes, options = {}) => apiRequest("/monitor/domains/bulk/preview", { ...options, method: "POST", body: { domains, changes } }),
  applyDomainBulk: (targets, changes, options = {}) => apiRequest("/monitor/domains/bulk/apply", { ...options, method: "POST", body: { targets, changes }, timeoutMs: 60000 }),
  updateDomainMeta: (domain, body, options = {}) => apiRequest(`/monitor/domains/${enc(domain)}`, { ...options, method: "PUT", body }),
  openResultEvents: async ({ signal, since }) => {
    const bearer = token;
    const response = await fetch(`${API_BASE}/monitor/results/events`, {
      signal, credentials: "same-origin", cache: "no-store",
      headers: {
        Accept: "text/event-stream",
        ...(bearer ? { Authorization: `Bearer ${bearer}` } : {}),
        ...(since ? { "Last-Event-ID": since } : {}),
      },
    });
    if (response.status === 401 && bearer && bearer === token && !signal?.aborted && typeof window !== "undefined") {
      window.dispatchEvent(new Event("netwatch:unauthorized"));
    }
    return response;
  },
  getResults: ({ since, ...options } = {}) => apiRequest(`/monitor/results/summary${query({ since })}`, options),
  getDomainTimeline: (domain, { before, ...options } = {}) => apiRequest(`/monitor/results/${enc(domain)}/timeline${query({ before })}`, options),
  getResultDetail: (domain, options) => apiRequest(`/monitor/results/${enc(domain)}`, options),
  addDomains: (domains, options = {}) => apiRequest("/monitor/domains", { ...options, method: "POST", body: { domains } }),
  removeDomain: (domain, purgeData = false, options = {}) => apiRequest(`/monitor/domains/${enc(domain)}${query({ purge_data: purgeData })}`, { ...options, method: "DELETE" }),
  submitMonitoring: (domains, options = {}) => submit("/jobs/monitoring", { domains, ...(options.timeout_seconds !== undefined ? { timeout_seconds: options.timeout_seconds } : {}), ...(options.tls_port !== undefined ? { tls_port: options.tls_port } : {}), ...(options.override_pause !== undefined ? { override_pause: options.override_pause } : {}) }, options),
  quickDiagnostics: (domain, options) => submit(`/monitor/diagnostics/${enc(domain)}`, {}, options),
  checkOne: (domain, options) => api.submitMonitoring([domain], options),
  triggerNow: (options) => submit("/monitor/trigger", {}, options),
  getStatus: (options) => apiRequest("/monitor/status", options),
  getJob: (id, options) => apiRequest(`/jobs/${enc(id)}`, options),
  waitForJob,
  configRevisions: ({ domain, beforeId, ...options } = {}) => apiRequest("/config/revisions" + query({ domain, before_id: beforeId }), options),
  getConfig: (options) => apiRequest("/config", { ...options, revalidate: true }),
  getIntervals: (options) => apiRequest("/config/intervals", { ...options, revalidate: true }),
  /** @param {Partial<ConfigEnvelope> & {secrets?: object}} patch */
  saveConfig: async (patch, revision = patch?.revision, options = {}) => {
    if (!Number.isSafeInteger(revision) || revision < 1) throw new ApiError("Muat ulang konfigurasi sebelum menyimpan.", { status: 428, code: "CONFIG_REVISION_REQUIRED" });
    if (!patch || (!patch.settings && !patch.secrets)) throw new ApiError("Perubahan konfigurasi tidak valid.", { status: 422, code: "VALIDATION_FAILED" });
    return apiRequest("/config", { ...options, method: "PATCH", headers: { "If-Match": `"${revision}"` }, body: { ...(patch.settings ? { settings: patch.settings } : {}), ...(patch.secrets ? { secrets: patch.secrets } : {}) } });
  },
  getHistory: (domain, limit = 100, options = {}) => apiRequest(`/history${query({ domain, limit, offset: options.offset, with_total: options.with_total ?? true, job_id: options.job_id })}`, options),
  getStats: (domain, options) => apiRequest(`/history/stats${query({ domain })}`, options),
  getGlobalTrend: (year, options = {}) => apiRequest(`/history/global-trend${query({ year, month: options.month })}`, options),
  getDomainLatencyHistory: (domain, { start, end }, options) =>
    apiRequest(`/history/latency-trend${query({ domain, start, end })}`, options),
  getDailySummary: (domain, year, options) => apiRequest(`/history/daily-summary${query({ domain, year })}`, options),
  getIncidents: (domain, options = {}) => apiRequest(`/incidents${query({
    domain, q: options.q, limit: options.limit ?? 100, offset: options.offset ?? 0, resolved: options.resolved, status: options.status,
    from: options.from, to: options.to, severity: options.severity, failure_kind: options.failureKind,
  })}`, options),
  getIncidentRecurrence: (id, options = {}) => apiRequest(`/incidents/${enc(id)}/recurrence`, options),
  getIncidentCorrelations: (id, options = {}) => apiRequest(`/incidents/${enc(id)}/correlations`, options),
  compareIncidentDeployment: (incidentId, markerId, hours, options = {}) => apiRequest(
    `/incidents/${enc(incidentId)}/deployments/${enc(markerId)}/compare${query({ hours })}`, options,
  ),
  getIncidentTimeline: (id, options = {}) => apiRequest(`/incidents/${enc(id)}/timeline${query({ after: options.after, limit: options.limit })}`, options),
  addIncidentChangeMarker: (id, marker, options = {}) => apiRequest(`/incidents/${enc(id)}/change-markers`, {
    ...options, method: "POST", body: marker,
  }),
  addIncidentCorrectiveAction: (id, details, options = {}) => apiRequest(`/incidents/${enc(id)}/corrective-actions`, {
    ...options, method: "POST", body: details,
  }),
  addIncidentNote: (id, body, options = {}) => apiRequest(`/incidents/${enc(id)}/notes`, { ...options, method: "POST", body: { body } }),
  updateIncidentRca: (id, update, options = {}) => apiRequest(`/incidents/${enc(id)}/rca`, { ...options, method: "PUT", body: update }),
  acknowledgeIncident: (id, options = {}) => apiRequest(`/incidents/${enc(id)}/acknowledge`, { ...options, method: "POST" }),
  getAlertState: async (domain, options) => {
    const response = await apiRequest(`/alerts/state${query({ domain })}`, options);
    const states = Array.isArray(response) ? response : response?.states;
    if (!Array.isArray(states)) throw new ApiError("Response state alert tidak valid.", { code: "INVALID_RESPONSE" });
    return states;
  },
  getMaintenance: (options = {}) => apiRequest("/maintenance", options),
  scheduleMaintenance: (body, options = {}) => apiRequest("/maintenance", { ...options, method: "POST", body }),
  getUnreadCount: async ({ signal } = {}) => {
    const { total } = await api.getNotifications({ read: false, limit: 1, signal });
    if (!Number.isSafeInteger(total) || total < 0) {
      throw new ApiError("Jumlah notifikasi tidak valid.", { code: "INVALID_RESPONSE" });
    }
    return total;
  },
  getNotifications: (options = {}) => apiRequest(`/notifications${query({
    domain: options.domain, severity: options.severity, from: options.from, to: options.to,
    incident_status: options.incidentStatus, read: options.read, limit: options.limit, offset: options.offset,
  })}`, options),
  setNotificationRead: (id, read, options = {}) => apiRequest(`/notifications/${enc(id)}/read`, {
    ...options, method: "PUT", body: { read },
  }),
  getDeliveryHistory: (options = {}) => apiRequest(`/alerts/delivery-history${query({
    channel: options.channel, limit: options.limit, offset: options.offset,
  })}`, options),
  getDeliveryAttempts: (id, options = {}) => apiRequest(`/alerts/delivery-history/${enc(id)}/attempts${query({
    limit: options.limit, offset: options.offset,
  })}`, options),
  getOutbox: (options) => apiRequest("/alerts/outbox", options),
  retryAlert: (id, options = {}) => apiRequest(`/alerts/outbox/${enc(id)}/retry`, { ...options, method: "POST", body: {} }),
  resetAlert: (domain, options = {}) => apiRequest(`/alerts/state/${enc(domain)}`, { ...options, method: "DELETE" }),
  testTelegram: async (body = {}, options = {}) => {
    if (!body || Object.keys(body).length) throw new ApiError("Tes Telegram memakai credential tersimpan; simpan konfigurasi terlebih dahulu.", { status: 422, code: "VALIDATION_FAILED" });
    return submit("/alerts/test", {}, options);
  },
  triggerSslDigest: (options) => submit("/alerts/ssl-digest/trigger", {}, options),
  getSLA: (domain, year, month, options = {}) => apiRequest(
    `/sla/${enc(domain)}${query({ ...reportQuery(year, month, options.range), heatmap: options.heatmap ? true : undefined })}`,
    options,
  ),
  compareDomains: (domains, year, month, options = {}) => apiRequest(
    `/analytics/domains/compare${query({ domains: domains.join(","), ...reportQuery(year, month, options.range) })}`,
    { ...options, timeoutMs: 35000 },
  ),
  compareSla: (domain, baseline, period, options = {}) => apiRequest(
    `/sla/${enc(domain)}/compare${query({ baseline, period, equal_duration: options.equalDuration ? true : undefined })}`, options,
  ),
  getSlaTarget: (domain, options = {}) => apiRequest(`/sla/${enc(domain)}/target`, options),
  updateSlaTarget: (domain, change, options = {}) => apiRequest(`/sla/${enc(domain)}/target`, {
    ...options, method: "PUT", body: change,
  }),
  getSlaCalendar: (domain, options = {}) => apiRequest(`/sla/${enc(domain)}/calendar`, options),
  updateSlaCalendar: (domain, change, options = {}) => apiRequest(`/sla/${enc(domain)}/calendar`, {
    ...options, method: "PUT", body: change,
  }),
  getAllSLA: async (year, month, options = {}) => {
    const domains = [];
    let offset = 0;
    let period;
    do {
      const page = await apiRequest(`/sla${query({ year, month, offset, limit: 50 })}`, options);
      if (!Array.isArray(page.domains)) throw new ApiError("Response SLA tidak valid.", { code: "INVALID_RESPONSE" });
      domains.push(...page.domains);
      period = page.period;
      if (page.next_offset == null) return { ...page, period, domains };
      if (!Number.isSafeInteger(page.next_offset) || page.next_offset <= offset || page.domains.length === 0) throw new ApiError("Pagination SLA tidak valid.", { code: "INVALID_RESPONSE" });
      offset = page.next_offset;
    } while (offset <= 10000);
    throw new ApiError("Terlalu banyak domain untuk satu tampilan SLA.", { code: "ANALYTICS_LIMIT" });
  },
  exportSlaPdf: (year, month, domain, options = {}) => apiRequest(`/report/sla/pdf${query({ ...reportQuery(year, month, options.range), domain })}`, { ...options, responseType: "pdf", timeoutMs: 30000 }),
  exportPerformancePdf: (year, month, domain, options = {}) => apiRequest(
    `/report/performance/pdf${query({ ...reportQuery(year, month, options.range), domain })}`,
    { ...options, responseType: "pdf", timeoutMs: 35000 },
  ),
  exportIncidentsPdf: (id, options = {}) => apiRequest(`/report/incidents/${enc(id)}/pdf`, {
    ...options, responseType: "pdf", timeoutMs: 35000,
  }),
  getDnsTrend: (domain, year, month, options = {}) => apiRequest(
    `/timeseries/${enc(domain)}/dns${query({ year, month })}`, options,
  ),
  getTcpTrend: (domain, year, month, options = {}) => apiRequest(
    `/timeseries/${enc(domain)}/tcp${query({ year, month })}`, options,
  ),
  getTlsTrend: (domain, year, month, options = {}) => apiRequest(
    `/timeseries/${enc(domain)}/tls${query({ year, month })}`, options,
  ),
  getTtfbTrend: (domain, year, month, options = {}) => apiRequest(
    `/timeseries/${enc(domain)}/ttfb${query({ year, month })}`, options,
  ),
  getHistoricalLatencyBaseline: (domain, at, options = {}) => apiRequest(
    `/timeseries/${enc(domain)}/latency/baseline${query({ at })}`, options,
  ),
  getLatencyTrend: (domain, options = {}) => apiRequest(`/timeseries/${enc(domain)}/latency${query({ start: options.start, end: options.end, bucket_minutes: options.bucket_minutes, hours: options.hours })}`, options),
  getUptimeWindows: (domain, options = {}) => apiRequest(`/timeseries/${enc(domain)}/uptime${query({ start: options.start, end: options.end })}`, options),
  getAggregated: (domain, options = {}) => apiRequest(`/timeseries/${enc(domain)}/aggregated${query({ start: options.start, end: options.end, bucket_minutes: options.bucket_minutes, hours: options.hours, source: options.source })}`, options),
  securityScan: (domain, options) => submit("/jobs/security", { domains: [domain] }, options),
  securityLatest: (domain, options) => apiRequest(`/security/${enc(domain)}/latest`, options),
  securityScanAll: (options) => submit("/security/scan-all", {}, options),
  securityBatchStatus: (options) => apiRequest("/security/batch-status", options),
  securityBulkScan: (domains, options) => submit("/security/bulk-scan", { domains }, options),
  securityClearBatch: (options = {}) => apiRequest("/security/clear-batch", { ...options, method: "POST", body: {} }),
  listBackups: (options) => apiRequest("/backup", options),
  backupStatus: (options) => apiRequest("/backup/status", options),
  createBackup: (options = {}) => submit("/backup", {}, options),
  restoreBackup: (filename, options = {}) => apiRequest(`/backup/restore/${enc(filename)}`, { ...options, method: "POST", body: {} }),
  deleteBackup: (filename, options = {}) => apiRequest(`/backup/${enc(filename)}`, { ...options, method: "DELETE" }),
  uploadNetwatchBackup: (file, { trusted = false, ...options } = {}) => apiRequest("/backup/netwatch", { ...options, method: "POST", rawBody: file, headers: { "X-Backup-Filename": enc(file.name), "X-Backup-Trusted": String(trusted) }, timeoutMs: 120000, expectedStatus: 202 }),
  currentNetwatchRestore: (options) => apiRequest("/backup/netwatch", options),
  getNetwatchRestore: (id, options) => apiRequest(`/backup/netwatch/${enc(id)}`, options),
  activateNetwatchRestore: (id, options = {}) => apiRequest(`/backup/netwatch/${enc(id)}/activate`, { ...options, method: "POST", body: { confirmed: true }, expectedStatus: 202 }),
  discardNetwatchRestore: (id, options = {}) => apiRequest(`/backup/netwatch/${enc(id)}/discard`, { ...options, method: "POST", body: {} }),
  uploadBackup: (body, options = {}) => apiRequest("/backup/upload", { ...options, method: "POST", body, timeoutMs: 30000 }),
  exportPdf: (domain, options = {}) => apiRequest(`/report/pdf${query({ domain, limit: options.limit ?? 100 })}`, { ...options, responseType: "pdf", timeoutMs: 30000 }),
  exportSslCriticalPdf: (options = {}) => apiRequest("/report/ssl-critical/pdf", { ...options, responseType: "pdf", timeoutMs: 30000 }),
};
