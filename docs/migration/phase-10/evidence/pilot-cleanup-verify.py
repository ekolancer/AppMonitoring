#!/usr/bin/env python3
"""Fail-closed, read-only cleanup check after an owned pilot exits."""
import argparse,datetime,json,os,subprocess,time
from pathlib import Path
p=argparse.ArgumentParser();p.add_argument('--pid',required=True,type=int);p.add_argument('--run',required=True);a=p.parse_args();out=Path(__file__).resolve().parent;end=time.monotonic()+8*3600
while time.monotonic()<end:
 try:os.kill(a.pid,0)
 except ProcessLookupError:break
 time.sleep(15)
else:raise SystemExit('bounded wait expired; no cleanup assertion')
time.sleep(30)
progress=json.loads((out/'pilot-progress.json').read_text())
if progress.get('run')!=a.run:raise SystemExit('run changed; no cleanup assertion')
results={};errors=[]
for key,args in [('containers',['docker','ps','-a','--format','{{.Names}}']),('networks',['docker','network','ls','--format','{{.Name}}']),('volumes',['docker','volume','ls','--format','{{.Name}}'])]:
 try:
  q=subprocess.run(args,capture_output=True,text=True,timeout=30);results[key]=q.stdout.splitlines()
  if q.returncode:errors.append({'probe':key,'returncode':q.returncode})
 except subprocess.TimeoutExpired:errors.append({'probe':key,'timeout':True});results[key]=[]
ledger=json.loads((out/'pilot-owned-volumes.json').read_text());expected=[v['volume'] for v in ledger.get('owned_volumes',[])] if ledger.get('run')==a.run else [];remaining={k:[v for v in values if v.startswith(a.run+'-') or v in expected] for k,values in results.items()};private_state=Path('/private/tmp/'+a.run+'-state.json').exists();d={'run':a.run,'status':'PASS_OWNED_CLEANUP' if not errors and not any(remaining.values()) and not private_state and len(expected)>0 else 'REVIEW_OWNED_CLEANUP','at':datetime.datetime.now(datetime.timezone.utc).isoformat(),'probe_errors':errors,'remaining_owned':remaining,'credential_state_present':private_state,'probe_mode':'readonly;daemonerrorsneverinterpretedasabsence','production_accessed':False};(out/'pilot-cleanup-independent-results.json').write_text(json.dumps(d,indent=2)+'\n');print(d['status'],flush=True)
