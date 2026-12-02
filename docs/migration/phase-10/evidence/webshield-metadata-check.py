#!/usr/bin/env python3
"""Focused typed legacy-health/registry regression in an owned PostgreSQL namespace."""
from pathlib import Path
import datetime,hashlib,json,os,secrets,shutil,subprocess,tempfile,time
ROOT=Path(__file__).resolve().parents[4];OUT=Path(__file__).parent
name='appmon-phase10-metadata-'+str(int(time.time()));password=secrets.token_hex(24)
source=ROOT/'backend/src/webshield.rs';before=hashlib.sha256(source.read_bytes()).hexdigest();created=False
PG='timescale/timescaledb:2.17.2-pg16@sha256:4e459e217f00cbb09920c34d245501e63427e6767a495de57ce76823ff280f12'
def event(kind,**extra):
 with (OUT/'pilot-events.jsonl').open('a') as f:f.write(json.dumps({'at':datetime.datetime.now(datetime.timezone.utc).isoformat(),'phase':'mixed','event':kind,'owner':'webshield-metadata-focused-verification',**extra})+'\n')
def run(v,**kw):return subprocess.run(v,cwd=ROOT,capture_output=True,text=True,**kw)
started=time.monotonic();event('external_metadata_tests_start',source_sha256=before)
try:
 p=run(['docker','run','-d','--name',name,'-p','127.0.0.1::5432','-e','POSTGRES_USER=test','-e','POSTGRES_DB=phase3_metadata','-e','POSTGRES_PASSWORD='+password,PG]);assert p.returncode==0;created=True
 for _ in range(120):
  if run(['docker','exec',name,'pg_isready','-h','127.0.0.1','-U','test']).returncode==0:break
  time.sleep(.25)
 else:raise RuntimeError('owned PostgreSQL TCP readiness timeout')
 inspect=json.loads(run(['docker','inspect',name]).stdout)[0];port=int(inspect['NetworkSettings']['Ports']['5432/tcp'][0]['HostPort'])
 docker=shutil.which('docker');endpoint=run(['docker','context','inspect','--format','{{.Endpoints.docker.Host}}']).stdout.strip()
 with tempfile.TemporaryDirectory(prefix='appmon-phase10-metadata-yarac-') as td:
  wrapper=Path(td)/'yarac';wrapper.write_text('#!/usr/bin/python3\nimport pathlib,subprocess,sys\nsource=pathlib.Path(sys.argv[-2]).read_bytes()\np=subprocess.run('+repr([docker,'-H',endpoint,'run','--rm','-i','--network','none','--user','0:0','--entrypoint','sh','app-mon-rust-backend:phase10-import-amd64','-c','cat > /tmp/fixture.yar; yarac --fail-on-warnings /tmp/fixture.yar /tmp/fixture.yarc'])+',input=source,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)\nsys.exit(p.returncode)\n');wrapper.chmod(0o700)
  env={**os.environ,'CARGO_HOME':'/private/tmp/netwatch-cargo','RUSTUP_HOME':'/private/tmp/netwatch-rustup','CARGO_TARGET_DIR':'/private/tmp/netwatch-phase3-stage/target','TEST_DATABASE_URL':f'postgres://test:{password}@127.0.0.1:{port}/phase3_metadata','APPMON_YARAC_PATH':str(wrapper)}
  tests=[('typed_health_unit',['/private/tmp/netwatch-cargo/bin/cargo','test','--locked','-p','app-mon-backend','--lib','webshield::tests::agent_health_projection_rejects_arbitrary_legacy_metadata','--','--test-threads=1']),('real_postgres_protocol',['/private/tmp/netwatch-cargo/bin/cargo','test','--locked','-p','app-mon-backend','--lib','webshield::database_tests::protocol_commit_replay_revoke_rules_and_triage','--','--ignored','--test-threads=1'])]
  logs=[];results=[]
  for label,command in tests:
   p=run(command,env=env);logs.append(label+'\n'+p.stdout+p.stderr);results.append({'test':label,'exit_code':p.returncode});
   if p.returncode:break
  log='\n'.join(logs).replace(password,'[REDACTED]').replace(str(wrapper),'[OWNED_REAL_YARAC_WRAPPER]');(OUT/'webshield-metadata-tests.log').write_text(log)
  after=hashlib.sha256(source.read_bytes()).hexdigest();passed=all(x['exit_code']==0 for x in results) and len(results)==2 and before==after
  result={'status':'PASS' if passed else 'FAIL','source_sha256':after,'source_stable':before==after,'tests':results,'database':'owned disposable PostgreSQL schema, no pilot mutation','compiler':'actual YARA in local image, no simulator','legacy_db_config_preserved_on_get':passed,'strict_v1_values_and_registry_projection':passed,'production_accessed':False,'live_telegram':False,'elapsed_seconds':round(time.monotonic()-started,3)}
  (OUT/'webshield-metadata-results.json').write_text(json.dumps(result,indent=2)+'\n');print(json.dumps(result,indent=2));assert passed
finally:
 if created:run(['docker','rm','-fv',name])
 event('external_metadata_tests_end',elapsed_seconds=round(time.monotonic()-started,3),fixture_removed=created)
