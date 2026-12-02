#!/usr/bin/env python3
"""Analyze all-slow degradation, fault epochs and resource trends without equating gauges to sockets."""
import datetime,json,math,statistics
from pathlib import Path
out=Path(__file__).resolve().parent;rows=[json.loads(v) for v in (out/'pilot-timeseries.jsonl').read_text().splitlines() if v.strip()];events=[json.loads(v) for v in (out/'pilot-events.jsonl').read_text().splitlines() if v.strip()]
def dt(v):return datetime.datetime.fromisoformat(v)
def percentile(v,p):return sorted(v)[max(0,math.ceil(len(v)*p)-1)] if v else None
def stats(v):return {'count':len(v),'min':min(v,default=None),'max':max(v,default=None),'p95':percentile(v,.95),'mean':statistics.mean(v) if v else None}
mixed=[r for r in rows if r['phase']=='mixed'];start=next(e for e in events if e.get('phase')=='mixed' and e['event']=='phase_start');ends=[e for e in events if e.get('phase')=='mixed' and e['event']=='phase_end'];end=ends[-1] if ends else None
faults=[];open_events={}
pairs={'backend_sigkill_start':'backend_sigkill_end','db_stop_start':'db_stop_end'}
for e in events:
 if e['event'] in pairs:open_events[e['event']]=e
 for a,b in pairs.items():
  if e['event']==b and a in open_events:faults.append({'kind':a,'start':open_events[a]['at'],'end':e['at']})
gaps=[]
for a,b in zip(mixed,mixed[1:]):
 wall=(dt(b['at'])-dt(a['at'])).total_seconds();mono=b['monotonic']-a['monotonic']
 if abs(wall-mono)>5 or max(wall,mono)>120:gaps.append({'kind':'observed_host_clock_or_suspend_gap','start':a['at'],'end':b['at'],'utc_seconds':wall,'active_monotonic_seconds':mono})
# Host gaps invalidate continuity and are never accepted fault windows.
primary=json.loads((out/'pilot-results.json').read_text())
api=[json.loads(v) for v in (out/'pilot-api.jsonl').read_text().splitlines() if v.strip()];non200=[]
for r in api:
 if r['status']==200:continue
 kinds=[f['kind'] for f in faults if dt(f['start'])-datetime.timedelta(seconds=10)<=dt(r['at'])<=dt(f['end'])+datetime.timedelta(seconds=120)]
 host=[g['kind'] for g in gaps if dt(g['start'])-datetime.timedelta(seconds=10)<=dt(r['at'])<=dt(g['end'])+datetime.timedelta(seconds=120)]
 non200.append({**r,'classified_faults':kinds,'correlated_host_gaps':host})
(out/'pilot-api-fault-review.json').write_text(json.dumps({'scope':'Allnon200including0transporterrors retained. Only actual SIGKILL/DBstop windows classify acceptable faults (10spre/120srecovery). Hostgaps are correlated separately and NEVER excuse errors.','fault_windows':faults,'non200':non200,'unclassified_non200':sum(not r['classified_faults'] for r in non200)},indent=2)+'\n')
allslow_start=next((e['at'] for e in events if e['event']=='fixture_mode' and e.get('value')=='all_slow'),None);allslow_end=next((e['at'] for e in events if allslow_start and e['event']=='fixture_mode' and e.get('value')=='mixed' and dt(e['at'])>dt(allslow_start)),None)
slow=[r for r in mixed if allslow_start and allslow_end and dt(allslow_start)<=dt(r['at'])<=dt(allslow_end)]
recover=next((r for r in mixed if allslow_end and dt(r['at'])>dt(allslow_end) and 'db' in r and r['db']['queue_age_seconds']<=30 and r['db']['running']<=8),None)
epochs=[];current=[];previous_uptime=None
for r in rows:
 uptime=r.get('prometheus',{}).get('app_mon_uptime_seconds')
 if uptime is not None and previous_uptime is not None and uptime<previous_uptime:
  if current:epochs.append(current)
  current=[]
 if uptime is not None:previous_uptime=uptime
 current.append(r)
if current:epochs.append(current)
summaries=[]
for i,epoch in enumerate(epochs):
 active=epoch[-1]['monotonic']-epoch[0]['monotonic'];rss=[r['backend_rss_kib']*1024 for r in epoch if 'backend_rss_kib' in r];tasks=[];queues=[]
 for r in epoch:
  queues.append(r.get('db',{}).get('queue_age_seconds',0))
  for c in r.get('containers',[]):
   if c.get('Name','').endswith('-backend'):
    try:tasks.append(int(c['PIDs']))
    except (ValueError,KeyError):pass
 cut=max(1,len(rss)//4);first=statistics.mean(rss[:cut]) if rss else None;last=statistics.mean(rss[-cut:]) if rss else None
 summaries.append({'epoch':i+1,'start':epoch[0]['at'],'end':epoch[-1]['at'],'active_monotonic_seconds':active,'samples':len(epoch),'rss_bytes':stats(rss),'first_quarter_rss_mean_bytes':first,'last_quarter_rss_mean_bytes':last,'rss_delta_bytes':last-first if first is not None else None,'tasks':stats(tasks),'queue_age_seconds':stats(queues),'interpretation':'Useful>=30min epochtrend; restartsseparate. Reportdelta/nopresumeduniversalflatthreshold.' if active>=1800 else 'Shortepoch; notleakplateauproof'})
result={'status':('ANALYZED_COMPLETED_FAILED_PROFILE' if primary.get('status')!='PASS_LOCAL_PILOT' else 'ANALYZED_COMPLETED_PASS_PROFILE') if end else 'IN_PROGRESS_PROFILE_REVIEW','primary_pilot_status':primary.get('status'),'analysis_completed':bool(end),'acceptance_pass':primary.get('status')=='PASS_LOCAL_PILOT','run':json.loads((out/'pilot-progress.json').read_text()).get('run'),'mixed_start':start['at'],'mixed_end':end['at'] if end else None,'mixed_active_monotonic_seconds':end.get('elapsed_monotonic_seconds') if end else mixed[-1]['monotonic']-mixed[0]['monotonic'],'mixed_utc_wall_seconds':(dt(end['at'])-dt(start['at'])).total_seconds() if end else (dt(mixed[-1]['at'])-dt(start['at'])).total_seconds(),'clock_gaps':gaps,'allslow':{'start':allslow_start,'end':allslow_end,'samples':len(slow),'queue_age_seconds':stats([r['db']['queue_age_seconds'] for r in slow if 'db'in r]),'coalesced_before':slow[0].get('db',{}).get('coalesced_slots') if slow else None,'coalesced_after':slow[-1].get('db',{}).get('coalesced_slots') if slow else None,'recovered_to_bounded_mixed_backlog_at':recover['at'] if recover else None,'recovery_seconds':(dt(recover['at'])-dt(allslow_end)).total_seconds() if recover else None,'scope':'All50streameddeadline profile expecteddegraded. Returnto35fast10slow5timeoutmixed, notallfast; all50fastverifiedseparatelyduringfinaldrain.'},'process_epochs':summaries,'app_pool_peak':max(r.get('prometheus',{}).get('app_mon_db_connections',0) for r in rows),'network_permit_gauge_peak':max(r.get('prometheus',{}).get('app_mon_active_network_probes',0) for r in rows),'fixture_accepted_handler_peak':max(r.get('fixture',{}).get('tcp_max',0) for r in rows),'sampled_commit_orphan_peak':max(r.get('db',{}).get('committed_without_ledger',0) for r in rows),'sampled_duplicate_history_peak':max(r.get('db',{}).get('duplicate_history_jobids',0) for r in rows),'non200_count':len(non200),'unclassified_non200':sum(not r['classified_faults'] for r in non200),'limits_note':'Permitgauge≠physicalFD; fixtureaccepted-handlercountmayinclude server-sidehalfclosed handlers afterclientfdclosed andisnotclientcap. SeeLinux16FDsaturationisolatedtest and60sphysicalwitness. pgactivityincludesobserver+Timescalebeyondapp10pool. Imageupgrade events are reported separately; a process restart is not evidence of an image change.'}
result['image_upgrade_event_count']=sum(e['event']=='controlled_upgrade_start' for e in events)
result['runtime_image']=primary.get('runtime_image')
result['continuous_profile_zero_gaps']=primary.get('checks',{}).get('continuous_profile_zero_gaps')
result['strict_fault_classification_matches_primary_audit']=result['unclassified_non200']==sum(not r['classified_faults'] for r in json.loads((out/'pilot-workload-audit.json').read_text())['mixed_api_errors'])
(out/'pilot-longrun-review.json').write_text(json.dumps(result,indent=2)+'\n');print(json.dumps({k:v for k,v in result.items() if k!='process_epochs'},indent=2))
