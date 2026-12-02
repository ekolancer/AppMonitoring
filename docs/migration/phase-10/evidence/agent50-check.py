#!/usr/bin/env python3
"""Join the owned domain pilot at mixed start; never connects to a production Hub."""
from pathlib import Path
import datetime,json,os,signal,subprocess,tempfile,time,urllib.request,urllib.error,uuid
ROOT=Path(__file__).resolve().parents[4];OUT=Path(__file__).parent;PROGRESS=OUT/'pilot-progress.json';IMAGE='appmon-agent-verify:phase10-amd64';RUN='appmon-phase10-agent50-'+str(int(time.time()));NODE=RUN+'-nodes';RELAY=RUN+'-relay';VOLUME=RUN+'-data'
# Dedicated local-only relay preserves the agent loopback HTTP exception across Hub restarts.
relay_code='''import socket,threading,select,os
host=os.environ['PILOT_BACKEND']
def pipe(a):
 b=None
 try:
  b=socket.create_connection((host,8000),3)
  while True:
   ready,_,_=select.select([a,b],[],[],15)
   if not ready:break
   for x in ready:
    data=x.recv(65536)
    if not data:return
    (b if x is a else a).sendall(data)
 except OSError:pass
 finally:
  a.close()
  if b:b.close()
s=socket.socket();s.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1);s.bind(('127.0.0.1',8000));s.listen()
while True:
 a,_=s.accept();threading.Thread(target=pipe,args=(a,),daemon=True).start()
'''
def docker(*args,input=None):
 p=subprocess.run(['docker',*args],cwd=ROOT,input=input,capture_output=True,text=True)
 if p.returncode:raise RuntimeError('owned Docker command failed: '+' '.join(args[:2])+' '+p.stderr[-500:])
 return p.stdout.strip()
def progress():
 for _ in range(20):
  try:return json.loads(PROGRESS.read_text())
  except (OSError,ValueError):time.sleep(.25)
 raise RuntimeError('pilot progress unavailable after retries')
def call(state,method,path,body=None,token=None):
 headers={'Content-Type':'application/json'}
 if token:headers['Authorization']='Bearer '+token
 req=urllib.request.Request('http://127.0.0.1:8323'+path,data=json.dumps(body).encode() if body is not None else None,headers=headers,method=method)
 with urllib.request.urlopen(req,timeout=15) as r:return r.status,json.loads(r.read())
FAILURE_STATES={'FAIL_LOCAL_PILOT','FAILED_OR_INTERRUPTED'}
def ensure_pilot(p):
 if p.get('status') in FAILURE_STATES:raise RuntimeError('owned domain pilot failed; agent workload cannot be accepted')
def save_progress(value):
 target=OUT/'agent50-progress.json';temporary=target.with_suffix('.tmp');temporary.write_text(json.dumps(value,indent=2)+'\n');temporary.replace(target)
def stop_signal(number,frame):raise InterruptedError('owned controller stopped by signal')
signal.signal(signal.SIGTERM,stop_signal)
created=[];identities=[];samples=[];state=None;result=None
try:
 while True:
  p=progress()
  ensure_pilot(p)
  if p.get('phase')=='mixed':break
  if p.get('status')=='PASS_LOCAL_PILOT':raise RuntimeError('pilot completed before agent profile joined')
  time.sleep(5)
 state=json.loads(Path(p['state_file']).read_text());assert state['run'].startswith('appmon-phase10-pilot-')
 backend_identity=json.loads(docker('inspect',state['backend']))[0]['Image']
 assert json.loads(docker('image','inspect',backend_identity))[0]['Architecture']=='amd64'
 assert json.loads(docker('image','inspect',IMAGE))[0]['Architecture']=='amd64'
 _,login=call(state,'POST','/auth/login',{'username':'pilot-admin','password':state['admin_password']});token=login['access_token']
 for i in range(50):
  status,v=call(state,'POST','/v2/webshield/agents',{'name':f'G10 isolated node {i:02}'},token);assert status==201;identities.append(v)
 docker('volume','create',VOLUME);created.append(VOLUME)
 setup='''import json,pathlib,os,sys
v=json.load(sys.stdin);root=pathlib.Path('/fixture');root.mkdir(exist_ok=True)
(root/'supervisor.py').write_text(v['supervisor']);os.chown(root,65532,65532);root.chmod(0o700)
for i,a in enumerate(v['agents']):
 p=root/f'node-{i:02}';p.mkdir();(p/'watch').mkdir();(p/'state').mkdir()
 (p/'api-key').write_text(a['api_key']);(p/'api-key').chmod(0o600)
 for n in range(10):(p/'watch'/f'file-{n}.php').write_text('<?php echo "fixture initial";' + chr(10))
 c={'hub_url':'http://127.0.0.1:8000','allow_insecure_loopback':True,'credential_file':str(p/'api-key'),'state_dir':str(p/'state'),'watch_roots':[str(p/'watch')],'reconcile_secs':60,'heartbeat_secs':60,'rules_sync_secs':300,'debounce_ms':500}
 (p/'config.json').write_text(json.dumps(c))
 for entry in p.rglob('*'):os.chown(entry,65532,65532)
 os.chown(p,65532,65532);p.chmod(0o700)
os.chown(root/'supervisor.py',65532,65532)
'''
 docker('run','--rm','-i','--network','none','--user','0:0','-v',VOLUME+':/fixture','--entrypoint','python3',IMAGE,'-c',setup,input=json.dumps({'agents':identities,'supervisor':(OUT/'agent50-supervisor.py').read_text()}))
 docker('run','-d','--name',RELAY,'--network',state['network'],'--cpus','.25','--memory','128m','--memory-swap','128m','--pids-limit','128','-e','PILOT_BACKEND='+state['backend'],'--entrypoint','python3',IMAGE,'-c',relay_code);created.append(RELAY)
 docker('run','-d','--name',NODE,'--platform','linux/amd64','--network','container:'+RELAY,'--cpus','2','--memory','2g','--memory-swap','2g','--pids-limit','512','--ulimit','nofile=256:256','--user','65532:65532','--read-only','--cap-drop','ALL','--security-opt','no-new-privileges','-v',VOLUME+':/fixture','--entrypoint','python3',IMAGE,'/fixture/supervisor.py');created.append(NODE)
 start=datetime.datetime.now(datetime.timezone.utc).isoformat();max_pending=0;max_spool=0;peak_node_rss=0
 while True:
  p=progress();ensure_pilot(p);phase=p.get('phase')
  if phase!='mixed':
   if phase!='drain':raise RuntimeError('pilot left mixed without a valid drain window')
   break
  try:
   raw=docker('exec',NODE,'cat','/fixture/summary.json')
  except RuntimeError:
   status=json.loads(docker('inspect',NODE))[0]['State']
   if not status['Running']:raise RuntimeError('owned agent supervisor exited')
   time.sleep(1);continue
  row=json.loads(raw);row['at']=datetime.datetime.now(datetime.timezone.utc).isoformat();row['run']=RUN;row['domain_pilot_run']=state['run'];samples.append(row)
  if len(row['nodes'])!=50 or any(not n['alive'] for n in row['nodes']):raise RuntimeError('one or more agent process exited')
  max_pending=max(max_pending,sum(n.get('pending') or 0 for n in row['nodes']));max_spool=max(max_spool,sum(n.get('spool_bytes') or 0 for n in row['nodes']));peak_node_rss=max(peak_node_rss,max(n['peak_rss_bytes'] for n in row['nodes']))
  with (OUT/'agent50-timeseries.jsonl').open('a') as f:f.write(json.dumps(row)+'\n')
  save_progress({'status':'RUNNING','run':RUN,'domain_pilot_run':state['run'],'at':row['at'],'started_at':start,'alive':sum(n['alive'] for n in row['nodes']),'pending':sum(n.get('pending') or 0 for n in row['nodes']),'churn_rounds':row['churn_rounds'],'peak_node_rss_bytes':peak_node_rss})
  time.sleep(10)
 active=json.loads(docker('exec',NODE,'cat','/fixture/summary.json'))
 docker('exec',NODE,'touch','/fixture/stop-churn')
 deadline=time.monotonic()+110
 time.sleep(65)
 while time.monotonic()<deadline:
  last=json.loads(docker('exec',NODE,'cat','/fixture/summary.json'))
  if all(n.get('pending')==0 for n in last['nodes']):break
  time.sleep(2)
 else:raise RuntimeError('agent spool did not drain in local grace')
 assert len(last['nodes'])==50 and all(n['alive'] and n['initial_complete'] for n in last['nodes'])
 assert active['elapsed_seconds']>=21500 and last['churn_rounds']>=int(active['elapsed_seconds']/6)-3,'full mixed duration/churn lower bound not met'
 assert all(n['peak_rss_bytes']<=256*1024*1024 for n in last['nodes']),'per-agent memory budget exceeded'
 assert all(not n['degraded'] for n in last['nodes']),'agent health remains degraded'
 verify_code="import pathlib,json,hashlib; r=pathlib.Path('/fixture'); print(json.dumps([{'node':i,'hashes':{str(f):hashlib.sha256(f.read_bytes()).hexdigest() for f in (r/f'node-{i:02}'/'watch').glob('*.php')}} for i in range(50)]))"
 expected=json.loads(docker('exec',NODE,'python3','-c',verify_code))
 ids=','.join("'"+a['agent_id']+"'::uuid" for a in identities)
 query="SELECT coalesce(json_agg(row_to_json(q)),'[]') FROM (SELECT DISTINCT ON(agent_id,file_path) agent_id,file_path,file_hash FROM scan_results WHERE agent_id IN ("+ids+") ORDER BY agent_id,file_path,observed_at DESC,scanned_at DESC)q"
 actual=json.loads(docker('exec',state['db'],'psql','-X','-qAt','-U','appmon','-d','appmon','-c',query))
 lookup={(row['agent_id'],row['file_path']):row['file_hash'] for row in actual}
 assert all(lookup.get((identities[e['node']]['agent_id'],path))==digest for e in expected for path,digest in e['hashes'].items()),'latest Hub hashes do not match all500files'
 count_query="SELECT min(n) FROM(SELECT agent_id,count(*)n FROM scan_results WHERE agent_id IN("+ids+") GROUP BY agent_id)t"
 minimum=int(docker('exec',state['db'],'psql','-X','-qAt','-U','appmon','-d','appmon','-c',count_query))
 assert minimum>=10+last['churn_rounds'],'logical observation count below generated changes'

 result={'status':'PASS_LOCAL_AGENT50','run':RUN,'domain_pilot_run':state['run'],'started_at':start,'finished_at':datetime.datetime.now(datetime.timezone.utc).isoformat(),'nodes':50,'files_per_node':10,'changes_per_minute_per_node':10,'actual_churn_rounds':last['churn_rounds'],'active_workload_seconds':active['elapsed_seconds'],'samples':len(samples),'peak_pending_all_nodes':max_pending,'peak_spool_bytes_all_nodes':max_spool,'peak_node_rss_bytes':peak_node_rss,'final_pending':0,'all500_latest_hashes_match':True,'minimum_events_per_node':minimum,'final_health_degraded':False,'image':json.loads(docker('image','inspect',IMAGE))[0]['Id'],'architecture':'amd64','scope':'50 independent real agent processes, keys, roots and durable state; simulated hosts share one constrained supervisor container; same Hub as domain mixed pilot','limits':{'aggregate_emulated_agent_cpu':2,'aggregate_memory_bytes':2147483648,'per_process_nofile':256,'aggregate_pids':512},'production_accessed':False,'live_telegram':False}
 (OUT/'agent50-results.json').write_text(json.dumps(result,indent=2)+'\n');save_progress(result);print(json.dumps(result,indent=2))
except BaseException as exc:
 result={'status':'FAILED_LOCAL_AGENT50','run':RUN,'at':datetime.datetime.now(datetime.timezone.utc).isoformat(),'exception_type':type(exc).__name__,'message':str(exc)[:500],'production_accessed':False}
 (OUT/'agent50-results.json').write_text(json.dumps(result,indent=2)+'\n');save_progress(result);raise
finally:
 if NODE in created:
  subprocess.run(['docker','stop','-t','35',NODE],capture_output=True)
  subprocess.run(['docker','rm','-f','-v',NODE],capture_output=True)
 if RELAY in created:subprocess.run(['docker','rm','-f','-v',RELAY],capture_output=True)
 if VOLUME in created:subprocess.run(['docker','volume','rm',VOLUME],capture_output=True)
 remaining=[]
 for name in [n for n in [NODE,RELAY,VOLUME] if n in created]:
  kind='volume' if name==VOLUME else 'container'
  probe=subprocess.run(['docker',kind,'inspect',name],capture_output=True,text=True)
  missing=probe.returncode!=0 and ('no such' in probe.stderr.lower())
  if not missing:remaining.append(name)
 (OUT/'agent50-cleanup.json').write_text(json.dumps({'run':RUN,'owned_resources_removed':not remaining,'credential_volume_removed':VOLUME not in remaining,'remaining_or_unverified':remaining})+'\n')
