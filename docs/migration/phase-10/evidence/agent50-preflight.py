#!/usr/bin/env python3
"""Short, explicitly non-acceptance preflight of the same 50-agent fixture setup."""
from pathlib import Path
import ast,json,os,subprocess,time,urllib.request
ROOT=Path(__file__).resolve().parents[4];OUT=Path(__file__).parent
S=json.loads(Path('/private/tmp/appmon-phase10-state.json').read_text());assert S['project'].startswith('appmon-phase10-smoke-')
RUN='appmon-phase10-agent50-preflight-'+str(int(time.time()));NODE=RUN+'-nodes';RELAY=RUN+'-relay';VOLUME=RUN+'-data';IMAGE='appmon-agent-verify:phase10-amd64'
def docker(*args,input=None):
 p=subprocess.run(['docker',*args],input=input,capture_output=True,text=True)
 if p.returncode:raise RuntimeError('fixture Docker failure: '+p.stderr[-400:])
 return p.stdout.strip()
def request(path,body,token=None):
 h={'Content-Type':'application/json'}
 if token:h['Authorization']='Bearer '+token
 r=urllib.request.Request(S['url']+'/api'+path,data=json.dumps(body).encode(),headers=h)
 with urllib.request.urlopen(r,timeout=20) as q:return json.loads(q.read())
constants={}
for n in ast.walk(ast.parse((OUT/'agent50-check.py').read_text())):
 if isinstance(n,ast.Assign):
  for t in n.targets:
   if isinstance(t,ast.Name) and t.id in ('setup','relay_code'):constants[t.id]=ast.literal_eval(n.value)
created=[]
try:
 login=request('/auth/login',{'username':S['admin_username'],'password':S['admin_password']});token=login['access_token']
 agents=[request('/v2/webshield/agents',{'name':f'Preflight node {i:02}'},token) for i in range(50)]
 docker('volume','create',VOLUME);created.append(VOLUME)
 docker('run','--rm','-i','--network','none','--user','0:0','-v',VOLUME+':/fixture','--entrypoint','python3',IMAGE,'-c',constants['setup'],input=json.dumps({'agents':agents,'supervisor':(OUT/'agent50-supervisor.py').read_text()}))
 docker('run','-d','--name',RELAY,'--network',S['project']+'_default','--memory','128m','--cpus','.25','--pids-limit','128','-e','PILOT_BACKEND='+S['project']+'-backend-1','--entrypoint','python3',IMAGE,'-c',constants['relay_code']);created.append(RELAY)
 docker('run','-d','--name',NODE,'--platform','linux/amd64','--network','container:'+RELAY,'--cpus','2','--memory','2g','--memory-swap','2g','--pids-limit','512','--ulimit','nofile=256:256','--read-only','--cap-drop','ALL','--security-opt','no-new-privileges','--user','65532:65532','-v',VOLUME+':/fixture','--entrypoint','python3',IMAGE,'/fixture/supervisor.py');created.append(NODE)
 start=time.monotonic();last=None
 while time.monotonic()-start<90:
  try:
   last=json.loads(docker('exec',NODE,'cat','/fixture/summary.json'))
   assert all(n['alive'] for n in last['nodes'])
  except (ValueError,RuntimeError):
   state=json.loads(docker('inspect',NODE))[0]['State']
   if not state['Running']:raise RuntimeError('50-agent supervisor exited')
  time.sleep(2)
 docker('exec',NODE,'touch','/fixture/stop-churn');time.sleep(65)
 for _ in range(15):
  last=json.loads(docker('exec',NODE,'cat','/fixture/summary.json'))
  if all(n.get('pending')==0 for n in last['nodes']):break
  time.sleep(2)
 assert len(last['nodes'])==50 and all(n['alive'] and n['initial_complete'] and n['pending']==0 and not n['degraded'] for n in last['nodes'])
 assert all(n['peak_rss_bytes']<=256*1024*1024 for n in last['nodes'])
 result={'status':'PASS_PREFLIGHT_ONLY','nodes':50,'churn_rounds':last['churn_rounds'],'elapsed_seconds':last['elapsed_seconds'],'peak_node_rss_bytes':max(n['peak_rss_bytes'] for n in last['nodes']),'pending':0,'degraded_nodes':0,'scope':'Short setup/resource/delivery preflight only; not six-hour G10 acceptance','image':json.loads(docker('image','inspect',IMAGE))[0]['Id'],'production_accessed':False}
 (OUT/'agent50-preflight-results.json').write_text(json.dumps(result,indent=2)+'\n');print(json.dumps(result,indent=2))
finally:
 if NODE in created:subprocess.run(['docker','stop','-t','35',NODE],capture_output=True);subprocess.run(['docker','rm','-f','-v',NODE],capture_output=True)
 if RELAY in created:subprocess.run(['docker','rm','-f','-v',RELAY],capture_output=True)
 if VOLUME in created:subprocess.run(['docker','volume','rm',VOLUME],capture_output=True)
