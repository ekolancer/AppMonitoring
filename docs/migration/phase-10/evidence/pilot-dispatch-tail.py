#!/usr/bin/env python3
"""Capture queued-to-start latency by operational class during final owned drain."""
from pathlib import Path
import argparse,datetime,json,math,subprocess,time
p=argparse.ArgumentParser();p.add_argument('--state',required=True,type=Path);args=p.parse_args();s=json.loads(args.state.read_text());out=Path(__file__).resolve().parent
while True:
 try:x=json.loads((out/'pilot-progress.json').read_text())
 except (OSError,ValueError):time.sleep(1);continue
 if x.get('run')!=s['run']:raise SystemExit('run changed')
 if x.get('phase')=='drain':break
 if x.get('status') not in ['RUNNING','WAITING_RUNTIME_IMAGE']:raise SystemExit('ended beforecapture')
 time.sleep(1)
events=[json.loads(v) for v in (out/'pilot-events.jsonl').read_text().splitlines() if v.strip()];start=next(e['at'] for e in events if e.get('phase')=='mixed' and e['event']=='phase_start');end=next(e['at'] for e in events if e.get('phase')=='mixed' and e['event']=='phase_end')
query=f"SELECT coalesce(json_agg(row_to_json(x)),'[]') FROM (SELECT job_id,job_role,job_type,source_kind,submitted_at,scheduled_for,started_at,finished_at,status,error_code FROM jobs WHERE submitted_at<'{end}'::timestamptz AND submitted_at>='{start}'::timestamptz ORDER BY submitted_at,job_id)x"
q=subprocess.run(['docker','exec',s['db'],'psql','-X','-v','ON_ERROR_STOP=1','-U','appmon','-d','appmon','-At','-c',query],capture_output=True,text=True,check=True);rows=json.loads(q.stdout);(out/'pilot-dispatch-intervals.json').write_text(json.dumps(rows,indent=2)+'\n');groups={}
for r in rows:
 if not r['started_at'] or r['job_role']=='parent':continue
 key=r['job_type']+':'+r['source_kind'];origin=r['scheduled_for'] if r['source_kind']=='scheduled' else r['submitted_at'];seconds=(datetime.datetime.fromisoformat(r['started_at'])-datetime.datetime.fromisoformat(origin)).total_seconds();groups.setdefault(key,[]).append(seconds)
bounds=[.005,.01,.05,.1,.25,.5,1,2.5,5,15,30,60,120]
result={'status':'CAPTURED_PER_CLASS_DISPATCH_WAIT','run':s['run'],'classes':{},'method':'Scheduled usesstarted_at-scheduled_for; manual/security usesstarted_at-submitted_at; nearest-rank p95 and cumulativebins. This is scheduler/dispatchwait, NOT networksemaphorewait. Separateactualnetworkclasslimittestproveslow4/reserved12 admissionblocking.'}
for key,values in groups.items():
 ordered=sorted(values);result['classes'][key]={'count':len(values),'p95_seconds':ordered[math.ceil(.95*len(values))-1],'max_seconds':max(values),'cumulative_histogram':{str(b):sum(v<=b for v in values) for b in bounds},'above120':sum(v>120 for v in values)}
(out/'pilot-dispatch-wait-review.json').write_text(json.dumps(result,indent=2)+'\n');print(json.dumps(result,indent=2))
