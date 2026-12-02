#!/usr/bin/env python3
"""Verify all targets recover after the runner returns them to fast mode during finaldrain."""
from pathlib import Path
import argparse,datetime,json,subprocess,time
p=argparse.ArgumentParser();p.add_argument('--state',required=True,type=Path);args=p.parse_args();s=json.loads(args.state.read_text());out=Path(__file__).resolve().parent
while True:
 try:x=json.loads((out/'pilot-progress.json').read_text())
 except (OSError,ValueError):time.sleep(1);continue
 if x.get('run')!=s['run']:raise SystemExit('run changed')
 if x.get('phase')=='drain':break
 if x.get('status') not in ['RUNNING','WAITING_RUNTIME_IMAGE']:raise SystemExit('pilot ended beforedrain')
 time.sleep(1)
started=datetime.datetime.now(datetime.timezone.utc).isoformat();time.sleep(100)
query="SELECT json_build_object('latest_total',(SELECT count(*) FROM monitor_latest_results),'trusted_tls_and_http_online',(SELECT count(*) FROM monitor_latest_results WHERE result_json->'ssl'->>'verified'='true' AND result_json->'http'->>'online'='true'),'max_latest_age_seconds',(SELECT max(extract(epoch FROM clock_timestamp()-checked_at)) FROM monitor_latest_results),'active_nonterminal_rows',(SELECT count(*) FROM jobs j WHERE status IN ('pending','running') OR (job_role='parent' AND EXISTS(SELECT 1 FROM jobs c WHERE c.parent_job_id=j.job_id AND c.status IN ('pending','running')))))"
p=subprocess.run(['docker','exec',s['db'],'psql','-X','-v','ON_ERROR_STOP=1','-U','appmon','-d','appmon','-At','-c',query],capture_output=True,text=True)
if p.returncode:
 p=subprocess.run(['docker','exec',s['db'],'psql','-X','-v','ON_ERROR_STOP=1','-U','appmon','-d','appmon','-At','-c',query],capture_output=True,text=True,check=True)
value=json.loads(p.stdout);result={'status':'PASS_FINAL_FAST_RECOVERY' if value['latest_total']==50 and value['trusted_tls_and_http_online']==50 and value['max_latest_age_seconds']<=65 and value['active_nonterminal_rows']<=8 else 'REVIEW_FINAL_FAST_RECOVERY','run':s['run'],'drain_seen_at':started,'captured_at':datetime.datetime.now(datetime.timezone.utc).isoformat(),'seconds_after_drain_seen':100,'values':value,'scope':'All50targetsmodefastduringfinaldrain, after6hmixedwithallslow/faultscenarios; samplerisreadonlyanddoesnotchangegeneration/schedules.'};(out/'pilot-drain-recovery-results.json').write_text(json.dumps(result,indent=2)+'\n');print(json.dumps(result,indent=2))
