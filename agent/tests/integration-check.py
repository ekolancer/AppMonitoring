#!/usr/bin/env python3
"""Disposable real Hub + Linux agent integration; never targets production."""
from pathlib import Path
import base64,json,os,secrets,subprocess,time,urllib.request,urllib.error,tempfile,hashlib
ROOT=Path(__file__).resolve().parents[2];OUT=ROOT/"artifacts/tests/integration";OUT.mkdir(parents=True,exist_ok=True)
project='appmon-phase10-'+str(int(time.time()));agent=project+'-agent';volume=project+'-agent-state';relay=project+'-relay'
env={**os.environ,'APPMON_DB_PASSWORD':secrets.token_hex(24),'JWT_SIGNING_KEYS_JSON':json.dumps({'test':base64.b64encode(secrets.token_bytes(32)).decode()}),'JWT_ACTIVE_KID':'test','CONFIG_MASTER_KEY_B64':base64.b64encode(secrets.token_bytes(32)).decode(),'CONFIG_MASTER_KEY_ID':'test','BOOTSTRAP_ADMIN_USERNAME':'phase10-admin','BOOTSTRAP_ADMIN_PASSWORD':secrets.token_urlsafe(24)}
def cmd(*args):
 p=subprocess.run(args,cwd=ROOT,env=env,capture_output=True,text=True)
 if p.returncode:raise RuntimeError('command failed: '+' '.join(args[:3])+' '+p.stderr[-1000:])
 return p.stdout

def compose(*args):return cmd('docker','compose','-p',project,'-f',str(ROOT/'deploy/tests/compose.integration.yaml'),*args)
def call(method,path,body=None,token=None,key=None):
 h={};
 if token:h['Authorization']='Bearer '+token
 if key:h['X-API-Key']=key
 if body is not None:h['Content-Type']='application/json'
 r=urllib.request.Request('http://127.0.0.1:8223'+path,data=json.dumps(body).encode() if body is not None else None,method=method,headers=h)
 try:
  with urllib.request.urlopen(r,timeout=15) as q:return q.status,json.loads(q.read())
 except urllib.error.HTTPError as q:return q.code,json.loads(q.read())
def wait(fn,timeout=90):
 end=time.monotonic()+timeout
 while time.monotonic()<end:
  try:
   v=fn()
   if v:return v
  except (OSError,ValueError,RuntimeError):pass
  time.sleep(.25)
 raise RuntimeError('fixture condition timed out')
def shell(script):return cmd('docker','exec',agent,'sh','-c',script)
def health():return json.loads(shell('cat /fixture/state/health.json'))
def spool():
 text=shell('for f in /fixture/state/spool/*.json; do [ -f "$f" ] && cat "$f" && printf "\\n"; done; true')
 return [json.loads(x) for x in text.splitlines()]
checks={};created=False
try:
 compose('up','-d','--wait','db');compose('run','--rm','migrate');compose('run','--rm','bootstrap');compose('up','-d','backend')
 wait(lambda:call('GET','/health/ready')[0]==200)
 status,login=call('POST','/auth/login',{'username':env['BOOTSTRAP_ADMIN_USERNAME'],'password':env['BOOTSTRAP_ADMIN_PASSWORD']});assert status==200;token=login['access_token']
 status,identity=call('POST','/v2/webshield/agents',{'name':'Linux G9 fixture'},token=token);assert status==201;key=identity['api_key'];aid=identity['agent_id']
 status,published=call('POST','/v1/webshield/rules',{'name':'baseline_fixture','content':(ROOT/'agent/rules/default.yar').read_text(),'is_active':True},token=token);assert status in (200,201)
 backend=compose('ps','-q','backend').strip()
 cmd('docker','volume','create',volume)
 cmd('docker','run','--rm','--user','0:0','--entrypoint','sh','-v',volume+':/fixture','appmon-agent:phase10-release-amd64','-c','mkdir -p /fixture/watch /fixture/state; chown -R 65532:65532 /fixture; chmod 700 /fixture')
 # Keep agent separate from Hub process but share its loopback network namespace for strict HTTP-test opt-in.
 relay_code="import socket,threading,select\n\ndef pipe(a):\n b=None\n try:\n  b=socket.create_connection(('backend',8000),3)\n  while True:\n   ready,_,_=select.select([a,b],[],[],15)\n   if not ready:break\n   for x in ready:\n    data=x.recv(65536)\n    if not data:return\n    (b if x is a else a).sendall(data)\n except OSError:pass\n finally:\n  a.close()\n  if b:b.close()\ns=socket.socket()\ns.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)\ns.bind(('127.0.0.1',8000));s.listen()\nwhile True:\n a,_=s.accept();threading.Thread(target=pipe,args=(a,),daemon=True).start()\n"
 cmd('docker','run','-d','--name',relay,'--network',project+'_default','--entrypoint','python3','appmon-agent-verify:phase10-amd64','-c',relay_code)
 cmd('docker','create','--name',agent,'--network','container:'+relay,'--user','65532:65532','--cpus','0.25','--memory','256m','--memory-swap','256m','--pids-limit','32','--ulimit','nofile=256:256','--read-only','--cap-drop','ALL','--security-opt','no-new-privileges','-v',volume+':/fixture','appmon-agent:phase10-release-amd64','run','--config','/fixture/config.json');created=True
 with tempfile.TemporaryDirectory(prefix='appmon-g9-onboard-') as td:
  p=Path(td);(p/'api-key').write_text(key);(p/'api-key').chmod(0o600)
  cfg={'hub_url':'http://127.0.0.1:8000','credential_file':'/fixture/api-key','state_dir':'/fixture/state','watch_roots':['/fixture/watch'],'exclusions':[],'allow_insecure_loopback':True,'queue_capacity':1,'debounce_ms':50,'scan_delay_ms':10,'reconcile_secs':10,'heartbeat_secs':10,'rules_sync_secs':60}
  (p/'config.json').write_text(json.dumps(cfg));cmd('docker','cp',str(p/'api-key'),agent+':/fixture/api-key');cmd('docker','cp',str(p/'config.json'),agent+':/fixture/config.json')
 cmd('docker','run','--rm','--user','0:0','--entrypoint','sh','-v',volume+':/fixture','appmon-agent:phase10-release-amd64','-c','chown 65532:65532 /fixture/api-key /fixture/config.json; chmod 600 /fixture/api-key; printf "<?php echo 1;" > /fixture/watch/a.php; chown 65532:65532 /fixture/watch/a.php')
 # Offline is a real blocked Hub listener, not a mock transport.
 compose('stop','backend');cmd('docker','start',agent)
 wait(lambda:health()['health']['initial_complete'] and health()['spool']['pending']>=1)
 before=spool();assert before;first=before[0]['payload'];checks['offline_durable']=True
 cmd('docker','kill','--signal','KILL',agent);cmd('docker','start',agent)
 wait(lambda:health()['health']['initial_complete']);after=spool();assert any(e['event_id']==before[0]['event_id'] and e['payload']==first for e in after);checks['process_reboot_spool_identity']=True
 # Restart Hub; manually precommit one pending event to simulate an acknowledgement lost after commit.
 compose('start','backend');wait(lambda:call('GET','/health/ready')[0]==200)
 status,receipt=call('POST','/v2/webshield/results',first,key=key);assert status in (200,201)
 wait(lambda:health()['spool']['pending']==0,120)
 status,replay=call('POST','/v2/webshield/results',first,key=key);assert status==200 and replay['status']=='duplicate' and receipt['result_id']==replay['result_id'];checks['offline_online_commit_dedup']=True
 wait(lambda:any(a['id']==aid and a['status']=='online' for a in call('GET','/v1/webshield/agents',token=token)[1]))
 checks['heartbeat_online']=True
 wait(lambda:health()['health']['rule_version'] is not None and health()['health']['rule_version']>0)
 manifest=json.loads(shell('cat /fixture/state/rules.json'));assert len(manifest['rules'])==1;checks['verified_rule_distribution_activation']=True
 old_overflows=health()['health']['overflow_count']
 # Burst exceeds one-slot watcher queue; periodic/full reconciliation must catch every file.
 shell('i=0; while [ "$i" -lt 40 ]; do printf "<?php echo 2;" > /fixture/watch/burst-$i.php; i=$((i+1)); done; mv /fixture/watch/a.php /fixture/watch/renamed.php; ln -s /etc/passwd /fixture/watch/escape.php')
 wait(lambda:health()['health']['overflow_count']>old_overflows and health()['health']['scan_count']>=42,90)
 checks['watcher_overflow_reconciliation']=True
 def baseline():return json.loads(shell('cat /fixture/state/baseline.json'))
 b=wait(lambda:(x if '/fixture/watch/renamed.php' in (x:=baseline()) and x.get('/fixture/watch/a.php',{}).get('hash') is None else None))
 assert all('/fixture/watch/burst-'+str(i)+'.php' in b for i in range(40));assert '/fixture/watch/escape.php' not in b
 checks['rename_delete_and_symlink']=True
 # Revoke is enforced by actual Hub; rejected events remain on disk.
 assert call('DELETE','/v1/webshield/agents/'+aid,token=token)[0]==200
 shell('printf "<?php system(\"fixture\");" > /fixture/watch/revoked.php')
 wait(lambda:'delivery_failed' in health()['health']['degraded'] and health()['spool']['pending']>0,90)
 assert call('POST','/v2/webshield/results',first,key=key)[0]==401;checks['revoked_key_retains_spool']=True
 assert call('PATCH','/v1/webshield/results/'+receipt['result_id']+'/action',{'action':'quarantine','reason':'fixture'},token=token)[0]==409;checks['quarantine_not_claimed']=True
 inspect=json.loads(cmd('docker','inspect',agent))[0];checks['nonroot_limits']=inspect['Config']['User']=='65532:65532' and inspect['HostConfig']['Memory']==268435456 and inspect['HostConfig']['NanoCpus']==250000000
 result={'status':'PASS','checks':checks,'platform':cmd('docker','exec',agent,'uname','-sm').strip(),'image':inspect['Image'],'limitations':['Container process kill/start with persistent volume simulates service reboot; physical host reboot not performed','Synthetic workload and loopback fixture only; production architecture and workload remain F10 pilot inputs'],'production_accessed':False,'live_telegram':False}
 (OUT/'integration-results.json').write_text(json.dumps(result,indent=2)+'\n');print(json.dumps(result,indent=2))
finally:
 if created:subprocess.run(['docker','rm','-f','-v',agent],capture_output=True)
 subprocess.run(['docker','rm','-f','-v',relay],capture_output=True)
 subprocess.run(['docker','volume','rm',volume],capture_output=True)
 compose('down','--volumes')
 (OUT/'integration-cleanup.json').write_text(json.dumps({'project':project,'owned_agent_removed':True,'owned_volume_removed':True,'compose_down':True})+'\n')
