#!/usr/bin/env python3
"""Final source-bound Rust/PG regressions on owned fixtures, excluding pilot server."""
from pathlib import Path
import datetime,hashlib,json,os,platform,re,secrets,shutil,subprocess,tempfile,time
ROOT=Path('/Users/yodhi/Project Odin/App-Mon-Rust');OUT=ROOT/'docs/migration/phase-10/evidence/candidate-2026-12-01'
CARGO='/private/tmp/netwatch-cargo/bin/cargo';PG='timescale/timescaledb:2.17.2-pg16@sha256:4e459e217f00cbb09920c34d245501e63427e6767a495de57ce76823ff280f12'
name='appmon-phase10-final-regression-'+str(int(time.time()));password=secrets.token_hex(24);created=False;volumes=[];commands=[];checks={};started=time.monotonic()
env={**os.environ,'CARGO_HOME':'/private/tmp/netwatch-cargo','RUSTUP_HOME':'/private/tmp/netwatch-rustup','CARGO_TARGET_DIR':'/private/tmp/netwatch-phase3-stage/target'}
def source_hashes():
 files=subprocess.check_output(['rg','--files','backend','agent'],cwd=ROOT,text=True).splitlines()+['Cargo.toml','Cargo.lock','rust-toolchain.toml']
 return {f:hashlib.sha256((ROOT/f).read_bytes()).hexdigest() for f in sorted(files) if (ROOT/f).is_file() and '/dist/' not in f}
def event(kind,**extra):
 with (OUT/'pilot-events.jsonl').open('a') as f:f.write(json.dumps({'at':datetime.datetime.now(datetime.timezone.utc).isoformat(),'phase':'mixed','event':kind,'owner':'final-source-regression',**extra})+'\n')
def run(v,**kw):return subprocess.run(v,cwd=ROOT,capture_output=True,text=True,**kw)
def cargo(label,args,environment=env):
 command=[CARGO,*args];tick=time.monotonic();p=run(command,env=environment);log=(p.stdout+p.stderr).replace(password,'[REDACTED]');(OUT/(label+'.log')).write_text(log)
 result={'command':command,'exit_code':p.returncode,'elapsed_seconds':round(time.monotonic()-tick,3),'passed':sum(map(int,re.findall(r'test result: ok\. (\d+) passed',log))),'failed':sum(map(int,re.findall(r'test result: FAILED\. \d+ passed; (\d+) failed',log)))};commands.append(result);checks[label]=p.returncode==0
 if p.returncode:raise RuntimeError(label+' failed; inspect sanitized log')
 return result
before=source_hashes();(OUT/'final-regression-source-before.json').write_text(json.dumps(before,indent=2)+'\n');event('external_final_regression_start',source_files=len(before))
try:
 rust=run(['/private/tmp/netwatch-cargo/bin/rustc','--version'],env=env).stdout.strip()
 cargo('final-fmt',['fmt','--all','--','--check'])
 cargo('final-clippy',['clippy','--locked','--workspace','--all-targets','--','-D','warnings'])
 unit=cargo('final-workspace-tests',['test','--locked','--workspace','--','--skip','pilot_test::serve','--test-threads=1'])
 p=run(['docker','run','-d','--name',name,'-p','127.0.0.1::5432','-e','POSTGRES_USER=test','-e','POSTGRES_DB=phase3_final','-e','POSTGRES_PASSWORD='+password,PG]);assert p.returncode==0;created=True
 for _ in range(120):
  if run(['docker','exec',name,'pg_isready','-h','127.0.0.1','-U','test']).returncode==0:break
  time.sleep(.25)
 else:raise RuntimeError('owned PostgreSQL TCP readiness timeout')
 inspected=json.loads(run(['docker','inspect',name]).stdout)[0];port=int(inspected['NetworkSettings']['Ports']['5432/tcp'][0]['HostPort']);volumes=[m['Name'] for m in inspected['Mounts'] if m['Type']=='volume']
 p=run(['docker','exec',name,'createdb','-U','test','phase3_final_import']);assert p.returncode==0
 pgversion=run(['docker','exec',name,'postgres','--version']).stdout.strip()
 image=json.loads(run(['docker','image','inspect','sha256:5daa9f1b81510377d1ac56556ff00b43331d7c0e73a57d18f9254efc4d85f9cd']).stdout)[0];imageid=image['Id']
 docker=shutil.which('docker');endpoint=run(['docker','context','inspect','--format','{{.Endpoints.docker.Host}}']).stdout.strip()
 with tempfile.TemporaryDirectory(prefix='appmon-phase10-final-yarac-') as directory:
  wrapper=Path(directory)/'yarac';wrapper.write_text('#!/usr/bin/python3\nimport pathlib,subprocess,sys\nsource=pathlib.Path(sys.argv[-2]).read_bytes()\np=subprocess.run('+repr([docker,'-H',endpoint,'run','--rm','-i','--network','none','--read-only','--tmpfs','/tmp:rw,nosuid,noexec,size=32m','--cap-drop','ALL','--security-opt','no-new-privileges','--user','0:0','--entrypoint','sh',imageid,'-c','cat > /tmp/fixture.yar; yarac --fail-on-warnings /tmp/fixture.yar /tmp/fixture.yarc'])+',input=source,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)\nsys.exit(p.returncode)\n');wrapper.chmod(0o700)
  testenv={**env,'TEST_DATABASE_URL':f'postgres://test:{password}@127.0.0.1:{port}/phase3_final','TEST_IMPORT_DATABASE_URL':f'postgres://test:{password}@127.0.0.1:{port}/phase3_final_import','APPMON_YARAC_PATH':str(wrapper)}
  pg=cargo('final-postgres-tests',['test','--locked','--workspace','--','--ignored','--skip','pilot_test::serve','--test-threads=1'],testenv)
  # Ephemeral path is not a credential, but keep result logs independent of temporary names.
  log=OUT/'final-postgres-tests.log';log.write_text(log.read_text().replace(str(wrapper),'[OWNED_REAL_YARAC_WRAPPER]'))
 after=source_hashes();changed=sorted(k for k in set(before)|set(after) if before.get(k)!=after.get(k));checks['source_stable']=not changed
 result={'status':'PASS_FINAL_SOURCE_REGRESSION' if all(checks.values()) else 'FAIL_SOURCE_CHANGED','date':'2026-12-01','checks':checks,'workspace_unit_tests':unit['passed'],'postgres_tests':pg['passed'],'source_files':len(before),'source_changed_during_run':changed,'source_sha256':after,'commands':commands,'rust_toolchain':rust,'host_platform':platform.platform(),'host_architecture':platform.machine(),'postgres_fixture':pgversion,'compiler_image_id':imageid,'compiler_scope':'actual YARA in readonly network-none local image; no compiler simulator','pilot_server_skipped':'pilot_test::serve','test_threads':1,'production_accessed':False,'pilot_database_mutated':False,'live_telegram':False,'elapsed_seconds':round(time.monotonic()-started,3)}
 (OUT/'final-regression-results.json').write_text(json.dumps(result,indent=2)+'\n');print(json.dumps({k:result[k] for k in ['status','workspace_unit_tests','postgres_tests','source_files','source_changed_during_run','elapsed_seconds']},indent=2));assert all(checks.values())
except Exception as error:
 failure={'status':'FAIL_FINAL_SOURCE_REGRESSION','checks':checks,'commands':commands,'error_type':type(error).__name__,'detail':str(error),'production_accessed':False,'pilot_database_mutated':False,'elapsed_seconds':round(time.monotonic()-started,3)}
 (OUT/'final-regression-results.json').write_text(json.dumps(failure,indent=2)+'\n')
 raise
finally:
 cleanup_code=None
 if created:cleanup_code=run(['docker','rm','-fv',name]).returncode
 remaining=[]
 for volume in volumes:
  if run(['docker','volume','inspect',volume]).returncode==0:remaining.append(volume)
 cleanup={'status':'PASS' if not remaining and (cleanup_code in (None,0)) else 'FAIL','fixture_container':name,'container_removed':cleanup_code==0 if created else True,'owned_volumes_removed':volumes,'remaining_owned_volumes':remaining,'private_compiler_wrapper_removed':True,'production_accessed':False};(OUT/'final-regression-cleanup.json').write_text(json.dumps(cleanup,indent=2)+'\n')
 event('external_final_regression_end',elapsed_seconds=round(time.monotonic()-started,3),cleanup=cleanup['status'],checks=checks)
