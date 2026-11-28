"""Owned disposable PG16/Timescale backup drill; credentials stay in memory only."""
import json,os,pathlib,secrets,shutil,subprocess,tempfile,time
ROOT=pathlib.Path(__file__).resolve().parents[4];OUT=pathlib.Path(__file__).parent
BINARY=pathlib.Path(os.environ.get('APPMON_TEST_BINARY','/private/tmp/netwatch-phase3-stage/target/debug/app-mon-backend'))
stamp=str(int(time.time()));name='appmon-phase7-backup-'+stamp
password=secrets.token_hex(24);work=pathlib.Path(tempfile.mkdtemp(prefix='appmon-backup-drill-')).resolve();backups=work/'backups';backups.mkdir();tools=work/'tools';tools.mkdir()
checks={};commands=[]
(OUT/'backup-tool-debug.log').write_text('')
def run(label,args,env=None,ok=True,input=None):
 p=subprocess.run(args,cwd=ROOT,env=env,capture_output=True,text=True,input=input)
 text=(p.stdout+p.stderr).replace(password,'[REDACTED]');(OUT/('backup-'+label+'.log')).write_text(text)
 commands.append({'check':label,'exit':p.returncode});print(label,p.returncode,flush=True)
 if ok and p.returncode:raise RuntimeError(label+' failed: '+text[-1500:])
 return p
try:
 run('postgres-start',['docker','run','--rm','-d','--name',name,'-p','127.0.0.1::5432','-v',str(backups)+':'+str(backups),'-e','POSTGRES_USER=test','-e','POSTGRES_PASSWORD='+password,'-e','POSTGRES_DB=phase3_backup','timescale/timescaledb:2.17.2-pg16'])
 for _ in range(100):
  if subprocess.run(['docker','exec',name,'pg_isready','-h','127.0.0.1','-U','test','-d','phase3_backup'],capture_output=True).returncode==0:break
  time.sleep(.25)
 else:raise RuntimeError('database readiness timed out')
 port=subprocess.check_output(['docker','port',name,'5432/tcp'],text=True).strip().split(':')[-1]
 # Test wrappers use the container's PG16 tools; production uses fixed native PG16 paths.
 for program in ['pg_dump','pg_restore']:
  script=tools/program
  script.write_text('''#!/usr/bin/python3
import os,subprocess,sys
args=sys.argv[1:]
for key,value in [('--host','127.0.0.1'),('--port','5432')]:
 if key in args:args[args.index(key)+1]=value
result=subprocess.run(['/usr/local/bin/docker','--config','/private/tmp','-H','unix:///Users/yodhi/.orbstack/run/docker.sock','exec','-e','PGPASSWORD',%r,%r]+args,capture_output=True)
sys.stdout.buffer.write(result.stdout);sys.stderr.buffer.write(result.stderr)
open(%r,'a').write(result.stderr.decode(errors='replace').replace(os.environ.get('PGPASSWORD','not-set'),'[REDACTED]'))
raise SystemExit(result.returncode)
'''%(name,program,str(OUT/'backup-tool-debug.log')));script.chmod(0o700)
 env={**os.environ,'DATABASE_URL':f'postgres://test:{password}@127.0.0.1:{port}/phase3_backup','BACKUP_DIR':str(backups),'APPMON_PG_BIN_DIR':str(tools),'APPMON_MAINTENANCE':'1'}
 run('migrate',[str(BINARY),'migrate'],env)
 sql="""INSERT INTO monitored_domains(domain,added_at,is_active) VALUES('backup-fixture.invalid',clock_timestamp(),false);INSERT INTO check_history(domain,checked_at,http_online,http_latency_ms) SELECT 'backup-fixture.invalid','2026-11-01'::timestamptz+n*interval '1 hour',n%2=0,12.5+n FROM generate_series(1,100) n;CALL refresh_continuous_aggregate('check_history_hourly','2026-11-01','2026-11-07');CALL refresh_continuous_aggregate('check_history_daily','2026-11-01','2026-11-07');INSERT INTO incidents(domain,started_at,resolved) VALUES('backup-fixture.invalid','2026-11-01',false);"""
 run('seed',['docker','exec','-i',name,'psql','-X','-v','ON_ERROR_STOP=1','-U','test','-d','phase3_backup'],input=sql)
 p=run('create',[str(BINARY),'backup-create'],env);created=json.loads(p.stdout.strip().splitlines()[-1]);filename=created['file'];checks['dump_created_with_manifest']=True
 run('verify',[str(BINARY),'backup-verify',filename],env);checks['archive_list_and_checksum_valid']=True
 newdb='appmon_restore_'+stamp
 p=run('restore',[str(BINARY),'backup-restore',filename,newdb,'--trusted-archive'],env);restored=json.loads(p.stdout.strip().splitlines()[-1]);assert restored['table_counts_and_checksums_match'] and restored['sequences_verified'];checks['clean_database_full_checksum_restore']=True
 assert restored['restore_audited'];p=run('restore-audit',['docker','exec',name,'psql','-X','-At','-U','test','-d',newdb,'-c',"SELECT count(*) FROM audit_events WHERE action='backup.restore_verified' AND actor='maintenance-cli'"]);assert p.stdout.strip()=='1';checks['restore_audit_committed']=True
 p=run('reused-target-refused',[str(BINARY),'backup-restore',filename,newdb,'--trusted-archive'],env,ok=False);assert p.returncode!=0;checks['existing_database_refused']=True
 p=run('active-target-refused',[str(BINARY),'backup-restore',filename,'phase3_backup','--trusted-archive'],env,ok=False);assert p.returncode!=0;checks['active_database_refused']=True
 p=run('maintenance-required',[str(BINARY),'backup-restore',filename,'appmon_restore_denied','--trusted-archive'],{**env,'APPMON_MAINTENANCE':'0'},ok=False);assert p.returncode!=0;checks['maintenance_guard_enforced']=True
 # CAGG materialization survived restore, not just plain public tables.
 query="SELECT (SELECT count(*) FROM check_history)||','||(SELECT sum(total) FROM check_history_hourly WHERE bucket<'2026-11-07')||','||(SELECT sum(total) FROM check_history_daily WHERE bucket<'2026-11-07');"
 p=run('timescale-integrity',['docker','exec',name,'psql','-X','-At','-U','test','-d',newdb,'-c',query]);assert p.stdout.strip()=='100,100,100';checks['timescale_chunks_and_cagg_restored']=True
 artifact=backups/filename
 with artifact.open('r+b') as f:f.seek(6);f.write(b'BAD')
 p=run('tamper-refused',[str(BINARY),'backup-verify',filename],env,ok=False);assert p.returncode!=0;checks['tampered_archive_refused']=True
 result={'status':'PASS','checks':checks,'restored_tables':restored['verified_tables'],'schema_version':restored['schema_version'],'postgres_tools':'16 inside owned fixture container','source_and_restore_disposable':True,'production_accessed':False,'live_telegram':False}
 (OUT/'backup-results.json').write_text(json.dumps(result,indent=2)+'\n');print(json.dumps(result,indent=2))
finally:
 subprocess.run(['docker','rm','-f','-v',name],capture_output=True);shutil.rmtree(work,ignore_errors=True);(OUT/'backup-commands.json').write_text(json.dumps(commands,indent=2)+'\n')
