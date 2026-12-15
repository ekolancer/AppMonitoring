#!/usr/bin/env python3
"""Offline production package. Restores NetWatch into a new empty Rust database."""
import argparse,base64,hashlib,json,os,secrets,subprocess,time,urllib.request,tempfile
from history_integrity import compare_history
from pathlib import Path
os.umask(0o077)
ROOT=Path(__file__).resolve().parent
p=argparse.ArgumentParser(description=__doc__);p.add_argument('action',choices=['verify','load','init','setup','restore','start','stop','status','backup']);p.add_argument('--snapshot',type=Path);p.add_argument('--admin-username',default='admin');a=p.parse_args()
def run(cmd,capture=False):
 x=subprocess.run(cmd,cwd=ROOT,stdout=subprocess.PIPE if capture else None,stderr=subprocess.PIPE)
 if x.returncode:raise SystemExit('Operation failed. Services may remain stopped; data/key retained. Inspect local private logs, never paste secret environment.')
 return x.stdout.decode().strip() if capture else ''
def compose(*cmd,capture=False):return run(['docker','compose','--env-file',str(ROOT/'private/runtime.env'),'-p','appmon-prod','-f','compose.yaml',*cmd],capture)
def cli(*cmd,snapshot=None,capture=False):
 extra=['-v',str(snapshot.resolve())+':/import:ro'] if snapshot else []
 return compose('run','--rm','--no-deps','-T','-e','APPMON_MAINTENANCE=1',*extra,'backend',*cmd,capture=capture)
def sql(q):return compose('exec','-T','db','psql','-X','-qAt','-v','ON_ERROR_STOP=1','-U','appmon','-d','appmon','-c',q,capture=True)
def verify():
 m=json.loads((ROOT/'manifest.json').read_text())
 for name,h in m['files'].items():
  f=ROOT/name
  if f.is_symlink() or not f.is_file():raise SystemExit('Invalid package member: '+name)
  hsh=hashlib.sha256()
  with f.open('rb') as stream:
   for block in iter(lambda:stream.read(1048576),b''):hsh.update(block)
  d=hsh.hexdigest()
  if d!=h:raise SystemExit('Package checksum mismatch: '+name)
 print('Package verified')
if a.action=='verify':verify()
elif a.action=='load':verify();run(['docker','load','-i',str(ROOT/'images.tar')])
elif a.action=='init':
 verify()
 if (ROOT/'private/runtime.env').exists():raise SystemExit('Existing keys retained; initialization refused')
 if run(['docker','ps','-aq','--filter','label=com.docker.compose.project=appmon-prod'],True):raise SystemExit('Existing production namespace; initialization refused')
 private=ROOT/'private';private.mkdir(mode=0o700,exist_ok=True);private.chmod(0o700)
 password=secrets.token_hex(24);key=lambda:base64.b64encode(secrets.token_bytes(32)).decode()
 env={'APPMON_DB_PASSWORD':password,'DATABASE_URL':f'postgres://appmon:{password}@db:5432/appmon','JWT_SIGNING_KEYS_JSON':json.dumps({'production':key()},separators=(',',':')),'JWT_ACTIVE_KID':'production','CONFIG_MASTER_KEY_B64':key(),'CONFIG_MASTER_KEY_ID':'production','PASSWORD_HASH_POLICY':'bcrypt','ROLLBACK_WINDOW_CLOSED':'false','BACKUP_DIR':'/var/lib/appmon/backups','APPMON_BACKUPS_ENABLED':'true','BIND_ADDR':'0.0.0.0:8000','METRICS_BIND_ADDR':'0.0.0.0:9000','APPMON_BIND_IP':'127.0.0.1','APPMON_HTTP_PORT':'3223','APPMON_UI_RESTORE_ENABLED':'true'}
 (private/'runtime.env').write_text(''.join(k+'='+v+'\n' for k,v in env.items()));print('Keys created once in private/runtime.env; no service started')
elif a.action=='setup':
 verify()
 if (ROOT/'private/installed.json').exists():raise SystemExit('Existing installation retained; setup refused')
 import getpass
 password=os.environ.get('BOOTSTRAP_ADMIN_PASSWORD') or getpass.getpass('Password admin awal (minimal 12 karakter): ')
 compose('up','-d','--wait','db');cli('migrate')
 if int(sql('SELECT count(*) FROM users')) or int(sql('SELECT count(*) FROM monitored_domains')):raise SystemExit('Setup requires an empty destination; existing data retained')
 bootstrap_env=dict(os.environ,BOOTSTRAP_ADMIN_USERNAME=a.admin_username,BOOTSTRAP_ADMIN_PASSWORD=password)
 cmd=['docker','compose','--env-file',str(ROOT/'private/runtime.env'),'-p','appmon-prod','-f','compose.yaml','run','--rm','--no-deps','-T','-e','BOOTSTRAP_ADMIN_USERNAME','-e','BOOTSTRAP_ADMIN_PASSWORD','backend','bootstrap-admin']
 result=subprocess.run(cmd,cwd=ROOT,env=bootstrap_env,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
 if result.returncode:raise SystemExit('Bootstrap failed; password must meet policy. No credential printed')
 sql("INSERT INTO app_config(key,value) VALUES('telegram_alerts_enabled','false'),('auto_backup_enabled','false'),('auto_backup_on_startup','false') ON CONFLICT(key) DO UPDATE SET value='false'; UPDATE config_state SET revision=revision+1;")
 compose('run','--rm','--no-deps','-T','--user','0:0','--cap-add','CHOWN','--entrypoint','chown','backend','65532:65532','/var/lib/appmon/backups')
 (ROOT/'private/installed.json').write_text(json.dumps({'setup_complete':True,'import_complete':False,'ui_restore_enabled':True},indent=2)+'\n')
 print('Setup complete. Run start, sign in, then Backup & pemulihan → Pulihkan backup NetWatch. No NetWatch service changed')
elif a.action=='restore':
 verify()
 if not a.snapshot:raise SystemExit('--snapshot required: prepared NetWatch stream directory')
 if (ROOT/'private/installed.json').exists():raise SystemExit('Restore to installed destination refused; use a new destination to retain existing history')
 active=compose('ps','--status','running','--services',capture=True).splitlines()
 if any(s in active for s in ['backend','frontend']):raise SystemExit('Stop this Rust namespace before restoring')
 compose('up','-d','--wait','db');cli('migrate')
 cli('import-legacy-stream','/import/manifest.json','--dry-run',snapshot=a.snapshot)
 applied=json.loads(cli('import-legacy-stream','/import/manifest.json','--apply',snapshot=a.snapshot,capture=True).splitlines()[-1])
 expected=json.loads((a.snapshot/'manifest.json').read_text())['history_rows'];actual=int(sql('SELECT count(*) FROM check_history'));assert expected==actual
 spec=next(t for t in json.loads((ROOT/'import-schema.json').read_text()) if t['name']=='check_history')
 columns=','.join('"'+c['name']+'"' for c in spec['columns'])
 with tempfile.TemporaryDirectory(prefix='verify-history-',dir=ROOT/'private') as scratch:
  target=Path(scratch)/'history.ndjson'
  with target.open('wb') as stream:
   subprocess.run(['docker','compose','--env-file',str(ROOT/'private/runtime.env'),'-p','appmon-prod','-f','compose.yaml','exec','-T','db','psql','-X','-qAt','-v','ON_ERROR_STOP=1','-U','appmon','-d','appmon','-c','SELECT row_to_json(h) FROM (SELECT '+columns+' FROM check_history ORDER BY id,checked_at) h'],cwd=ROOT,stdout=stream,stderr=subprocess.PIPE,check=True)
  assert compare_history(a.snapshot,target,ROOT/'import-schema.json')==expected
 sql((ROOT/'legacy-latest-index.sql').read_text())
 # Retain imported sender holds; prevent an immediate inherited backup at first startup.
 sql("UPDATE app_config SET value='false' WHERE key IN ('telegram_alerts_enabled','auto_backup_on_startup'); UPDATE config_state SET revision=revision+1;")
 compose('run','--rm','--no-deps','-T','--user','0:0','--cap-add','CHOWN','--entrypoint','chown','backend','65532:65532','/var/lib/appmon/backups')
 result={'history_rows':actual,'history_content_verified':True,'import_complete':True,'workers_started':False,'sender_enabled':False,'source':json.loads((a.snapshot/'prepare-report.json').read_text())}
 (ROOT/'private/installed.json').write_text(json.dumps(result,indent=2)+'\n');(ROOT/'private/import-report.json').write_text(json.dumps(applied,indent=2)+'\n');print(json.dumps(result))
elif a.action=='start':
 verify()
 if not (ROOT/'private/installed.json').exists():raise SystemExit('Restore/validation required before workers start')
 compose('up','-d','--wait','db','backend','frontend');print('Started Rust namespace only; this command never stops NetWatch. Inspect configured internal IP/port readiness.')
elif a.action=='stop':compose('stop','frontend','backend')
elif a.action=='status':compose('ps')
elif a.action=='backup':
 compose('stop','frontend','backend')
 try:
  report=json.loads(cli('backup-create',capture=True).splitlines()[-1]);(ROOT/'private/latest-backup.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps(report))
 finally:print('Workers left stopped to preserve explicit single-writer control; run start when appropriate')
