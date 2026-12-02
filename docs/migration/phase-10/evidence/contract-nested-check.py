#!/usr/bin/env python3
"""Nonempty nested legacy field fixtures on the final runtime, not response mocks."""
from pathlib import Path
import datetime,json,secrets,subprocess,urllib.request,urllib.error,uuid
from contract_fields import operation
OUT=Path(__file__).parent;S=json.loads(Path('/private/tmp/appmon-phase10-state.json').read_text());assert S['project'].startswith('appmon-phase10-smoke-');T=None;checks=[]
def call(method,path,body=None):
 h={'Authorization':'Bearer '+T} if T else {}
 if body is not None:h['Content-Type']='application/json'
 req=urllib.request.Request(S['url']+'/api'+path,headers=h,data=json.dumps(body).encode() if body is not None else None,method=method)
 try:q=urllib.request.urlopen(req,timeout=30)
 except urllib.error.HTTPError as e:q=e
 with q:return q.status,json.loads(q.read())
def cid(service):
 value=subprocess.check_output(['docker','ps','-q','--filter','label=com.docker.compose.project='+S['project'],'--filter','label=com.docker.compose.service='+service],text=True).strip();assert value;return value
def sql(query):
 p=subprocess.run(['docker','exec',cid('db'),'psql','-U','appmon','-d','appmon','-v','ON_ERROR_STOP=1','-At','-c',query],capture_output=True,text=True);assert p.returncode==0,p.stderr;return p.stdout

def recorded(n,path,assertion):
 st,v=call('GET',path);assert st==200;coverage=operation(n,v,st);assertion(v);checks.append({'id':f'API-{n:03}','status':'PASS','coverage':coverage});return v

def alerts():
 sql("INSERT INTO alert_outbox(domain,payload,status,created_at,last_error_code,terminal_reason) VALUES('contract-secret.invalid','PRIVATE_PAYLOAD','failed',clock_timestamp()-interval '2 days','CANARY_RAW_SECRET','{nested:CANARY_RAW_SECRET}')")
 v=recorded(3,'/alerts/outbox',lambda v: (len(v['dead_letter'])>0) or (_ for _ in ()).throw(AssertionError('dead letter empty')))
 assert v['failed_total']>=1 and v['counts']['pending']>=0 and v['counts']['sent']>=0
 assert 'CANARY_RAW_SECRET' not in json.dumps(v) and 'PRIVATE_PAYLOAD' not in json.dumps(v)
 assert any(x['last_error_code']=='DELIVERY_ERROR' for x in v['dead_letter'])
 recorded(2,'/alerts/state',lambda v: (len(v['states'])>0) or (_ for _ in ()).throw(AssertionError('state empty')))

def backup():
 v=recorded(13,'/backup',lambda v: (len(v['backups'])>0) or (_ for _ in ()).throw(AssertionError('archive list empty')))
 item=v['backups'][-1];assert item['exists'] is True and item['error'] is None
 name=item['file'];assert name.startswith('appmon-') and name.endswith('.dump') and '/' not in name
 args=['docker','exec',cid('backend'),'mv','/var/lib/appmon/backups/'+name,'/var/lib/appmon/backups/'+name+'.fixture-hidden']
 subprocess.run(args,check=True,capture_output=True)
 try:
  hidden=call('GET','/backup')[1];assert next(x for x in hidden['backups'] if x['file']==name)['exists'] is False
 finally:subprocess.run(args[:4]+[args[5],args[4]],check=True,capture_output=True)
 assert next(x for x in call('GET','/backup')[1]['backups'] if x['file']==name)['exists'] is True
 before=recorded(14,'/backup/status',lambda v: v['running'] is True or (_ for _ in ()).throw(AssertionError('actual worker not running')))
 assert before['last_backup'] is not None and before['schedule_mode']==before['mode']
 if before['enabled']:assert before['next_run'] is not None
 job=sql("SELECT job_id FROM jobs WHERE job_type='backup' AND status='completed' ORDER BY finished_at DESC LIMIT 1").strip();uuid.UUID(job)
 sql("UPDATE jobs SET status='failed',error_code='CANARY_RAW_SECRET',finished_at=clock_timestamp() WHERE job_id='"+job+"'")
 try:
  st,v=call('GET','/backup/status');assert st==200 and v['last_error']=='BACKUP_OPERATION_FAILED' and v['last_error_present'] is True and 'CANARY_RAW_SECRET' not in json.dumps(v)
 finally:sql("UPDATE jobs SET status='completed',error_code=NULL WHERE job_id='"+job+"'")
 checks.append({'id':'API-013/014','status':'PASS','assertions':['actual file exists,false while moved,true after restore','actual running worker','safe latest error marker; raw nested error absent']})

def incidents():
 d='contract-incidents-'+uuid.uuid4().hex[:8]+'.invalid';assert call('POST','/monitor/domains',{'domains':[d]})[0]==200;assert call('PUT','/monitor/domains/'+d,{'in_use':False})[0]==200
 sql("UPDATE monitor_incidents SET resolved=true,resolved_at=clock_timestamp() WHERE domain='"+d+"' AND NOT resolved")
 sql("INSERT INTO incidents(domain,started_at,resolved_at,duration_secs,trigger_reason,resolved) VALUES ('"+d+"',clock_timestamp()-interval '3 hours',clock_timestamp()-interval '3 hours'+interval '40 seconds',17,'contract-legacy-closed',true),('"+d+"',clock_timestamp()-interval '1 hour',NULL,NULL,'contract-legacy-open',false)")
 for closed in [True,False]:
  uid=str(uuid.uuid4());reason='contract-runtime-'+('closed' if closed else 'open')
  sql("INSERT INTO monitor_incidents(incident_id,domain_id,domain,opening_generation,opening_seq,opened_at,trigger_reason,resolved_at,resolved) SELECT '"+uid+"',domain_id,domain,generation,1,clock_timestamp()-interval '2 hours','"+reason+"',"+("clock_timestamp()-interval '2 hours'+interval '30 seconds'" if closed else 'NULL')+","+('true' if closed else 'false')+" FROM monitored_domains WHERE domain='"+d+"'")
 v=recorded(50,'/sla/'+d+'/incidents',lambda v: len(v['incidents'])>=4 or (_ for _ in ()).throw(AssertionError('incident fixture missing')));assert v['total']==len(v['incidents'])
 by={x['trigger_reason']:x for x in v['incidents']};assert by['contract-legacy-closed']['duration_secs']==17 and by['contract-runtime-closed']['duration_secs']==30
 for name in ['contract-legacy-open','contract-runtime-open']:assert by[name]['duration_secs'] is None
 st,limited=call('GET','/sla/'+d+'/incidents?limit=1');assert st==200 and limited['total']==1 and len(limited['incidents'])==1
 checks.append({'id':'API-050','status':'PASS','assertions':['legacy stored17 differs from elapsed40 preserved','runtime closed30 whole seconds','both open durations null','total is returned count after limit']})

def nonempty_history():
 for n,path,key in [(27,'/history?with_total=true','results'),(29,'/history/daily-summary?domain=g10-contract.invalid','days'),(36,'/monitor/results','results'),(37,'/monitor/results/summary','results'),(52,'/timeseries/g10-contract.invalid/latency','points'),(53,'/timeseries/g10-contract.invalid/uptime','windows'),(54,'/timeseries/g10-contract.invalid/aggregated','buckets'),(57,'/v1/webshield/agents',None),(60,'/v1/webshield/results',None)]:
  recorded(n,path,lambda v,key=key:len(v if key is None else v[key])>0 or (_ for _ in ()).throw(AssertionError('required nonempty collection')))

try:
 st,v=call('POST','/auth/login',{'username':S['admin_username'],'password':S['admin_password']});assert st==200;T=v['access_token']
 alerts();backup();incidents();nonempty_history();result={'status':'PASS','checks':checks,'scope':'Nonempty real API/DB fixtures, all stable nested item keys/types; no production access or live Telegram'};print('PASS nested fixtures',len(checks))
except Exception as e:result={'status':'FAIL','checks':checks,'error':str(e)};raise
finally:(OUT/'contract-nested-results.json').write_text(json.dumps(result,indent=2)+'\n')
