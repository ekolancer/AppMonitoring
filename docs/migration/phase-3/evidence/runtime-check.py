"""Native CLI + HTTP rehearsal using only explicitly named disposable phase3_ databases."""
from pathlib import Path
import base64,json,os,secrets,signal,stat,subprocess,time,urllib.request,urllib.error
root=Path(__file__).resolve().parents[4]; out=Path(__file__).parent
exe=root/'target/debug/app-mon-backend'
env={**os.environ,'JWT_SIGNING_KEYS_JSON':json.dumps({'v1':base64.b64encode(secrets.token_bytes(32)).decode()}),'JWT_ACTIVE_KID':'v1','CONFIG_MASTER_KEY_B64':base64.b64encode(secrets.token_bytes(32)).decode(),'CONFIG_MASTER_KEY_ID':'master-test','BIND_ADDR':'127.0.0.1:58223','METRICS_BIND_ADDR':'127.0.0.1:59223'}
env['DATABASE_URL']=os.environ['TEST_RUNTIME_DATABASE_URL'];env['LEGACY_DATABASE_URL']=os.environ['TEST_LEGACY_DATABASE_URL']
from urllib.parse import urlsplit
assert all(urlsplit(env[key]).path.startswith('/phase3_') for key in ['DATABASE_URL','LEGACY_DATABASE_URL'])
commands=[]
def command(*args,expect=0,extra=None):
 p=subprocess.run([exe,*args],env={**env,**(extra or {})},capture_output=True,text=True)
 commands.append({'operation':args[0] if args else 'serve','exit':p.returncode})
 assert p.returncode==expect,(args[0] if args else 'serve',p.returncode,p.stdout,p.stderr)
 return p
fixture=root/'backend/tests/fixtures/legacy-snapshot.json'
decisions=command('import-legacy',str(fixture),'--dry-run',extra={'DATABASE_URL':''})
report=json.loads(decisions.stdout);assert report['applied'] is False and len(report['table_counts'])==15
command('migrate')
# Export readonly source fixture, then import that exact captured snapshot.
export_path=Path('/private/tmp')/('phase3-export-'+secrets.token_hex(8)+'.json')
mapping_path=Path('/private/tmp')/('phase3-timezones-'+secrets.token_hex(8)+'.json')
mapping_path.write_text(json.dumps(json.loads(fixture.read_text())['naive_timezones']))
try:
 command('export-legacy',str(export_path),str(mapping_path))
 assert stat.S_IMODE(export_path.stat().st_mode)==0o600
 assert json.loads(export_path.read_text())['format_version']==1
 command('import-legacy',str(export_path),'--dry-run')
 imported=command('import-legacy',str(export_path),'--apply')
 imported_report=json.loads(imported.stdout);assert imported_report['applied']
 command('import-legacy',str(export_path),'--apply',expect=1)
finally:
 export_path.unlink(missing_ok=True);mapping_path.unlink(missing_ok=True)
locker=None
if os.environ.get('TEST_DATABASE_CONTAINER'):
 database=urlsplit(env['DATABASE_URL']).path[1:]
 locker=subprocess.Popen(['docker','exec',os.environ['TEST_DATABASE_CONTAINER'],'psql','-U','test','-d',database,'-Atq','-v','ON_ERROR_STOP=1','-c',"SET application_name='phase3-startup-lock'; BEGIN; LOCK TABLE app_config IN ACCESS EXCLUSIVE MODE; SELECT pg_sleep(8); COMMIT"],stdout=subprocess.DEVNULL,stderr=subprocess.PIPE,text=True)
 for _ in range(30):
  held=subprocess.check_output(['docker','exec',os.environ['TEST_DATABASE_CONTAINER'],'psql','-U','test','-d',database,'-Atqc',"SELECT count(*) FROM pg_locks l JOIN pg_stat_activity a ON a.pid=l.pid WHERE a.application_name='phase3-startup-lock' AND l.mode='AccessExclusiveLock' AND l.granted AND l.relation='app_config'::regclass"],text=True,timeout=5).strip()
  if held=='1':break
  if locker.poll() is not None:raise AssertionError('lock setup failed')
  time.sleep(.05)
 else:raise AssertionError('lock setup timed out')
log=(out/'runtime.log').open('w');start_server=time.monotonic();proc=subprocess.Popen([exe],env=env,stdout=log,stderr=log)
def call(method,path,body=None,token=None,headers=None,port=58223):
 headers={**(headers or {})}
 if token:headers['Authorization']='Bearer '+token
 if body is not None:headers['Content-Type']='application/json'
 req=urllib.request.Request(f'http://127.0.0.1:{port}'+path,data=json.dumps(body).encode() if body is not None else None,method=method,headers=headers)
 try:
  with urllib.request.urlopen(req,timeout=8) as r:return r.status,r.read().decode(),dict(r.headers)
 except urllib.error.HTTPError as e:return e.code,e.read().decode(),dict(e.headers)
try:
 if locker:
  for _ in range(100):
   try:
    if call('GET','/health/live')[0]==200:break
   except OSError:pass
   time.sleep(.05)
  else:raise AssertionError('liveness blocked by database lock')
  assert time.monotonic()-start_server<4.5
  assert call('GET','/health/ready')[0]==503
  assert locker.wait(timeout=10)==0
 for _ in range(100):
  try:
   if call('GET','/health/ready')[0]==200:break
  except OSError:pass
  if proc.poll() is not None:raise AssertionError('server exited')
  time.sleep(.1)
 else:raise AssertionError('readiness failed')
 status,body,headers=call('POST','/auth/login',{'username':'legacy-admin','password':'Legacy-Fixture-Password!'})
 assert status==200,(status,body);token=json.loads(body)['access_token']
 assert headers.get('cache-control',headers.get('Cache-Control'))=='no-store'
 assert call('GET','/auth/me',token=token)[0]==200
 status,body,_=call('GET','/config',token=token);config=json.loads(body);assert status==200
 revision=config['revision'];secret='fixture-new-secret-'+secrets.token_hex(8)
 status,body,_=call('PATCH','/config',{'secrets':{'telegram_bot_token':{'op':'set','value':secret}}},token,{'If-Match':f'"{revision}"'})
 assert status==200 and secret not in body
 assert 'app_mon_config_applied_revision' in call('GET','/metrics',port=59223)[1]
 proc.send_signal(signal.SIGTERM);started=time.monotonic();assert proc.wait(timeout=32)==0;elapsed=time.monotonic()-started
finally:
 if proc.poll() is None:proc.kill();proc.wait()
 log.close()
logs=(out/'runtime.log').read_text()
for forbidden in [token,secret,'Legacy-Fixture-Password!',env['CONFIG_MASTER_KEY_B64'],'synthetic-import-bot-token']:
 assert forbidden not in logs
for line in logs.splitlines():json.loads(line)
result={'dry_run_without_database':True,'startup_liveness_with_locked_config':bool(locker),'readonly_legacy_export':True,'snapshot_permissions':'0600','source_tables':len(report['table_counts']),'import_committed':True,'repeat_import_refused':True,'legacy_password_login':200,'encrypted_config_api':200,'metrics_applied_revision':True,'sigterm_exit':proc.returncode,'sigterm_seconds':elapsed,'logs_no_secrets':True}
(out/'runtime-results.json').write_text(json.dumps(result,indent=2)+'\n');(out/'runtime-commands.json').write_text(json.dumps(commands,indent=2)+'\n');print(json.dumps(result,indent=2))
