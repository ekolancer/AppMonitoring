#!/usr/bin/env python3
"""Recover report calculations from preserved interval exports; never accesses a DB."""
from pathlib import Path
import datetime,json,math,re
out=Path(__file__).resolve().parent
def dt(v):
 v=re.sub(r'\.(\d+)(?=Z|[+-]\d{2}:\d{2}$)',lambda m:'.'+m[1].ljust(6,'0')[:6],v)
 return datetime.datetime.fromisoformat(v.replace('Z','+00:00'))
for digits in range(1,7):assert dt('2026-11-30T00:00:00.'+'1'*digits+'+00:00').microsecond==int(('1'*digits).ljust(6,'0'))
primary=json.loads((out/'pilot-results.json').read_text());run=primary['run'];begin=dt(primary['mixed']['started_at']);finish=dt(primary['mixed']['finished_at']);provenance={'method':'Offline recalculation from preserved readonly DB exports. Original tail workers failed Python3.9 ISO parsing of variable fractional digits; parser now normalizes to six digits. No DB/test/runtime rerun.','primary_pilot_status':primary['status'],'run':run,'reviewed_at':datetime.datetime.now(datetime.timezone.utc).isoformat()}
def sweep(points):
 points.sort(key=lambda v:(v[0],v[1]));total=sub=peak=subpeak=0
 for _,d,is_sub in points:total+=d;sub+=d if is_sub else 0;peak=max(peak,total);subpeak=max(subpeak,sub)
 return peak,subpeak
rows=json.loads((out/'pilot-logical-intervals.json').read_text());points=[]
for r in rows:
 if r['started_at'] and r['finished_at'] and r['recovery_count']==0:points.extend([(dt(r['started_at']),1,r['source_kind']=='manual'),(dt(r['finished_at']),-1,r['source_kind']=='manual')])
peak,manual=sweep(points);d={**provenance,'status':'PASS_UNRECOVERED_INTERVAL_BOUND' if peak<=8 and manual<=2 else 'REVIEW_INTERVAL_BOUND','rows':len(rows),'recovered_rows_excluded':sum(r['recovery_count']>0 for r in rows),'peak_logical_overlap_unrecovered_rows':peak,'peak_manual_overlap_unrecovered_rows':manual,'logical_cap':8,'manual_cap':2,'limitation':'Partial witness: recovered intervals span first claim through final finish and include inactive leasewait, so omitted. Separate semaphore/direct tests prove admission caps.'};(out/'pilot-logical-bounds-review.json').write_text(json.dumps(d,indent=2)+'\n')
rows=json.loads((out/'pilot-queue-intervals.json').read_text());points=[]
for r in rows:
 if not r['terminal_at']:continue
 a=max(begin,dt(r['submitted_at']));b=min(finish,dt(r['terminal_at']))
 if a<b:points.extend([(a,1,r['source_kind']=='manual' and r['job_role']!='child'),(b,-1,r['source_kind']=='manual' and r['job_role']!='child')])
peak,manual=sweep(points);d={**provenance,'status':'PASS_PERSISTED_QUEUE_BOUND' if peak<=100 and manual<=20 else 'REVIEW_PERSISTED_QUEUE_BOUND','rows':len(rows),'peak_nonterminal_ordinary_rows':peak,'peak_manual_top_level':manual,'global_cap':100,'manual_cap':20,'limitation':'Accepted-to-terminal DB interval witness, including parent lifetime until allchildren terminal. Not live per-tick saturation proof.'};(out/'pilot-queue-bounds-review.json').write_text(json.dumps(d,indent=2)+'\n')
rows=json.loads((out/'pilot-dispatch-intervals.json').read_text());groups={}
for r in rows:
 if r['started_at'] and r['job_role']!='parent':groups.setdefault(r['job_type']+':'+r['source_kind'],[]).append((dt(r['started_at'])-dt(r['scheduled_for'] if r['source_kind']=='scheduled' else r['submitted_at'])).total_seconds())
d={**provenance,'status':'CAPTURED_PER_CLASS_DISPATCH_WAIT','classes':{},'limitation':'Scheduler/dispatchwait, not network semaphore wait; recovered rows may retain first claim and are not per-attempt observations.'}
for k,v in groups.items():
 v.sort();d['classes'][k]={'count':len(v),'p95_seconds':v[math.ceil(.95*len(v))-1],'max_seconds':v[-1],'above120':sum(x>120 for x in v)}
(out/'pilot-dispatch-wait-review.json').write_text(json.dumps(d,indent=2)+'\n');print('Recovered three interval reports offline; primary acceptance remains',primary['status'])
