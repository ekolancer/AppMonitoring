#!/usr/bin/env python3
"""Detached, owned-fixture validation. No production endpoint or existing database input."""
import argparse,datetime,hashlib,json,os,platform,re,secrets,shutil,signal,subprocess,sys,tarfile,tempfile,threading,time
from pathlib import Path
BASE=Path(__file__).resolve().parent
IMAGE=re.compile(r'sha256:[0-9a-f]{64}\Z');NAMESPACE=re.compile(r'appmon-dev-[a-z0-9-]{3,16}\Z')
ROLES=('backend','pilot_backend','agent','fixture','database')
def now():return datetime.datetime.now(datetime.timezone.utc).isoformat()
def digest(data):return hashlib.sha256(data).hexdigest()
def atomic(path,value):
 data=(json.dumps(value,indent=2)+'\n').encode();fd,tmp=tempfile.mkstemp(prefix='.'+path.name+'.',dir=path.parent)
 try:
  with os.fdopen(fd,'wb') as f:f.write(data);f.flush();os.fsync(f.fileno())
  os.replace(tmp,path)
 finally:
  if os.path.exists(tmp):os.unlink(tmp)

def read(path):return json.loads(path.read_text())
def cmd(args,timeout=120,input=None):
 p=subprocess.run(args,input=input,capture_output=True,text=True,timeout=timeout)
 if p.returncode:raise RuntimeError('command failed: '+' '.join(args[:3]))
 return p.stdout

def pin_local_daemon():
 context=os.environ.get('DOCKER_CONTEXT');endpoint=os.environ.get('DOCKER_HOST')
 if context or not endpoint:
  context=context or cmd(['docker','context','show']).strip();endpoint=json.loads(cmd(['docker','context','inspect',context]))[0]['Endpoints']['docker']['Host']
 assert endpoint.startswith('unix://'),'only the local Unix Docker daemon is supported; remote contexts are rejected'
 os.environ.pop('DOCKER_CONTEXT',None);os.environ['DOCKER_HOST']=endpoint
 return endpoint

PACKAGE_FILES=('test_ca_startup.py','runner.py','package.py','audit_run.py','verify_bundle.py','test_runner.py','test_audit_run.py','test_verify_bundle.py','README.md','offline-review.md','ops-checklist.md','ops-checklist-template.json','host-profile-template.json','verifier-results.json','profile.example.json','metrics_evaluate.py','metrics.py','capture_source.py','runner-results.json','harness/pilot-load.py','harness/pilot-fixture.py','harness/agent50-check.py','harness/agent50-supervisor.py')
def source_manifest():
 files={}
 for name in PACKAGE_FILES:
  p=BASE/name
  if p.exists():
   assert p.is_file() and not p.is_symlink(),'package sources must be regular owned files'
   files[name]=digest(p.read_bytes())
 return {'schema_version':1,'files':files}

def validate_config(config,mode):
 images=config.get('images',{});assert all(isinstance(images.get(r),str) and IMAGE.fullmatch(images[r]) for r in ROLES),'all five immutable local image IDs required'
 d=dict(config.get('durations',{}));defaults={'normal':3600,'mixed':21600,'warmup':120,'seed_minutes':43200,'drain':120}
 if mode=='smoke':
  defaults={'normal':5,'mixed':120,'warmup':3,'seed_minutes':2,'drain':90};d=dict(config.get('smoke_durations',{}))
 for k,v in defaults.items():d.setdefault(k,v)
 assert all(type(v) is int and v>0 for v in d.values()),'positive integer durations required'
 if mode=='smoke':assert d['normal']<=30 and d['mixed']<=120 and d['warmup']<=10 and d['seed_minutes']<=10 and d['drain']<=120,'smoke orchestration must stay short'
 if mode=='g10':assert all(d[k]>=defaults[k] for k in ['normal','mixed','warmup','seed_minutes','drain']),'G10 durations/data cannot be shortened'
 return {**config,'images':images,'durations':d}
def observed_pilot_phase(progress,previous):
 phase=progress.get('phase')
 if phase is None:return previous
 if phase not in ('setup','warmup','normal','mixed','drain','collect','finalize'):
  raise RuntimeError('invalid pilot phase')
 return phase

def agent_completed_during_drain(public,manifest,phase,exit_code):
 if exit_code!=0 or phase not in ('drain','collect','finalize'):return False
 try:
  marker=read(public/'agent50-collected.json');result=read(public/'agent50-results.json');checks=result.get('checks',{})
  required=('agent_count_50','all_alive_initial_complete','churn_lower_bound','per_node_memory','spool_drained','health_recovered','all500_latest_hashes_match','minimum_events','pilot_dependency_valid','collection_complete')
  if manifest['mode']=='g10':required+=('duration_full',)
  ident=manifest['run_id'];expected='SMOKE_NOT_G10' if manifest['mode']=='smoke' else 'PASS_LOCAL_AGENT50'
  return marker.get('run_id')==ident and marker.get('status')=='COLLECTED' and marker.get('checks')==checks and result.get('run')==ident+'-agents' and result.get('domain_pilot_run')==ident+'-pilot' and result.get('status')==expected and result.get('image')==manifest['images']['agent'] and all(checks.get(k) is True for k in required)
 except (OSError,ValueError,KeyError,TypeError):return False

def owned(run_dir):
 assert not run_dir.is_symlink(),'run directory must not be a symlink'
 run=run_dir.resolve();marker=read(run/'owner.json');assert marker['run_id']==run.name and re.fullmatch(r'appmon-dev-[a-z0-9-]{8,50}',run.name)
 assert not run.is_symlink() and marker['uid']==os.getuid(),'run owner mismatch'
 return run,marker
def boot_id():
 try:return digest(Path('/proc/sys/kernel/random/boot_id').read_bytes())
 except OSError:return None

def launch(args):
 assert NAMESPACE.fullmatch(args.namespace),'namespace must start appmon-dev- and use 3..16 lowercase letters/digits/hyphens'
 config=validate_config(read(args.config),args.mode)
 if args.supervisor=='systemd-user':
  assert platform.system()=='Linux' and cmd(['loginctl','show-user',str(os.getuid()),'--property=Linger','--value']).strip()=='yes','Enable systemd user linger before launch'
 else:assert args.mode=='smoke','G10 requires systemd-user supervisor with linger'
 if args.mode=='g10':
  assert config.get('build_source_sha256') and all(re.fullmatch(r'[0-9a-f]{64}',v) for v in config['build_source_sha256'].values()),'G10 needs the release build-source hash manifest from the offline handoff'
  release=platform.freedesktop_os_release();assert platform.system()=='Linux' and platform.machine()=='x86_64' and release.get('ID')=='ubuntu' and release.get('VERSION_ID')=='24.04','G10 requires native Ubuntu24.04 AMD64; use explicit smoke elsewhere'
 run_root=args.run_root.expanduser().resolve();assert run_root!=BASE and BASE not in run_root.parents,'run root must be outside package'
 run_root.mkdir(mode=0o700,parents=True,exist_ok=True)
 ident=args.namespace+'-'+datetime.datetime.now(datetime.timezone.utc).strftime('%Y%m%d%H%M%S')+'-'+secrets.token_hex(3);assert len(ident)<=61
 run=run_root/ident;run.mkdir(mode=0o700);(run/'private').mkdir(mode=0o700);(run/'public').mkdir(mode=0o700)
 marker={'schema_version':1,'run_id':ident,'uid':os.getuid(),'created_at':now(),'nonce':secrets.token_hex(24)};atomic(run/'owner.json',marker)
 sources=source_manifest();sources['runtime_source_sha256']=config.get('build_source_sha256',{});sources['runtime_source_manifest_sha256']=config.get('build_source_manifest_sha256');atomic(run/'public/source-manifest.json',sources);source_hash=digest((run/'public/source-manifest.json').read_bytes())
 manifest={'schema_version':1,'run_id':ident,'namespace':ident,'mode':args.mode,'started_at':now(),'requested_durations':config['durations'],'images':config['images'],'runtime_image':config['images']['pilot_backend'],'production_tools_image':config['images']['backend'],'source_manifest_sha256':source_hash,'source_sha256':sources['files'],'host_profile_evidence':'host-profile.json','platform':'linux/amd64'}
 atomic(run/'public/run-manifest.json',manifest);atomic(run/'public/image-manifest.json',{'schema_version':1,'images':config['images']});atomic(run/'public/profile.json',{'mode':args.mode,**config['durations'],'domains':50,'agent_processes':50,'files_per_agent':10,'changes_per_minute_per_agent':10})
 atomic(run/'private/config.json',config);atomic(run/'public/status.json',{**common(manifest),'status':'STARTING','run_id':ident,'at':now(),'pid':None})
 worker_command=[sys.executable,str(BASE/'runner.py'),'worker','--run-dir',str(run)]
 if args.supervisor=='systemd-user':
  assert platform.system()=='Linux','systemd-user requires Linux; smoke may explicitly use session supervisor'
  linger=cmd(['loginctl','show-user',str(os.getuid()),'--property=Linger','--value']).strip();assert linger=='yes','Enable user linger before detached G10: loginctl enable-linger <user>'
  cmd(['systemd-run','--user','--collect','--unit',ident,'--property=Type=exec','--property=Restart=no','--property=UMask=0077','--property=KillMode=mixed','--property=TimeoutStopSec=900','--property=StandardOutput=append:'+str(run/'private/worker.log'),'--property=StandardError=append:'+str(run/'private/worker.log'),*worker_command])
  pid=int(cmd(['systemctl','--user','show',ident,'--property=MainPID','--value']).strip())
 else:
  assert args.mode=='smoke','G10 uses systemd-user with linger; session supervisor is smoke-only'
  log=(run/'private/worker.log').open('ab',buffering=0)
  process=subprocess.Popen(worker_command,stdin=subprocess.DEVNULL,stdout=log,stderr=subprocess.STDOUT,start_new_session=True,close_fds=True);log.close();pid=process.pid
 atomic(run/'private/process.json',{'pid':pid,'boot_id_sha256':boot_id(),'command_run_dir':str(run),'supervisor':args.supervisor,'unit':ident if args.supervisor=='systemd-user' else None})
 print(json.dumps({'run_dir':str(run),'run_id':ident,'pid':pid,'mode':args.mode,'status_command':f'python3 runner.py status --run-dir {run}'}))

def status(args):
 run,_=owned(args.run_dir);s=read(run/'public/status.json');proc=read(run/'private/process.json') if (run/'private/process.json').exists() else {'pid':s.get('pid'),'boot_id_sha256':s.get('boot_id_sha256')}
 if s['status'] in ['RUNNING','STARTING']:
  alive=False
  try:
   os.kill(proc['pid'],0)
   if platform.system()=='Linux':alive=str(run).encode() in Path(f"/proc/{proc['pid']}/cmdline").read_bytes() and proc.get('boot_id_sha256')==boot_id()
   else:alive=True
  except (OSError,KeyError):pass
  if not alive:s={**s,'status':'INTERRUPTED','reason':'worker process or boot identity no longer matches; timed run cannot be resumed as continuous'}
 print(json.dumps(s,indent=2))
def stop(args):
 run,_=owned(args.run_dir);s=read(run/'public/status.json');assert s['status'] in ['STARTING','RUNNING'],'run is not active'
 proc=read(run/'private/process.json');assert platform.system()=='Linux' and proc['boot_id_sha256']==boot_id() and str(run).encode() in Path(f"/proc/{proc['pid']}/cmdline").read_bytes(),'worker identity mismatch'
 os.kill(proc['pid'],signal.SIGTERM);print('stop requested; collection and owned cleanup remain in worker')

def common(manifest):return {k:manifest[k] for k in ['run_id','source_manifest_sha256','images']}
def io_probe(run,manifest):
 name=manifest['run_id']+'-io';image=manifest['images']['fixture'];volume=False
 code="""import os,time,hashlib,json
p='/probe/io.bin';block=os.urandom(1048576);h=hashlib.sha256();tick=time.monotonic()
with open(p,'wb') as f:
 for _ in range(64):f.write(block);h.update(block)
 f.flush();os.fsync(f.fileno())
write=time.monotonic()-tick;tick=time.monotonic();r=hashlib.sha256()
with open(p,'rb') as f:
 while True:
  b=f.read(1048576)
  if not b:break
  r.update(b)
s=os.statvfs('/probe');os.unlink(p)
print(json.dumps({'status':'PASS' if h.hexdigest()==r.hexdigest() else 'FAIL','bytes':67108864,'write_seconds':write,'read_seconds':time.monotonic()-tick,'sha256_written':h.hexdigest(),'sha256_read':r.hexdigest(),'fsync':True,'statvfs':{'total_bytes':s.f_blocks*s.f_frsize,'free_bytes':s.f_bavail*s.f_frsize}}))
"""
 try:
  cmd(['docker','volume','create','--label','appmon.validation.run='+manifest['run_id'],name]);volume=True;info=json.loads(cmd(['docker','volume','inspect',name]))[0]
  data=json.loads(cmd(['docker','run','--rm','--pull','never','--label','appmon.validation.run='+manifest['run_id'],'--network','none','--platform','linux/amd64','--user','0:0','--cpus','.5','--memory','128m','-v',name+':/probe','--entrypoint','python3',image,'-c',code],timeout=120));return {**data,'owned_volume':name,'volume_mountpoint':info.get('Mountpoint'),'container_image':image}
 finally:
  if volume:cmd(['docker','volume','rm',name])

def cleanup(namespace):
 observations=[]
 for kind,listing,remove in [('container',['docker','ps','-aq'],['docker','rm','-f','-v']),('network',['docker','network','ls','-q'],['docker','network','rm']),('volume',['docker','volume','ls','-q'],['docker','volume','rm'])]:
  names=cmd([*listing,'--filter','label=appmon.validation.run='+namespace]).split()
  for name in names:
   try:cmd([*remove,name]);observations.append({'kind':kind,'id':name,'removed':True})
   except RuntimeError:observations.append({'kind':kind,'id':name,'removed':False})
 remaining={kind:cmd([*listing,'--filter','label=appmon.validation.run='+namespace]).split() for kind,listing in [('container',['docker','ps','-aq']),('network',['docker','network','ls','-q']),('volume',['docker','volume','ls','-q'])]}
 return observations,remaining

def find_host_backups(proc_root=Path('/proc')):
 backups=[]
 try:entries=list(proc_root.iterdir())
 except OSError:raise RuntimeError('HOST_PROCESS_INVENTORY_UNAVAILABLE') from None
 for entry in entries:
  if not entry.name.isdigit():continue
  try:name=(entry/'comm').read_text().strip()
  except (OSError,UnicodeError):continue
  if name in ('pg_dump','pg_dumpall','pg_basebackup','pg_restore'):
   backups.append({'pid':int(entry.name),'name':name})
 return sorted(backups,key=lambda p:p['pid'])

def assert_no_host_backup(public,phase,proc_root=Path('/proc'),record_empty=False):
 backups=find_host_backups(proc_root)
 if backups or record_empty:
  atomic(public/'host-backup-check.json',{'run_id':public.parent.name,'at':now(),'phase':phase,'status':'CONFLICT' if backups else 'NO_VISIBLE_BACKUP','processes':backups,'scope':'visible native process names only; no command arguments or environment collected','external_processes_stopped':False})
 if backups:raise RuntimeError('HOST_BACKGROUND_BACKUP_DETECTED')

def worker(args):
 run,_=owned(args.run_dir);public=run/'public';private=run/'private';manifest=read(public/'run-manifest.json');config=read(private/'config.json');namespace=manifest['run_id'];identity=common(manifest);children=[];stopping=threading.Event();failure=None;disk_samples=[];observations={**identity,'schema_version':1,'disk_samples':disk_samples};io={};actual_mount={};phase='preflight';docker_validated=False
 
 if hasattr(signal,'SIGHUP'):signal.signal(signal.SIGHUP,signal.SIG_IGN)
 signal.signal(signal.SIGTERM,lambda *_:stopping.set());signal.signal(signal.SIGINT,lambda *_:stopping.set())
 def save(state='RUNNING',**extra):atomic(public/'status.json',{**identity,'status':state,'run_id':namespace,'pid':os.getpid(),'boot_id_sha256':boot_id(),'at':now(),'phase':phase,**extra})
 def child(script,extra,log):
  f=(private/log).open('wb');p=subprocess.Popen([sys.executable,str(BASE/'harness'/script),'--run-dir',str(public),'--private-dir',str(private),'--namespace',namespace,'--mode',manifest['mode'],*extra],stdout=f,stderr=subprocess.STDOUT,cwd=BASE);f.close();children.append(p);return p
 try:
  save();validate_config(config,manifest['mode']);assert config['images']==manifest['images'] and config['durations']==manifest['requested_durations'],'run configuration changed after launch'
  assert digest((public/'source-manifest.json').read_bytes())==manifest['source_manifest_sha256'],'source manifest changed after launch'
  if manifest['mode']=='g10':
   release=platform.freedesktop_os_release();assert platform.system()=='Linux' and platform.machine()=='x86_64' and release.get('ID')=='ubuntu' and release.get('VERSION_ID')=='24.04','native G10 host required'
  endpoint=pin_local_daemon();docker_validated=True
  atomic(private/'daemon.json',{'endpoint':endpoint})
  if platform.system()=='Linux':assert_no_host_backup(public,phase,record_empty=True)
  sources=read(public/'source-manifest.json');assert all(digest((BASE/name).read_bytes())==sha for name,sha in sources['files'].items()),'package source differs from launch manifest'
  for role,image in manifest['images'].items():
   v=json.loads(cmd(['docker','image','inspect',image]))[0];assert v['Id']==image and v['Os']=='linux' and v['Architecture']=='amd64','local image identity/platform mismatch'
  try:release=getattr(platform,'freedesktop_os_release',lambda:{})()
  except OSError:release={}
  memory=0
  try:memory=int(next(line.split()[1] for line in Path('/proc/meminfo').read_text().splitlines() if line.startswith('MemTotal:')))*1024
  except (OSError,StopIteration):pass
  docker_info=json.loads(cmd(['docker','info','--format','{{json .}}']))
  observations.update(os_release=release,architecture=platform.machine(),runtime_architecture='amd64',cpu_count=os.cpu_count(),memory_bytes=memory,boot_id_sha256=boot_id(),docker={'server_version':docker_info.get('ServerVersion'),'architecture':docker_info.get('Architecture'),'data_root':docker_info.get('DockerRootDir')})
  io=io_probe(run,manifest);observations['io_probe']=io;atomic(public/'host-observations.json',observations)
  d=config['durations'];pilot=child('pilot-load.py',['--normal-seconds',str(d['normal']),'--mixed-seconds',str(d['mixed']),'--warmup-seconds',str(d['warmup']),'--seed-minutes',str(d['seed_minutes']),'--drain-seconds',str(d['drain']),'--runtime-image',config['images']['pilot_backend'],'--production-image',config['images']['backend'],'--fixture-image',config['images']['fixture'],'--db-image',config['images']['database']],'pilot.log')
  deadline=time.monotonic()+300
  while not (public/'pilot-progress.json').exists():
   assert pilot.poll() is None and time.monotonic()<deadline,'pilot setup did not publish progress'
   if stopping.wait(.5):raise InterruptedError('operator stopped run')
  agent=child('agent50-check.py',['--image',config['images']['agent']],'agent.log');started=time.monotonic();last_sample=0
  while pilot.poll() is None:
   if stopping.is_set():raise InterruptedError('operator stopped run')
   try:phase=observed_pilot_phase(read(public/'pilot-progress.json'),phase)
   except (OSError,ValueError):pass
   if platform.system()=='Linux':assert_no_host_backup(public,phase)
   agent_code=agent.poll()
   if agent_code is not None and not agent_completed_during_drain(public,manifest,phase,agent_code):raise RuntimeError('agent controller ended before valid drain collection; preserve evidence and fail timed profile')
   save()
   if time.monotonic()-last_sample>=15:
    statefile=private/'pilot-state.json'
    if statefile.exists():
     try:
      state=read(statefile)
      mounts=json.loads(cmd(['docker','inspect',state['db']]))[0]['Mounts'];mount=next(m for m in mounts if m['Destination']=='/var/lib/postgresql/data');actual_mount={'volume':mount.get('Name'),'host_mountpoint':mount.get('Source'),'container_destination':mount['Destination'],'verified':mount.get('Type')=='volume' and mount.get('Name')==namespace+'-dbdata'}
      fields=cmd(['docker','exec',state['db'],'df','-Pk','/var/lib/postgresql/data'],timeout=10).splitlines()[-1].split();disk_samples.append({'at':now(),'total_bytes':int(fields[1])*1024,'free_bytes':int(fields[3])*1024,'scope':'postgres_data_volume','mountpoint':'/var/lib/postgresql/data'})
     except (OSError,RuntimeError,StopIteration,ValueError,IndexError):pass
    last_sample=time.monotonic();observations['actual_data_mount']=actual_mount;atomic(public/'host-observations.json',observations)
   assert time.monotonic()-started<sum(d[k] for k in ['normal','mixed','warmup','drain'])+2400,'overall owned validation deadline exceeded'
   stopping.wait(2)
  phase='collect';save();agent.wait(timeout=280)
  if pilot.returncode or agent.returncode:failure='one or more workload controllers failed; audit results remain mandatory'
 except BaseException as error:
  failure=type(error).__name__+': '+str(error)
 finally:
  phase='collect';save(failure=failure)
  for p in reversed(children):
   if p.poll() is None:p.terminate()
  for p in reversed(children):
   try:p.wait(timeout=280)
   except subprocess.TimeoutExpired:p.kill();p.wait();failure=failure or 'controller cleanup deadline exceeded'
  cleanup_observations=[];remaining={'unknown':['cleanup not attempted']}
  try:
   if docker_validated:cleanup_observations,remaining=cleanup(namespace)
  except (OSError,RuntimeError,subprocess.TimeoutExpired):failure=failure or 'owned cleanup unavailable'
  # Private runtime credentials disappear before an export is permitted.
  for p in private.iterdir():
   if p.name in ['process.json','config.json','daemon.json'] or p.suffix=='.log':
    if p.is_file():p.chmod(0o600)
    continue
   if p.is_dir():shutil.rmtree(p)
   elif p.name!='worker.log':p.unlink()
  clean=not any(remaining.values());atomic(public/'cleanup.json',{**identity,'status':'PASS' if clean else 'FAIL','owned_resources_removed':clean,'credential_state_removed':not (private/'pilot-state.json').exists(),'observations':cleanup_observations,'remaining':remaining})
  observations['io_probe']=io;observations['actual_data_mount']=actual_mount;atomic(public/'host-observations.json',observations)
  fs=io.get('statvfs',{});totals=[s['total_bytes'] for s in disk_samples];fractions=[s['free_bytes']/s['total_bytes'] for s in disk_samples if s['total_bytes']]
  native=observations.get('os_release',{}).get('ID')=='ubuntu' and observations.get('os_release',{}).get('VERSION_ID')=='24.04' and observations.get('architecture')=='x86_64'
  host={**identity,'status':'PENDING','evidence_files':['public/host-observations.json'],'host_os':'Ubuntu 24.04 LTS' if native else observations.get('os_release',{}).get('PRETTY_NAME',platform.system()),'host_architecture':observations.get('architecture'),'runtime_architecture':'amd64','emulated':not native,'cpu_count':observations.get('cpu_count',0),'memory_bytes':observations.get('memory_bytes',0),'disk_bytes':min(totals) if totals else None,'minimum_free_fraction':min(fractions) if fractions else None,'disk_io_measured':io.get('status')=='PASS' and io.get('fsync') is True and io.get('sha256_written')==io.get('sha256_read'),'actual_data_mount_verified':actual_mount.get('verified',False)}
  if native and host['cpu_count']>=4 and host['memory_bytes']>=7_000_000_000 and (host['disk_bytes'] or 0)>=200_000_000_000 and (host['minimum_free_fraction'] or 0)>=.2 and host['disk_io_measured'] and host['actual_data_mount_verified'] and len(disk_samples)>=2:host['status']='PASS'
  atomic(public/'host-profile.json',host)
  supplied=config.get('ops',{});safe_ops={}
  for key in ['decision_owner','key_recovery_owner']:
   value=supplied.get(key)
   if isinstance(value,str) and len(value)<=128 and '\n' not in value:safe_ops[key]=value
  for key in ['attempt_budget_hours','recovery_budget_hours']:
   if type(supplied.get(key)) is int:safe_ops[key]=supplied[key]
  for key in ['key_restore_verified','internal_allowlist_reviewed','single_writer_sender_verified']:
   if type(supplied.get(key)) is bool:safe_ops[key]=supplied[key]
  atomic(public/'ops-observations.json',{**identity,'status':'PENDING','operator_input_present':bool(supplied),'declared_fields':safe_ops,'note':'Operator declarations require independent release-owner review; no key material is collected'})
  ops={**identity,**safe_ops,'status':'PENDING','evidence_files':['public/ops-observations.json'],'production_accessed':False,'cutover_authorized':False};atomic(public/'ops-checklist.json',ops)
  code_changes=[]
  for name,sha in manifest.get('source_sha256',{}).items():
   if name.endswith('.py'):
    try:matches=digest((BASE/name).read_bytes())==sha
    except OSError:matches=False
    if not matches:code_changes.append(name)
  if code_changes:failure=failure or 'PACKAGE_CODE_CHANGED_DURING_RUN'
  atomic(public/'source-integrity.json',{**identity,'status':'FAIL' if code_changes else 'PASS','code_changes':code_changes,'checked_before_analysis':True})
  try:
   subprocess.run([sys.executable,str(BASE/'audit_run.py'),'--run-dir',str(public),'--output',str(public/'analysis.json')],check=True,timeout=180)
  except (OSError,subprocess.SubprocessError):atomic(public/'analysis.json',{**identity,'status':'FAIL','error':'audit did not complete','mandatory_checks_not_waived':True});failure=failure or 'audit did not complete'
  analysis=read(public/'analysis.json');phase='finished';final='SMOKE_NOT_G10' if manifest['mode']=='smoke' and not failure and clean else 'FAIL' if failure or not clean or analysis.get('status')=='FAIL' else ('FAIL' if str(analysis.get('status','')).startswith('FAIL') else 'PASS' if analysis.get('status')=='PASS_G10_PROFILE' else 'PENDING')
  if final=='PASS' and (host['status']!='PASS' or ops['status']!='PASS'):final='PENDING'
  save(final,failure=failure,analysis='analysis.json',production_gate_passed=False)
  try:collect(argparse.Namespace(run_dir=run,output=run/'evidence.tar.gz'))
  except Exception:save('FAIL_COLLECTION',failure='public evidence archive was not produced',analysis='analysis.json',production_gate_passed=False)


def collect(args):
 run,_=owned(args.run_dir);s=read(run/'public/status.json');assert s['status'] not in ['RUNNING','STARTING'],'collect terminal runs only; status remains available while detached'
 # Use verifier inventory rules; no logs, private directories or symlinks enter an evidence bundle.
 sys.path.insert(0,str(BASE));from verify_bundle import safe_name,FILE_LIMIT,LIMIT
 files={};payload={}
 for p in sorted((run/'public').iterdir()):
  assert p.is_file() and not p.is_symlink(),'public inventory must be flat regular files';name='public/'+p.name;safe_name(name);assert p.stat().st_size<=FILE_LIMIT,'public artifact exceeds verifier file limit';data=p.read_bytes();payload[name]=data;files[name]={'sha256':digest(data),'size':len(data)}
 assert sum(x['size'] for x in files.values())<=LIMIT-FILE_LIMIT,'public inventory exceeds verifier total limit'
 manifest=(json.dumps({'schema_version':1,'files':files},indent=2)+'\n').encode();assert not args.output.is_symlink(),'output must not be a symlink';output=args.output.expanduser().resolve();assert (run/'public') not in output.parents,'archive output must be outside public inventory';assert not output.exists(),'output archive already exists';output.parent.mkdir(parents=True,exist_ok=True)
 import io
 fd=os.open(output,os.O_WRONLY|os.O_CREAT|os.O_EXCL|getattr(os,'O_NOFOLLOW',0),0o600)
 with os.fdopen(fd,'wb') as archive_file,tarfile.open(fileobj=archive_file,mode='w:gz',format=tarfile.USTAR_FORMAT) as tar:
  for name,data in [('bundle-manifest.json',manifest),*payload.items()]:
   entry=tarfile.TarInfo(name);entry.size=len(data);entry.mode=0o600;entry.mtime=0;tar.addfile(entry,io.BytesIO(data))
 print(json.dumps({'bundle':str(output),'bundle_sha256':digest(output.read_bytes()),'bundle_manifest_sha256':digest(manifest),'run_id':read(run/'public/run-manifest.json')['run_id'],'source_manifest_sha256':read(run/'public/run-manifest.json')['source_manifest_sha256'],'images':read(run/'public/run-manifest.json')['images']}))

def recover(args):
 run,_=owned(args.run_dir);public=run/'public';manifest=read(public/'run-manifest.json');identity=common(manifest)
 proc=read(run/'private/process.json') if (run/'private/process.json').exists() else {}
 try:
  pid=proc.get('pid');alive=bool(pid) and str(run).encode() in Path(f'/proc/{pid}/cmdline').read_bytes() and proc.get('boot_id_sha256')==boot_id()
 except OSError:alive=False
 assert not alive,'live worker owns recovery and cleanup'
 daemon=read(run/'private/daemon.json');assert daemon['endpoint'].startswith('unix://');os.environ.pop('DOCKER_CONTEXT',None);os.environ['DOCKER_HOST']=daemon['endpoint']
 observations,remaining=cleanup(manifest['run_id'])
 atomic(public/'cleanup.json',{**identity,'status':'FAIL' if any(remaining.values()) else 'PASS','owned_resources_removed':not any(remaining.values()),'credential_state_removed':False,'observations':observations,'remaining':remaining,'recovery_after_interruption':True})
 # Recovery never resumes elapsed hours or upgrades an interrupted profile to PASS.
 subprocess.run([sys.executable,str(BASE/'audit_run.py'),'--run-dir',str(public),'--output',str(public/'analysis.json')],check=False,timeout=180)
 atomic(public/'status.json',{**identity,'status':'INTERRUPTED','phase':'finished','at':now(),'reason':'workload worker/boot stopped; analysis of available evidence only; fresh timed run required','production_gate_passed':False})
 print('Interrupted evidence analyzed; rerun full timed profile for G10. Private files remain owned/local and are never bundled.')


def main():
 p=argparse.ArgumentParser(description=__doc__);s=p.add_subparsers(dest='command',required=True)
 a=s.add_parser('launch');a.add_argument('--config',type=Path,required=True);a.add_argument('--run-root',type=Path,required=True);a.add_argument('--namespace',required=True);a.add_argument('--mode',choices=['g10','smoke'],default='g10');a.add_argument('--supervisor',choices=['systemd-user','session'],default='systemd-user');a.set_defaults(fn=launch)
 for name,fn in [('status',status),('stop',stop),('worker',worker),('collect',collect),('recover',recover)]:
  a=s.add_parser(name);a.add_argument('--run-dir',type=Path,required=True);a.set_defaults(fn=fn)
  if name=='collect':a.add_argument('--output',type=Path,required=True)
 args=p.parse_args();args.fn(args)
if __name__=='__main__':main()
