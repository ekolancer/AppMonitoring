#!/usr/bin/env python3
"""Capture DB interval evidence during the owned pilot's final drain, before its DB is deleted."""
from pathlib import Path
import argparse,datetime,json,subprocess,time
p=argparse.ArgumentParser();p.add_argument('--state',required=True,type=Path);args=p.parse_args();s=json.loads(args.state.read_text());out=Path(__file__).resolve().parent;progress=out/'pilot-progress.json'
while True:
 try:x=json.loads(progress.read_text())
 except (OSError,ValueError):time.sleep(1);continue
 if x.get('run')!=s['run']:raise SystemExit('pilot run changed')
 if x.get('phase')=='drain':break
 if x.get('status') not in ('RUNNING','WAITING_RUNTIME_IMAGE'):raise SystemExit('pilot ended beforetailcapture')
 time.sleep(1)
events=[json.loads(v) for v in (out/'pilot-events.jsonl').read_text().splitlines() if v.strip()];start=next(e['at'] for e in events if e.get('phase')=='mixed' and e['event']=='phase_start');end=next(e['at'] for e in events if e.get('phase')=='mixed' and e['event']=='phase_end')
query=f"SELECT coalesce(json_agg(row_to_json(x)),'[]') FROM (SELECT job_id,job_role,source_kind,started_at,finished_at,status,error_code,claim_count,recovery_count FROM jobs WHERE job_type='monitoring' AND job_role<>'parent' AND started_at>='{start}'::timestamptz AND started_at<'{end}'::timestamptz ORDER BY started_at,job_id)x"
p=subprocess.run(['docker','exec',s['db'],'psql','-X','-v','ON_ERROR_STOP=1','-U','appmon','-d','appmon','-At','-c',query],capture_output=True,text=True,check=True);rows=json.loads(p.stdout);(out/'pilot-logical-intervals.json').write_text(json.dumps(rows,indent=2)+'\n')
points=[]
for row in rows:
 if row['finished_at'] and row['recovery_count']==0:
  points.extend([(datetime.datetime.fromisoformat(row['started_at']),1,row['source_kind']),(datetime.datetime.fromisoformat(row['finished_at']),-1,row['source_kind'])])
points.sort(key=lambda v:(v[0],v[1]));total=manual=0;peak_total=peak_manual=0
for _,delta,kind in points:
 total+=delta;manual+=delta if kind=='manual' else 0;peak_total=max(peak_total,total);peak_manual=max(peak_manual,manual)
result={'status':'PASS_PERSISTED_INTERVAL_BOUNDS' if peak_total<=8 and peak_manual<=2 else 'REVIEW_INTERVAL_BOUND','run':s['run'],'captured_at':datetime.datetime.now(datetime.timezone.utc).isoformat(),'window_start':start,'window_end':end,'job_rows':len(rows),'peak_logical_overlap_unrecovered_rows':peak_total,'peak_manual_overlap_unrecovered_rows':peak_manual,'logical_cap':8,'manual_cap':2,'rows_with_recovery':sum(r['recovery_count']>0 for r in rows),'limitations':['Sweep excludes recoveredjobs: started_at retainsfirstclaim while finished_at isfinalclaim; fullintervalincludesinactiveleasewait and cannotmeasureactualworkeroccupancy','Unrecoveredrowsprovidepartialoccupancywitnessonly; recoveredclaimcaps requirehardguard/directtests','Lease/commit DBintervals are not physicalsocketmeasurements; combine runtime semaphore/queueguard proof and G4/G5tests','Shared4 lowerprioritypool and reserved12 derivation is sourceinvariant, not per-class livewaithistogram']}
(out/'pilot-logical-bounds-review.json').write_text(json.dumps(result,indent=2)+'\n');print(json.dumps(result,indent=2))
