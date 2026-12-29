import { wsApi } from "./webshield_api.js";
import { jakartaMonth } from "./period.js";
import test, { afterEach } from 'node:test';
import assert from 'node:assert/strict';
import { api, ApiError, setApiToken } from './api.js';
const originalFetch = globalThis.fetch;
const originalWindow = globalThis.window;
afterEach(() => { globalThis.fetch = originalFetch; setApiToken(null); if (originalWindow === undefined) delete globalThis.window; else globalThis.window = originalWindow; });
const json = (body, status = 200, headers = {}) => new Response(JSON.stringify(body), { status, headers: { 'content-type': 'application/json', ...headers } });

test('canonical config envelope, PATCH revision and write-only secret operations', async () => {
  const calls = [];
  const envelope = { revision: 7, settings: { scheduler_interval: 60 }, secret_status: { telegram_bot_token_configured: true } };
  globalThis.fetch = async (url, options) => { calls.push({ url, options }); return json(envelope); };
  assert.deepEqual(await api.getConfig(), envelope);
  await api.saveConfig({ revision: 7, settings: { scheduler_interval: 300 }, secrets: { telegram_bot_token: { op: 'set', value: 'synthetic-token' } } });
  assert.equal(calls[1].url, '/api/config');
  assert.equal(calls[1].options.method, 'PATCH');
  assert.equal(calls[1].options.headers['If-Match'], '"7"');
  assert.deepEqual(JSON.parse(calls[1].options.body), { settings: { scheduler_interval: 300 }, secrets: { telegram_bot_token: { op: 'set', value: 'synthetic-token' } } });
  await assert.rejects(api.saveConfig({ settings: {} }), error => error.code === 'CONFIG_REVISION_REQUIRED');
  assert.equal(calls.length, 2);
});

test('typed 403 and config conflict retain request IDs without logging out', async () => {
  let unauthorized = 0;
  globalThis.window = { dispatchEvent() { unauthorized++; } };
  setApiToken('fixture-token');
  globalThis.fetch = async () => json({ code: 'CONFIG_REVISION_CONFLICT', detail: 'Configuration changed' }, 409, { 'x-request-id': 'request-7' });
  await assert.rejects(api.getConfig(), error => error instanceof ApiError && error.status === 409 && error.code === 'CONFIG_REVISION_CONFLICT' && error.request_id === 'request-7');
  globalThis.fetch = async () => json({ code: 'FORBIDDEN', detail: 'Permission denied' }, 403);
  await assert.rejects(api.getOutbox(), error => error.status === 403);
  assert.equal(unauthorized, 0);
});

test('only current authenticated token 401 emits unauthorized; bad login and stale token do not', async () => {
  let unauthorized = 0;
  globalThis.window = { dispatchEvent(event) { assert.equal(event.type, 'netwatch:unauthorized'); unauthorized++; } };
  setApiToken('current-token');
  globalThis.fetch = async (_url, options) => { assert.equal(options.headers.Authorization, undefined); return json({ code: 'INVALID_CREDENTIALS', detail: 'Invalid login' }, 401); };
  await assert.rejects(api.login('user', 'bad-password'));
  assert.equal(unauthorized, 0);
  globalThis.fetch = async () => json({ code: 'INVALID_TOKEN' }, 401);
  await assert.rejects(api.me());
  assert.equal(unauthorized, 1);
  let respond;
  globalThis.fetch = () => new Promise(resolve => { respond = resolve; });
  const oldRequest = api.me();
  setApiToken('replacement-token');
  respond(json({ code: 'INVALID_TOKEN' }, 401));
  await assert.rejects(oldRequest);
  assert.equal(unauthorized, 1);
});

test('quick diagnostics submit a dedicated job for a single registered domain', async () => {
  const calls = [];
  globalThis.fetch = async (url, options) => {
    calls.push({ url, options });
    return json({ job_id: 'diagnostic-1', kind: 'diagnostics', status: 'pending' }, 202);
  };
  const job = await api.quickDiagnostics('example.com', { idempotencyKey: 'diag-fixture' });
  assert.equal(job.kind, 'diagnostics');
  assert.equal(calls[0].url, '/api/monitor/diagnostics/example.com');
  assert.equal(calls[0].options.method, 'POST');
  assert.equal(calls[0].options.headers['Idempotency-Key'], 'diag-fixture');
  assert.deepEqual(JSON.parse(calls[0].options.body), {});
  assert.equal(job.result, undefined);
});

test('configuration revision history distinguishes global and domain cursors', async () => {
  const calls = [];
  globalThis.fetch = async (url) => {
    calls.push(url);
    return json({ revisions: [], next_before_id: null });
  };
  await api.configRevisions();
  await api.configRevisions({ domain: "example.com", beforeId: 12 });
  assert.deepEqual(calls, ["/api/config/revisions", "/api/config/revisions?domain=example.com&before_id=12"]);
});

test('bulk domain preview and apply preserve the patch and reviewed versions', async () => {
  const calls = [];
  globalThis.fetch = async (url, options) => {
    calls.push({ url, method: options.method, body: JSON.parse(options.body) });
    return json({ results: [] });
  };
  const changes = { ssl_warn_days_override: 5, tags: "" };
  await api.previewDomainBulk(["example.com"], changes);
  await api.applyDomainBulk([{ domain: "example.com", version: "reviewed" }], changes);
  assert.deepEqual(calls, [
    { url: "/api/monitor/domains/bulk/preview", method: "POST", body: { domains: ["example.com"], changes } },
    { url: "/api/monitor/domains/bulk/apply", method: "POST", body: { targets: [{ domain: "example.com", version: "reviewed" }], changes } },
  ]);
});

test("copy preview sends only the source and selected targets", async () => {
  let call;
  globalThis.fetch = async (url, options) => {
    call = [url, options.method, JSON.parse(options.body)];
    return json({ source: "source.example", changes: { check_timeout_override: 5 }, results: [] });
  };
  const preview = await api.previewDomainCopy("source.example", ["target.example"]);
  assert.deepEqual(call, ["/api/monitor/domains/bulk/copy-preview", "POST", {
    source: "source.example", domains: ["target.example"],
  }]);
  assert.deepEqual(preview.changes, { check_timeout_override: 5 });
});

test('manual checks submit canonical durable jobs and never pretend 202 is a result', async () => {
  let captured;
  globalThis.fetch = async (url, options) => { captured = { url, options }; return json({ job_id: 'job-1', status: 'pending', status_url: '/api/jobs/job-1' }, 202); };
  const accepted = await api.checkOne('EXAMPLE.com', { idempotencyKey: 'one-operation', timeout_seconds: 10 });
  assert.equal(accepted.status, 'pending');
  assert.equal(accepted.result, undefined);
  assert.equal(captured.url, '/api/jobs/monitoring');
  assert.equal(captured.options.headers['Idempotency-Key'], 'one-operation');
  assert.deepEqual(JSON.parse(captured.options.body), { domains: ['EXAMPLE.com'], timeout_seconds: 10 });
  globalThis.fetch = async () => json({ domain: 'example.com', http: { online: true } });
  await assert.rejects(api.checkOne('example.com'), error => error.code === 'INVALID_JOB_RESPONSE');
});

test('job polling progresses to committed completion, preserves pending and rejects terminal failure', async () => {
  let statuses = ['pending', 'running', 'completed'];
  globalThis.fetch = async () => json({ job_id: 'job-1', status: statuses.shift() });
  const seen = [];
  assert.equal((await api.waitForJob('job-1', { pollIntervalMs: 10, timeoutMs: 1000, onUpdate: job => seen.push(job.status) })).status, 'completed');
  assert.deepEqual(seen, ['pending', 'running', 'completed']);
  globalThis.fetch = async () => json({ job_id: 'job-1', status: 'running' });
  await assert.rejects(api.waitForJob('job-1', { timeoutMs: 1 }), error => error.code === 'JOB_PENDING' && error.pending && error.job.status === 'running');
  globalThis.fetch = async () => json({ job_id: 'job-1', status: 'failed', error_code: 'RETRY_EXHAUSTED' });
  await assert.rejects(api.waitForJob('job-1'), error => error.code === 'JOB_FAILED' && error.job.error_code === 'RETRY_EXHAUSTED');
});

test('request timeout and caller abort release pending fetch/poll without a false result', async () => {
  globalThis.fetch = (_url, { signal }) => new Promise((_resolve, reject) => { signal.addEventListener('abort', () => reject(new DOMException('aborted', 'AbortError')), { once: true }); });
  await assert.rejects(api.getJob('job-1', { timeoutMs: 5 }), error => error.code === 'REQUEST_TIMEOUT');
  const controller = new AbortController();
  const pending = api.getHistory('example.com', 10, { signal: controller.signal });
  controller.abort();
  await assert.rejects(pending, error => error.name === 'AbortError');
  let calls = 0;
  globalThis.fetch = async () => { calls++; return json({ job_id: 'job-1', status: 'pending' }); };
  const pollingController = new AbortController();
  const polling = api.waitForJob('job-1', { signal: pollingController.signal, pollIntervalMs: 1000 });
  await new Promise(resolve => setTimeout(resolve, 2));
  pollingController.abort();
  await assert.rejects(polling, error => error.name === 'AbortError');
  assert.equal(calls, 1);
});

test('same-origin read contracts preserve null data and encode filters', async () => {
  const calls = [];
  globalThis.fetch = async (url) => { calls.push(url); if (url.startsWith('/api/alerts/state')) return json({ states: [] }); return json({ results: [{ domain: 'example.com', checked_at: null, http: null }], total: 1 }); };
  const result = await api.getResults();
  assert.equal(result.results[0].http, null);
  await api.health();
  await api.getHistory('example.com', 20, { offset: 40, with_total: true });
  await api.getIncidents('example.com', { resolved: false, limit: 10 });
  await api.getAlertState('example.com');
  assert.deepEqual(calls, ['/api/monitor/results/summary', '/api/health/ready', '/api/history?domain=example.com&limit=20&offset=40&with_total=true', '/api/incidents?domain=example.com&limit=10&offset=0&resolved=false', '/api/alerts/state?domain=example.com']);
});

test('configured Telegram tests cannot carry credentials', async () => {
  let calls = 0;
  globalThis.fetch = async () => { calls++; return json({ job_id: 'alert-job', status: 'pending' }, 202); };
  await assert.rejects(api.testTelegram({ telegram_bot_token: 'never-send' }), error => error.code === 'VALIDATION_FAILED');
  assert.equal(calls, 0);
  assert.equal((await api.testTelegram({})).status, 'pending');
  assert.equal(calls, 1);
});


test('phase7 reads encode period and PDF failures retain canonical errors', async () => {
  const calls = [];
  globalThis.fetch = async (url) => { calls.push(url); return json(url.startsWith('/api/sla?') ? {period:"2026-11",domains:[],total:0,next_offset:null} : {uptime_pct:null, coverage_pct:null}); };
  assert.equal((await api.getSLA('example.com',2026,11)).uptime_pct,null);
  await api.getAllSLA(2026,11);
  await api.getAggregated('example.com',{start:'2026-11-01T00:00:00Z',source:'raw'});
  assert.deepEqual(calls,['/api/sla/example.com?year=2026&month=11','/api/sla?year=2026&month=11&offset=0&limit=50','/api/timeseries/example.com/aggregated?start=2026-11-01T00%3A00%3A00Z&source=raw']);
  globalThis.fetch = async () => new Response('%PDF-1.4\nfixture',{headers:{'Content-Type':'application/pdf'}});
  assert.equal((await api.exportPdf('example.com')).type,'application/pdf');
  globalThis.fetch = async () => new Response(new Uint8Array(2*1024*1024+1),{headers:{'Content-Type':'application/pdf'}});
  await assert.rejects(api.exportPdf(),error=>error.code==='REPORT_TOO_LARGE');
  globalThis.fetch = async () => json({code:'REPORT_TOO_LARGE',detail:'Too many rows'},413);
  await assert.rejects(api.exportPdf(),error=>error.status===413&&error.code==='REPORT_TOO_LARGE');
});


test('report month follows Jakarta at UTC month and leap-year boundaries', () => {
  assert.equal(jakartaMonth(new Date('2026-10-31T16:59:59Z')),'2026-10');
  assert.equal(jakartaMonth(new Date('2026-10-31T17:00:00Z')),'2026-11');
  assert.equal(jakartaMonth(new Date('2024-02-29T17:00:00Z')),'2024-03');
});


test('phase8 scanner acceptance persists a job instead of returning fabricated scan evidence', async () => {
  const calls = [];
  globalThis.fetch = async (url, options) => { calls.push({url,options}); return json({job_id:'scan-1',status:'pending'},202); };
  assert.equal((await api.securityScan('example.com')).job_id,'scan-1');
  assert.equal(calls[0].url,'/api/jobs/security');
  assert.equal(calls[0].options.method,'POST');
  assert.deepEqual(JSON.parse(calls[0].options.body),{domains:['example.com']});
  await api.securityBulkScan(['example.com','two.invalid']);
  assert.deepEqual(JSON.parse(calls[1].options.body),{domains:['example.com','two.invalid']});
  globalThis.fetch = async () => json({code:'POLICY_DENIED',detail:'Target denied'},403);
  await assert.rejects(api.securityScan('internal.invalid'), e => e.status===403 && e.code==='POLICY_DENIED');
  globalThis.fetch = async () => json({job_id:'fake',status:'completed'},200);
  await assert.rejects(api.securityScan('example.com'), e => e.code==='INVALID_JOB_RESPONSE');
});

test('WebShield shares current session auth, PATCHes audited triage and encodes bounded filters', async () => {
  setApiToken('webshield-session');
  const calls=[];
  globalThis.fetch=async (url,options)=>{calls.push({url,options});return json({status:'acknowledged'});};
  await wsApi.updateResultAction('id/1','acknowledge','Reviewed evidence');
  assert.equal(calls[0].url,'/api/v1/webshield/results/id%2F1/action');
  assert.equal(calls[0].options.method,'PATCH');
  assert.equal(calls[0].options.headers.Authorization,'Bearer webshield-session');
  assert.deepEqual(JSON.parse(calls[0].options.body),{action:'acknowledge',reason:'Reviewed evidence'});
  await wsApi.getResults({risk_level:'high',agent_id:'agent/1',threat_type:'path match'});
  assert.equal(calls[1].url,'/api/v1/webshield/results?limit=100&risk_level=high&agent_id=agent%2F1&threat_type=path+match');
  globalThis.fetch=async()=>json({code:'ACTION_NOT_AVAILABLE',detail:'No filesystem command'},409);
  await assert.rejects(wsApi.updateResultAction('id','quarantine','reason'),e=>e.status===409&&e.code==='ACTION_NOT_AVAILABLE');
});

test('WebShield credential lifecycle and PDF use canonical bounded/error-aware requests', async () => {
  const calls=[];
  globalThis.fetch=async(url,options)=>{calls.push({url,options});return json({agent_id:'agent-1',api_key:'one-time-key'},201);};
  assert.equal((await wsApi.registerAgent({name:'test'})).agent_id,'agent-1');
  await wsApi.rotateAgent('agent/1');
  await wsApi.deleteAgent('agent/1');
  assert.equal(calls[1].url,'/api/v1/webshield/agents/agent%2F1/rotate');
  assert.equal(calls[2].options.method,'DELETE');
  globalThis.fetch=async()=>new Response('%PDF-1.4\nfixture',{headers:{'Content-Type':'application/pdf'}});
  assert.equal((await wsApi.generateReport()).type,'application/pdf');
  globalThis.fetch=async()=>json({code:'INVALID_RULE',detail:'Compiler validation failed'},422);
  await assert.rejects(wsApi.createRule({name:'invalid',content:'broken'}),e=>e.status===422&&e.message==='Compiler validation failed');
});


test('alert state envelope keeps legacy fields and adapts the active reader', async () => {
  const state = { domain: 'example.com', last_status: null, alerted_offline: false, status: null, consecutive_failures: 0 };
  globalThis.fetch = async () => json({ states: [state] });
  assert.deepEqual(await api.getAlertState(), [state]);
  globalThis.fetch = async () => json([state]);
  assert.deepEqual(await api.getAlertState(), [state]);
  globalThis.fetch = async () => json({ states: null });
  await assert.rejects(api.getAlertState(), error => error.code === 'INVALID_RESPONSE');
});


test('NetWatch restore uploads one raw dump without a user manifest and separates activation', async () => {
  const file = new Blob(['PGDMP-fixture']); Object.defineProperty(file, 'name', { value: 'netwatch-backup-20261215-065330.dump' });
  let seen;
  setApiToken('fixture-token');
  globalThis.fetch = async (url, options) => { seen = {url, options}; return json({job_id:'restore-1',phase:'queued'}, 202); };
  await api.uploadNetwatchBackup(file, { trusted:true });
  assert.equal(seen.url, '/api/backup/netwatch'); assert.equal(seen.options.body, file);
  assert.equal(seen.options.headers['Content-Type'], 'application/octet-stream');
  assert.equal(seen.options.headers['X-Backup-Trusted'], 'true'); assert.equal(seen.options.headers.Authorization, 'Bearer fixture-token');
  assert.equal(seen.options.headers['X-Backup-Filename'], file.name);
  await api.activateNetwatchRestore('restore-1');
  assert.equal(seen.url, '/api/backup/netwatch/restore-1/activate'); assert.deepEqual(JSON.parse(seen.options.body), {confirmed:true});
});


test('HTTP internal origins submit all manual jobs without randomUUID', async () => {
  const descriptor = Object.getOwnPropertyDescriptor(globalThis, 'crypto');
  const source = globalThis.crypto;
  const calls = [];
  Object.defineProperty(globalThis, 'crypto', { configurable: true, value: { getRandomValues: source.getRandomValues.bind(source) } });
  try {
    globalThis.fetch = async (url, options) => { calls.push({ url, key: options.headers['Idempotency-Key'] }); return json({ job_id: 'http-job', status: 'pending' }, 202); };
    await api.checkOne('example.com');
    await api.triggerNow();
    await api.securityScan('example.com');
    await api.securityBulkScan(['example.com']);
    assert.deepEqual(calls.map(call => call.url), ['/api/jobs/monitoring', '/api/monitor/trigger', '/api/jobs/security', '/api/security/bulk-scan']);
    for (const { key } of calls) assert.match(key, /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/);
    assert.equal(new Set(calls.map(call => call.key)).size, 4);
    await api.checkOne('example.com', { idempotencyKey: 'retry-operation' });
    assert.equal(calls.at(-1).key, 'retry-operation');
  } finally {
    if (descriptor) Object.defineProperty(globalThis, 'crypto', descriptor);
    else delete globalThis.crypto;
  }
});

test('monitoring summary requests changes only when a cursor is available', async () => {
  const paths = [];
  globalThis.fetch = async (url) => { paths.push(url); return json({ results: [] }); };
  await api.getResults({ since: null });
  await api.getResults({ since: 'fixture-epoch:42' });
  assert.deepEqual(paths, ['/api/monitor/results/summary', '/api/monitor/results/summary?since=fixture-epoch%3A42']);
});

test('metadata sends its own validator and reuses the last response on a matching 304', async () => {
  setApiToken('metadata-fixture-session');
  const bodies = {
    '/api/config': { revision: 1, settings: { scheduler_interval: 60 } },
    '/api/config/intervals': { current_seconds: 60 },
    '/api/monitor/domains': [{ domain: 'cache.example', tags: '' }],
    '/api/monitor/domains/cache.example': { domain: 'cache.example', tags: '' },
  };
  const calls = [];
  globalThis.fetch = async (url, options) => {
    calls.push({ url, options });
    const etag = `W/"${url}-${JSON.stringify(bodies[url]).length}"`;
    if (options.headers['If-None-Match'] === etag) return new Response(null, { status: 304, headers: { etag } });
    return json(bodies[url], 200, { etag });
  };
  for (const read of [api.getConfig, api.getIntervals, api.getDomains, () => api.getDomainDetail('cache.example')]) {
    const first = await read();
    assert.deepEqual(await read(), first);
    assert.equal(calls.at(-2).options.headers['If-None-Match'], undefined);
    assert.ok(calls.at(-1).options.headers['If-None-Match']);
    assert.equal(calls.at(-1).options.cache, 'no-store');
  }
  const domains = await api.getDomains();
  domains[0].tags = 'local edit';
  assert.equal((await api.getDomains())[0].tags, '');
  bodies['/api/monitor/domains'][0].tags = 'remote change';
  assert.equal((await api.getDomains())[0].tags, 'remote change');
});

test('a metadata read started before an edit cannot overwrite the updated configuration', async () => {
  setApiToken('editor-fixture-session');
  const first = { revision: 7, settings: { scheduler_interval: 60 } };
  const saved = { revision: 8, settings: { scheduler_interval: 300 } };
  let finishPreviousRead;
  let reads = 0;
  globalThis.fetch = async (_url, options) => {
    if (options.method === 'PATCH') return json(saved);
    if (++reads === 1) return json(first, 200, { etag: 'W/"before"' });
    if (reads === 2) {
      assert.equal(options.headers['If-None-Match'], 'W/"before"');
      return new Promise(resolve => { finishPreviousRead = resolve; });
    }
    return json(saved, 200, { etag: 'W/"after"' });
  };
  await api.getConfig();
  const stale = api.getConfig();
  await api.saveConfig(saved, 7);
  finishPreviousRead(new Response(null, { status: 304, headers: { etag: 'W/"before"' } }));
  await assert.rejects(stale, { name: 'AbortError' });
  assert.deepEqual(await api.getConfig(), saved);
});

test('changing sessions discards validators and rejects an in-flight response from the previous session', async () => {
  setApiToken('old-fixture-session');
  let finishOld;
  const requests = [];
  globalThis.fetch = async (_url, { headers }) => {
    requests.push(headers);
    if (requests.length === 2) {
      return new Promise(resolve => { finishOld = resolve; });
    }
    return json({ revision: 1, settings: {} }, 200, { etag: 'W/"only-this-session"' });
  };
  await api.getConfig();
  const oldRead = api.getConfig();
  assert.equal(requests[1]['If-None-Match'], 'W/"only-this-session"');
  setApiToken(null);
  setApiToken('new-fixture-session');
  finishOld(new Response(null, { status: 304, headers: { etag: 'W/"only-this-session"' } }));
  await assert.rejects(oldRead, { name: 'AbortError' });
  await api.getConfig();
  assert.equal(requests[2]['If-None-Match'], undefined);
  setApiToken('new-fixture-session');
  await api.getConfig();
  assert.equal(requests[3]['If-None-Match'], undefined);
});

test('restore activation clears stored metadata and accepts a lower configuration revision', async () => {
  setApiToken('restore-fixture-session');
  let restoring = false;
  globalThis.fetch = async (url, { headers }) => {
    if (url.endsWith('/activate')) {
      restoring = true;
      return json({ status: 'activating' }, 202);
    }
    assert.equal(headers['If-None-Match'], undefined);
    return restoring
      ? json({ revision: 1, instance_epoch: 'restored', settings: { timeout: 10 } }, 200, { etag: 'W/"restored"' })
      : json({ revision: 9, instance_epoch: 'previous', settings: { timeout: 8 } }, 200, { etag: 'W/"previous"' });
  };
  assert.equal((await api.getConfig()).revision, 9);
  await api.activateNetwatchRestore('fixture');
  assert.equal((await api.getConfig()).revision, 1);
});

test('an older conditional read cannot undo a newer response from a restored instance', async () => {
  setApiToken('concurrent-restore-fixture-session');
  let finishOld;
  let requests = 0;
  globalThis.fetch = async () => {
    if (++requests === 1) return json({ revision: 9, instance_epoch: 'old', settings: {} }, 200, { etag: 'W/"old"' });
    if (requests === 2) return new Promise(resolve => { finishOld = resolve; });
    return json({ revision: 1, instance_epoch: 'restored', settings: {} }, 200, { etag: 'W/"restored"' });
  };
  await api.getConfig();
  const older = api.getConfig();
  assert.equal((await api.getConfig()).instance_epoch, 'restored');
  finishOld(new Response(null, { status: 304, headers: { etag: 'W/"old"' } }));
  await assert.rejects(older, { name: 'AbortError' });
});

test('monitoring SSE sends its session and resume cursor only in headers', async () => {
  let unauthorized = 0;
  globalThis.window = { dispatchEvent() { unauthorized++; } };
  setApiToken('stream-token');
  let resolve;
  globalThis.fetch = (path, { headers }) => {
    assert.equal(path, '/api/monitor/results/events');
    assert.equal(headers.Authorization, 'Bearer stream-token');
    assert.equal(headers.Accept, 'text/event-stream');
    assert.equal(headers['Last-Event-ID'], 'cursor');
    return new Promise((done) => { resolve = done; });
  };
  const pending = api.openResultEvents({ since: 'cursor' });
  setApiToken('new-token');
  resolve(new Response(null, { status: 401 }));
  assert.equal((await pending).status, 401);
  assert.equal(unauthorized, 0);
  globalThis.fetch = async () => new Response(null, { status: 401 });
  await api.openResultEvents({});
  assert.equal(unauthorized, 1);
});

test('incident acknowledgement uses the current session and preserves concurrency conflicts', async () => {
  const incidentId = '5e26c07b-2b3e-4224-b2a5-c5f7825261bb';
  setApiToken('operator-session');
  globalThis.fetch = async (url, options) => {
    assert.equal(url, `/api/incidents/${incidentId}/acknowledge`);
    assert.equal(options.method, 'POST');
    assert.equal(options.headers.Authorization, 'Bearer operator-session');
    return json({ code: 'INCIDENT_ALREADY_ACKNOWLEDGED' }, 409);
  };
  await assert.rejects(api.acknowledgeIncident(incidentId),
    error => error.status === 409 && error.code === 'INCIDENT_ALREADY_ACKNOWLEDGED');
});

test('incident timeline passes the chronological cursor and page limit', async () => {
  const id = '5e26c07b-2b3e-4224-b2a5-c5f7825261bb';
  const after = '{"at":"2026-11-27T00:03:00Z","rank":1,"position":0}';
  globalThis.fetch = async (url, options) => {
    const request = new URL(url, 'http://fixture.test');
    assert.equal(request.pathname, `/api/incidents/${id}/timeline`);
    assert.equal(request.searchParams.get('after'), after);
    assert.equal(request.searchParams.get('limit'), '2');
    assert.ok(!options.method || options.method === 'GET');
    return json({ events: [], next_cursor: null });
  };
  assert.deepEqual(await api.getIncidentTimeline(id, { after, limit: 2 }), { events: [], next_cursor: null });
});

test('investigation notes send only text and use the server attribution', async () => {
  const id = '5e26c07b-2b3e-4224-b2a5-c5f7825261bb';
  const body = 'Temuan\nPemeriksaan berikutnya';
  const result = { note_id: 1, body, author: 'operator', created_at: '2026-11-27T00:03:00Z' };
  globalThis.fetch = async (url, options) => {
    assert.equal(url, `/api/incidents/${id}/notes`);
    assert.equal(options.method, 'POST');
    assert.deepEqual(JSON.parse(options.body), { body });
    return json(result, 201);
  };
  assert.deepEqual(await api.addIncidentNote(id, body), result);
});

test('incident RCA includes an explicit assessment and revision', async () => {
  const id = '5e26c07b-2b3e-4224-b2a5-c5f7825261bb';
  const draft = { revision: 1, rca: { status: 'verified', body: 'Penyebab diverifikasi' } };
  globalThis.fetch = async (url, options) => {
    assert.equal(url, `/api/incidents/${id}/rca`);
    assert.equal(options.method, 'PUT');
    assert.deepEqual(JSON.parse(options.body), draft);
    return json({ code: 'INCIDENT_RCA_CONFLICT' }, 409);
  };
  await assert.rejects(api.updateIncidentRca(id, draft),
    error => error.status === 409 && error.code === 'INCIDENT_RCA_CONFLICT');
});

test('incident history encodes combined filters and preserves the page offset', async () => {
  const filters = {
    offset: 25, limit: 25, status: 'acknowledged', severity: 'high', failureKind: 'dns',
    from: '2026-11-27T08:00:00+07:00', to: '2026-11-28T00:00:00+07:00',
  };
  globalThis.fetch = async url => {
    const request = new URL(url, 'http://fixture.test');
    assert.equal(request.pathname, '/api/incidents');
    assert.deepEqual(Object.fromEntries(request.searchParams), {
      domain: 'timeline.example', offset: '25', limit: '25', status: 'acknowledged',
      severity: 'high', failure_kind: 'dns', from: filters.from, to: filters.to,
    });
    return json({ total: 27, incidents: [] });
  };
  assert.equal((await api.getIncidents('timeline.example', filters)).total, 27);
});

test('incident correlations have a dedicated authenticated read endpoint', async () => {
  const id = '5e26c07b-2b3e-4224-b2a5-c5f7825261bb';
  setApiToken('operator-session');
  globalThis.fetch = async (url, options) => {
    assert.equal(url, `/api/incidents/${id}/correlations`);
    assert.equal(options.method ?? 'GET', 'GET');
    assert.equal(options.headers.Authorization, 'Bearer operator-session');
    return json({ candidates: [], window_minutes: 15, truncated: false });
  };
  assert.deepEqual(await api.getIncidentCorrelations(id), { candidates: [], window_minutes: 15, truncated: false });
});

test('notification incident links resolve to one incident ID', async () => {
  const { incidentIdFromPath } = await import('./incident-navigation.js');
  const id = '5e26c07b-2b3e-4224-b2a5-c5f7825261bb';
  assert.equal(incidentIdFromPath(`/incidents/${id}`), id);
  assert.equal(incidentIdFromPath('/incidents'), null);
  assert.equal(incidentIdFromPath(`/incidents/${id}/other`), null);
});

test('notification center sends filter values and changes only the current account read flag', async () => {
  globalThis.fetch = async (url, options) => {
    const request = new URL(url, 'http://fixture.test');
    if (options.method === 'PUT') {
      assert.equal(request.pathname, '/api/notifications/7/read');
      assert.deepEqual(JSON.parse(options.body), { read: false });
      return json({ id: 7, read_at: null });
    }
    assert.equal(request.pathname, '/api/notifications');
    assert.equal(request.searchParams.get('read'), 'false');
    assert.equal(request.searchParams.get('incident_status'), 'open');
    assert.equal(request.searchParams.get('from'), '2026-11-27T08:00:00+07:00');
    return json({ total: 0, items: [] });
  };
  await api.getNotifications({ read: false, incidentStatus: 'open', from: '2026-11-27T08:00:00+07:00' });
  assert.deepEqual(await api.setNotificationRead(7, false), { id: 7, read_at: null });
});

test('delivery history scopes browsing by channel and loads attempts for a delivery', async () => {
  const calls = [];
  globalThis.fetch = async url => {
    calls.push(new URL(url, 'http://fixture.test'));
    return json({ total: 0, items: [] });
  };
  await api.getDeliveryHistory({ channel: 'telegram', limit: 25 });
  await api.getDeliveryAttempts(41, { offset: 25 });
  assert.equal(calls[0].pathname, '/api/alerts/delivery-history');
  assert.equal(calls[0].searchParams.get('channel'), 'telegram');
  assert.equal(calls[1].pathname, '/api/alerts/delivery-history/41/attempts');
  assert.equal(calls[1].searchParams.get('offset'), '25');
});

test('maintenance schedules send recurrence, mute, and SLA options together', async () => {
  const schedule = {
    scope: 'environment', target: 'production', starts_at: '2026-11-27T08:00:00+07:00',
    ends_at: '2026-11-27T09:00:00+07:00', recurrence: 'weekly', occurrences: 4,
    reason: 'Pembaruan', mute: true, exclude_sla: false,
  };
  globalThis.fetch = async (url, options) => {
    assert.equal(url, '/api/maintenance');
    assert.equal(options.method, 'POST');
    assert.deepEqual(JSON.parse(options.body), schedule);
    return json({ id: 'fixture', domains: 2, occurrences: 4 }, 201);
  };
  assert.equal((await api.scheduleMaintenance(schedule)).occurrences, 4);
});

test('corrective action sends separate action and outcome to the incident endpoint', async () => {
  const id = '5e26c07b-2b3e-4224-b2a5-c5f7825261bb';
  const input = { action: 'Perbaikan konfigurasi', outcome: 'Layanan pulih' };
  const result = { action_id: 4, ...input, author: 'operator' };
  globalThis.fetch = async (url, options) => {
    assert.equal(url, `/api/incidents/${id}/corrective-actions`);
    assert.equal(options.method, 'POST');
    assert.deepEqual(JSON.parse(options.body), input);
    return json(result, 201);
  };
  assert.deepEqual(await api.addIncidentCorrectiveAction(id, input), result);
});

test('incident recurrence loads prior episodes for the selected incident', async () => {
  const id = '5e26c07b-2b3e-4224-b2a5-c5f7825261bb';
  const result = { window_hours: 168, failure_kind: 'dns', previous_incidents: [], truncated: false };
  globalThis.fetch = async (url, options) => {
    assert.equal(url, `/api/incidents/${id}/recurrence`);
    assert.equal(options.method, 'GET');
    return json(result);
  };
  assert.deepEqual(await api.getIncidentRecurrence(id), result);
});

test('incident change markers send type, version, notes and event time', async () => {
  const id = '5e26c07b-2b3e-4224-b2a5-c5f7825261bb';
  const marker = { change_kind: 'rollback', version: 'v1.2.2', note: 'Pulihkan versi', occurred_at: '2026-11-26T07:00:00+07:00' };
  const result = { marker_id: 1, author: 'operator' };
  globalThis.fetch = async (url, options) => {
    assert.equal(url, `/api/incidents/${id}/change-markers`);
    assert.equal(options.method, 'POST');
    assert.deepEqual(JSON.parse(options.body), marker);
    return json(result, 201);
  };
  assert.deepEqual(await api.addIncidentChangeMarker(id, marker), result);
});

test('DNS trend sends the selected domain and report month', async () => {
  const result = { domain: 'dns.example', failure_count: 1, duration_count: 2, days: [] };
  globalThis.fetch = async (url, options) => {
    assert.equal(url, '/api/timeseries/dns.example/dns?year=2026&month=11');
    assert.equal(options.method, 'GET');
    return json(result);
  };
  assert.deepEqual(await api.getDnsTrend('dns.example', 2026, 11), result);
});

test('TCP trend loads a domain and month through the TCP endpoint', async () => {
  const result = { domain: 'tcp.example', failure_count: 2, duration_count: 3, days: [] };
  globalThis.fetch = async (url, options) => {
    assert.equal(url, '/api/timeseries/tcp.example/tcp?year=2026&month=11');
    assert.equal(options.method, 'GET');
    return json(result);
  };
  assert.deepEqual(await api.getTcpTrend('tcp.example', 2026, 11), result);
});

test('TLS trend loads HTTPS handshake data for a domain and month', async () => {
  const result = { domain: 'tls.example', failure_count: 2, duration_count: 3, days: [] };
  globalThis.fetch = async (url, options) => {
    assert.equal(url, '/api/timeseries/tls.example/tls?year=2026&month=11');
    assert.equal(options.method, 'GET');
    return json(result);
  };
  assert.deepEqual(await api.getTlsTrend('tls.example', 2026, 11), result);
});

test('TTFB trend loads measurements for the selected domain and month', async () => {
  const result = { domain: 'ttfb.example', duration_count: 2, days: [] };
  globalThis.fetch = async (url, options) => {
    assert.equal(url, '/api/timeseries/ttfb.example/ttfb?year=2026&month=11');
    assert.equal(options.method, 'GET');
    return json(result);
  };
  assert.deepEqual(await api.getTtfbTrend('ttfb.example', 2026, 11), result);
});

test('setting an SLA target sends the last reviewed revision with the percentage', async () => {
  const domain = 'sla.example';
  const change = { target_pct: 99.95, expected_revision: null };
  const result = { domain, current: { revision: 'fixture', target_pct: 99.95, effective_from: '2026-12-01T00:00:00Z' } };
  globalThis.fetch = async (url, options) => {
    assert.equal(url, '/api/sla/sla.example/target');
    assert.equal(options.method, 'PUT');
    assert.deepEqual(JSON.parse(options.body), change);
    return json(result);
  };
  assert.deepEqual(await api.updateSlaTarget(domain, change), result);
});

test('SLA comparison sends explicit baseline and report months', async () => {
  const result = { domain: 'sla.example', delta: { coverage_pp: -25 } };
  globalThis.fetch = async (url, options) => {
    assert.equal(url, '/api/sla/sla.example/compare?baseline=2026-10&period=2026-11');
    assert.equal(options.method, 'GET');
    return json(result);
  };
  assert.deepEqual(await api.compareSla('sla.example', '2026-10', '2026-11'), result);
});

test('incident exports take an incident ID and return a PDF', async () => {
  const id = '5e26c07b-2b3e-4224-b2a5-c5f7825261bb';
  globalThis.fetch = async (url, options) => {
    assert.equal(url, `/api/report/incidents/${id}/pdf`);
    assert.equal(options.method, 'GET');
    return new Response('%PDF-1.4\nfixture', { headers: { 'Content-Type': 'application/pdf' } });
  };
  assert.equal((await api.exportIncidentsPdf(id)).type, 'application/pdf');
});

test('historical latency baseline encodes the WIB reference timestamp', async () => {
  globalThis.fetch = async (url, options) => {
    assert.equal(url, '/api/timeseries/latency.example/latency/baseline?at=2026-12-21T10%3A30%3A00%2B07%3A00');
    assert.equal(options.method, 'GET');
    return json({ status: 'insufficient', sample_count: 4, median_ms: null });
  };
  assert.equal((await api.getHistoricalLatencyBaseline('latency.example', '2026-12-21T10:30:00+07:00')).sample_count, 4);
});

test('SLA performance comparison opts in to equal elapsed periods', async () => {
  globalThis.fetch = async (url, options) => {
    assert.equal(url, '/api/sla/sla.example/compare?baseline=2026-10&period=2026-11&equal_duration=true');
    assert.equal(options.method, 'GET');
    return json({ equal_duration: true, changes: { p95_latency_ms: { absolute: 100, relative_pct: 100 } } });
  };
  const report = await api.compareSla('sla.example', '2026-10', '2026-11', { equalDuration: true });
  assert.equal(report.changes.p95_latency_ms.relative_pct, 100);
});

test('deployment comparison is scoped to the incident marker and selected hours', async () => {
  const id = '5e26c07b-2b3e-4224-b2a5-c5f7825261bb';
  globalThis.fetch = async (url, options) => {
    assert.equal(url, `/api/incidents/${id}/deployments/42/compare?hours=6`);
    assert.equal(options.method, 'GET');
    return json({ interpretation: 'descriptive_only' });
  };
  assert.equal((await api.compareIncidentDeployment(id, '42', 6)).interpretation, 'descriptive_only');
});

test('SLA calendar preserves date-specific closures and the reviewed revision', async () => {
  const calls = [];
  const calendar = {
    timezone: 'Asia/Jakarta', weekdays: [1, 2, 3, 4, 5],
    hours: { open_minute: 540, close_minute: 1020 },
    exceptions: { '2026-12-25': null },
  };
  const current = { revision: 'fixture-revision', calendar };
  globalThis.fetch = async (url, options) => {
    calls.push({ url, options });
    return json({ current });
  };
  assert.deepEqual(await api.getSlaCalendar('calendar.example'), { current });
  await api.updateSlaCalendar('calendar.example', { calendar, expected_revision: current.revision });
  assert.deepEqual(calls.map(call => call.url), Array(2).fill('/api/sla/calendar.example/calendar'));
  assert.equal(calls[1].options.method, 'PUT');
  assert.deepEqual(JSON.parse(calls[1].options.body), { calendar, expected_revision: current.revision });
});

test('application performance PDF requests a single domain and reporting month', async () => {
  globalThis.fetch = async (url, options) => {
    assert.equal(url, '/api/report/performance/pdf?year=2026&month=11&domain=performance.example');
    assert.equal(options.method ?? 'GET', 'GET');
    return new Response('%PDF-fixture', { headers: { 'content-type': 'application/pdf' } });
  };
  const pdf = await api.exportPerformancePdf(2026, 11, 'performance.example');
  assert.equal(await pdf.text(), '%PDF-fixture');
});

test('custom SLA and performance requests share calendar dates and pin the displayed cutoff for export', async () => {
  const calls = [];
  const cutoff = '2026-11-01T04:15:34.123Z';
  const range = { startDate: '2026-10-31', endDate: '2026-11-01' };
  globalThis.fetch = async url => {
    calls.push(new URL(url, 'https://fixture.invalid'));
    if (url.includes('/report/')) return new Response('%PDF-fixture', { headers: { 'content-type': 'application/pdf' } });
    return new Response(JSON.stringify({ period_end: cutoff }), { headers: { 'content-type': 'application/json' } });
  };
  const report = await api.getSLA('performance.example', 2026, 11, { range });
  await api.exportSlaPdf(2026, 11, 'performance.example', { range: { ...range, asOf: report.period_end } });
  await api.exportPerformancePdf(2026, 11, 'performance.example', { range });
  assert.deepEqual(calls.map(url => url.pathname), [
    '/api/sla/performance.example', '/api/report/sla/pdf', '/api/report/performance/pdf',
  ]);
  for (const { searchParams } of calls) {
    assert.equal(searchParams.get('start_date'), range.startDate);
    assert.equal(searchParams.get('end_date'), range.endDate);
    assert.equal(searchParams.get('year'), null);
    assert.equal(searchParams.get('month'), null);
  }
  assert.equal(calls[1].searchParams.get('as_of'), cutoff);
});

test('SLA heatmap is opt-in and follows the domain detail reporting range', async () => {
  const calls = [];
  globalThis.fetch = async url => {
    calls.push(new URL(url, 'https://fixture.invalid'));
    return new Response(JSON.stringify({}), { headers: { 'content-type': 'application/json' } });
  };
  await api.getSLA('heatmap.example', 2026, 11);
  await api.getSLA('heatmap.example', 2026, 11, {
    heatmap: true, range: { startDate: '2026-10-31', endDate: '2026-11-01' },
  });
  assert.equal(calls[0].searchParams.get('heatmap'), null);
  assert.equal(calls[1].searchParams.get('heatmap'), 'true');
  assert.equal(calls[1].searchParams.get('start_date'), '2026-10-31');
  assert.equal(calls[1].searchParams.get('end_date'), '2026-11-01');
  assert.equal(calls[1].searchParams.get('month'), null);
});

test('domain comparison requests one shared custom range for all selected domains', async () => {
  globalThis.fetch = async url => {
    const endpoint = new URL(url, 'https://fixture.invalid');
    assert.equal(endpoint.pathname, '/api/analytics/domains/compare');
    assert.equal(endpoint.searchParams.get('domains'), 'alpha.example,beta.example');
    assert.equal(endpoint.searchParams.get('start_date'), '2026-11-01');
    assert.equal(endpoint.searchParams.get('end_date'), '2026-11-01');
    assert.equal(endpoint.searchParams.has('year'), false);
    return new Response(JSON.stringify({ domains: [] }), { headers: { 'content-type': 'application/json' } });
  };
  await api.compareDomains(['alpha.example', 'beta.example'], 2026, 11, {
    range: { startDate: '2026-11-01', endDate: '2026-11-01' },
  });
});

test('incident search encodes literal query and keeps the session and cancellation signal', async () => {
  setApiToken("fixture");
  globalThis.fetch = async (path, options) => {
    const url = new URL(path, 'https://app.example');
    assert.equal(url.pathname, '/api/incidents');
    assert.equal(url.searchParams.get("q"), 'api&db %');
    assert.equal(url.searchParams.get("limit"), "8");
    assert.equal(new Headers(options.headers).get("authorization"), "Bearer fixture");
    assert.ok(options.signal);
    return json({ incidents: [], total: 0 });
  };
  await api.getIncidents(null, { q: 'api&db %', limit: 8, signal: new AbortController().signal });
});

test("unread badge uses the account total across pages without center filters", async () => {
  let total = 123;
  globalThis.fetch = async url => {
    const request = new URL(url, "http://fixture.test");
    assert.equal(request.pathname, "/api/notifications");
    assert.deepEqual(Object.fromEntries(request.searchParams), { read: "false", limit: "1" });
    return json({ total, items: [{ id: 42 }] });
  };
  assert.equal(await api.getUnreadCount(), 123);
  total = 0;
  assert.equal(await api.getUnreadCount(), 0);
});

test("missing and malformed unread counts are not reported as zero", async () => {
  for (const total of [undefined, null, -1, 1.2, "3"]) {
    globalThis.fetch = async () => json({ total, items: [] });
    await assert.rejects(api.getUnreadCount(), error => error.code === "INVALID_RESPONSE");
  }
});

test("favorite updates send only the desired flag to the selected domain", async () => {
  for (const favorite of [true, false]) {
    globalThis.fetch = async (url, options) => {
      assert.equal(url, "/api/monitor/domains/app.example/favorite");
      assert.equal(options.method, "PUT");
      assert.deepEqual(JSON.parse(options.body), { favorite });
      return json({ domain: "app.example", favorite });
    };
    assert.equal((await api.setDomainFavorite("app.example", favorite)).favorite, favorite);
  }
});

test("dashboard preference loads and saves as the authenticated user without an account parameter", async () => {
  const filter = { status: "down", tag: "ops", domain_id: null };
  let stored = null;
  globalThis.fetch = async (url, options) => {
    assert.equal(url, "/api/monitor/dashboard-filter");
    if (options.method === "PUT") stored = JSON.parse(options.body);
    return json(stored);
  };
  assert.equal(await api.getDashboardFilter(), null);
  assert.deepEqual(await api.saveDashboardFilter(filter), filter);
  assert.deepEqual(await api.getDashboardFilter(), filter);
});
