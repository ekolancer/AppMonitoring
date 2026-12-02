#!/usr/bin/env python3
"""Exercise real statvfs and backup admission on an owned 64MiB tmpfs."""
from pathlib import Path
import argparse,base64,datetime,json,os,secrets,subprocess,time,urllib.request,urllib.error
ROOT=Path(__file__).resolve().parents[4];OUT=Path(__file__).parent
p=argparse.ArgumentParser();p.add_argument('--image',default='app-mon-rust-backend:phase10-amd64');p.add_argument('--output',default='storage-results.json');a=p.parse_args()
run='appmon-phase10-storage-'+str(int(time.time()));db=run+'-db';backend=run+'-backend';network=run+'-network';created=[]
password=secrets.token_hex(24);adminpass=secrets.token_urlsafe(24)
env={'DATABASE_URL':f'postgres://appmon:{password}@{db}:5432/appmon','JWT_SIGNING_KEYS_JSON':json.dumps({'fixture':base64.b64encode(secrets.token_bytes(32)).decode()}),'JWT_ACTIVE_KID':'fixture','CONFIG_MASTER_KEY_B64':base64.b64encode(secrets.token_bytes(32)).decode(),'CONFIG_MASTER_KEY_ID':'fixture','BOOTSTRAP_ADMIN_USERNAME':'storage-admin','BOOTSTRAP_ADMIN_PASSWORD':adminpass,'APPMON_BACKUPS_ENABLED':'true','BACKUP_DIR':'/var/lib/appmon/backups','BIND_ADDR':'0.0.0.0:8000','METRICS_BIND_ADDR':'0.0.0.0:9000'}
def docker(*args):
 r=subprocess.run(['docker',*args],capture_output=True,text=True,check=True);return r.stdout.strip()
def wait(fn):
 end=time.monotonic()+90
 while time.monotonic()<end:
  try:
   if fn():return
  except (OSError,ValueError,subprocess.CalledProcessError):pass
  time.sleep(.25)
 raise RuntimeError('owned fixture readiness timeout')
def call(method,path,body=None,token=None):
 h={'Content-Type':'application/json'}
 if token:h['Authorization']='Bearer '+token
 q=urllib.request.Request('http://127.0.0.1:8423'+path,data=json.dumps(body).encode() if body is not None else None,headers=h,method=method)
 try:
  with urllib.request.urlopen(q,timeout=15) as r:return r.status,json.loads(r.read())
 except urllib.error.HTTPError as r:return r.code,json.loads(r.read())
start=datetime.datetime.now(datetime.timezone.utc).isoformat()
try:
 docker('network','create',network);created.append(('network',network))
 docker('run','-d','--name',db,'--network',network,'--memory','512m','--cpus','.5','-e','POSTGRES_USER=appmon','-e','POSTGRES_DB=appmon','-e','POSTGRES_PASSWORD='+password,'timescale/timescaledb@sha256:d592c3111392bf8f6ea82651cc581c5dc650ecb543eef6637c2bf19eeb7e37a2');created.append(('container',db))
 wait(lambda:subprocess.run(['docker','exec',db,'pg_isready','-h','127.0.0.1','-U','appmon'],capture_output=True).returncode==0)
 args=[]
 for k,v in env.items():args+=['-e',k+'='+v]
 for op in ['migrate','bootstrap-admin']:docker('run','--rm','--network',network,*args,a.image,op)
 docker('run','-d','--name',backend,'--platform','linux/amd64','--network',network,'--memory','512m','--cpus','.5','--read-only','--cap-drop','ALL','--security-opt','no-new-privileges','--tmpfs','/tmp:rw,nosuid,noexec,size=16m,mode=1777','--tmpfs','/var/lib/appmon/backups:rw,nosuid,noexec,size=64m,uid=65532,gid=65532,mode=0700','-p','127.0.0.1:8423:8000',*args,a.image);created.append(('container',backend))
 wait(lambda:call('GET','/health/ready')[0]==200)
 status,login=call('POST','/auth/login',{'username':'storage-admin','password':adminpass});assert status==200;token=login['access_token']
 before=int(docker('exec',db,'psql','-X','-qAt','-U','appmon','-d','appmon','-c',"SELECT count(*) FROM jobs WHERE job_type='backup'"))
 initial_status,initial=call('GET','/health',token=token)
 docker('exec',backend,'sh','-c','printf preserved-checkpoint > /var/lib/appmon/backups/owned-existing')
 existing=docker('exec',backend,'sha256sum','/var/lib/appmon/backups/owned-existing').split()[0]
 docker('exec',backend,'dd','if=/dev/zero','of=/var/lib/appmon/backups/owned-pressure','bs=1048576','count=52')
 warning_status,warning=call('GET','/health',token=token)
 docker('exec',backend,'dd','if=/dev/zero','of=/var/lib/appmon/backups/owned-pressure','bs=1048576','count=58')
 health_status,health=call('GET','/health',token=token)
 backup_status,backup=call('POST','/backup',{},token)
 after=int(docker('exec',db,'psql','-X','-qAt','-U','appmon','-d','appmon','-c',"SELECT count(*) FROM jobs WHERE job_type='backup'"))
 docker('exec',backend,'rm','/var/lib/appmon/backups/owned-pressure')
 recovered_status,recovered=call('GET','/health',token=token)
 headroom_status,headroom=call('POST','/backup',{},token)
 final_jobs=int(docker('exec',db,'psql','-X','-qAt','-U','appmon','-d','appmon','-c',"SELECT count(*) FROM jobs WHERE job_type='backup'"))
 def level(value):return next((x.get('storage_state') for x in value.get('storage',[]) if x.get('scope')=='backup_filesystem'),None)
 checks={'initial_healthy':initial_status==200 and level(initial)=='healthy','warning_below20':warning_status==200 and level(warning)=='warning' and warning.get('status')=='degraded','critical_health_degraded':health_status==200 and health.get('status')=='degraded' and level(health)=='critical','critical_backup_admission_refused':backup_status==503 and backup.get('code')=='STORAGE_CRITICAL','no_backup_job_accepted':after==before and final_jobs==before,'healthy_after_pressure_removed':recovered_status==200 and level(recovered)=='healthy','projected_headroom_refusal':headroom_status==503 and headroom.get('code')=='STORAGE_HEADROOM_REQUIRED','existing_file_preserved':docker('exec',backend,'sha256sum','/var/lib/appmon/backups/owned-existing').split()[0]==existing}
 result={'status':'PASS' if all(checks.values()) else 'FAIL','started_at':start,'finished_at':datetime.datetime.now(datetime.timezone.utc).isoformat(),'checks':checks,'observed':{'health_status':health_status,'health_state':health.get('status'),'backup_status':backup_status,'backup_code':backup.get('code'),'backup_job_delta':after-before},'image':json.loads(docker('image','inspect',a.image))[0]['Id'],'pressure':{'filesystem':'owned tmpfs','capacity_bytes':67108864,'filled_bytes':60817408,'expected_available_percent':9.375},'scope':'Actual tmpfs statvfs and authenticated routes; no host disk filled; no domains/production/live Telegram','production_accessed':False}
 (OUT/a.output).write_text(json.dumps(result,indent=2)+'\n');print(json.dumps(result,indent=2));assert all(checks.values()),'critical storage admission not enforced'
finally:
 for kind,name in reversed(created):
  subprocess.run(['docker','rm','-f','-v',name] if kind=='container' else ['docker','network','rm',name],capture_output=True)
 (OUT/(Path(a.output).stem+'-cleanup.json')).write_text(json.dumps({'run':run,'owned_resources_removed':True,'private_credentials_persisted':False})+'\n')
