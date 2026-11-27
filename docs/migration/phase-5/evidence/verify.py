"""Reproducible local checks on a newly created disposable Timescale container."""
from pathlib import Path
import json, os, re, subprocess, time, urllib.parse
root=Path(__file__).resolve().parents[4]
evidence=Path(__file__).parent
cargo='/private/tmp/netwatch-cargo/bin/cargo'
env={**os.environ,'CARGO_HOME':'/private/tmp/netwatch-cargo','RUSTUP_HOME':'/private/tmp/netwatch-rustup','CARGO_TARGET_DIR':'/private/tmp/netwatch-phase3-stage/target'}
commands=[]
def run(name,args,extra_env=None):
 start=time.monotonic();p=subprocess.run(args,cwd=root,env={**env,**(extra_env or {})},capture_output=True,text=True)
 output=p.stdout+p.stderr;(evidence/(name+'.log')).write_text(output)
 commands.append({'check':name,'command':args,'exit':p.returncode,'duration_seconds':round(time.monotonic()-start,2)})
 (evidence/'commands.json').write_text(json.dumps(commands,indent=2)+'\n')
 print(name,p.returncode,flush=True)
 if p.returncode: print(output[-12000:]); raise SystemExit(p.returncode)
 return output
name='appmon-phase5-verify-'+str(int(time.time()));image='timescale/timescaledb:2.17.2-pg16@sha256:4e459e217f00cbb09920c34d245501e63427e6767a495de57ce76823ff280f12'
first='phase3_phase5_final_'+name.rsplit('-',1)[-1];second='phase3_phase5_import_'+name.rsplit('-',1)[-1]
try:
 run('fmt',[cargo,'fmt','--all','--','--check'])
 run('clippy',[cargo,'clippy','--locked','--offline','--workspace','--all-targets','--','-D','warnings'])
 normal=run('tests',[cargo,'test','--locked','--offline','--workspace'])
 run('postgres-start',['docker','run','-d','--name',name,'-e','POSTGRES_USER=test','-e','POSTGRES_PASSWORD=isolated-phase5-password','-e','POSTGRES_DB='+first,'-p','127.0.0.1::5432',image])
 for _ in range(60):
  p=subprocess.run(['docker','exec',name,'pg_isready','-h','127.0.0.1','-U','test','-d',first],capture_output=True)
  if p.returncode==0: break
  time.sleep(1)
 else: raise RuntimeError('disposable PostgreSQL did not become ready')
 port=subprocess.check_output(['docker','port',name,'5432/tcp'],text=True).strip().rsplit(':',1)[1]
 run('create-import-database',['docker','exec',name,'createdb','-U','test',second])
 base='postgres://test:isolated-phase5-password@127.0.0.1:'+port+'/'
 integration=run('database-tests',[cargo,'test','--locked','--offline','--workspace','--','--ignored','--test-threads=1'],{'TEST_DATABASE_URL':base+first,'TEST_IMPORT_DATABASE_URL':base+second})
 schema=run('schema-export',['docker','exec',name,'psql','-U','test','-d',first,'-c',"COPY (SELECT table_name,column_name,data_type,is_nullable FROM information_schema.columns WHERE table_schema='public' ORDER BY table_name,ordinal_position) TO STDOUT WITH CSV HEADER"])
 (evidence/'schema-columns.csv').write_text(schema)
 run('native-build',[cargo,'build','--locked','--offline'])
 run('image-build',['docker','build','-t','app-mon-rust-backend:phase5','.'])
 run('compose-smoke',['python3','docs/migration/phase-5/evidence/compose-check.py'])
 count=lambda text:sum(map(int,re.findall(r'test result: ok\. (\d+) passed',text)))
 result={'status':'PASS_LOCAL_PHASE5','platform':'macOS ARM64 host; PostgreSQL 16 / TimescaleDB 2.17.2 disposable container','normal_passed':count(normal),'database_passed':count(integration),'fmt':'PASS','clippy':'PASS','native_build':'PASS','image_build':'PASS','compose_smoke':'PASS','fresh_databases':[first,second],'telegram_sender':'conditional worker implemented; explicit user approval2026-11-27; live transport denied in unit tests; only local sinks used','latency_mad_and_ssl_digest':'implemented; deterministic policy and PostgreSQL timeline/clock tests','hosted_ci':'not run','amd64':'not run','production':'not accessed'}
 (evidence/'verification-results.json').write_text(json.dumps(result,indent=2)+'\n');print(json.dumps(result,indent=2))
finally:
 subprocess.run(['docker','rm','-f','-v',name],capture_output=True,text=True)
