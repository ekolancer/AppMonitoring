#!/usr/bin/env python3
"""Capture ordinary job queue intervals at final drain without touching pilot rows."""
from pathlib import Path
import argparse,datetime,json,subprocess,time
p=argparse.ArgumentParser();p.add_argument('--state',required=True,type=Path);args=p.parse_args();s=json.loads(args.state.read_text());out=Path(__file__).resolve().parent
while True:
 try:x=json.loads((out/'pilot-progress.json').read_text())
 except (OSError,ValueError):time.sleep(1);continue
 if x.get('run')!=s['run']:raise SystemExit('run changed')
 if x.get('phase')=='drain':break
 if x.get('status') not in ['RUNNING','WAITING_RUNTIME_IMAGE']:raise SystemExit('pilot ended beforecapture')
 time.sleep(1)
events=[json.loads(v) for v in (out/'pilot-events.jsonl').read_text().splitlines() if v.strip()];start=next(e['at'] for e in events if e.get('phase')=='mixed' and e['event']=='phase_start');end=next(e['at'] for e in events if e.get('phase')=='mixed' and e['event']=='phase_end')
query=f"SELECT coalesce(json_agg(row_to_json(x)),'[]') FROM (SELECT j.job_id,j.job_role,j.job_type,j.source_kind,j.submitted_at,CASE WHEN j.job_role='parent' THEN (SELECT CASE WHEN bool_and(c.status NOT IN ('pending','running')) THEN max(c.finished_at) ELSE clock_timestamp() END FROM jobs c WHERE c.parent_job_id=j.job_id) ELSE coalesce(j.finished_at,clock_timestamp()) END terminal_at,j.status,j.error_code FROM jobs j WHERE j.submitted_at<'{end}'::timestamptz ORDER BY j.submitted_at,j.job_id)x"
p=subprocess.run(['docker','exec',s['db'],'psql','-X','-v','ON_ERROR_STOP=1','-U','appmon','-d','appmon','-At','-c',query],capture_output=True,text=True,check=True);rows=json.loads(p.stdout);(out/'pilot-queue-intervals.json').write_text(json.dumps(rows,indent=2)+'\n');points=[];begin=datetime.datetime.fromisoformat(start);finish=datetime.datetime.fromisoformat(end)
for r in rows:
 if not r['terminal_at']:continue
 a=max(begin,datetime.datetime.fromisoformat(r['submitted_at']));b=min(finish,datetime.datetime.fromisoformat(r['terminal_at']))
 if a>=b:continue
 is_manual=r['source_kind']=='manual' and r['job_role']!='child';points.extend([(a,1,is_manual),(b,-1,is_manual)])
points.sort(key=lambda r:(r[0],r[1]));total=manual=peak=manual_peak=0
for _,delta,is_manual in points:total+=delta;manual+=delta if is_manual else 0;peak=max(peak,total);manual_peak=max(manual_peak,manual)
result={'status':'PASS_PERSISTED_QUEUE_BOUND' if peak<=100 and manual_peak<=20 else 'FAIL_QUEUE_BOUND','run':s['run'],'rows':len(rows),'peak_nonterminal_ordinary_rows':peak,'global_cap':100,'peak_manual_top_level':manual_peak,'manual_cap':20,'method':'Sweep accepted submitted_at to terminal timestamps. Parent remains active until allchildren terminal; parents andchildren counted likeactualqueue_capacitySQL. Includesmonitoring/security/otherjobtypes.','limitation':'Timestamp-derived DB-state witness; not a live per-tick observer and not a saturation100 claim.'};(out/'pilot-queue-bounds-review.json').write_text(json.dumps(result,indent=2)+'\n');print(json.dumps(result,indent=2))
