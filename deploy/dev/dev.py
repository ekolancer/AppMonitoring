#!/usr/bin/env python3
"""Persistent single-server dev deployment. Never removes database volumes."""
import argparse,base64,hashlib,json,os,secrets,subprocess,time,urllib.request
from pathlib import Path
ROOT=Path(__file__).resolve().parent
os.umask(0o077)
def run(args,capture=False):
 p=subprocess.run(args,cwd=ROOT,stdout=subprocess.PIPE if capture else None,stderr=subprocess.PIPE if capture else None)
 if p.returncode:raise SystemExit('Operation failed; inspect local container logs. No credentials printed by installer.')
 return p.stdout.decode() if capture else ''
def compose(*args,capture=False):return run(['docker','compose','--env-file',str(ROOT/'private/runtime.env'),'-p','appmon-dev','-f','compose.yaml',*args],capture)
def verify():
 m=json.loads((ROOT/'manifest.json').read_text())
 for name,expected in m['files'].items():
  p=ROOT/name
  if p.is_symlink() or not p.is_file():raise SystemExit('Missing or symlink package member: '+name)
  h=hashlib.sha256()
  with p.open('rb') as f:
   for b in iter(lambda:f.read(1048576),b''):h.update(b)
  if h.hexdigest()!=expected:raise SystemExit('Checksum mismatch: '+name)
 print('Package checksums verified')
def cli(*args,capture=False):
 extra=['--user',f'{os.getuid()}:{os.getgid()}','-v',str(ROOT/'data')+':/import:ro'] if args and args[0]=='import-legacy-stream' else []
 return compose('run','--rm','--no-deps','-T','-e','APPMON_MAINTENANCE=1',*extra,'backend',*args,capture=capture)
def sql(q):
 return run(['docker','compose','--env-file',str(ROOT/'private/runtime.env'),'-p','appmon-dev','-f','compose.yaml','exec','-T','db','psql','-X','-qAt','-v','ON_ERROR_STOP=1','-U','appmon','-d','appmon','-c',q],True).strip()
def start():
 if not (ROOT/'private/installed.json').exists():raise SystemExit('Install has not completed; do not start workers before import validation.')
 compose('up','-d','db','backend','frontend')
 for _ in range(120):
  try:
   with urllib.request.urlopen('http://127.0.0.1:3223/api/health/ready',timeout=3) as r:
    if r.status==200:print('Ready: http://127.0.0.1:3223 (use SSH tunnel from your computer)');return
  except Exception:time.sleep(1)
 raise SystemExit('Readiness timeout; data retained. Run python3 dev.py logs')
def install():
 verify()
 if (ROOT/'private/runtime.env').exists():raise SystemExit('Existing installation detected; use start/status. Never overwrite keys or re-import automatically.')
 if run(['docker','ps','-aq','--filter','label=com.docker.compose.project=appmon-dev'],True).strip():raise SystemExit('Existing appmon-dev containers found; choose existing deployment, do not overwrite.')
 run(['docker','compose','version'])
 run(['docker','load','-i',str(ROOT/'images.tar')])
 private=ROOT/'private';private.mkdir(mode=0o700,exist_ok=True);private.chmod(0o700)
 password=secrets.token_hex(24)
 b64=lambda:base64.b64encode(secrets.token_bytes(32)).decode()
 env={'APPMON_DB_PASSWORD':password,'DATABASE_URL':f'postgres://appmon:{password}@db:5432/appmon','JWT_SIGNING_KEYS_JSON':json.dumps({'dev':b64()},separators=(',',':')),'JWT_ACTIVE_KID':'dev','CONFIG_MASTER_KEY_B64':b64(),'CONFIG_MASTER_KEY_ID':'dev','PASSWORD_HASH_POLICY':'bcrypt','ROLLBACK_WINDOW_CLOSED':'false','BACKUP_DIR':'/var/lib/appmon/backups','APPMON_BACKUPS_ENABLED':'true','BIND_ADDR':'0.0.0.0:8000','METRICS_BIND_ADDR':'0.0.0.0:9000'}
 (private/'runtime.env').write_text(''.join(k+'='+v+'\n' for k,v in env.items()));(private/'runtime.env').chmod(0o600)
 compose('up','-d','db')
 for _ in range(120):
  p=subprocess.run(['docker','compose','--env-file',str(private/'runtime.env'),'-p','appmon-dev','-f','compose.yaml','exec','-T','db','pg_isready','-h','127.0.0.1','-U','appmon'],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,cwd=ROOT)
  if p.returncode==0:break
  time.sleep(1)
 else:raise SystemExit('Database readiness timeout; preserve private/runtime.env for recovery')
 cli('migrate')
 cli('import-legacy-stream','/import/manifest.json','--dry-run')
 cli('import-legacy-stream','/import/manifest.json','--apply')
 # Only the DEV copy is changed; the imported archive and original backup remain intact.
 sql("UPDATE app_config SET value='false' WHERE key IN ('telegram_alerts_enabled','auto_backup_on_startup'); UPDATE app_config SET value='{\"private_target_allowlist\":[]}' WHERE key='network_policy'; UPDATE config_state SET revision=revision+1;")
 count=int(sql('SELECT count(*) FROM check_history'))
 if count!=570670:raise SystemExit('History count mismatch; workers not started')
 compose('run','--rm','--no-deps','-T','--user','0:0','--cap-add','CHOWN','--entrypoint','chown','backend','65532:65532','/var/lib/appmon/backups')
 (private/'installed.json').write_text(json.dumps({'history_rows':count,'import_complete':True,'phase':10,'production':False}))
 start()
def backup():
 compose('stop','frontend','backend')
 try:
  report=json.loads(cli('backup-create',capture=True).strip().splitlines()[-1])
  (ROOT/'private/latest-backup.json').write_text(json.dumps(report,indent=2)+'\n')
  print(json.dumps(report))
 finally:start()
def drill():
 compose('stop','frontend','backend')
 try:
  report=json.loads(cli('backup-create',capture=True).strip().splitlines()[-1]);dest='appmon_restore_dev_'+str(int(time.time()))
  restored=json.loads(cli('backup-restore',report['file'],dest,'--trusted-archive',capture=True).strip().splitlines()[-1])
  if not all(restored.get(k) for k in ['table_counts_and_checksums_match','sequences_verified','restore_audited']):raise SystemExit('Restore drill validation failed')
  result={'destination':dest,'source_database_unchanged':True,'restore_report':restored,'phase':10}
  (ROOT/'private/restore-drill.json').write_text(json.dumps(result,indent=2)+'\n');print(json.dumps(result))
 finally:start()
p=argparse.ArgumentParser();p.add_argument('action',choices=['verify','install','start','stop','status','logs','backup','drill']);a=p.parse_args()
if a.action=='verify':verify()
elif a.action=='install':install()
elif a.action=='start':start()
elif a.action=='stop':compose('stop')
elif a.action=='status':compose('ps')
elif a.action=='logs':compose('logs','--tail','80','backend','frontend')
elif a.action=='backup':backup()
elif a.action=='drill':drill()
