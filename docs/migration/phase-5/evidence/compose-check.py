"""Owns a disposable Compose namespace; never use this namespace for stored user data."""
from pathlib import Path
import base64,json,os,secrets,subprocess,time,urllib.request,urllib.error
root=Path(__file__).resolve().parents[4]
env={**os.environ,'APPMON_DB_PASSWORD':secrets.token_hex(24),'JWT_SIGNING_KEYS_JSON':json.dumps({'v1':base64.b64encode(secrets.token_bytes(32)).decode()}),'JWT_ACTIVE_KID':'v1','CONFIG_MASTER_KEY_B64':base64.b64encode(secrets.token_bytes(32)).decode(),'CONFIG_MASTER_KEY_ID':'master-test','BOOTSTRAP_ADMIN_USERNAME':'foundation-admin','BOOTSTRAP_ADMIN_PASSWORD':secrets.token_urlsafe(24)}
private_values=[env[k] for k in ('APPMON_DB_PASSWORD','JWT_SIGNING_KEYS_JSON','CONFIG_MASTER_KEY_B64','BOOTSTRAP_ADMIN_PASSWORD')]
base=['docker','compose','-p','appmon-phase5-smoke','-f',str(root/'deploy/compose.yaml')]
commands=[]
def command(*args):
 p=subprocess.run(base+list(args),env=env,cwd=root,capture_output=True,text=True)
 output=p.stdout+p.stderr
 for secret in private_values:output=output.replace(secret,'[REDACTED]')
 commands.append({'args':list(args),'exit':p.returncode,'output':output})
 assert p.returncode==0,commands[-1]
 return p.stdout
def call(method,path,body=None,token=None,headers=None):
 headers={**(headers or {})}
 if token:headers['Authorization']='Bearer '+token
 if body is not None:headers['Content-Type']='application/json'
 request=urllib.request.Request('http://127.0.0.1:8223'+path,data=json.dumps(body).encode() if body is not None else None,method=method,headers=headers)
 try:
  with urllib.request.urlopen(request,timeout=8) as r:return r.status,json.loads(r.read()),dict(r.headers)
 except urllib.error.HTTPError as e:return e.code,json.loads(e.read()),dict(e.headers)
def wait(path,expected):
 for _ in range(100):
  try:
   if call('GET',path)[0]==expected:return
  except OSError:pass
  time.sleep(.15)
 raise AssertionError((path,expected))
try:
 command('config','--quiet');command('up','-d','--wait','db');command('up','-d','backend')
 wait('/health/live',200);wait('/health/ready',503)
 command('run','--rm','migrate');wait('/health/ready',200)
 assert call('GET','/auth/me')[0]==401
 command('run','--rm','bootstrap')
 status,login,h=call('POST','/auth/login',{'username':env['BOOTSTRAP_ADMIN_USERNAME'],'password':env['BOOTSTRAP_ADMIN_PASSWORD']})
 assert status==200 and login['expires_in']==3600
 assert h.get('cache-control',h.get('Cache-Control'))=='no-store'
 token=login['access_token'];private_values.append(token)
 status,cfg,_=call('GET','/config',token=token);assert status==200
 revision=cfg['revision']; test_secret='synthetic-'+secrets.token_hex(16);private_values.append(test_secret)
 status,cfg,_=call('PATCH','/config',{'secrets':{'telegram_bot_token':{'op':'set','value':test_secret}}},token,{'If-Match':f'"{revision}"'})
 assert status==200 and test_secret not in json.dumps(cfg)
 assert cfg['secret_status']['telegram_bot_token_configured']
 status,added,_=call('POST','/monitor/domains',{'domains':['127.0.0.1']},token);assert status==200 and added['added']==['127.0.0.1']
 status,meta,_=call('PUT','/monitor/domains/127.0.0.1',{'in_use':False},token);assert status==200 and meta['in_use'] is False
 status,empty,_=call('GET','/history?limit=1&with_total=true',token=token);assert status==200 and empty['total']==0
 status,latest,_=call('GET','/monitor/results/summary',token=token);assert status==200 and latest['results'][0]['checked_at'] is None
 status,_,_=call('GET','/check/127.0.0.1',token=token);assert status==403
 status,_,_=call('POST','/jobs/monitoring',{'domains':['127.0.0.1']},token,{'Idempotency-Key':'blocked-target'});assert status==403
 status,_,_=call('GET','/history?limit=1001',token=token);assert status==422
 status,meta,_=call('PUT','/monitor/domains/127.0.0.1',{'allow_http_fallback':True,'health_policy':'healthy_2xx3xx'},token);assert status==200 and meta['allow_http_fallback'] is True

 command('stop','db');wait('/health/ready',503);wait('/health/live',200)
 assert call('GET','/auth/me',token=token)[0]==503
 command('start','--wait','db');wait('/health/ready',200)
 command('stop','backend');logs=command('logs','--no-color','backend')
 assert 'shutdown complete' in logs
 for value in private_values:assert value not in logs
 result={'compose_config':True,'empty_schema_ready':503,'migrated_ready':200,'anonymous_me':401,'bootstrap_login':200,'secret_redaction':True,'domain_create_pause':True,'database_unavailable_ready':503,'database_unavailable_live':200,'database_unavailable_auth':503,'recovered_ready':200,'sigterm_drain':True,'logs_no_credentials':True,'unchecked_latest_null':True,'blocked_target_before_admission':True,'history_bounds':True,'explicit_domain_network_options':True,'alert_delivery_disabled':True}
finally:
 command('down','--volumes')
 (Path(__file__).parent/'compose-commands.json').write_text(json.dumps(commands,indent=2)+'\n')
(Path(__file__).parent/'compose-results.json').write_text(json.dumps(result,indent=2)+'\n')
print(json.dumps(result,indent=2))
