#!/usr/bin/env python3
"""TEST-056 real PG exporter/importer/commit/incident/sender replay, own namespaces."""
from pathlib import Path
import datetime,json,os,secrets,subprocess,time,hashlib
ROOT=Path(__file__).resolve().parents[4];OUT=Path(__file__).parent;name='appmon-phase10-shadow-'+str(int(time.time()));password=secrets.token_hex(24);created=False;volumes=[]
def event(kind,**extra):
 with (OUT/'pilot-events.jsonl').open('a') as f:f.write(json.dumps({'at':datetime.datetime.now(datetime.timezone.utc).isoformat(),'phase':'mixed','event':kind,'owner':'migration-shadow-replay',**extra})+'\n')
def run(v,**kw):return subprocess.run(v,cwd=ROOT,capture_output=True,text=True,**kw)
BACKUP=ROOT.parent/'NetWatch/backups/netwatch-backup-20260618-040849.sql.gz';backup_hash=hashlib.sha256(BACKUP.read_bytes()).hexdigest()
start=time.monotonic();event('migration_shadow_start')
try:
 p=run(['docker','run','-d','--name',name,'-p','127.0.0.1::5432','-e','POSTGRES_USER=test','-e','POSTGRES_DB=phase3_shadow','-e','POSTGRES_PASSWORD='+password,'timescale/timescaledb:2.17.2-pg16@sha256:4e459e217f00cbb09920c34d245501e63427e6767a495de57ce76823ff280f12']);assert p.returncode==0;created=True
 for _ in range(120):
  if run(['docker','exec',name,'pg_isready','-h','127.0.0.1','-U','test']).returncode==0:break
  time.sleep(.25)
 else:raise RuntimeError('owned PostgreSQL TCP readiness timeout')
 state=json.loads(run(['docker','inspect',name]).stdout)[0];port=state['NetworkSettings']['Ports']['5432/tcp'][0]['HostPort'];volumes=[m['Name'] for m in state['Mounts'] if m['Type']=='volume'];env={**os.environ,'TEST_DATABASE_URL':f'postgres://test:{password}@127.0.0.1:{port}/phase3_shadow','PHASE10_SHADOW_REPORT':str(OUT/'shadow-replay-results.json'),'CARGO_HOME':'/private/tmp/netwatch-cargo','RUSTUP_HOME':'/private/tmp/netwatch-rustup','CARGO_TARGET_DIR':'/private/tmp/netwatch-phase3-stage/target'}
 command=['/private/tmp/netwatch-cargo/bin/cargo','test','--locked','-p','app-mon-backend','--test','migration_shadow','--','--ignored','--test-threads=1'];p=run(command,env=env);(OUT/'shadow-replay-tests.log').write_text((p.stdout+p.stderr).replace(password,'[REDACTED]'));assert p.returncode==0
 result=json.loads((OUT/'shadow-replay-results.json').read_text());assert hashlib.sha256(BACKUP.read_bytes()).hexdigest()==backup_hash;result.update({'actual_selected_backup_sha256_before_after':backup_hash,'elapsed_seconds':round(time.monotonic()-start,3),'source_sha256':hashlib.sha256((ROOT/'backend/tests/migration_shadow.rs').read_bytes()).hexdigest(),'command':command});(OUT/'shadow-replay-results.json').write_text(json.dumps(result,indent=2)+'\n');print(json.dumps({'status':result['status'],'observations':result['replayed_observations'],'elapsed_seconds':result['elapsed_seconds']}))
finally:
 if created:assert run(['docker','rm','-fv',name]).returncode==0
 assert all(run(['docker','volume','inspect',v]).returncode!=0 for v in volumes)
 (OUT/'shadow-replay-cleanup.json').write_text(json.dumps({'status':'PASS','container_and_owned_volumes_removed':True,'production_accessed':False})+'\n');event('migration_shadow_end',elapsed_seconds=round(time.monotonic()-start,3))
