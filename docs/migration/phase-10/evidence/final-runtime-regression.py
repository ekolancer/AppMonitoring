#!/usr/bin/env python3
"""Run final-image contract/browser checks in a disposable namespace and always clean it."""
from pathlib import Path
import csv,datetime,hashlib,json,os,shutil,subprocess,sys,time,uuid
OUT=Path(__file__).parent;ROOT=OUT.parents[3];STATE=Path('/private/tmp/appmon-phase10-state.json')
expected_frontend=os.environ['CONTRACT_EXPECTED_FRONTEND_IMAGE'];
expected=os.environ['CONTRACT_EXPECTED_BACKEND_IMAGE'];assert expected.startswith('sha256:') and len(expected)==71
assert not STATE.exists(),'another verification fixture owns the state path'
def now():return datetime.datetime.now(datetime.timezone.utc).isoformat()
def event(name,**kw):
 progress=json.loads((OUT/'pilot-progress.json').read_text());row={'timestamp':now(),'event':name,'owner':'phase10_delta','pilot_phase':progress.get('phase'),'pilot_status':progress.get('status'),**kw}
 fd=os.open(OUT/'pilot-events.jsonl',os.O_WRONLY|os.O_APPEND);os.write(fd,(json.dumps(row)+'\n').encode());os.close(fd)
def run(args,log):
 with (OUT/log).open('w') as f:r=subprocess.run(args,cwd=ROOT,stdout=f,stderr=subprocess.STDOUT)
 assert r.returncode==0,log+' failed'
def source_hashes():
 files=[*ROOT.glob('backend/src/*.rs'),*ROOT.glob('backend/migrations/*.sql'),*ROOT.glob('frontend/netwatch-ui/src/**/*.jsx'),*ROOT.glob('frontend/netwatch-ui/src/**/*.js'),*ROOT.glob('frontend/netwatch-ui/src/**/*.css'),ROOT/'Cargo.lock',ROOT/'backend/Dockerfile',ROOT/'frontend/netwatch-ui/Dockerfile']
 return {str(f.relative_to(ROOT)):hashlib.sha256(f.read_bytes()).hexdigest() for f in sorted(files) if f.is_file()}
source_before=source_hashes()
archive=OUT/('pre-final-backend-candidate-'+uuid.uuid4().hex[:8]);archive.mkdir(exist_ok=True)
for n in ['browser-results.json','browser-final-amd64-results.json','ui-03-results.json','ui-03-final-amd64-results.json','browser-final-image-proof.json','browser-final-cleanup.json','ui-03-source.json','ui-final-image.json']:
 if (OUT/n).exists():shutil.copy2(OUT/n,archive/n)
event('external_final_candidate_regression_start',backend=expected)
result={'status':'IN_PROGRESS','started_at':now(),'expected_backend':expected};project=None
try:
 run([sys.executable,str(OUT/'browser-compose-check.py'),'--keep'],'final-candidate-compose.log')
 state=json.loads(STATE.read_text());project=state['project']
 for src,dst in [('compose-results.json','contract-compose-results.json'),('compose-commands.json','contract-compose-commands.json')]:shutil.copy2(OUT/src,OUT/dst)
 run([sys.executable,str(OUT/'contract-fixture-check.py')],'contract-fixture.log')
 run([sys.executable,str(OUT/'contract-persistence-check.py')],'contract-persistence.log')
 run([sys.executable,str(OUT/'contract-nested-check.py')],'contract-nested.log')
 boundary={'started_at':now(),'samples':[]}
 db=subprocess.check_output(['docker','ps','-q','--filter','label=com.docker.compose.project='+project,'--filter','label=com.docker.compose.service=db'],text=True).strip();assert db
 tick=time.monotonic()
 while True:
  query="SELECT json_build_object('submitted_last_minute',(SELECT count(*) FROM jobs WHERE job_type='security' AND submitted_at>clock_timestamp()-interval '1 minute'),'queued',(SELECT count(*) FROM jobs WHERE job_type='security' AND status IN ('pending','running')))"
  sample=json.loads(subprocess.check_output(['docker','exec',db,'psql','-U','appmon','-d','appmon','-At','-c',query],text=True));boundary['samples'].append({'at':now(),**sample})
  if sample['submitted_last_minute']<=2 and sample['queued']==0:break
  assert time.monotonic()-tick<90,'security quota/drain did not settle'
  time.sleep(1)
 boundary.update(finished_at=now(),wait_seconds=round(time.monotonic()-tick,3),counter_or_config_changed=False)
 (OUT/'contract-browser-admission-boundary.json').write_text(json.dumps(boundary,indent=2)+'\n')
 run(['node',str(OUT/'browser-check.mjs')],'browser-final-check.log')
 run(['node',str(OUT/'ui-03-check.mjs')],'ui-03-final-copy.log')
 nested=json.loads((OUT/'contract-nested-results.json').read_text());assert nested['status']=='PASS'
 c=json.loads((OUT/'contract-fixture-results.json').read_text());b=json.loads((OUT/'browser-results.json').read_text());u=json.loads((OUT/'ui-03-results.json').read_text());p=json.loads((OUT/'contract-persistence-results.json').read_text());n=json.loads((OUT/'contract-request-negative-results.json').read_text())
 assert c['status']=='PASS_CONTRACT_FIXTURES' and c['operations']==69 and b['status']=='PASS' and len(b['checks'])==10 and u['status']=='PASS' and len(u['checks'])==6 and p['status']=='PASS' and n['status']=='PASS'
 for src,dst in [('browser-results.json','browser-final-amd64-results.json'),('ui-03-results.json','ui-03-final-amd64-results.json')]:shutil.copy2(OUT/src,OUT/dst)
 images={}
 for service,image in c['runtime_images'].items():
  cid=subprocess.check_output(['docker','ps','-q','--filter','label=com.docker.compose.project='+project,'--filter','label=com.docker.compose.service='+service],text=True).strip()
  running=json.loads(subprocess.check_output(['docker','inspect',cid]))[0]['Image'];info=json.loads(subprocess.check_output(['docker','image','inspect',image]))[0];assert running==image and info['Architecture']=='amd64'
  images[service]={'image':image,'architecture':info['Architecture'],'running_matches_expected':True}
 assert source_before==source_hashes(),'runtime source changed during final verification'
 def field_paths(schema,prefix=''):
  found=[]
  for key,child in schema.get('properties',{}).items():found.append(prefix+key);found.extend(field_paths(child,prefix+key+'.'))
  if 'items' in schema:found.extend(field_paths(schema['items'],prefix+'[].'))
  for child in schema.get('anyOf',[]):found.extend(field_paths(child,prefix))
  return sorted(set(found))
 field_spec=json.loads((OUT/'contract-field-spec.json').read_text())
 proof={'project':project,'images':images,'source_sha256':source_before,'source_stable_during_run':True,'scope':'Final contract69/browser10/UI03six on isolated AMD64 runtime; observed before cleanup'}
 for name in ['browser-final-image-proof.json','ui-03-source.json','ui-final-image.json']:(OUT/name).write_text(json.dumps(proof,indent=2)+'\n')
 with (OUT/'contract-operation-traceability.csv').open('w') as f:
  w=csv.writer(f);w.writerow(['id','decision','legacy_path','observed_statuses','core_fields','reviewed_stable_nested_fields','intentional_difference','runtime_proof','target_contract_source'])
  for op in c['traceability']:
   checks=[x for x in c['checks'] if x['id']==op['id']]
   w.writerow([op['id'],op['decision'],op['legacy_path'],json.dumps([x['observed_status'] for x in checks]),';'.join(sorted(set(k for x in checks for k in (x['schema'] or {})))), ';'.join(field_paths(field_spec['operations'][op['id']]['preserved_schema'])),' | '.join(op['intentional_difference']),op['runtime_proof'],op['target_contract_source']])
 files=['contract_fields.py','contract-field-spec.json','contract-nested-check.py','contract-fixture-check.py','contract-persistence-check.py','browser-check.mjs','ui-03-check.mjs','final-runtime-regression.py']
 result.update(status='PASS_FINAL_CANDIDATE',operations=69,operation_fixtures=len(c['checks']),role_negatives=sum(len(x.get('role_checks',[])) for x in c['checks']),request_negatives=len(n['checks']),persistence_groups=len(p['checks']),nested_fixture_groups=len(nested['checks']),browser_workflows=10,browser_axe_audits=len(b['audits']),ui03_workflows=6,ui03_axe_audits=len(u['audits']),images=images,harness_sha256={f:hashlib.sha256((OUT/f).read_bytes()).hexdigest() for f in files},production_accessed=False,live_telegram=False)
 (OUT/'contract-fixture-summary.json').write_text(json.dumps({'status':'PASS_LOCAL_CORE_CONTRACT69','operations':69,'operation_fixtures':len(c['checks']),'role_negatives':sum(len(x.get('role_checks',[])) for x in c['checks']),'request_negatives':len(n['checks']),'persistence_groups':len(p['checks']),'runtime_images':c['runtime_images'],'restored_legacy_fields':['API002 envelope and legacy state fields','API003 safe outbox aliases and sent_at','API013 safe actual file exists/error','API014 scheduler/history/actual worker fields','API050 total and legacy/runtime duration','API064 create name equals input'],'nested_fixture_groups':len(nested['checks']),'harness_sha256':result['harness_sha256']},indent=2)+'\n')
except BaseException as exc:
 result.update(status='FAIL_FINAL_CANDIDATE',error=str(exc));raise
finally:
 if STATE.exists() and project is None:project=json.loads(STATE.read_text())['project']
 cleanup={'project':project,'private_state_removed':not STATE.exists()}
 if STATE.exists():
  try:
   run([sys.executable,str(OUT/'browser-compose-check.py'),'--cleanup'],'contract-cleanup.log')
   assert not subprocess.check_output(['docker','ps','-aq','--filter','label=com.docker.compose.project='+project],text=True).strip()
   assert not subprocess.check_output(['docker','volume','ls','-q','--filter','label=com.docker.compose.project='+project],text=True).strip()
   cleanup.update(containers_removed=True,volumes_removed=True,private_state_removed=not STATE.exists(),pilot_untouched=True)
  except BaseException as exc:cleanup['error']=str(exc);result['status']='FAIL_CLEANUP'
 cleanup['completed_at']=now();(OUT/'contract-cleanup.json').write_text(json.dumps(cleanup,indent=2)+'\n');(OUT/'browser-final-cleanup.json').write_text(json.dumps(cleanup,indent=2)+'\n');result['cleanup']=cleanup;result['finished_at']=now();(OUT/'final-runtime-regression-results.json').write_text(json.dumps(result,indent=2)+'\n');event('external_final_candidate_regression_end',status=result['status'])
print(result['status'])
