import { fileURLToPath } from 'node:url';

export const now = new Date('2027-01-15T04:00:00Z');
export const domain = 'perpustakaan.layanan.example.org';
const checked = new Date(+now - 120000).toISOString();
const domains = [domain, 'status.example.org'].map((name, i) => ({
  domain: name, domain_id: String(i + 1), in_use: true, is_active: true,
  tags: [i ? 'Internal' : 'Publik'], service_type: 'HTTP', favorite: false,
}));
const results = domains.map(({domain}, i) => ({
  domain, checked_at: checked, online: !i, resolved_ip: '192.0.2.10',
  http: { online: !i, status_code: i ? 502 : 200, latency_ms: i ? 340.32 : 259.548 },
  ssl: { valid: true, days_remaining: i ? 10 : 72, issuer: 'Example CA' },
}));
const history = [259,320,215,306,440,270,391,205,530,290,370,300,340].map((ms,i) => ({
  ...results[0], checked_at: new Date(Date.parse(checked) - i * 86400000).toISOString(),
  http: { ...results[0].http, latency_ms: ms },
}));
const sla = domains.map(({domain}, i) => ({
  domain, coverage_pct: 100, uptime_pct: i ? 98.7 : 100, availability_time_pct: i ? 98.7 : 100,
  p50_latency_ms: 201.453, p95_latency_ms: 445.345, p99_latency_ms: 521.765,
  incidents: [], incident_count: 0, total_checks: 320,
}));
const user = { username: 'operator', role: 'admin', is_active: true, mfa_enabled: false };
const responses = {
  '/health/ready': { ready: true }, '/health': { status: 'ok', version: '1.0.0' },
  '/auth/login': { ...user, access_token: 'visual-only', expires_in: 3600 },
  '/auth/me': user, '/auth/users': [user], '/auth/sessions': { active: [], history: [] },
  '/config': { revision: 1, instance_epoch: 1, settings: { scheduler_interval: 3600 }, secrets: {} },
  '/config/intervals': [], '/monitor/domains': domains, '/monitor/domains/archive/list': { domains: [] },
  '/monitor/status': { interval: 3600, running: true },
  '/monitor/dashboard-filter': { status: 'all', tag: null, domain_id: null },
  '/monitor/results/summary': { results },
  ['/monitor/results/' + domain]: results[0],
  ['/monitor/domains/' + domain]: domains[0],
  '/history': { results: history, total: history.length },
  '/history/stats': { total: history.length, avg_latency: 324.457, uptime_pct: 100 },
  '/history/global-trend': { days: [{date:'2027-01-14', samples:100, online:98}] },
  '/maintenance': { windows: [] },
  '/alerts/delivery-history': { items: [], total: 0 },
  '/history/latency-trend': { points: history.slice(0,2).reverse().map(row => ({ts:row.checked_at,latency_ms:row.http.latency_ms})), resolution:'raw', bucket_minutes: 60 },
  ...Object.fromEntries(['dns','tls','tcp','ttfb'].map(stage => ['/timeseries/'+domain+'/'+stage, { days: [], evidence_count: 0, observations: 0 }])),
  '/history/daily-summary': { days: [] },
  ['/monitor/results/'+domain+'/timeline']: { events: [] },
  ['/timeseries/'+domain+'/latency']: { points: [] },
  '/v1/webshield/agents': [], '/v1/webshield/results': [], '/v1/webshield/rules': [],
  '/incidents': { incidents: [], total: 0 }, '/notifications': { items: [], total: 0 },
  '/alerts/state': [], '/alerts/outbox': { items: [], counts: {failed:0}, total: 0, held_import:0 },
  '/sla': { domains: sla }, ['/sla/' + domain]: sla[0],
  ['/timeseries/' + domain + '/aggregated']: { buckets: [] },
  ['/security/'+domain+'/latest']: { scanned_at:checked, overall_score:92, overall_grade:'A', issues:[] },
  '/backup/netwatch': { job:null },
  '/backup': { backups: [] },
  '/backup/status': { deployment_enabled: true, mode: 'manual', timezone: 'Asia/Jakarta', keep_days: 14 },
  '/v1/webshield/dashboard/stats': { agents: { total: 0, online: 0 }, scans: { total: 0 }, risk_map: [] },
};

export async function installFixtures(page) {
  const failures = new Set();
  page.on('console', msg => { if (msg.type() === 'error') failures.add(msg.text()); });
  page.on('pageerror', error => failures.add(error.message));
  await page.clock.setFixedTime(now);
  await page.route('**/*', route => {
    const url = new URL(route.request().url());
    if (url.hostname === 'fonts.googleapis.com') {
      const body = [400,500,600].map(weight =>
        `@font-face{font-family:Outfit;font-weight:${weight};src:url(https://fonts.gstatic.com/${weight}.woff2)}`
      ).join('\n');
      return route.fulfill({contentType:'text/css',body});
    }
    if (url.hostname === 'fonts.gstatic.com' && /^\/[456]00\.woff2$/.test(url.pathname)) {
      const weight = url.pathname.slice(1,4);
      return route.fulfill({path:fileURLToPath(new URL(`../node_modules/@fontsource/outfit/files/outfit-latin-${weight}-normal.woff2`,import.meta.url)),headers:{'access-control-allow-origin':'*'}});
    }
    if (url.origin !== 'http://127.0.0.1:43227') return route.abort();
    if (!url.pathname.startsWith('/api/')) return route.continue();
    const path = url.pathname.slice(4);
    if (path === '/monitor/results/events') return route.fulfill({contentType:'text/event-stream', body:': ready\n\n'});
    const method = route.request().method();
    if (!(path in responses) || method !== (path === '/auth/login' ? 'POST' : 'GET')) {
      failures.add(method + ' ' + path);
      return route.fulfill({ status: 501, json: { message: 'Fixture belum tersedia' } });
    }
    return route.fulfill({json: responses[path] ?? {}});
  });
  return failures;
}
