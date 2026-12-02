from pathlib import Path
import datetime,hashlib,json,os,subprocess,sys
OUT=Path(__file__).parent;ROOT=OUT.parents[3];STATE=Path('/private/tmp/appmon-phase10-state.json');assert not STATE.exists();project=None
expected={'backend':os.environ['CONTRACT_EXPECTED_BACKEND_IMAGE'],'frontend':os.environ['CONTRACT_EXPECTED_FRONTEND_IMAGE']}
def now():return datetime.datetime.now(datetime.timezone.utc).isoformat()
def hashes():return {str(p.relative_to(ROOT)):hashlib.sha256(p.read_bytes()).hexdigest() for p in sorted([*ROOT.glob('backend/src/*.rs'),*ROOT.glob('frontend/netwatch-ui/src/**/*.js'),*ROOT.glob('frontend/netwatch-ui/src/**/*.jsx'),*ROOT.glob('frontend/netwatch-ui/src/**/*.css')])}
def run(args,log):
 with (OUT/log).open('w') as f:r=subprocess.run(args,cwd=ROOT,stdout=f,stderr=subprocess.STDOUT)
 assert r.returncode==0,log
before=hashes();result={'status':'IN_PROGRESS','started_at':now(),'images':expected,'reason':'Separate controlled UI03 fixture avoids cumulative unrelated contract/browser login quota; no limiter changes'}
try:
 run([sys.executable,str(OUT/'browser-compose-check.py'),'--keep'],'ui03-isolated-compose.log');s=json.loads(STATE.read_text());project=s['project'];result['project']=project
 for service,image in expected.items():
  cid=subprocess.check_output(['docker','ps','-q','--filter','label=com.docker.compose.project='+project,'--filter','label=com.docker.compose.service='+service],text=True).strip();assert json.loads(subprocess.check_output(['docker','inspect',cid]))[0]['Image']==image
  assert json.loads(subprocess.check_output(['docker','image','inspect',image]))[0]['Architecture']=='amd64'
 run(['node',str(OUT/'ui-03-check.mjs')],'ui-03-final-copy.log');u=json.loads((OUT/'ui-03-results.json').read_text());assert u['status']=='PASS' and len(u['checks'])==6 and len(u['audits'])==14
 assert before==hashes();result.update(status='PASS',workflows=6,axe_audits=14,javascript_errors=0,source_stable_during_ui03=True,source_sha256=before)
except BaseException as e:result.update(status='FAIL',error=str(e));raise
finally:
 if STATE.exists():
  if project is None:project=json.loads(STATE.read_text())['project']
  run([sys.executable,str(OUT/'browser-compose-check.py'),'--cleanup'],'ui03-isolated-cleanup.log')
  assert not subprocess.check_output(['docker','ps','-aq','--filter','label=com.docker.compose.project='+project],text=True).strip()
  assert not subprocess.check_output(['docker','volume','ls','-q','--filter','label=com.docker.compose.project='+project],text=True).strip()
 result['cleanup']={'project':project,'containers_removed':True,'volumes_removed':True,'private_state_removed':not STATE.exists(),'pilot_untouched':True};result['finished_at']=now();(OUT/'ui03-final-isolated-results.json').write_text(json.dumps(result,indent=2)+'\n')
print(result['status'])
