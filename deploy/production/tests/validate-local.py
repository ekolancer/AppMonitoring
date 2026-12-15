#!/usr/bin/env python3
"""Offline final acceptance against the supplied normalized NetWatch snapshot."""
import argparse,base64,datetime,hashlib,json,os,secrets,shutil,subprocess,tempfile,time
from pathlib import Path
os.umask(0o077)
p=argparse.ArgumentParser();p.add_argument('--snapshot',type=Path,required=True);p.add_argument('--output',type=Path,required=True);a=p.parse_args();a.output.mkdir(parents=True,exist_ok=True)
r=Path(__file__).resolve().parent
if not (r/'import-schema.json').exists():r=r.parent
name='appmon-production-restore-'+secrets.token_hex(5);work=Path(tempfile.mkdtemp(prefix='appmon-production-validation-'));password=secrets.token_hex(24)
PG='sha256:8b12100d9633f34465d87d96516757f35966087b10b8e97d9ebafdd7ebd1407e'
backend='appmon-production:20261215';verify='appmon-production-verify:20261215';created=False
report={'status':'RUNNING','production_accessed':False,'backup':json.loads((a.snapshot/'prepare-report.json').read_text())}
def run(cmd,stdin=None,check=True):
 x=subprocess.run(cmd,input=stdin,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
 if check and x.returncode:
  (work/'error.private').write_bytes(x.stderr);raise RuntimeError('Fixture command failed; secrets withheld: '+cmd[0])
 return x
def sql(q,db='rust_import'):return run(['docker','exec','-i',name,'psql','-X','-qAt','-v','ON_ERROR_STOP=1','-U','test','-d',db],q.encode()).stdout.decode().strip()
env={'DATABASE_URL':f'postgres://test:{password}@127.0.0.1:5432/rust_import','CONFIG_MASTER_KEY_B64':base64.b64encode(secrets.token_bytes(32)).decode(),'CONFIG_MASTER_KEY_ID':'local-validation','JWT_SIGNING_KEYS_JSON':json.dumps({'local':base64.b64encode(secrets.token_bytes(32)).decode()}),'JWT_ACTIVE_KID':'local','BACKUP_DIR':'/work/backups','APPMON_BACKUPS_ENABLED':'true','APPMON_MAINTENANCE':'1'}
f=work/'runtime.env';f.write_text(''.join(k+'='+v+'\n' for k,v in env.items()));(work/'backups').mkdir()
def cli(*args,image=backend,check=True):
 cmd=['docker','run','--rm','--platform','linux/amd64','--network','container:'+name,'--user','0:0','--read-only','--cap-drop','ALL','--security-opt','no-new-privileges','--env-file',str(f),'-e','APPMON_PRODUCTION_CONTINUITY_FIXTURE=1','-v',str(work)+':/work','-v',str(a.snapshot.resolve())+':/snapshot:ro',image,*args]
 return run(cmd,check=check)
def save(n,v):(a.output/n).write_text(json.dumps(v,indent=2)+'\n')
try:
 before_existing=run(['docker','ps','-aq']).stdout.decode().split()
 run(['docker','run','--platform','linux/amd64','-d','--name',name,'--network','none','-e','POSTGRES_USER=test','-e','POSTGRES_PASSWORD='+password,'-e','POSTGRES_DB=rust_import',PG,'postgres','-c','timescaledb.max_background_workers=0']);created=True
 for _ in range(120):
  if run(['docker','exec',name,'pg_isready','-U','test'],check=False).returncode==0:break
  time.sleep(.5)
 else:raise RuntimeError('DB readiness failed')
 cli('migrate');dry=json.loads(cli('import-legacy-stream','/snapshot/manifest.json','--dry-run').stdout.decode().strip().splitlines()[-1]);save('dry-run.json',dry)
 applied=json.loads(cli('import-legacy-stream','/snapshot/manifest.json','--apply').stdout.decode().strip().splitlines()[-1]);save('apply.json',applied)
 assert cli('import-legacy-stream','/snapshot/manifest.json','--apply',check=False).returncode!=0
 total=json.loads((a.snapshot/'manifest.json').read_text())['history_rows'];assert int(sql('SELECT count(*) FROM check_history'))==total
 # Stream every restored legacy column back out, compare canonical rows with timezone normalization.
 specs=json.loads((r/'import-schema.json').read_text());spec=next(t for t in specs if t['name']=='check_history');columns=','.join('"'+c['name']+'"' for c in spec['columns'])
 out=work/'restored-history.ndjson'
 with out.open('wb') as stream:
  subprocess.run(['docker','exec',name,'psql','-X','-qAt','-U','test','-d','rust_import','-c','SELECT row_to_json(h) FROM (SELECT '+columns+' FROM check_history ORDER BY id,checked_at) h'],stdout=stream,stderr=subprocess.PIPE,check=True)
 zones=json.loads((a.snapshot/'metadata.json').read_text())['naive_timezones']
 def normalize(row):
  for c in spec['columns']:
   if c['kind']=='TIMESTAMPTZ' and row[c['name']] is not None:
    dt=datetime.datetime.fromisoformat(row[c['name']].replace('Z','+00:00'))
    if dt.tzinfo is None:
     from zoneinfo import ZoneInfo
     dt=dt.replace(tzinfo=ZoneInfo(zones['check_history.'+c['name']]))
    row[c['name']]=dt.astimezone(datetime.timezone.utc).isoformat()
   if c['kind'] in ['DOUBLE PRECISION','FLOAT'] and row[c['name']] is not None:row[c['name']]=float(row[c['name']])
  return row
 count=0
 from itertools import zip_longest
 with (a.snapshot/'history.ndjson').open() as src,out.open() as dst:
  for x,y in zip_longest(src,dst):
   assert x is not None and y is not None,'history row count differs'
   assert normalize(json.loads(x))==normalize(json.loads(y)),'history row content differs'
   count+=1
 assert count==total
 sql((r/'legacy-latest-index.sql').read_text())
 hold=json.loads(sql("SELECT json_build_object('non_sent',count(*) FILTER(WHERE status IS DISTINCT FROM 'sent'),'held_non_sent',count(*) FILTER(WHERE status IS DISTINCT FROM 'sent' AND import_hold)) FROM alert_outbox"));assert hold['non_sent']==hold['held_non_sent']
 verified=json.loads(cli(image=verify).stdout.decode().strip().splitlines()[-1]);save('continuity-read.json',verified);assert verified['history_before_continuity']==total and verified['history_after_continuity']==total+1
 backup=json.loads(cli('backup-create').stdout.decode().strip().splitlines()[-1]);dest='appmon_restore_phase10_final'
 restored=json.loads(cli('backup-restore',backup['file'],dest,'--trusted-archive').stdout.decode().strip().splitlines()[-1]);save('rust-backup-restore.json',restored)
 assert restored['table_counts_and_checksums_match'] and restored['sequences_verified'] and restored['restore_audited']
 assert int(sql('SELECT count(*) FROM check_history',dest))==total+1
 assert cli('backup-restore',backup['file'],dest,'--trusted-archive',check=False).returncode!=0
 report.update(status='PASS_LOCAL_PRODUCTION_RESTORE',history_rows_compared=count,history_rows_after_new_observation=total+1,all_old_history_rows_match=True,duplicate_import_refused=True,outbox_hold=hold,restore_to_existing_db_refused=True,continuity=verified,backend_image_id=json.loads(run(['docker','image','inspect',backend]).stdout)[0]['Id'],existing_containers_unchanged=all(x in run(['docker','ps','-aq']).stdout.decode().split() for x in before_existing),platform='Linux AMD64 emulated on Mac; not a server benchmark')
except Exception as ex:
 report.update(status='FAIL',failure=str(ex));raise
finally:
 if created:run(['docker','rm','-fv',name],check=False)
 shutil.rmtree(work,ignore_errors=True)
 report['cleanup']={'owned_container_removed':run(['docker','ps','-aq','--filter','name=^/'+name+'$']).stdout.strip()==b'','private_runtime_and_rust_backups_removed':not work.exists()}
 save('result.json',report);print(json.dumps(report,indent=2))
