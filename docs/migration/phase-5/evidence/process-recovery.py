"""Real backend kill/restart evidence on an owned disposable PostgreSQL database.

Only .invalid domain names are checked: DNS may be queried, but no target
connection is possible. Uses SQL failpoints only in the owned test database.
"""
from pathlib import Path
import base64,hashlib,json,os,secrets,signal,socket,subprocess,time,urllib.request,urllib.error
ROOT=Path(__file__).resolve().parents[4]
OUT=Path(__file__).parent
CONTAINER='appmon-g5-delivery'
DB='phase3_g5_process_'+str(int(time.time()))
BINARY=Path('/private/tmp/netwatch-phase3-stage/target/debug/app-mon-backend')
binary_hash=hashlib.sha256(BINARY.read_bytes()).hexdigest()
process=None
logs=[]
checks={}
def sql(statement, database=DB):
 p=subprocess.run(['docker','exec','-i',CONTAINER,'psql','-X','-v','ON_ERROR_STOP=1','-U','test','-d',database,'-At'],input=statement,text=True,capture_output=True,timeout=30)
 if p.returncode:raise AssertionError(p.stderr)
 return p.stdout.strip()
def port():
 with socket.socket() as s:s.bind(('127.0.0.1',0));return s.getsockname()[1]
http=port();metrics=port()
env={**os.environ,'DATABASE_URL':f'postgres://test:isolated-delivery-password@127.0.0.1:55437/{DB}','BIND_ADDR':f'127.0.0.1:{http}','METRICS_BIND_ADDR':f'127.0.0.1:{metrics}','JWT_SIGNING_KEYS_JSON':json.dumps({'test':base64.b64encode(secrets.token_bytes(32)).decode()}),'JWT_ACTIVE_KID':'test','CONFIG_MASTER_KEY_B64':base64.b64encode(secrets.token_bytes(32)).decode(),'CONFIG_MASTER_KEY_ID':'test','BOOTSTRAP_ADMIN_USERNAME':'process-admin','BOOTSTRAP_ADMIN_PASSWORD':secrets.token_urlsafe(24)}
def call(method,path,body=None,token=None):
 headers={}
 if body is not None:headers['Content-Type']='application/json'
 if token:headers['Authorization']='Bearer '+token
 r=urllib.request.Request(f'http://127.0.0.1:{http}'+path,data=json.dumps(body).encode() if body is not None else None,method=method,headers=headers)
 try:
  with urllib.request.urlopen(r,timeout=3) as response:return response.status,json.loads(response.read())
 except urllib.error.HTTPError as response:return response.code,json.loads(response.read())
def wait(predicate, seconds=25):
 end=time.monotonic()+seconds
 while time.monotonic()<end:
  try:
   value=predicate()
   if value:return value
  except (OSError,urllib.error.URLError):pass
  time.sleep(.1)
 raise AssertionError('timed out waiting for process/database condition')
def start():
 global process
 file=OUT/f'process-recovery-{len(logs)+1}.log';handle=file.open('w');logs.append(handle)
 process=subprocess.Popen([str(BINARY)],env=env,cwd=ROOT,stdout=handle,stderr=subprocess.STDOUT)
 wait(lambda:call('GET','/health/ready')[0]==200)
 status,result=call('POST','/auth/login',{'username':env['BOOTSTRAP_ADMIN_USERNAME'],'password':env['BOOTSTRAP_ADMIN_PASSWORD']});assert status==200
 return result['access_token']
def stop(sig):
 global process
 process.send_signal(sig);code=process.wait(timeout=32);process=None;return code
def job(domain):return sql(f"SELECT job_id FROM jobs WHERE domain='{domain}' ORDER BY submitted_at LIMIT 1")
def snapshot(id):
 return json.loads(sql(f"SELECT json_build_object('status',status,'claims',claim_count,'recoveries',recovery_count,'token',lease_token,'history',(SELECT count(*) FROM check_history WHERE job_id=j.job_id),'ledger',(SELECT count(*) FROM check_commit_ledger WHERE job_id=j.job_id)) FROM jobs j WHERE job_id='{id}'"))
def sleeping():return sql("SELECT count(*) FROM pg_stat_activity WHERE datname=current_database() AND wait_event='PgSleep'")=='1'
try:
 sql(f'CREATE DATABASE {DB}',database='postgres')
 for command in ('migrate','bootstrap-admin'):
  p=subprocess.run([str(BINARY),command],env=env,cwd=ROOT,capture_output=True,text=True,timeout=30);assert p.returncode==0,p.stderr
 # Delay the first initial job without changing the production binary.
 sql("CREATE FUNCTION defer_job() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN NEW.not_before=clock_timestamp()+interval '1 hour';RETURN NEW;END $$;CREATE TRIGGER defer_job BEFORE INSERT ON jobs FOR EACH ROW EXECUTE FUNCTION defer_job();")
 token=start();domain='process-recovery.invalid'
 assert call('POST','/monitor/domains',{'domains':[domain]},token)[0]==200
 id=job(domain);assert snapshot(id)['status']=='pending'
 assert stop(signal.SIGKILL)==-signal.SIGKILL
 assert snapshot(id)['status']=='pending'
 checks['api_accepted_initial_job_survives_sigkill_before_execution']=True
 sql("DROP TRIGGER defer_job ON jobs;DROP FUNCTION defer_job();UPDATE jobs SET not_before=clock_timestamp();CREATE FUNCTION pause_history() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN PERFORM pg_sleep(3);RETURN NEW;END $$;CREATE TRIGGER pause_history BEFORE INSERT ON check_history FOR EACH ROW EXECUTE FUNCTION pause_history();")
 token=start();wait(sleeping);assert snapshot(id)['status']=='running';token_before=snapshot(id)['token']
 stop(signal.SIGKILL)
 # PostgreSQL notices a vanished client after the bounded failpoint returns.
 wait(lambda:not sleeping(),seconds=15)
 before=snapshot(id);assert before['history']==0 and before['ledger']==0 and before['status']=='running',before
 checks['sigkill_during_result_transaction_rolls_back_history_and_ledger']=True
 assert sql("SELECT count(*) FROM monitor_incidents")=='0'
 assert sql("SELECT count(*) FROM alert_outbox")=='0'
 checks['no_partial_incident_or_outbox']=True
 sql("DROP TRIGGER pause_history ON check_history;UPDATE jobs SET lease_until=clock_timestamp()-interval '1 second',network_not_after=clock_timestamp()-interval '10 seconds' WHERE status='running';UPDATE monitor_domain_state SET active_lease_until=clock_timestamp()-interval '1 second';")
 token=start();wait(lambda:snapshot(id)['status']=='completed')
 after=snapshot(id);assert after['claims']==2 and after['recoveries']==1 and after['history']==1 and after['ledger']==1 and after['token']>token_before,after
 checks['expired_lease_recovered_to_one_fenced_commit']=True
 assert stop(signal.SIGTERM)==0
 token=start();assert snapshot(id)==after
 checks['completed_result_survives_process_restart_without_duplicate']=True
 # A SIGTERM arriving during a result commit must drain that commit atomically.
 sql("CREATE TRIGGER pause_history BEFORE INSERT ON check_history FOR EACH ROW EXECUTE FUNCTION pause_history();")
 domain2='process-drain.invalid';assert call('POST','/monitor/domains',{'domains':[domain2]},token)[0]==200
 id2=job(domain2);wait(sleeping);assert snapshot(id2)['status']=='running'
 assert stop(signal.SIGTERM)==0
 drained=snapshot(id2);assert drained['status']=='completed' and drained['history']==1 and drained['ledger']==1,drained
 checks['sigterm_during_result_commit_drains_atomically']=True
 token=start();assert snapshot(id2)==drained
 checks['drained_commit_survives_restart']=True
 assert stop(signal.SIGTERM)==0
 checks['process_logs_contain_shutdown_complete']=any('shutdown complete' in Path(h.name).read_text() for h in logs)
 assert hashlib.sha256(BINARY.read_bytes()).hexdigest()==binary_hash, 'binary changed during verification'
 result={'status':'PASS','binary_sha256':binary_hash,'database':DB,'checks':checks,'first_job':{'before_crash':before,'after_recovery':after},'sigterm_job':drained,'limits':['Lease/deadline timestamps advanced in owned database to avoid 45-second wait.','This core script exercises SIGTERM during SQL commit; active socket process cancellation is verified separately in active-socket-results.json.','This script does not kill PostgreSQL during commit or crash after Telegram acceptance.','Only reserved .invalid DNS lookups; no target socket or Telegram credentials.']}
 (OUT/'process-recovery-results.json').write_text(json.dumps(result,indent=2)+'\n');print(json.dumps(result,indent=2))
finally:
 if process is not None and process.poll() is None:process.kill();process.wait(timeout=5)
 for h in logs:h.close()
 sql(f"SELECT pg_terminate_backend(pid) FROM pg_stat_activity WHERE datname='{DB}';",database='postgres')
 sql(f'DROP DATABASE IF EXISTS {DB}',database='postgres')
