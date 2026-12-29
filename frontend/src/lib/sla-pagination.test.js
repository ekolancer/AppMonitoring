import test from 'node:test';
import assert from 'node:assert/strict';
import { api } from './api.js';
import { rankSlaStability } from './sla-stability.js';

const report = (domain, changes = {}) => ({
  domain, coverage_pct: 95, completeness: 'complete', incident_metrics_complete: true,
  started_incident_count: 1, incident_count: 1, downtime_secs: 10,
  p95_latency_ms: 100, latency_sample_count: 20, mttr_secs: 120, ...changes,
});

test('SLA loads all 60 domains through bounded pages', async () => {
  const calls=[];
  globalThis.fetch=async url=>{
    calls.push(url); const offset=Number(new URL(url,'http://local').searchParams.get('offset')||0);
    const domains=Array.from({length:Math.min(50,60-offset)},(_,i)=>report(`d${i+offset}.example`, { downtime_secs: 60 - i - offset }));
    return new Response(JSON.stringify({period:'2026-12',domains,total:60,offset,limit:50,next_offset:offset===0?50:null}),{headers:{'content-type':'application/json'}});
  };
  const data=await api.getAllSLA(2026,12);
  assert.equal(data.domains.length,60);
  assert.equal(new Set(data.domains.map(d=>d.domain)).size,60);
  assert.equal(calls.length,2);
  assert.equal(rankSlaStability(data.domains)[0].row.domain, 'd59.example');
});


test('stability ranks by downtime, incident starts, P95, MTTR, then domain', () => {
  const records = [
    report('higher-downtime.example', { downtime_secs: 11, started_incident_count: 0 }),
    report('more-incidents.example', { started_incident_count: 2, p95_latency_ms: 10 }),
    report('slower-p95.example', { p95_latency_ms: 102, mttr_secs: 5 }),
    report('slower-recovery.example', { mttr_secs: 180 }),
    report('tie-b.example'),
    report('tie-a.example'),
    report('no-incident.example', { started_incident_count: 0, incident_count: 0, mttr_secs: null }),
  ];
  const result = rankSlaStability(records);
  assert.deepEqual(result.map(entry => [entry.rank, entry.row.domain]), [
    [1, 'no-incident.example'], [2, 'tie-a.example'], [3, 'tie-b.example'],
    [4, 'slower-recovery.example'], [5, 'slower-p95.example'],
    [6, 'more-incidents.example'], [7, 'higher-downtime.example'],
  ]);
  assert.equal(records[0].domain, 'higher-downtime.example');
});

test('domains lacking coverage or required metrics stay visible without ranks', () => {
  const result = rankSlaStability([
    report('below-coverage.example', { coverage_pct: 94.9999, downtime_secs: 0 }),
    report('no-coverage.example', { coverage_pct: null }),
    report('partial.example', { completeness: 'partial' }),
    report('unreconciled.example', { incident_metrics_complete: false }),
    report('few-samples.example', { latency_sample_count: 19 }),
    report('no-p95.example', { p95_latency_ms: null }),
    report('open.example', { mttr_secs: null }),
    report('eligible.example'),
  ]);
  assert.equal(result[0].row.domain, 'eligible.example');
  assert.equal(result[0].rank, 1);
  assert.deepEqual(Object.fromEntries(result.slice(1).map(({ row, reason, rank }) => {
    assert.equal(rank, undefined);
    return [row.domain, reason];
  })), {
    'below-coverage.example': 'coverage', 'no-coverage.example': 'coverage',
    'partial.example': 'history', 'unreconciled.example': 'history',
    'few-samples.example': 'latency', 'no-p95.example': 'latency', 'open.example': 'duration',
  });
});

test('health score exposes each weighted contribution and withholds an incomplete score', async () => {
  const { domainHealthScore } = await import('./domain-health-score.js');
  const monthly = report('weighted.example', { availability_time_pct: 99, coverage_pct: 80, p95_latency_ms: 1000 });
  const result = domainHealthScore(monthly);
  assert.equal(result.score, 86.9);
  assert.deepEqual(result.components.map(({ weight, score, contribution }) => [weight, score, contribution]), [
    [60, 99, 59.4], [25, 80, 20], [15, 50, 7.5],
  ]);
  assert.equal(domainHealthScore({ ...monthly, availability_time_pct: 100, coverage_pct: 100, p95_latency_ms: 0 }).score, 100);
  assert.equal(domainHealthScore({ ...monthly, coverage_pct: 79.9999 }).reason, 'coverage');
  assert.equal(domainHealthScore({ ...monthly, completeness: 'partial' }).score, null);
  assert.equal(domainHealthScore({ ...monthly, latency_sample_count: 19 }).reason, 'latency');
  assert.equal(domainHealthScore({ ...monthly, availability_time_pct: null }).score, null);
});

test('active Down stays visible alongside a high historical score and during flapping', async () => {
  const { domainHealthScore, healthIndicators } = await import('./domain-health-score.js');
  const monthly = report('down.example', { availability_time_pct: 100, coverage_pct: 100 });
  const observation = {
    checked_at: '2026-12-20T00:00:00Z', observationState: 'current',
    http: { online: false, error: 'CONNECT_FAILED' },
  };
  assert.equal(domainHealthScore(monthly).score, 100);
  assert.deepEqual(healthIndicators(observation), ['down']);
  assert.deepEqual(healthIndicators({ ...observation, flapping: true }), ['down', 'unstable']);
  assert.deepEqual(healthIndicators({ ...observation, observationState: 'stale' }), ['stale']);
  assert.deepEqual(healthIndicators({ ...observation, refreshFailed: true }), ['unknown']);
  assert.deepEqual(healthIndicators({ ...observation, http: { online: false, status_code: 503 } }), ['application_error']);
  assert.deepEqual(healthIndicators(null), ['unknown']);
});
