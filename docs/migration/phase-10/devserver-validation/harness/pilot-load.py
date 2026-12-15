#!/usr/bin/env python3
"""Owned 50-domain pilot: 30d seed, two-cycle warmup, 60m normal and 6h mixed.

The cfg(test) server uses production handlers/worker/storage and a fixture-only CA.
No public target, production database, or Telegram service is contacted.
"""
from pathlib import Path
import argparse,base64,collections,datetime,hashlib,json,math,os,re,secrets,shutil,socket,statistics,subprocess,sys,tempfile,threading,time,urllib.error,urllib.request,uuid
ROOT=Path(__file__).resolve().parents[1]
P=argparse.ArgumentParser();P.add_argument('--run-dir',required=True);P.add_argument('--private-dir',required=True);P.add_argument('--namespace',required=True);P.add_argument('--db-image',required=True);P.add_argument('--mode',choices=['g10','smoke'],required=True);P.add_argument('--seed-minutes',type=int,default=43200);P.add_argument('--drain-seconds',type=int,default=120);P.add_argument('--normal-seconds',type=int,default=3600);P.add_argument('--mixed-seconds',type=int,default=21600);P.add_argument('--warmup-seconds',type=int,default=120);P.add_argument('--runtime-image',required=True);P.add_argument('--production-image',required=True);P.add_argument('--fixture-image',required=True);P.add_argument('--platform',default='linux/amd64');ARGS=P.parse_args()
if min(ARGS.normal_seconds,ARGS.mixed_seconds,ARGS.warmup_seconds)<1:raise SystemExit('positive duration required')
OUT=Path(ARGS.run_dir).resolve();PRIVATE=Path(ARGS.private_dir).resolve();assert OUT.is_dir() and PRIVATE.is_dir();assert re.fullmatch(r'appmon-dev-[a-z0-9-]{8,50}',ARGS.namespace)
if ARGS.mode=='g10' and (ARGS.normal_seconds<3600 or ARGS.mixed_seconds<21600 or ARGS.warmup_seconds<120 or ARGS.seed_minutes<43200):raise SystemExit('G10 durations/data cannot be shortened')
RUN=ARGS.namespace+'-pilot';DB=RUN+'-db';BACKEND=RUN+'-backend';FIXTURE=RUN+'-fixture';NETWORK=RUN+'-network'
TMP=Path(tempfile.mkdtemp(prefix='fixture-',dir=PRIVATE));STATE=PRIVATE/'pilot-state.json'
LOG=OUT/'pilot-timeseries.jsonl';API=OUT/'pilot-api.jsonl';PROGRESS=OUT/'pilot-progress.json';EVENTS=OUT/'pilot-events.jsonl'
REQUEST_META=threading.local()
STOP=threading.Event();LOCK=threading.Lock();TOKENLOCK=threading.Lock();TOKEN='';PHASE='setup';TIMED_START=None;CONTINUITY_GAPS=[];AUXILIARY_TRANSPORT_FAILURES=[]
HOST='';METRICS='';OPEN=urllib.request.build_opener(urllib.request.ProxyHandler({}))
DOMAINS=[f'd{i:02}.pilot.test' for i in range(50)];PASSWORD=secrets.token_hex(24);ADMINPASS=secrets.token_urlsafe(24)
ENV={'APPMON_COMMIT_TIMINGS':'1','DATABASE_URL':'','JWT_SIGNING_KEYS_JSON':json.dumps({'pilot':base64.b64encode(secrets.token_bytes(32)).decode()}),'JWT_ACTIVE_KID':'pilot','CONFIG_MASTER_KEY_B64':base64.b64encode(secrets.token_bytes(32)).decode(),'CONFIG_MASTER_KEY_ID':'pilot','BOOTSTRAP_ADMIN_USERNAME':'pilot-admin','BOOTSTRAP_ADMIN_PASSWORD':ADMINPASS,'PASSWORD_HASH_POLICY':'bcrypt','ROLLBACK_WINDOW_CLOSED':'false','BIND_ADDR':'0.0.0.0:8000','METRICS_BIND_ADDR':'0.0.0.0:9000','APPMON_BACKUPS_ENABLED':'false','PILOT_TEST_CA_DER':'/run/pilot-ca.der','PILOT_TEST_NAMESPACE':'appmon-phase10'}
COMMANDS=[]
def now():return datetime.datetime.now(datetime.timezone.utc).isoformat()
def record(path,value):
 with LOCK:
  with path.open('a') as f:f.write(json.dumps(value,separators=(',',':'))+'\n')
def event(name,**details):record(EVENTS,{'at':now(),'phase':PHASE,'event':name,**details})
def command(args,timeout=120,check=True,input=None):
 try:p=subprocess.run(args,cwd=ROOT,capture_output=True,text=True,input=input,timeout=timeout)
 except subprocess.TimeoutExpired:raise RuntimeError('OWNED_COMMAND_TIMEOUT') from None
 if check and p.returncode:
  text=p.stderr[-3000:]
  for secret in [PASSWORD,ADMINPASS,*ENV.values()]:
   if len(secret)>20:text=text.replace(secret,'[REDACTED]')
  raise RuntimeError('command failed '+repr(args[:3])+': '+text)
 return p.stdout

def docker(*args,**kw):
 args=list(args)
 if args and args[0]=='run':args[1:1]=['--pull','never','--label','appmon.validation.run='+ARGS.namespace]
 if args[:2] in (['network','create'],['volume','create']):args[2:2]=['--label','appmon.validation.run='+ARGS.namespace]
 return command(['docker',*args],**kw)

class BackendStartupError(Exception):pass

def prepare_public_ca(path):
 # Only the public certificate crosses the non-root bind mount boundary.
 path.chmod(0o644)

def require_normal_commit_budget(report):
 checks=report.get('checks',{})
 required=('normal_commit_p95_upper_le250ms','commit_observations_sufficient','normal_commit_failures_zero','commit_absolute_le5s')
 if not all(checks.get(key) is True for key in required):raise RuntimeError('NORMAL_COMMIT_SLO_FAILED')

def allocate_backend_ports():
 # Docker's automatic host ports can change on restart; explicit loopback ports persist.
 with socket.socket(socket.AF_INET,socket.SOCK_STREAM) as api,socket.socket(socket.AF_INET,socket.SOCK_STREAM) as metrics:
  api.bind(('127.0.0.1',0));metrics.bind(('127.0.0.1',0))
  return (api.getsockname()[1],metrics.getsockname()[1])

def backend_ports(info):
 state=info.get('State',{})
 if not state.get('Running'):
  raise BackendStartupError('BACKEND_STARTUP_FAILED')
 ports=info.get('NetworkSettings',{}).get('Ports') or {}
 for port in ('8000/tcp','9000/tcp'):
  bindings=ports.get(port)
  if not bindings:return None
  if len(bindings)!=1 or bindings[0].get('HostIp')!='127.0.0.1':
   raise BackendStartupError('BACKEND_PORT_BINDING_UNSAFE')
  value=bindings[0].get('HostPort','')
  if not value.isdigit() or not 0<int(value)<65536:return None
 return ports

def sql(query,timeout=180):return docker('exec',DB,'psql','-X','-v','ON_ERROR_STOP=1','-U','appmon','-d','appmon','-At','-c',query,timeout=timeout).strip()
def wait(fn,seconds=120):
 end=time.monotonic()+seconds
 while time.monotonic()<end:
  try:
   value=fn()
   if value:return value
  except (RuntimeError,OSError,ValueError):pass
  time.sleep(.5)
 raise RuntimeError('fixture condition timeout')
def request(method,path,body=None,token=None,headers=None):
 REQUEST_META.request_id=None
 def capture(headers):
  try:REQUEST_META.request_id=str(uuid.UUID(headers.get('X-Request-ID','')))
  except (ValueError,TypeError,AttributeError):pass
 h=dict(headers or {})
 if token:h['Authorization']='Bearer '+token
 if body is not None:h['Content-Type']='application/json'
 r=urllib.request.Request(HOST+path,data=json.dumps(body).encode() if body is not None else None,method=method,headers=h)
 try:
  with OPEN.open(r,timeout=8) as q:
   capture(q.headers);return q.status,json.loads(q.read())
 except urllib.error.HTTPError as e:
  capture(e.headers);return e.code,json.loads(e.read())
def login():
 global TOKEN
 with TOKENLOCK:
  status,body=request('POST','/auth/login',{'username':'pilot-admin','password':ADMINPASS})
  if status!=200:raise RuntimeError('fixture login failed '+str(status))
  TOKEN=body['access_token'];return TOKEN

def authorized(method,path,body=None,headers=None):
 status,value=request(method,path,body,TOKEN,headers)
 if status==401:login();status,value=request(method,path,body,TOKEN,headers)
 return status,value

def reader(number):
 endpoints=['/monitor/results/summary','/monitor/domains','/monitor/results/d00.pilot.test'];i=0
 while not STOP.is_set():
  phase=PHASE;started=time.monotonic();status=0;code=None
  try:
   status,value=authorized('GET',endpoints[(i+number)%len(endpoints)])
   if status!=200 and isinstance(value,dict):code=value.get('code') if isinstance(value.get('code'),str) and re.fullmatch(r'[A-Z0-9_]{1,64}',value['code']) is not None else None
  except (OSError,ValueError,RuntimeError):pass
  record(API,{'at':now(),'phase':phase,'client':number,'path':endpoints[(i+number)%len(endpoints)],'status':status,'code':code,'request_id':getattr(REQUEST_META,'request_id',None),'seconds':round(time.monotonic()-started,6)})
  i+=1;STOP.wait(max(.05,2-(time.monotonic()-started)))

def database_log_summary(raw):
 counts=collections.Counter()
 for severity,code in re.findall(r'\b(ERROR|FATAL|PANIC):\s+([0-9A-Z]{5}):',raw):
  counts[severity+':'+code]+=1
 return {'sqlstate_counts':dict(counts),'lock_wait_logged':'still waiting for' in raw,'raw_log_exported':False,'limitation':'SQLSTATE logs do not identify client-side pool acquisition timeouts'}

def db_metrics():
 q="""SELECT json_build_object(
 'jobs',(SELECT coalesce(json_object_agg(coalesce(status,'parent'),n),'{}') FROM (SELECT status,count(*) n FROM jobs WHERE job_type='monitoring' GROUP BY status)x),
 'scheduled_completed',(SELECT count(*) FROM jobs WHERE job_type='monitoring' AND source_kind='scheduled' AND status='completed'),
 'queue_age_seconds',(SELECT coalesce(extract(epoch FROM clock_timestamp()-min(submitted_at)),0) FROM jobs WHERE status='pending'),
 'running',(SELECT count(*) FROM jobs WHERE status='running'),
 'coalesced_slots',(SELECT coalesce(sum(coalesced_slots_count),0) FROM monitor_schedules),
 'outbox_oldest_pending_seconds',(SELECT coalesce(extract(epoch FROM clock_timestamp()-min(created_at)),0) FROM alert_outbox WHERE status='pending'),
 'outbox_pending',(SELECT count(*) FROM alert_outbox WHERE status='pending'),
 'db_connections',(SELECT count(*) FROM pg_stat_activity WHERE datname=current_database()),
 'db_session_waits',(SELECT coalesce(json_agg(row_to_json(x)),'[]') FROM (SELECT state,wait_event_type,wait_event,count(*) session_count FROM pg_stat_activity WHERE datname=current_database() AND pid<>pg_backend_pid() GROUP BY state,wait_event_type,wait_event)x),
 'db_blocked_sessions',(SELECT count(*) FROM pg_stat_activity WHERE datname=current_database() AND cardinality(pg_blocking_pids(pid))>0),
 'db_bytes',pg_database_size(current_database()),
 'committed_without_ledger',(SELECT count(*) FROM jobs j LEFT JOIN check_commit_ledger l USING(job_id) WHERE j.job_type='monitoring' AND j.status='completed' AND l.job_id IS NULL),
 'duplicate_history_jobids',(SELECT count(*) FROM (SELECT job_id FROM check_history WHERE job_id IS NOT NULL GROUP BY job_id HAVING count(*)>1)x),
 'network_failures',(SELECT coalesce(json_object_agg(code,n),'{}') FROM (SELECT coalesce(result->'evidence'->>'error_code','none') code,count(*) n FROM jobs WHERE job_type='monitoring' AND status='completed' GROUP BY 1)x),
 'runtime_failed',(SELECT coalesce(json_object_agg(error_code,n),'{}') FROM (SELECT coalesce(error_code,'none')error_code,count(*)n FROM jobs WHERE status='failed' GROUP BY 1)x)
 )"""
 return json.loads(sql(q))
def sample():
 row={'at':now(),'phase':PHASE,'monotonic':time.monotonic()}
 try:
  with OPEN.open(METRICS,timeout=3) as r:metrics=r.read().decode()
  row['prometheus']={}
  for line in metrics.splitlines():
   if line and not line.startswith('#'):
    name,value=line.rsplit(' ',1)
    try:row['prometheus'][name]=float(value)
    except ValueError:pass
 except OSError:row['metrics_unavailable']=True
 try:
  stat=docker('stats','--no-stream','--format','{{json .}}',BACKEND,DB,FIXTURE,timeout=15)
  row['containers']=[json.loads(line) for line in stat.splitlines() if line.strip()]
 except (RuntimeError,subprocess.TimeoutExpired):row['container_stats_unavailable']=True
 try:row['db']=db_metrics()
 except (RuntimeError,subprocess.TimeoutExpired):row['db_unavailable']=True
 try:
  row['backend_rss_kib']=int(docker('exec',BACKEND,'sh','-c',"awk '/^VmRSS:/{print $2}' /proc/1/status",timeout=5).strip())
 except (ValueError,RuntimeError,subprocess.TimeoutExpired):pass
 try:row['fixture']=json.loads((TMP/'fixture-stats.json').read_text())
 except (ValueError,OSError):pass
 record(LOG,row)
 progress={'status':'RUNNING','run':RUN,'phase':PHASE,'at':row['at'],'pid':os.getpid(),'state_file':str(STATE),'last_sample':row,'normal_seconds':ARGS.normal_seconds,'mixed_seconds':ARGS.mixed_seconds}
 PROGRESS.write_text(json.dumps(progress,indent=2)+'\n')

def metrics_phase(start,end):
 q=f"""SELECT coalesce(json_agg(row_to_json(x)),'[]') FROM (
 SELECT j.job_id,j.domain,j.source_kind,j.scheduled_for,j.started_at,j.finished_at,j.status,j.error_code,
 extract(epoch FROM j.started_at-j.scheduled_for) start_lag_seconds,
 extract(epoch FROM l.committed_at-j.scheduled_for) freshness_seconds,
 extract(epoch FROM j.finished_at-j.started_at) slot_seconds,
 h.total_duration_ms network_ms,
 j.recovery_count,j.claim_count,
 j.result->'evidence'->>'error_code' network_error,
 j.result->'evidence'->>'body_truncated' body_truncated
 FROM jobs j LEFT JOIN check_commit_ledger l USING(job_id) LEFT JOIN check_history h ON h.id=l.history_id AND h.checked_at=l.checked_at
 WHERE j.job_type='monitoring' AND j.scheduled_for>='{start}'::timestamptz AND j.scheduled_for<'{end}'::timestamptz
 ORDER BY j.scheduled_for,j.job_id)x"""
 return json.loads(sql(q,timeout=120))
def percentile(data,p):
 return sorted(data)[max(0,math.ceil(len(data)*p)-1)] if data else None

def summarize(phase,start,end):
 rows=metrics_phase(start,end);(OUT/f'pilot-{phase}-jobs.json').write_text(json.dumps(rows,indent=2)+'\n')
 api=[json.loads(line) for line in API.read_text().splitlines() if json.loads(line)['phase']==phase]
 values=[r['seconds'] for r in api if r['status']==200];lags=[r['start_lag_seconds'] for r in rows if r['start_lag_seconds'] is not None];fresh=[r['freshness_seconds'] for r in rows if r['freshness_seconds'] is not None];slots=[r['slot_seconds'] for r in rows if r['slot_seconds'] is not None]
 return {'started_at':start,'finished_at':end,'scheduled_jobs':len(rows),'completed':sum(r['status']=='completed' for r in rows),'failed':sum(r['status']=='failed' for r in rows),'allowed_unclaimed_coalesced':sum(r.get('status')=='cancelled' and r.get('error_code')=='COALESCED' and r.get('claim_count')==0 and r.get('started_at') is None for r in rows),'terminal_allowed':bool(rows) and all(r.get('status') in ('completed','failed') or (r.get('status')=='cancelled' and r.get('error_code')=='COALESCED' and r.get('claim_count')==0 and r.get('started_at') is None) for r in rows),'start_lag_p95_seconds':percentile(lags,.95),'start_lag_max_seconds':max(lags,default=None),'freshness_p95_seconds':percentile(fresh,.95),'freshness_max_seconds':max(fresh,default=None),'freshness_over60':sum(x>60 for x in fresh),'slot_mean_seconds':statistics.mean(slots) if slots else None,'slot_p95_seconds':percentile(slots,.95),'api_samples':len(api),'api_non200':sum(r['status']!=200 for r in api),'api_p95_seconds':percentile(values,.95),'api_p99_seconds':percentile(values,.99),'percentile_method':'nearest rank; API reads only; expired-token retry includes refresh latency'}

def audit_workload():
 events=[json.loads(v) for v in EVENTS.read_text().splitlines() if v.strip()];windows=[];opened={}
 pairs={'backend_sigkill_start':'backend_sigkill_end','db_stop_start':'db_stop_end'}
 for e in events:
  if e['event'] in pairs:opened[e['event']]=e
  for start,end in pairs.items():
   if e['event']==end and start in opened:windows.append({'kind':start,'start':opened[start]['at'],'end':e['at']})
 def classified(at):
  t=datetime.datetime.fromisoformat(at)
  return [w['kind'] for w in windows if datetime.datetime.fromisoformat(w['start'])-datetime.timedelta(seconds=10)<=t<=datetime.datetime.fromisoformat(w['end'])+datetime.timedelta(seconds=120)]
 admissions=[];accepted=[]
 for e in events:
  if e['event'] not in ('security_admission','manual_admission','auxiliary_transport_failure'):continue
  kind=e.get('kind',e['event'].split('_')[0]);r={**e,'kind':kind,'classified_faults':classified(e['at'])}
  r['accepted']=e.get('status')==202 and bool(e.get('job_id'))
  r['bounded_refusal']=e.get('status')==429 and e.get('reason') in ('QUEUE_FULL','SECURITY_RATE_LIMIT')
  r['unclassified_failure']=not(r['accepted'] or r['bounded_refusal'] or r['classified_faults']);admissions.append(r)
  if r['accepted']:accepted.append(str(uuid.UUID(e['job_id'])))
 ids=','.join("'"+v+"'::uuid" for v in accepted)
 query="SELECT coalesce(json_agg(row_to_json(x)),'[]') FROM (SELECT j.job_id,j.job_type,j.job_role,j.status,j.error_code,j.submitted_at,j.finished_at,(SELECT coalesce(json_agg(json_build_object('job_id',c.job_id,'status',c.status,'error_code',c.error_code,'finished_at',c.finished_at)),'[]') FROM jobs c WHERE c.parent_job_id=j.job_id) children FROM jobs j WHERE j.job_id IN ("+(ids or 'NULL')+"))x"
 durable=json.loads(sql(query));nonterminal=[];failed=[]
 for r in durable:
  members=r['children'] if r['job_role']=='parent' else [r]
  if not members:nonterminal.append(r['job_id'])
  for member in members:
   if member['status'] not in ('completed','failed'):nonterminal.append(member['job_id'])
   if member['status']=='failed':failed.append({**member,'classified_faults':classified(member.get('finished_at') or r['submitted_at']) or classified(r['submitted_at'])})
 coverage={}
 for kind in ('manual','security'):
  rows=[r for r in admissions if r['kind']==kind];n=sum(r['accepted'] for r in rows);coverage[kind]={'attempts':len(rows),'accepted':n,'accepted_ratio':n/len(rows) if rows else 0,'required_ratio':.8,'pass':bool(rows) and n/len(rows)>=.8}
 api=[json.loads(v) for v in API.read_text().splitlines() if v.strip()];errors=[{**r,'classified_faults':classified(r['at'])} for r in api if r['phase']=='mixed' and r['status']!=200]
 checks={'auxiliary_unclassified_failures_zero':not any(r['unclassified_failure'] for r in admissions),'auxiliary_each_class_accepted_ratio':all(r['pass'] for r in coverage.values()),'auxiliary_durable_terminal':len(durable)==len(set(accepted)) and not nonterminal,'auxiliary_unclassified_runtime_failures_zero':not any(not r['classified_faults'] for r in failed),'mixed_unclassified_api_errors_zero':not any(not r['classified_faults'] for r in errors)}
 result={'run':RUN,'checks':checks,'fault_windows':windows,'classification_policy':'ActualSIGKILL/DBstopwindows only;10spre/120srecovery;hostsuspendisneveracceptedfault','coverage':coverage,'admissions':admissions,'durable_jobs':durable,'nonterminal_job_ids':nonterminal,'runtime_failed_jobs':failed,'mixed_api_errors':errors}
 (OUT/'pilot-workload-audit.json').write_text(json.dumps(result,indent=2)+'\n');return checks

def write_mode(value):
 temporary=TMP/'mode.tmp';temporary.write_text(value);temporary.replace(TMP/'mode');event('fixture_mode',value=value)
def run_phase(name,seconds,actions=None):
 global PHASE
 PHASE=name;start=now();clock=time.monotonic();executed=set();previous_wall=time.time();previous_mono=clock;event('phase_start',duration_seconds=seconds)
 def continuity():
  nonlocal previous_wall,previous_mono
  wall=time.time();mono=time.monotonic();wall_gap=wall-previous_wall;mono_gap=mono-previous_mono
  if name in ('normal','mixed') and (max(wall_gap,mono_gap)>120 or abs(wall_gap-mono_gap)>5):
   gap={'phase':name,'at':now(),'wall_seconds':wall_gap,'monotonic_seconds':mono_gap};CONTINUITY_GAPS.append(gap);event('continuity_gap_invalidates_profile',**{k:v for k,v in gap.items() if k not in ('phase','at')})
  previous_wall=wall;previous_mono=mono
 while time.monotonic()-clock<seconds:
  continuity();elapsed=time.monotonic()-clock
  for moment,action in (actions or []):
   if moment<=elapsed and moment not in executed:executed.add(moment);action()
  sample();STOP.wait(min(15,max(.1,seconds-(time.monotonic()-clock))))
 continuity();end=now();event('phase_end',elapsed_monotonic_seconds=time.monotonic()-clock)
 return start,end

def stop_signal(number,frame):raise InterruptedError('owned validation stopped')
import signal
signal.signal(signal.SIGTERM,stop_signal)
signal.signal(signal.SIGINT,stop_signal)
created=[];result={'status':'STARTING','run':RUN,'production_accessed':False,'live_telegram':False}
try:
 PROGRESS.write_text(json.dumps({'status':'STARTING','run':RUN,'phase':'setup','pid':os.getpid(),'at':now()},indent=2)+'\n')
 for path in [LOG,API,EVENTS]:path.write_text('')
 shutil.copyfile(Path(__file__).with_name('pilot-fixture.py'),TMP/'pilot-fixture.py');write_mode('normal')
 command(['openssl','req','-x509','-newkey','rsa:2048','-nodes','-keyout',str(TMP/'ca.key'),'-out',str(TMP/'ca.pem'),'-days','365','-subj','/CN=AppMon Phase10 Local Fixture CA','-addext','basicConstraints=critical,CA:TRUE','-addext','keyUsage=critical,keyCertSign,cRLSign'])
 command(['openssl','x509','-in',str(TMP/'ca.pem'),'-outform','DER','-out',str(TMP/'ca.der')])
 prepare_public_ca(TMP/'ca.der')
 command(['openssl','req','-newkey','rsa:2048','-nodes','-keyout',str(TMP/'leaf.key'),'-out',str(TMP/'leaf.csr'),'-subj','/CN=*.pilot.test'])
 (TMP/'leaf.ext').write_text('basicConstraints=critical,CA:FALSE\nkeyUsage=critical,digitalSignature,keyEncipherment\nextendedKeyUsage=serverAuth\nsubjectAltName=DNS:*.pilot.test\n')
 command(['openssl','x509','-req','-in',str(TMP/'leaf.csr'),'-CA',str(TMP/'ca.pem'),'-CAkey',str(TMP/'ca.key'),'-CAcreateserial','-out',str(TMP/'leaf.pem'),'-days','365','-extfile',str(TMP/'leaf.ext')])
 command(['openssl','req','-x509','-key',str(TMP/'leaf.key'),'-out',str(TMP/'bad.pem'),'-days','365','-subj','/CN=*.pilot.test','-addext','subjectAltName=DNS:*.pilot.test'])
 # Certificates stay in the private fixture directory; public evidence records hashes only.
 docker('network','create','--internal',NETWORK);created.append(('network',NETWORK))
 docker('volume','create',ARGS.namespace+'-dbdata');created.append(('volume',ARGS.namespace+'-dbdata'))
 docker('run','-d','--platform',ARGS.platform,'--name',DB,'--network',NETWORK,'--cpus','1.5','--memory','3g','--memory-swap','3g','-v',ARGS.namespace+'-dbdata:/var/lib/postgresql/data','-e','POSTGRES_USER=appmon','-e','POSTGRES_DB=appmon','-e','POSTGRES_PASSWORD='+PASSWORD,ARGS.db_image,'postgres','-c','log_error_verbosity=verbose','-c','log_lock_waits=on','-c','log_min_error_statement=panic','-c','log_parameter_max_length_on_error=0');created.append(('container',DB))
 wait(lambda:subprocess.run(['docker','exec',DB,'pg_isready','-h','127.0.0.1','-U','appmon'],capture_output=True).returncode==0)
 dbip=json.loads(docker('inspect',DB))[0]['NetworkSettings']['Networks'][NETWORK]['IPAddress'];ENV['DATABASE_URL']=f'postgres://appmon:{PASSWORD}@{dbip}:5432/appmon'
 docker('run','-d','--name',FIXTURE,'--user','0:0','--platform',ARGS.platform,'--network',NETWORK,'--cpus','.25','--memory','256m','--memory-swap','256m','--pids-limit','128','-v',str(TMP)+':/fixture','--entrypoint','python3',ARGS.fixture_image,'/fixture/pilot-fixture.py');created.append(('container',FIXTURE))
 fixtureip=json.loads(docker('inspect',FIXTURE))[0]['NetworkSettings']['Networks'][NETWORK]['IPAddress']
 envargs=[]
 for key,value in ENV.items():envargs+=['-e',key+'='+value]
 for operation in ['migrate','bootstrap-admin']:docker('run','--rm','--platform',ARGS.platform,'--network',NETWORK,*envargs,ARGS.production_image,operation,timeout=180)
 seed_start=time.monotonic();event('seed_start',rows=2160000)
 seed=sql("WITH base AS MATERIALIZED (SELECT clock_timestamp() t) INSERT INTO check_history(domain,checked_at,http_online,http_status_code,http_latency_ms,ssl_valid,http_response_size,http_error,ssl_days_remaining) SELECT 'd'||lpad(d::text,2,'0')||'.pilot.test',t-interval '30 days'+n*interval '1 minute',true,200,1.0,true,2,NULL,365 FROM generate_series(0,49)d CROSS JOIN generate_series(1,"+str(ARGS.seed_minutes)+")n CROSS JOIN base",timeout=1200)
 sql('ANALYZE check_history',timeout=120);seed_metrics=json.loads(sql("SELECT json_build_object('rows',count(*),'first',min(checked_at),'last',max(checked_at),'parent_relation_bytes',pg_total_relation_size('check_history'),'history_total_bytes',(SELECT sum(total_bytes) FROM hypertable_detailed_size('check_history')),'db_bytes',pg_database_size(current_database())) FROM check_history",timeout=120))
 event('seed_complete',seconds=time.monotonic()-seed_start,**seed_metrics)
 STATE.write_text(json.dumps({'run':RUN,'pid':os.getpid(),'tmpdir':str(TMP),'network':NETWORK,'db':DB,'backend':BACKEND,'fixture':FIXTURE,'env':ENV,'admin_password':ADMINPASS,'ca_der':str(TMP/'ca.der'),'fixture_ip':fixtureip,'started_at':now()}));STATE.chmod(0o600)
 PROGRESS.write_text(json.dumps({'status':'WAITING_RUNTIME_IMAGE','run':RUN,'pid':os.getpid(),'state_file':str(STATE),'seed':seed_metrics,'ca_der':str(TMP/'ca.der')},indent=2)+'\n')
 wait(lambda:subprocess.run(['docker','image','inspect',ARGS.runtime_image],capture_output=True).returncode==0,seconds=1800)
 api_port,metrics_port=allocate_backend_ports()
 docker('run','-d','--platform',ARGS.platform,'--name',BACKEND,'--network',NETWORK,'--dns',fixtureip,'--cpus','2','--memory','1536m','--memory-swap','1536m','--pids-limit','64','--read-only','--cap-drop','ALL','--security-opt','no-new-privileges','-p',f'127.0.0.1:{api_port}:8000','-p',f'127.0.0.1:{metrics_port}:9000','--tmpfs','/tmp:rw,noexec,nosuid,size=32m,mode=1777','-v',str(TMP/'ca.der')+':/run/pilot-ca.der:ro',*envargs,ARGS.runtime_image);created.append(('container',BACKEND))
 docker('network','connect','bridge',BACKEND)
 ports=wait(lambda:backend_ports(json.loads(docker('inspect',BACKEND))[0]))
 HOST='http://127.0.0.1:'+ports['8000/tcp'][0]['HostPort'];METRICS='http://127.0.0.1:'+ports['9000/tcp'][0]['HostPort']+'/metrics'
 state=json.loads(STATE.read_text());state['hub_url']=HOST;STATE.write_text(json.dumps(state));STATE.chmod(0o600)
 wait(lambda:request('GET','/health/ready')[0]==200);login()
 status,cfg=authorized('GET','/config');assert status==200
 policy={'private_target_allowlist':[{'host':d,'cidrs':[fixtureip+'/32'],'ports':[80,443],'schemes':['http','https']} for d in DOMAINS]}
 status,cfg=authorized('PATCH','/config',{'settings':{'network_policy':policy,'telegram_alerts_enabled':False,'auto_backup_enabled':False}},headers={'If-Match':'"'+str(cfg['revision'])+'"'});assert status==200,(status,cfg)
 assert authorized('POST','/monitor/domains',{'domains':DOMAINS})[0]==200
 for domain in DOMAINS:assert authorized('PUT','/monitor/domains/'+domain,{'allow_http_fallback':True})[0]==200
 status,smoke=authorized('POST','/jobs/monitoring',{'domains':DOMAINS[:2],'timeout_seconds':20,'tls_port':443},headers={'Idempotency-Key':'pilot-parent-sampler-smoke'});assert status==202
 wait(lambda:authorized('GET','/jobs/'+smoke['job_id'])[1].get('status')=='completed')
 assert 'parent' in db_metrics()['jobs'];event('preflight_parent_sampler_ok')
 for n in range(5):threading.Thread(target=reader,args=(n,),daemon=True).start()
 if ARGS.mode=='smoke':
  event('smoke_readiness_start',deadline_seconds=120)
  try:
   wait(lambda:int(sql("SELECT count(*) FROM jobs WHERE status='completed' AND job_type='monitoring'"))>=50 and int(sql("SELECT count(*) FROM monitor_latest_results WHERE result_json->'ssl'->>'verified'='true' AND result_json->'http'->>'online'='true'"))==50,seconds=120)
  except RuntimeError:raise RuntimeError('SMOKE_READINESS_TIMEOUT') from None
  event('smoke_readiness_complete')
 warm_start,warm_end=run_phase('warmup',ARGS.warmup_seconds)
 if int(sql("SELECT count(*) FROM jobs WHERE status='completed' AND job_type='monitoring'"))<50:raise RuntimeError('WARMUP_COMPLETED50_NOT_READY')
 if int(sql("SELECT count(*) FROM monitor_latest_results WHERE result_json->'ssl'->>'verified'='true' AND result_json->'http'->>'online'='true'"))!=50:raise RuntimeError('WARMUP_TRUSTED_TLS50_NOT_READY')
 normal_start,normal_end=run_phase('normal',ARGS.normal_seconds)
 wait(lambda:int(sql("SELECT count(*) FROM jobs WHERE job_type='monitoring' AND scheduled_for>='"+normal_start+"'::timestamptz AND scheduled_for<'"+normal_end+"'::timestamptz AND status IN ('pending','running')"))==0,seconds=40)
 normal=summarize('normal',normal_start,normal_end);(OUT/'pilot-normal-results.json').write_text(json.dumps(normal,indent=2)+'\n')
 if ARGS.mode=='g10':
  command([sys.executable,str(ROOT/'metrics.py'),'--evidence',str(OUT),'--cpu-cores','4','--backend-memory-mib','1536'])
  require_normal_commit_budget(json.loads((OUT/'pilot-metrics-evaluation.json').read_text()))
  event('normal_commit_budget_passed')
 write_mode('mixed')
 def kill_backend():
  event('backend_sigkill_start',running=int(sql("SELECT count(*) FROM jobs WHERE status='running'")))
  docker('kill','--signal','KILL',BACKEND);docker('start',BACKEND)
  restarted=wait(lambda:backend_ports(json.loads(docker('inspect',BACKEND))[0]))
  if any(restarted[k]!=ports[k] for k in ('8000/tcp','9000/tcp')):raise RuntimeError('BACKEND_RESTART_PORTS_CHANGED')
  try:wait(lambda:request('GET','/health/ready')[0]==200)
  except RuntimeError:raise RuntimeError('BACKEND_RESTART_NOT_READY') from None
  event('backend_sigkill_end',api_host_port=api_port,metrics_host_port=metrics_port)

 def db_fault():
  event('db_stop_start');docker('stop','-t','1',DB);time.sleep(45);docker('start',DB);wait(lambda:subprocess.run(['docker','exec',DB,'pg_isready','-h','127.0.0.1','-U','appmon'],capture_output=True).returncode==0);event('db_stop_end')
 def auxiliary():
  event('auxiliary_jobs')
  operations=[('security','/jobs/security',{'domains':DOMAINS[:4]},None),('manual','/jobs/monitoring',{'domains':[DOMAINS[0],DOMAINS[35]],'timeout_seconds':20,'tls_port':443},{'Idempotency-Key':'pilot-'+str(uuid.uuid4())})]
  for kind,path,body,headers in operations:
   try:
    status,value=authorized('POST',path,body,headers=headers);event(kind+'_admission',status=status,job_id=value.get('job_id'),reason=value.get('code'))
   except (OSError,ValueError,RuntimeError) as exc:
    failure={'kind':kind,'at':now(),'exception_type':type(exc).__name__};AUXILIARY_TRANSPORT_FAILURES.append(failure);event('auxiliary_transport_failure',**{k:v for k,v in failure.items() if k!='at'})
 actions=([(15,kill_backend),(45,db_fault),(105,auxiliary)] if ARGS.mode=='smoke' else [(300,auxiliary),(1800,kill_backend),(3600,db_fault),(7200,lambda:write_mode('all_slow')),(8100,lambda:write_mode('mixed'))])
 actions.extend((moment,auxiliary) for moment in range(600,ARGS.mixed_seconds,300) if moment not in {1800,3600,7200,8100})
 mixed_start,mixed_end=run_phase('mixed',ARGS.mixed_seconds,actions)
 if ARGS.mode=='smoke':
  events=[json.loads(v) for v in EVENTS.read_text().splitlines() if v.strip()]
  if not all(any(e['event']==name for e in events) for name in ('backend_sigkill_end','db_stop_end')):raise RuntimeError('SMOKE_FAULT_COVERAGE_INCOMPLETE')
 write_mode('normal');PHASE='drain'
 wait(lambda:int(sql("SELECT count(*) FROM jobs WHERE job_type='monitoring' AND scheduled_for>='"+mixed_start+"'::timestamptz AND scheduled_for<'"+mixed_end+"'::timestamptz AND status IN ('pending','running')"))==0,seconds=120)
 run_phase('drain',ARGS.drain_seconds)
 wait(lambda:(OUT/'agent50-collected.json').exists(),seconds=240)
 mixed=summarize('mixed',mixed_start,mixed_end)
 STOP.set();PHASE='finalize';sample()
 samples=[json.loads(s) for s in LOG.read_text().splitlines()];normal_samples=[s for s in samples if s['phase']=='normal']
 rss=max((s.get('backend_rss_kib',0)*1024 for s in samples),default=0)
 probes=max((s.get('prometheus',{}).get('app_mon_active_network_probes',0) for s in samples),default=0)
 cpu=[]
 for s in normal_samples:
  if s.get('containers'):cpu.append(sum(float(c['CPUPerc'].strip('%')) for c in s['containers'])/4)
 checks={'continuous_profile_zero_gaps':not CONTINUITY_GAPS,'normal_duration':ARGS.normal_seconds>=3600,'mixed_duration':ARGS.mixed_seconds>=21600,'normal50domains':normal['scheduled_jobs']>=2950,'normal_terminal':normal['completed']+normal['failed']==normal['scheduled_jobs'],'normal_failed_zero':normal['failed']==0,'normal_api_errors_zero':normal['api_non200']==0,'mixed_terminal':mixed['terminal_allowed'],'normal_start_lag_p95':normal['start_lag_p95_seconds'] is not None and normal['start_lag_p95_seconds']<=5,'normal_start_lag_max':normal['start_lag_max_seconds'] is not None and normal['start_lag_max_seconds']<=15,'normal_freshness_p95':normal['freshness_p95_seconds'] is not None and normal['freshness_p95_seconds']<=30,'normal_freshness_max':normal['freshness_max_seconds'] is not None and normal['freshness_max_seconds']<=60,'normal_api_p95':normal['api_p95_seconds'] is not None and normal['api_p95_seconds']<=.3,'normal_api_p99':normal['api_p99_seconds'] is not None and normal['api_p99_seconds']<=1,'db_sample_coverage':sum('db' in s for s in samples)>=.95*len(samples),'normal_cpu_mean':bool(cpu) and statistics.mean(cpu)<=70,'backend_rss':rss<=1536*1024*1024,'target_socket_cap':probes<=16,'no_commit_orphan':all(s.get('db',{}).get('committed_without_ledger',0)==0 for s in samples),'no_duplicate_history':all(s.get('db',{}).get('duplicate_history_jobids',0)==0 for s in samples)}
 checks.update(audit_workload())
 result={'phase':'finalize','status':'SMOKE_NOT_G10' if ARGS.mode=='smoke' else ('PASS_LOCAL_PILOT' if all(checks.values()) else 'FAIL_LOCAL_PILOT'),'run':RUN,'scope':'cfg(test) server with production handlers/worker/storage, trusted fixture-onlyCA; synthetic Docker LinuxAMD64 on declared dev host; host-profile.json records native or emulated scope','normal':normal,'mixed':mixed,'continuity_gaps':CONTINUITY_GAPS,'auxiliary_transport_failures':AUXILIARY_TRANSPORT_FAILURES,'checks':checks,'seed':seed_metrics,'backend_peak_rss_bytes':rss,'normal_total_cpu_mean_percent_of_four_cores':statistics.mean(cpu) if cpu else None,'active_probe_sample_peak':probes,'duration_seconds':{'warmup':ARGS.warmup_seconds,'normal':ARGS.normal_seconds,'mixed':ARGS.mixed_seconds},'platform_requested':ARGS.platform,'runtime_image':json.loads(docker('image','inspect',ARGS.runtime_image))[0]['Id'],'production_tools_image':json.loads(docker('image','inspect',ARGS.production_image))[0]['Id'],'fixture_image':{'id':json.loads(docker('image','inspect',ARGS.fixture_image))[0]['Id'],'architecture':json.loads(docker('image','inspect',ARGS.fixture_image))[0]['Architecture'],'scope':'Pythonnetworkfixtureonly;notagentworkload'},'db_image':json.loads(docker('inspect',DB))[0]['Image'],'source_manifest_sha256':hashlib.sha256((OUT/'source-manifest.json').read_bytes()).hexdigest(),'fixture_sha256':hashlib.sha256((Path(__file__).with_name('pilot-fixture.py')).read_bytes()).hexdigest(),'fixture_ca_sha256':hashlib.sha256((TMP/'ca.der').read_bytes()).hexdigest(),'fixture_leaf_sha256':hashlib.sha256((TMP/'leaf.pem').read_bytes()).hexdigest(),'production_accessed':False,'live_telegram':False,'limits':{'aggregate_cpu_cores':3.75,'db_memory_mib':3072,'backend_memory_mib':1536,'fixture_memory_mib':256},'limitations':['Native host/storage observations are recorded separately; targets and agent hosts remain declared synthetic workloads','Sender is deliberately disabled; outbox age is measured but30s healthy-sender SLO notapplicable','Agent separate-host spool verified by separate F9/F10agentrunner, not included in Hub CPUbudget','User target updated to Ubuntu24.04LTS4vCPU8GB200GB and50agents; this Hub fixture uses3.75CPU/4864MiB aggregate container ceilings within4CPU8GBtarget. Disk capacity is not a locallyallocated target partition']}
 (OUT/'pilot-results.json').write_text(json.dumps(result,indent=2)+'\n');PROGRESS.write_text(json.dumps(result,indent=2)+'\n');print(json.dumps(result,indent=2),flush=True)
except BaseException as exc:
 result={'status':'FAILED_OR_INTERRUPTED','run':RUN,'phase':PHASE,'at':now(),'exception_type':type(exc).__name__,'message':'Owned workload failed or was interrupted; inspect structured checks and private local log','diagnostic_code':str(exc) if str(exc) in {'SMOKE_READINESS_TIMEOUT','WARMUP_COMPLETED50_NOT_READY','WARMUP_TRUSTED_TLS50_NOT_READY','OWNED_COMMAND_TIMEOUT','BACKEND_STARTUP_FAILED','BACKEND_PORT_BINDING_UNSAFE','BACKEND_RESTART_PORTS_CHANGED','BACKEND_RESTART_NOT_READY','SMOKE_FAULT_COVERAGE_INCOMPLETE','NORMAL_COMMIT_SLO_FAILED'} else None,'state_file':str(STATE),'production_accessed':False};(OUT/'pilot-failure.json').write_text(json.dumps(result,indent=2)+'\n');PROGRESS.write_text(json.dumps(result,indent=2)+'\n');raise
finally:
 STOP.set()
 if STATE.exists():
  deadline=time.monotonic()+240
  while not (OUT/'agent50-collected.json').exists() and time.monotonic()<deadline:time.sleep(1)

 if any(kind=='container' and name==BACKEND for kind,name in created):
  safe=[];allowed={'LEASE_LOST','LEASE_RENEW_STORAGE','CONFIG_OR_LIFECYCLE_CHANGED','VALIDITY_STORAGE','SHUTDOWN_OR_PARENT_CANCELLED'}
  logs=subprocess.run(['docker','logs','--timestamps',BACKEND],capture_output=True,text=True)
  raw=logs.stdout+'\n'+logs.stderr
  for secret in [PASSWORD,ADMINPASS,*ENV.values()]:
   if len(secret)>20:raw=raw.replace(secret,'[REDACTED]')
  logfile=PRIVATE/'backend-startup.log'
  fd=os.open(logfile,os.O_WRONLY|os.O_CREAT|os.O_TRUNC,0o600)
  os.fchmod(fd,0o600)
  with os.fdopen(fd,'w') as f:f.write(raw)
  inspected=subprocess.run(['docker','inspect',BACKEND],capture_output=True,text=True)
  diagnostic={'log_captured':logs.returncode==0}
  if inspected.returncode==0:
   state=json.loads(inspected.stdout)[0].get('State',{})
   diagnostic.update({k:state.get(k) for k in ('Status','Running','ExitCode','OOMKilled')})
  (OUT/'backend-startup-diagnostics.json').write_text(json.dumps(diagnostic,indent=2)+'\n')

  for raw in (logs.stdout+'\n'+logs.stderr).splitlines():
   line=re.sub(r'\x1b\[[0-9;]*m','',raw);job=None;cause=None
   try:
    value=json.loads(line[line.find('{'):]);fields=value.get('fields',value);job=fields.get('job_id');cause=fields.get('cancellation_cause')
   except (ValueError,AttributeError):
    j=re.search(r'job_id[=:]\s*"?([0-9a-fA-F-]{36})',line);c=re.search(r'cancellation_cause[=:]\s*"?([A-Z_]+)',line)
    if j and c:job=j.group(1);cause=c.group(1)
   if cause not in allowed:continue
   try:job=str(uuid.UUID(job))
   except (ValueError,TypeError,AttributeError):continue
   safe.append({'job_id':job,'cancellation_cause':cause})
  (OUT/'watchdog-cancellations.jsonl').write_text(''.join(json.dumps(row)+'\n' for row in safe))
  (OUT/'watchdog-diagnostics.json').write_text(json.dumps({'run_id':ARGS.namespace,'log_capture_succeeded':logs.returncode==0,'safe_event_count':len(safe),'fields_retained':['job_id','cancellation_cause'],'raw_log_exported':False})+'\n')
 if any(kind=='container' and name==DB for kind,name in created):
  db_logs=subprocess.run(['docker','logs','--timestamps',DB],capture_output=True,text=True)
  db_raw=db_logs.stdout+'\n'+db_logs.stderr
  for secret in [PASSWORD,ADMINPASS,*ENV.values()]:
   if len(secret)>20:db_raw=db_raw.replace(secret,'[REDACTED]')
  fd=os.open(PRIVATE/'database.log',os.O_WRONLY|os.O_CREAT|os.O_TRUNC,0o600)
  os.fchmod(fd,0o600)
  with os.fdopen(fd,'w') as f:f.write(db_raw)
  db_summary={'run_id':ARGS.namespace,'log_capture_succeeded':db_logs.returncode==0,**database_log_summary(db_raw)}
  (OUT/'database-diagnostics.json').write_text(json.dumps(db_summary,indent=2)+'\n')
 for kind,name in reversed(created):
  if kind=='container':subprocess.run(['docker','rm','-f','-v',name],capture_output=True)
  elif kind=='volume':subprocess.run(['docker','volume','rm',name],capture_output=True)
  else:subprocess.run(['docker','network','rm',name],capture_output=True)
 shutil.rmtree(TMP,ignore_errors=True);STATE.unlink(missing_ok=True)
 (OUT/'pilot-cleanup.json').write_text(json.dumps({'run':RUN,'owned_resources_removed':True,'credential_state_removed':True,'at':now()})+'\n')
