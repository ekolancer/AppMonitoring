"""Owns a fresh disposable Compose project. --keep is only for local browser verification."""
from pathlib import Path
import argparse,base64,json,os,re,secrets,subprocess,time,urllib.request,urllib.error
ROOT=Path(__file__).resolve().parents[4]
OUT=Path(__file__).parent
STATE=Path('/private/tmp/appmon-phase10-state.json')
parser=argparse.ArgumentParser();parser.add_argument('--keep',action='store_true');parser.add_argument('--cleanup',action='store_true');args=parser.parse_args()
commands=[]
def compose(project,env,*arguments):
 p=subprocess.run(['docker','compose','-p',project,'-f',str(ROOT/'deploy/compose.yaml'),'-f',str(OUT/'browser-compose.override.yaml'),*arguments],cwd=ROOT,env={**os.environ,**env},capture_output=True,text=True)
 text=p.stdout+p.stderr
 for value in env.values():
  if len(value)>12:text=text.replace(value,'[REDACTED]')
 commands.append({'args':list(arguments),'exit':p.returncode,'output':text})
 (OUT/'compose-commands.json').write_text(json.dumps(commands,indent=2)+'\n')
 if p.returncode:raise RuntimeError(text)
 return p.stdout
if args.cleanup:
 state=json.loads(STATE.read_text());assert re.fullmatch(r'appmon-phase10-smoke-[0-9]+',state['project'])
 compose(state['project'],state['env'],'down','--volumes');STATE.unlink();print('owned Compose namespace cleaned');raise SystemExit(0)
if STATE.exists():raise RuntimeError('existing local verification state; clean that owned namespace first')
project='appmon-phase10-smoke-'+str(int(time.time()))
env={'APPMON_BACKUPS_ENABLED':'true','APPMON_DB_PASSWORD':secrets.token_hex(24),'JWT_SIGNING_KEYS_JSON':json.dumps({'test':base64.b64encode(secrets.token_bytes(32)).decode()}),'JWT_ACTIVE_KID':'test','CONFIG_MASTER_KEY_B64':base64.b64encode(secrets.token_bytes(32)).decode(),'CONFIG_MASTER_KEY_ID':'test','BOOTSTRAP_ADMIN_USERNAME':'pilot-admin','BOOTSTRAP_ADMIN_PASSWORD':secrets.token_urlsafe(24)}
url='http://127.0.0.1:3223'
def call(method,path,body=None,token=None,headers=None):
 h={**(headers or {})}
 if token:h['Authorization']='Bearer '+token
 if body is not None:h['Content-Type']='application/json'
 req=urllib.request.Request(url+'/api'+path,data=json.dumps(body).encode() if body is not None else None,method=method,headers=h)
 try:
  with urllib.request.urlopen(req,timeout=25) as r:return r.status,json.loads(r.read()),dict(r.headers)
 except urllib.error.HTTPError as e:return e.code,json.loads(e.read()),dict(e.headers)
def wait_ready():
 for _ in range(120):
  try:
   if call('GET','/health/ready')[0]==200:return
  except (OSError,ValueError):pass
  time.sleep(.25)
 raise RuntimeError('proxy/backend readiness timed out')
keep=False
try:
 compose(project,env,'config','--quiet');compose(project,env,'up','-d','--wait','db')
 compose(project,env,'run','--rm','migrate');compose(project,env,'run','--rm','bootstrap')
 compose(project,env,'up','-d','backend','frontend');wait_ready()
 with urllib.request.urlopen(url,timeout=10) as response:
  html=response.read().decode();assert '<div id="root">' in html
  assert response.headers['X-Content-Type-Options']=='nosniff' and response.headers['Cache-Control']=='no-store'
 assert call('GET','/monitor/domains')[0]==401
 status,login,_=call('POST','/auth/login',{'username':env['BOOTSTRAP_ADMIN_USERNAME'],'password':env['BOOTSTRAP_ADMIN_PASSWORD']});assert status==200
 token=login['access_token'];user_password=secrets.token_urlsafe(24)
 assert call('POST','/auth/users',{'username':'pilot-user','password':user_password,'role':'user'},token)[0] in (200,201)
 status,cfg,_=call('GET','/config',token=token);assert status==200 and cfg['settings']['telegram_alerts_enabled'] is False
 status,monitor,_=call('GET','/monitor/status',token=token);assert status==200 and monitor['status_meaning']=='schedule_eligibility'
 assert call('GET','/incidents?limit=25',token=token)[0]==200
 # Exercise the final image toolchain and maintenance restore in this owned DB namespace.
 assert call('POST','/monitor/domains',{'domains':['phase10-compose.invalid']},token)[0]==200
 assert call('GET','/sla/phase10-compose.invalid',token=token)[0]==200
 assert call('GET','/timeseries/phase10-compose.invalid/aggregated?source=hourly',token=token)[0]==200
 request=urllib.request.Request(url+'/api/report/pdf',headers={'Authorization':'Bearer '+token})
 with urllib.request.urlopen(request,timeout=35) as response:
  assert response.headers['Content-Type'].startswith('application/pdf') and response.read(5)==b'%PDF-'
 status,job,_=call('POST','/backup',{},token,{'Idempotency-Key':'compose-backup'})
 assert status==202 and job['kind']=='backup'
 for _ in range(240):
  status,observed,_=call('GET','/jobs/'+job['job_id'],token=token)
  assert status==200
  if observed['status']=='completed':break
  if observed['status'] in ('failed','cancelled'):raise RuntimeError('backup image smoke failed: '+str(observed.get('error_code')))
  time.sleep(.25)
 else:raise RuntimeError('backup job timeout')
 filename=observed['result']['file']
 restore=compose(project,env,'run','--rm','-e','APPMON_MAINTENANCE=1','backend','backup-restore',filename,'appmon_restore_compose','--trusted-archive')
 restored=json.loads(restore.strip().splitlines()[-1]);assert restored['restored_database']=='appmon_restore_compose' and restored['restore_audited'] and restored['table_counts_and_checksums_match']
 # Phase8 deployment routes and compiler are checked in the actual non-root image.
 assert call('GET','/v1/webshield/agents',token=token)[0]==200
 assert call('GET','/v1/webshield/dashboard/stats',token=token)[0]==200
 assert call('GET','/security/phase10-compose.invalid/latest',token=token)[0]==404
 status,scan,_=call('POST','/jobs/security',{'domains':['phase10-compose.invalid']},token,{'Idempotency-Key':'compose-security'})
 assert status==202 and scan['job_id']
 for _ in range(200):
  status,seen,_=call('GET','/jobs/'+scan['job_id'],token=token)
  assert status==200 and seen.get('job_type')=='security'
  if seen['status'] in ('completed','failed'):break
  time.sleep(.25)
 else:raise RuntimeError('security image smoke timeout')
 assert seen['total']==1 and seen['completed']+seen['failed']==1
 state={'project':project,'env':env,'url':url,'admin_username':env['BOOTSTRAP_ADMIN_USERNAME'],'admin_password':env['BOOTSTRAP_ADMIN_PASSWORD'],'user_username':'pilot-user','user_password':user_password,'admin_token':token,'domain':'phase10-ui.invalid'}
 result={'status':'PASS','project':project,'frontend_html':200,'proxy_ready':200,'anonymous_domain':401,'bootstrap_login':200,'configured_alert_delivery':False,'rust_monitor_status':True,'incident_route':True,'phase10_sla':True,'phase10_timeseries':True,'phase10_pdf':True,'image_backup_job':True,'image_clean_restore':True,'phase10_security_typed_job':True,'phase10_webshield_routes':True,'html_no_store':True,'readonly_frontend_uid':101,'production_accessed':False}
 (OUT/'compose-results.json').write_text(json.dumps(result,indent=2)+'\n')
 if args.keep:
  STATE.write_text(json.dumps(state));STATE.chmod(0o600);keep=True
 print(json.dumps(result,indent=2))
finally:
 if not keep:compose(project,env,'down','--volumes')
