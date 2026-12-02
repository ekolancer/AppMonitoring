#!/usr/bin/env python3
"""Evaluate persisted pilot evidence with explicit budgets and histogram limitations."""
import argparse,collections,json,math,re,statistics
from pathlib import Path
p=argparse.ArgumentParser();p.add_argument('--evidence',type=Path,default=Path(__file__).resolve().parent);p.add_argument('--cpu-cores',type=float,default=4);p.add_argument('--backend-memory-mib',type=int,default=1536);args=p.parse_args();out=args.evidence
samples=[json.loads(s) for s in (out/'pilot-timeseries.jsonl').read_text().splitlines() if s.strip()]
def rank(values,p):return sorted(values)[max(0,math.ceil(len(values)*p)-1)] if values else None

def deltas(rows,name):
 previous={};total=collections.defaultdict(float)
 for sample in rows:
  current={k:v for k,v in sample.get('prometheus',{}).items() if k.startswith(name)}
  for key,value in current.items():
   if key in previous:total[key]+=value-previous[key] if value>=previous[key] else value
  previous=current
 return dict(total)

def histogram(rows,name,outcome):
 delta=deltas(rows,name);buckets=[];count=0;total=0
 for key,value in delta.items():
  if f'outcome="{outcome}"' not in key:continue
  if '_bucket{' in key:
   bound=re.search(r'le="([^"]+)"',key).group(1);buckets.append((math.inf if bound=='+Inf' else float(bound),value))
  elif '_count{' in key:count=value
  elif '_sum{' in key:total=value
 buckets.sort();p95=next((b for b,n in buckets if count and n>=.95*count),None)
 return {'count':count,'mean_seconds':total/count if count else None,'p95_upper_bucket_seconds':p95 if p95!=math.inf else None,'above5_seconds':count-next((n for b,n in buckets if b==5),0),'method':'counter deltas with reset handling; phase boundary resolution equals polling interval; p95 is upper histogram bucket, not exact quantile'}

def phase(name):
 rows=[s for s in samples if s['phase']==name];cpu=[];memory=[];connections=[];queue=[]
 for sample in rows:
  try:
   if len(sample.get('containers',[]))>=3:cpu.append(sum(float(c['CPUPerc'].strip('%')) for c in sample['containers'])/args.cpu_cores)
  except ValueError:pass
  if sample.get('backend_rss_kib'):memory.append(sample['backend_rss_kib']*1024)
  db=sample.get('db',{});connections.append(db.get('db_connections',0));queue.append(db.get('queue_age_seconds',0))
 cut=max(1,len(memory)//4);first=statistics.mean(memory[:cut]) if memory else None;last=statistics.mean(memory[-cut:]) if memory else None
 return {'samples':len(rows),'cpu_observation_count':len(cpu),'memory_observation_count':len(memory),'cpu_mean_percent_of_host_budget':statistics.mean(cpu) if cpu else None,'cpu_p95_percent_of_host_budget':rank(cpu,.95),'backend_rss_peak_bytes':max(memory,default=None),'backend_rss_first_quarter_mean_bytes':first,'backend_rss_last_quarter_mean_bytes':last,'backend_rss_delta_bytes':last-first if first is not None else None,'db_connections_max':max(connections,default=None),'oldest_queue_age_peak_seconds':max(queue,default=None),'commit_success':histogram(rows,'app_mon_monitor_commit_seconds','success'),'commit_failure':histogram(rows,'app_mon_monitor_commit_seconds','failure'),'logical_duration':histogram(rows,'app_mon_monitor_logical_seconds','all')}

normal=phase('normal');mixed=phase('mixed')
checks={'normal_cpu_coverage':normal['samples']>0 and normal['cpu_observation_count']>=.95*normal['samples'],'memory_coverage':bool(samples) and sum(bool(s.get('backend_rss_kib')) for s in samples)>=.95*len(samples),'db_coverage':bool(samples) and sum('db' in s for s in samples)>=.95*len(samples),'normal_commit_p95_upper_le250ms':normal['commit_success']['p95_upper_bucket_seconds'] is not None and normal['commit_success']['p95_upper_bucket_seconds']<=.25,'commit_observations_sufficient':normal['commit_success']['count']>=2900,'normal_commit_failures_zero':normal['commit_failure']['count']==0,'commit_absolute_le5s':normal['commit_success']['above5_seconds']==0,'backend_memory_within_budget':all(s.get('backend_rss_kib',0)*1024<=args.backend_memory_mib*1024*1024 for s in samples),'normal_cpu_mean_le70pct':normal['cpu_mean_percent_of_host_budget'] is not None and normal['cpu_mean_percent_of_host_budget']<=70}
result={'status':'PASS_SAMPLED_METRICS' if all(checks.values()) else 'PENDING_OR_FAILED_METRICS','checks':checks,'normal':normal,'mixed':mixed,'host_cpu_budget_cores':args.cpu_cores,'backend_memory_budget_mib':args.backend_memory_mib,'limitations':['RSS plateau comparison is reported, not a mathematical proof of no eventual leak','Fault windows intentionally permit commit failures and temporary backlog; refer event timestamps','Sender disabled; pending outbox age is measured without healthy-sender delivery SLO claim','Final G10 also requires completed normal+mixed durations, API/job final results and operator inputs']}
(out/'pilot-metrics-evaluation.json').write_text(json.dumps(result,indent=2)+'\n');print(json.dumps(result,indent=2))
