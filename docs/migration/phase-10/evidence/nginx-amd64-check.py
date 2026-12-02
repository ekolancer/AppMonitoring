#!/usr/bin/env python3
"""Wait for mixed pilot, verify runtime-only Nginx upgrade against that owned Hub."""
from pathlib import Path
import argparse,datetime,hashlib,json,os,re,secrets,subprocess,tempfile,time,urllib.error,urllib.request
ROOT=Path(__file__).resolve().parents[4];OUT=Path(__file__).parent;PROGRESS=OUT/'pilot-progress.json';EVENTS=OUT/'pilot-events.jsonl';UISTATE=Path('/private/tmp/appmon-phase10-state.json');IMAGE='app-mon-rust-frontend:phase10-amd64';RUN='appmon-phase10-nginx-'+secrets.token_hex(5)
EXPECTED=json.loads(PROGRESS.read_text())['run']
parser=argparse.ArgumentParser();parser.add_argument('--normal-replay',action='store_true');args=parser.parse_args()
OPEN=urllib.request.build_opener(urllib.request.ProxyHandler({}))
started=False;reader=None;admin_token=None;state=None;image=None;result=None

def now():return datetime.datetime.now(datetime.timezone.utc).isoformat()
def progress():
 for _ in range(20):
  try:return json.loads(PROGRESS.read_text())
  except (OSError,ValueError):time.sleep(.25)
 raise RuntimeError('pilot progress unavailable')
def event(name,**extra):
 row={'at':now(),'phase':progress().get('phase'),'event':name,'owner':'nginx-amd64-runtime-verification',**extra}
 fd=os.open(EVENTS,os.O_WRONLY|os.O_APPEND|os.O_CREAT,0o644)
 try:os.write(fd,(json.dumps(row)+'\n').encode())
 finally:os.close(fd)
def command(args,timeout=90):
 p=subprocess.run(args,cwd=ROOT,capture_output=True,text=True,timeout=timeout)
 if p.returncode:raise RuntimeError('owned command failed: '+' '.join(args[:3])+' '+p.stderr[-800:])
 return p.stdout.strip()
def docker(*args):return command(['docker',*args])
def call(method,path,body=None,token=None,base='http://127.0.0.1:8323'):
 headers={}
 if body is not None:headers['Content-Type']='application/json'
 if token:headers['Authorization']='Bearer '+token
 req=urllib.request.Request(base+path,data=json.dumps(body).encode() if body is not None else None,headers=headers,method=method)
 try:
  with OPEN.open(req,timeout=20) as response:return response.status,response.read(),dict(response.headers)
 except urllib.error.HTTPError as response:return response.code,response.read(),dict(response.headers)
def parsed(method,path,body=None,token=None,base='http://127.0.0.1:8323'):
 status,data,headers=call(method,path,body,token,base);return status,json.loads(data),headers
def static_manifest(image):
 container=docker('create',image)
 try:
  with tempfile.TemporaryDirectory(prefix='appmon-nginx-assets-') as td:
   docker('cp',container+':/usr/share/nginx/html/.',td)
   return {str(p.relative_to(td)):hashlib.sha256(p.read_bytes()).hexdigest() for p in sorted(Path(td).rglob('*')) if p.is_file()}
 finally:docker('rm',container)
try:
 (OUT/'nginx-amd64-progress.json').write_text(json.dumps({'status':'WAITING_FOR_MIXED','run':EXPECTED,'at':now(),'build_not_started':True},indent=2)+'\n')
 deadline=time.monotonic()+8*3600
 while True:
  current=progress()
  if current.get('run')!=EXPECTED:raise RuntimeError('pilot identity changed while waiting')
  if current.get('phase')=='mixed':break
  if current.get('status') in ['FAIL_LOCAL_PILOT','FAILED_OR_INTERRUPTED']:raise RuntimeError('pilot failed before mixed')
  if time.monotonic()>deadline:raise RuntimeError('mixed phase wait deadline exceeded')
  time.sleep(5)
 state=json.loads(Path(current['state_file']).read_text());assert state['run']==EXPECTED
 event('external_frontend_build_start',platform='linux/amd64',target_image=IMAGE,reason='Nginx1.30.8plusconfirmedStatCardthemeforegroundfix' if (OUT/'nginx-amd64-color-fix.json').exists() else 'Nginx1.30.8runtimeonlyupgrade; normalwindowfinished; appsourcefrozen')
 build=subprocess.run(['docker','build','--platform','linux/amd64','-t',IMAGE,'frontend/netwatch-ui'],cwd=ROOT,capture_output=True,text=True,timeout=1200)
 (OUT/'nginx-amd64-build.log').write_text(build.stdout+build.stderr)
 event('external_frontend_build_end',exit_code=build.returncode,target_image=IMAGE)
 assert build.returncode==0,'frontend AMD64 build failed'
 image=json.loads(docker('image','inspect',IMAGE))[0];assert image['Architecture']=='amd64' and image['Os']=='linux'
 prior=OUT/'ui-final-image-arm64-prior.json'
 old=json.loads((prior if prior.exists() else OUT/'ui-final-image.json').read_text())['built_image']
 assets=static_manifest(IMAGE)
 comparison={'new_files':assets,'earlier_image':old}
 try:
  previous=static_manifest(old);comparison.update({'earlier_files':previous,'all_static_assets_identical':assets==previous,'comparison_status':'PASS' if assets==previous else 'DIFFERENT'})
 except RuntimeError as exc:comparison.update({'comparison_status':'EARLIER_IMAGE_UNAVAILABLE','comparison_error':str(exc)[:300]})
 (OUT/'nginx-amd64-assets.json').write_text(json.dumps(comparison,indent=2)+'\n')
 color_fix=OUT/'nginx-amd64-color-fix.json'
 if comparison.get('comparison_status')=='DIFFERENT' and not color_fix.exists():raise RuntimeError('runtime-only upgrade changed application assets; review required')
 backend=json.loads(docker('inspect',state['backend']))[0]
 ip=backend['NetworkSettings']['Networks'][state['network']]['IPAddress'];assert re.fullmatch(r'\d+\.\d+\.\d+\.\d+',ip)
 event('external_frontend_ui_start',image_id=image['Id'],sidecar=RUN,limits={'cpu_cores':.25,'memory_bytes':134217728},reason='readonlybrowserandproxychecks; singletemporaryreaderonly')
 docker('run','-d','--name',RUN,'--platform','linux/amd64','--network','bridge','--add-host','backend:'+ip,'-p','127.0.0.1:3223:8080','--user','101:101','--read-only','--cap-drop','ALL','--security-opt','no-new-privileges','--cpus','.25','--memory','128m','--memory-swap','128m','--pids-limit','32','--tmpfs','/tmp:rw,noexec,nosuid,size=32m,mode=1777',IMAGE);started=True
 docker('network','connect',state['network'],RUN)
 end=time.monotonic()+60
 while True:
  try:
   if call('GET','/api/health/ready',base='http://127.0.0.1:3223')[0]==200:break
  except OSError:pass
  if time.monotonic()>end:raise RuntimeError('Nginx sidecar readiness timeout')
  time.sleep(.25)
 status,login,_=parsed('POST','/auth/login',{'username':'pilot-admin','password':state['admin_password']});assert status==200;admin_token=login['access_token']
 reader='ui-runtime-'+secrets.token_hex(6);password=secrets.token_urlsafe(24)
 status,_,_=parsed('POST','/auth/users',{'username':reader,'password':password,'role':'user'},admin_token);assert status in [200,201]
 if UISTATE.exists():raise RuntimeError('another UI fixture state exists; refusing overwrite')
 fd=os.open(UISTATE,os.O_WRONLY|os.O_CREAT|os.O_EXCL,0o600)
 try:os.write(fd,json.dumps({'project':EXPECTED,'url':'http://127.0.0.1:3223','admin_username':'pilot-admin','admin_password':state['admin_password'],'user_username':reader,'user_password':password}).encode())
 finally:os.close(fd)
 smoke=[]
 for path in ['/api/health','/api/v1/webshield/dashboard/stats']:
  status,body,headers=parsed('GET',path,token=admin_token,base='http://127.0.0.1:3223');assert status==200,path
  lower={k.lower():v for k,v in headers.items()};assert lower.get('x-content-type-options')=='nosniff' and lower.get('x-frame-options')=='SAMEORIGIN' and lower.get('cache-control')=='no-store';assert 'x-request-id' in lower
  smoke.append({'path':path,'status':status,'request_id_present':True,'nosniff':True,'frame_options':'SAMEORIGIN','cache_control':'no-store'})
 status,_,headers=call('GET','/',base='http://127.0.0.1:3223');assert status==200
 lower={k.lower():v for k,v in headers.items()};assert lower.get('server')=='nginx' and lower.get('referrer-policy')=='strict-origin-when-cross-origin'
 assert call('GET','/api/health',base='http://127.0.0.1:3223')[0]==401
 test=subprocess.run(['node',str(OUT/'ui-03-check.mjs')],cwd=ROOT,capture_output=True,text=True,timeout=300)
 (OUT/'nginx-amd64-ui.log').write_text(test.stdout+test.stderr)
 ui=json.loads((OUT/'ui-03-results.json').read_text());(OUT/'nginx-amd64-ui-results.json').write_text(json.dumps(ui,indent=2)+'\n')
 inspect=json.loads(docker('inspect',RUN))[0];assert inspect['Image']==image['Id']
 version=subprocess.run(['docker','exec',RUN,'nginx','-V'],capture_output=True,text=True,check=True)
 packages=docker('exec',RUN,'apk','info','-vv');alpine=docker('exec',RUN,'cat','/etc/alpine-release')
 metadata={'nginx':(version.stdout+version.stderr).strip(),'alpine':alpine,'packages':packages.splitlines()};(OUT/'nginx-amd64-runtime-metadata.json').write_text(json.dumps(metadata,indent=2)+'\n')
 assert 'nginx/1.30.8' in metadata['nginx']
 result={'status':'PASS_NGINX_AMD64_RUNTIME' if test.returncode==0 and ui['status']=='PASS' else 'FAIL_NGINX_AMD64_UI','pilot_run':EXPECTED,'image_id':image['Id'],'built_equals_running':True,'platform':'linux/amd64','nginx_version':'1.30.8','alpine':alpine,'smoke':smoke,'anonymous_health':401,'ui_checks':len(ui['checks']),'axe_audits':len(ui['audits']),'axe_violations':sum(len(a['violations']) for a in ui['audits']),'js_errors':ui['javascript_errors'],'all_static_assets_identical':comparison.get('all_static_assets_identical'),'app_source_changed':False,'sidecar_limits':{'cpu_cores':.25,'memory_bytes':134217728,'readonly':True,'user':'101:101','cap_drop':['ALL'],'no_new_privileges':True},'scope':'newAMD64NginxsidecaronexistingmixedpilotHub; notnativeUbuntu; domain/scheduler/settingsnotmodified','production_accessed':False}
 if color_fix.exists():result.update({'app_source_changed':True,'intentional_change':'StatCardstatusforegroundusesexistingNWthemeinktokens; confirmedhistoricalnormalSecured1.74contrastfailure','color_fix_evidence':'nginx-amd64-color-fix.json'})
 if args.normal_replay:
  events=[json.loads(line) for line in EVENTS.read_text().splitlines()]
  start=next(e['at'] for e in events if e.get('event')=='phase_start' and e.get('phase')=='normal')
  end=next(e['at'] for e in events if e.get('event')=='phase_end' and e.get('phase')=='normal')
  query="SELECT json_agg(result_json ORDER BY domain) FROM (SELECT DISTINCT ON(domain) domain,result_json FROM check_history WHERE checked_at>='"+start+"'::timestamptz AND checked_at<'"+end+"'::timestamptz AND result_json IS NOT NULL AND job_id IS NOT NULL ORDER BY domain,checked_at DESC) q"
  records=json.loads(docker('exec',state['db'],'psql','-X','-qAt','-U','appmon','-d','appmon','-c',query));assert len(records)==50 and all(r['ssl']['valid'] and r['ssl']['days_remaining']>30 for r in records)
  snapshot=Path('/private/tmp/appmon-phase10-normal-ui-replay.json');fd=os.open(snapshot,os.O_WRONLY|os.O_CREAT|os.O_EXCL,0o600)
  try:os.write(fd,json.dumps({'results':records,'normal_window':{'start':start,'end':end}}).encode())
  finally:os.close(fd)
  try:
   replay=subprocess.run(['node',str(OUT/'ui-secured-replay.mjs')],cwd=ROOT,capture_output=True,text=True,timeout=120)
   (OUT/'ui-secured-replay.log').write_text(replay.stdout+replay.stderr);result['secured_replay_status']=json.loads((OUT/'ui-secured-replay-results.json').read_text())['status']
  finally:snapshot.unlink(missing_ok=True)
 (OUT/'nginx-amd64-results.json').write_text(json.dumps(result,indent=2)+'\n');print(json.dumps(result,indent=2),flush=True)
 assert result['status']=='PASS_NGINX_AMD64_RUNTIME','UI on runtime upgrade failed'
 if args.normal_replay:assert result['secured_replay_status']=='PASS_UI_SECURED_REPLAY','historicalnormalSecuredbranchfailedcontrast'
except BaseException as exc:
 (OUT/'nginx-amd64-failure.json').write_text(json.dumps({'status':'FAILED_OR_INTERRUPTED','at':now(),'run':EXPECTED,'exception_type':type(exc).__name__,'message':str(exc)[:1000]},indent=2)+'\n');raise
finally:
 cleaned_reader=False
 if reader and admin_token:
  try:cleaned_reader=parsed('DELETE','/auth/users/'+reader,token=admin_token)[0]==200
  except Exception:pass
 if UISTATE.exists():
  try:
   saved=json.loads(UISTATE.read_text())
   if saved.get('user_username')==reader:UISTATE.unlink()
  except (OSError,ValueError):pass
 if started:subprocess.run(['docker','rm','-f',RUN],capture_output=True)
 if state:
  try:event('external_frontend_ui_end',sidecar=RUN,reader_removed=cleaned_reader,result=(result or {}).get('status','FAIL'))
  except Exception:pass
 cleanup={'sidecar_removed':not started or subprocess.run(['docker','inspect',RUN],capture_output=True).returncode!=0,'temporary_reader_created':bool(reader),'temporary_reader_removed':cleaned_reader if reader else True,'private_ui_state_removed':not UISTATE.exists(),'domain_pilot_stopped':False}
 (OUT/'nginx-amd64-cleanup.json').write_text(json.dumps(cleanup,indent=2)+'\n')
