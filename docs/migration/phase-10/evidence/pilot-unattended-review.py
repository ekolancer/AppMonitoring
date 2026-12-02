#!/usr/bin/env python3
"""Run bounded postprocessing after this owned pilot exits; leave G10 to human review."""
from pathlib import Path
import argparse,datetime,hashlib,json,os,re,subprocess,time
P=argparse.ArgumentParser();P.add_argument('--pid',type=int,required=True);P.add_argument('--run',required=True);A=P.parse_args()
if not re.fullmatch(r'appmon-phase10-pilot-\d+',A.run):raise SystemExit('invalid owned namespace')
OUT=Path(__file__).resolve().parent;ROOT=OUT.parents[3];deadline=time.monotonic()+8*3600

def now():return datetime.datetime.now(datetime.timezone.utc).isoformat()
def read(name):
 try:return json.loads((OUT/name).read_text())
 except (OSError,ValueError):return {}
def command(args,timeout=120):
 p=subprocess.run(args,cwd=ROOT,capture_output=True,text=True,timeout=timeout)
 return p

def save(v):(OUT/'pilot-unattended-review.json').write_text(json.dumps(v,indent=2)+'\n')
result={'run':A.run,'pid':A.pid,'status':'WAITING_PILOT_EXIT','started_at':now(),'production_accessed':False,'phase11_started':False};save(result)
while True:
 if read('pilot-progress.json').get('run')!=A.run:raise SystemExit('run changed; refuse postprocessing')
 try:os.kill(A.pid,0)
 except ProcessLookupError:break
 if time.monotonic()>=deadline:
  result.update(status='WAIT_EXPIRED_NO_MUTATION',finished_at=now());save(result);raise SystemExit(2)
 time.sleep(15)
progress=read('pilot-progress.json');result['controller_exit_observed_at']=now();result['controller_status']=progress.get('status');result['analyzers']={}
for script,args in [('pilot-evaluate.py',['--cpu-cores','4','--backend-memory-mib','1536']),('pilot-longrun-review.py',[])]:
 try:
  p=command(['python3',str(OUT/script),*args]);(OUT/(script.replace('.py','')+'-unattended.log')).write_text(p.stdout+p.stderr);result['analyzers'][script]={'returncode':p.returncode}
 except subprocess.TimeoutExpired:result['analyzers'][script]={'timeout':True}
# Source binding is independent of a HEAD read at the end of a long run.
source=read('pilot-release-build-source.json');result['source_matches_release_manifest']={n:Path(ROOT/n).is_file() and hashlib.sha256(Path(ROOT/n).read_bytes()).hexdigest()==h for n,h in source.get('source_sha256',{}).items()};result['release_image_binding']=source.get('images',{})
result['runner_snapshot_matches_launch']=hashlib.sha256((OUT/'pilot-load-release-launch-snapshot.py').read_bytes()).hexdigest()==read('pilot-release-launch.json').get('runner_sha256')
result['evidence']={}
for name in ['pilot-results.json','pilot-metrics-evaluation.json','pilot-workload-audit.json','pilot-longrun-review.json','pilot-logical-bounds-review.json','pilot-queue-bounds-review.json','pilot-dispatch-wait-review.json','pilot-drain-recovery-results.json','pilot-cleanup.json','agent50-results.json','agent50-cleanup.json']:
 d=read(name);same=d.get('run')==A.run or d.get('domain_pilot_run')==A.run
 result['evidence'][name]={'exists':bool(d),'status':d.get('status'),'same_run':same,'run':d.get('run'),'domain_pilot_run':d.get('domain_pilot_run')}
# Delete only recorded, unattached anonymous volumes belonging to this run.
ledger=read('pilot-owned-volumes.json');result['owned_volume_cleanup']=[]
if ledger.get('run')==A.run:
 for v in ledger.get('owned_volumes',[]):
  name=v['volume']
  if not re.fullmatch(r'[0-9a-f]{64}',name) or not v['container'].startswith(A.run+'-'):raise SystemExit('unexpected volume ledger')
  attached=command(['docker','ps','-a','--filter','volume='+name,'--format','{{.Names}}']).stdout.strip();entry={'volume':name,'attached':bool(attached)}
  if not attached:
   exists=command(['docker','volume','inspect',name]).returncode==0;entry['existed_after_runner']=exists
   if exists:entry['removed']=command(['docker','volume','rm',name]).returncode==0
  result['owned_volume_cleanup'].append(entry)
containers=command(['docker','ps','-a','--format','{{.Names}}']);result['remaining_owned_pilot_containers']=[n for n in containers.stdout.splitlines() if n in [A.run+'-'+s for s in ['backend','db','fixture']]];networks=command(['docker','network','ls','--format','{{.Name}}']);result['owned_network_still_present']=A.run+'-network' in networks.stdout.splitlines();result['credential_state_still_present']=Path('/private/tmp/'+A.run+'-state.json').exists()
result['status']='READY_FOR_HUMAN_REVIEW' if progress.get('status') in ('PASS_LOCAL_PILOT','FAIL_LOCAL_PILOT') else 'FAILED_OR_INCOMPLETE_REVIEW_REQUIRED';result['finished_at']=now();result['g10_automatically_approved']=False;save(result);print(json.dumps({'run':A.run,'status':result['status'],'finished_at':result['finished_at']}),flush=True)
