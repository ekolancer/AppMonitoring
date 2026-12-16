import os
import json,urllib.request,urllib.error,time,secrets,subprocess,hashlib
from pathlib import Path
root=Path(os.environ.get('APPMON_UI_TEST_ROOT','/tmp/appmon-ui-restore'));private=root/'install/private';login=json.loads((private/'browser-login.json').read_text());base='http://127.0.0.1:39223/api'
def request(path,body=None,token=None,headers=None):
 h={'Content-Type':'application/json'};h.update(headers or {})
 if token:h['Authorization']='Bearer '+token
 payload=json.dumps(body).encode() if isinstance(body,dict) else body
 req=urllib.request.Request(base+path,data=payload,headers=h,method='POST' if body is not None else 'GET')
 try:
  with urllib.request.urlopen(req,timeout=30) as x:return x.status,json.loads(x.read())
 except urllib.error.HTTPError as x:return x.code,json.loads(x.read())
checks={}
for _ in range(60):
 try:
  if request('/health/ready')[0]==200:break
 except Exception:pass
 time.sleep(1)
status,auth=request('/auth/login',login);assert status==200;admin=auth['access_token']
status,v=request('/auth/users',{'username':'local_restore_viewer','password':secrets.token_urlsafe(24),'role':'user'},admin);assert status in [200,201,409]
# Mint a scoped user JWT using the local fixture's signing key; no source password is touched.
import base64,hmac
secret=dict(x.split('=',1) for x in (private/'runtime.env').read_text().splitlines());kid=secret['JWT_ACTIVE_KID'];key=base64.b64decode(json.loads(secret['JWT_SIGNING_KEYS_JSON'])[kid])
row=json.loads(subprocess.check_output(['docker','exec','appmon-restore-test-db-1','psql','-X','-qAt','-U','appmon','-d','appmon','-c',"SELECT json_build_object('sub',username,'user_id',user_id,'role',role,'auth_revision',auth_revision) FROM users WHERE username='local_restore_viewer'"]).decode())
row.update(iat=int(time.time()),exp=int(time.time())+3600,iss='app-mon-rust',aud='app-mon-dashboard')
def enc(x):return base64.urlsafe_b64encode(json.dumps(x,separators=(',',':')).encode()).rstrip(b'=')
signed=enc({'alg':'HS256','typ':'JWT','kid':kid})+b'.'+enc(row);viewer=(signed+b'.'+base64.urlsafe_b64encode(hmac.new(key,signed,hashlib.sha256).digest()).rstrip(b'=')).decode()
headers={'Content-Type':'application/octet-stream','X-Backup-Filename':'netwatch-backup-20261215-065330.dump','X-Backup-Trusted':'true'}
checks['unauthenticated_rejected']=request('/backup/netwatch',b'PGDMPbroken',headers=headers)[0]==401
checks['non_admin_rejected']=request('/backup/netwatch',b'PGDMPbroken',viewer,headers)[0]==403
checks['trust_confirmation_required']=request('/backup/netwatch',b'PGDMPbroken',admin,dict(headers,**{'X-Backup-Trusted':'false'}))[0]==400
checks['wrong_magic_rejected']=request('/backup/netwatch',b'NOT A DUMP',admin,headers)[0]==400
status,job=request('/backup/netwatch',b'PGDMPbroken',admin,headers);assert status==202
for _ in range(90):
 status,job=request('/backup/netwatch/'+job['job_id'],token=admin)
 if job['phase']=='failed':break
 time.sleep(1)
checks['broken_archive_failed_safely']=job['phase']=='failed'
checks['failed_restore_activation_rejected']=request('/backup/netwatch/'+job['job_id']+'/activate',{'confirmed':True},admin)[0]==409
count=subprocess.check_output(['docker','exec','appmon-restore-test-db-1','psql','-X','-qAt','-U','appmon','-d','appmon','-c','SELECT count(*) FROM check_history']).decode().strip()
checks['existing_history_untouched']=count=='1'
checks['no_active_pointer_on_failure']=subprocess.run(['docker','exec','appmon-restore-test-backend-1','test','-e','/var/lib/appmon/backups/ui-active-database.json'],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL).returncode!=0
checks['retry_unblocked_after_failure']=request('/backup/netwatch',token=admin)[1]['job'] is None
assert all(checks.values()),checks
(root/'guard-results.json').write_text(json.dumps({'status':'PASS','checks':checks},indent=2));print(json.dumps(checks))
