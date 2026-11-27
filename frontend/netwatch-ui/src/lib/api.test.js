import test, { afterEach } from 'node:test';
import assert from 'node:assert/strict';
import { api, ApiError, NotMigratedError, setApiToken } from './api.js';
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
  globalThis.fetch = async (url) => { calls.push(url); return json({ results: [{ domain: 'example.com', checked_at: null, http: null }], total: 1 }); };
  const result = await api.getResults();
  assert.equal(result.results[0].http, null);
  await api.health();
  await api.getHistory('example.com', 20, { offset: 40, with_total: true });
  await api.getIncidents('example.com', { resolved: false, limit: 10 });
  await api.getAlertState('example.com');
  assert.deepEqual(calls, ['/api/monitor/results/summary', '/api/health/ready', '/api/history?domain=example.com&limit=20&offset=40&with_total=true', '/api/incidents?domain=example.com&limit=10&offset=0&resolved=false', '/api/alerts/state?domain=example.com']);
});

test('unmigrated features reject locally and configured Telegram tests cannot carry credentials', async () => {
  let calls = 0;
  globalThis.fetch = async () => { calls++; return json({ job_id: 'alert-job', status: 'pending' }, 202); };
  for (const method of ['getSLA', 'getLatencyTrend', 'securityScan', 'listBackups', 'exportPdf']) await assert.rejects(api[method]('example.com'), error => error instanceof NotMigratedError && error.code === 'NOT_MIGRATED');
  await assert.rejects(api.testTelegram({ telegram_bot_token: 'never-send' }), error => error.code === 'VALIDATION_FAILED');
  assert.equal(calls, 0);
  assert.equal((await api.testTelegram({})).status, 'pending');
  assert.equal(calls, 1);
});
