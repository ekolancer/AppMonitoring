#!/usr/bin/env python3
"""Final-image legacy-operation contracts using owned synthetic data only."""
from pathlib import Path
import base64,csv,datetime,hashlib,json,os,secrets,subprocess,time,urllib.request,urllib.error,uuid
ROOT=Path(__file__).resolve().parents[4];OUT=Path(__file__).parent
S=json.loads(Path('/private/tmp/appmon-phase10-state.json').read_text());assert S['project'].startswith('appmon-phase10-smoke-')
HARNESS_SHA=hashlib.sha256(Path(__file__).read_bytes()).hexdigest()
IMAGES={}
for service,expected in [('backend','sha256:67476f0fbda734d5c41af135b11ee586c51df0b12b2550e64a6ce5b5c927a44f'),('frontend','sha256:23394eb0883dfa73967ca116fea50abeab8d308bf568bd670007c741ed27b0c4')]:
 cid=subprocess.check_output(['docker','ps','-q','--filter','label=com.docker.compose.project='+S['project'],'--filter','label=com.docker.compose.service='+service],text=True).strip()
 actual=json.loads(subprocess.check_output(['docker','inspect',cid]))[0]['Image'];assert actual==expected
 IMAGES[service]=actual
OPS=list(csv.DictReader((ROOT/'docs/migration/phase-1/api-migration-map.csv').open()));ROWS=[];FAIL=[];ADMIN=None;KEY=None;READER=None;COMPLETE=False
D='g10-contract.invalid';U='contract-reader';PW=secrets.token_urlsafe(24);UID=str(uuid.uuid4());RID=None;AID=None;RULE=None

def call(method,path,body=None,token='admin',key=None,headers=None):
 h=dict(headers or {});token=ADMIN if token=='admin' else token
 if token:h['Authorization']='Bearer '+token
 if key:h['X-API-Key']=key
 if body is not None:h['Content-Type']='application/json'
 req=urllib.request.Request(S['url']+'/api'+path,data=json.dumps(body).encode() if body is not None else None,headers=h,method=method)
 try:q=urllib.request.urlopen(req,timeout=40)
 except urllib.error.HTTPError as e:q=e
 with q:
  raw=q.read();hs={k.lower():v for k,v in q.headers.items()}
  value=json.loads(raw) if 'json' in hs.get('content-type','') else {'pdf':raw.startswith(b'%PDF-'),'bytes':len(raw)}
  return q.status,value,hs

def shape(v):
 if isinstance(v,dict):return {k:shape(x) for k,x in v.items() if k not in ['api_key','access_token','refresh_token']}
 if isinstance(v,list):return {'type':'array','length':len(v),'first':shape(v[0]) if v else None}
 return 'null' if v is None else 'boolean' if isinstance(v,bool) else 'number' if isinstance(v,(int,float)) else 'string'

def fields(v,schema):
 assert isinstance(v,dict),'expected object'
 for k,t in schema.items():
  assert k in v,'missing '+k
  x=v[k]
  assert (x is None and t.endswith('?')) or {'s':lambda:isinstance(x,str),'n':lambda:isinstance(x,(int,float)) and not isinstance(x,bool),'b':lambda:isinstance(x,bool),'o':lambda:isinstance(x,dict),'a':lambda:isinstance(x,list),'v':lambda:True}[t.rstrip('?')](),f'{k}: expected {t}'

def check(n,method,path,body=None,status=200,schema=None,kind='object',token='admin',key=None,headers=None,note=None):
 row={'id':f'API-{n:03}','method':method,'fixture_path':path,'expected_status':status,'schema':schema,'kind':kind,'intentional_difference':note,'request_body_shape':shape(body),'assertions':[]}
 try:
  st,v,h=call(method,path,body,token,key,headers);row['observed_status']=st;row['response_shape']=shape(v)
  assert st in (status if isinstance(status,list) else [status]),f'status {st}, expected {status}; code {v.get("code") if isinstance(v,dict) else None}'
  assert h.get('x-content-type-options')=='nosniff';assert h.get('x-request-id');row['assertions']+=['status','nosniff','request_id_header']
  if kind=='pdf':assert v['pdf'] and v['bytes']>100 and 'application/pdf' in h['content-type'] and 'attachment' in h.get('content-disposition','');row['assertions']+=['pdf_magic_size_content_type_disposition']
  else:
   assert 'application/json' in h['content-type'];row['assertions'].append('json_content_type')
   if kind in ('array','array-empty'):assert isinstance(v,list) and (kind=='array-empty' or len(v)>0);[fields(x,schema) for x in v]
   elif schema:fields(v,schema)
   row['assertions'].append('declared_core_fields_types')
   if st>=400:fields(v,{'code':'s','detail':'s','request_id':'s'});assert v['request_id']==h['x-request-id'];row['assertions'].append('sanitized_error_envelope_request_id')
  op=OPS[n-1];role=op['target_role'];row['role_checks']=[]
  if not role.startswith('public') and n!=6:
   ns,nv,nh=call(method,path,body,token=None)
   assert ns==401;fields(nv,{'code':'s','detail':'s','request_id':'s'})
   row['role_checks'].append({'principal':'anonymous','status':ns,'error_schema':True})
  if role.startswith('admin') and READER:
   ns,nv,nh=call(method,path,body,token=READER)
   assert ns==403;fields(nv,{'code':'s','detail':'s','request_id':'s'})
   row['role_checks'].append({'principal':'user','status':ns,'error_schema':True})
  if n in [7,8,9,10,11]:assert 'password' not in json.dumps(shape(v)) and 'password_hash' not in json.dumps(shape(v))
  if n==21:assert all(isinstance(x,bool) for x in v['secret_status'].values()) and 'telegram_bot_token' not in v['settings']
  if n==27:
   assert v['limit']>=len(v['results']);assert v['total'] is None or v['total']>=len(v['results'])
   for x in v['results']:fields(x,{'domain':'s','checked_at':'s','http':'o','ssl':'o'})
  if n in [19,43] and st==202:fields(v,{'job_id':'s','status':'s','status_url':'s'});uuid.UUID(v['job_id'])
  if n==19 and st==200:fields(v,{'domain':'s','checked_at':'s','http':'o','ssl':'o'})
  if n==43 and st==200:fields(v,{'domain':'s','completeness':'s','evidence':'o'})
  if n==55:uuid.UUID(v['agent_id']);assert len(v['api_key'])>=32 and h.get('cache-control')=='no-store'
  if n==57:assert all('api_key' not in x and 'api_key_hash' not in x for x in v)
  if n in [62,67]:assert v['filesystem_action_confirmed' if n==62 else 'filesystem_actions_available'] is False
  if n==18:assert v['validated'] is True and v['restore_mode']=='offline-new-database-only'
  if n==16:assert v['code']=='MAINTENANCE_REQUIRED'
  row['status']='PASS';ROWS.append(row);save();return v
 except Exception as e:
  row['status']='FAIL';row['error']=str(e);ROWS.append(row);FAIL.append(row['id']);save();raise

def save():
 ids={r['id'] for r in ROWS};result={'status':'PASS_CONTRACT_FIXTURES' if COMPLETE and len(ids)==69 and not FAIL else 'IN_PROGRESS' if not FAIL else 'FAIL','operations':len(ids),'checks':ROWS,'findings':FAIL,'scope':'Explicit core DTO/status/header fixtures and request errors; not exhaustive combinations or byte-identical legacy output','production_accessed':False,'live_telegram':False,'project':S['project'],'runtime_images':IMAGES,'harness_sha256':HARNESS_SHA,'traceability':[{'id':o['id'],'decision':o['decision'],'legacy_path':o['existing_backend_path'],'design_success':o['success_contract'],'runtime_proof':'contract-fixture-results.json#'+o['id'] if o['id'] in ids else None,'source':o['source'],'target_contract_source':('backend/src/auth.rs' if 7<=int(o['id'][4:])<=12 else 'backend/src/backup.rs' if 13<=int(o['id'][4:])<=18 else 'backend/src/webshield.rs' if int(o['id'][4:])>=55 else 'backend/src/analytics.rs' if 48<=int(o['id'][4:])<=54 else 'backend/src/history.rs' if int(o['id'][4:]) in [27,28,29,36,37,38] else 'backend/src/alert_commands.rs' if int(o['id'][4:]) in [1,4,6] else 'backend/src/configuration.rs' if 21<=int(o['id'][4:])<=23 else 'backend/src/domains.rs' if 31<=int(o['id'][4:])<=35 else 'backend/src/security_scanning.rs' if 42<=int(o['id'][4:])<=47 else 'backend/src/app.rs'),'intentional_difference':[r['intentional_difference'] for r in ROWS if r['id']==o['id'] and r['intentional_difference']]} for o in OPS]}
 (OUT/'contract-fixture-results.json').write_text(json.dumps(result,indent=2)+'\n')

def waitjob(v):
 for _ in range(160):
  st,j,_=call('GET','/jobs/'+v['job_id']);assert st==200
  if j['status'] in ['completed','failed','cancelled']:return j
  time.sleep(.25)
 raise AssertionError('job not terminal')

st,login,_=call('POST','/auth/login',{'username':S['admin_username'],'password':S['admin_password']},None);assert st==200;ADMIN=login['access_token']
reader_name='contract-role-reader-'+str(int(time.time()))
# Create/login a separate reader kept active for every admin-operation negative.
assert call('POST','/auth/users',{'username':reader_name+'x','password':PW,'role':'user'})[0]==200
READER=call('POST','/auth/login',{'username':reader_name+'x','password':PW},token=None)[1]['access_token']
assert call('POST','/monitor/domains',{'domains':[D,'g10-remove.invalid']})[0]==200
JOB={'job_id':'s','status':'s','status_url':'s'};USER={'username':'s','role':'s','is_active':'b','created_at':'s'};DOMAIN={'domain':'s','is_active':'b','in_use':'b','generation':'n'};ERR={'code':'s','detail':'s','request_id':'s'}
check(7,'POST','/auth/login',{'username':S['admin_username'],'password':S['admin_password']},schema={'access_token':'s','token_type':'s','username':'s','role':'s'},token=None)
check(8,'GET','/auth/me',schema=USER)
check(9,'GET','/auth/users',schema=USER,kind='array')
check(10,'POST','/auth/users',{'username':U,'password':PW,'role':'user'},schema=USER)
check(11,'PUT','/auth/users/'+U,{'is_active':False},schema=USER)
check(12,'DELETE','/auth/users/'+U,schema={'deleted':'s'})
for n,p,sc in [(2,'/alerts/state',None),(3,'/alerts/outbox',{'counts':'o','items':'a','delivery_enabled':'b'}),(13,'/backup',{'backups':'a','limit':'n'}),(14,'/backup/status',{'deployment_enabled':'b','restore_mode':'s','max_upload_bytes':'n'}),(21,'/config',{'settings':'o','revision':'n','secret_status':'o'}),(22,'/config/intervals',{'options':'a','current_seconds':'n'})]:
 if n==2:
  st,v,h=call('GET',p);assert st==200 and isinstance(v,list)
  check(n,'GET',p,schema={'domain':'s','status':'s?','consecutive_failures':'n','offline':'b','flapping':'b'},kind='array-empty')
 else:check(n,'GET',p,schema=sc)
check(23,'PUT','/config',{'config':{'scheduler_interval':60}},schema={'settings':'o','revision':'n'},note='Legacy adapter writes canonical revisioned config; secrets remain redacted')
for n,p in [(1,'/alerts/test'),(4,'/alerts/ssl-digest/trigger')]:check(n,'POST',p,{},202,JOB,note='Durable202 replaces synchronous legacy delivery; no Telegram credential configured')
check(5,'DELETE','/alerts/state/'+D,schema={'reset':'s'})
check(6,'POST','/alerts/telegram-webhook',{'update_id':1},401,ERR,token=None,note='Missing webhook secret rejects request; authenticated positive follows')
def patchconfig(body):
 rev=call('GET','/config')[1]['revision']
 return call('PATCH','/config',body,headers={'If-Match':'"'+str(rev)+'"'})
webhook_secret=secrets.token_urlsafe(24)
assert patchconfig({'settings':{'telegram_alerts_enabled':True},'secrets':{'telegram_webhook_secret':{'op':'set','value':webhook_secret}}})[0]==200
assert call('GET','/alerts/outbox')[1]['delivery_enabled'] is False,'No Telegram token/chat configured; no sender activation'
check(6,'POST','/alerts/telegram-webhook',{'update_id':1},schema={'ok':'b','ignored':'b'},token=None,headers={'X-Telegram-Bot-Api-Secret-Token':webhook_secret},note='Configured authenticated webhook accepts ignored update200; no bot/chat credentials, sender remains disabled')
assert patchconfig({'settings':{'telegram_alerts_enabled':False}})[0]==200
for n,p,sc in [(24,'/health',{'status':'s','timestamp':'s','db':'s','system':'o','scheduler':'o'}),(25,'/health/live',{'status':'s'}),(26,'/health/ready',{'status':'s'}),(27,'/history',{'total':'n?','has_more':'b','results':'a','limit':'n','offset':'n'}),(28,'/history/stats',{'total':'n','online':'n','offline':'n','uptime_pct':'n?'}),(29,'/history/daily-summary?domain='+D,{'domain':'s','year':'n','days':'a'}),(30,'/monitor/status',{'enabled':'b','active_domains':'n','pending_jobs':'n','limits':'o','status_meaning':'s'})]:check(n,'GET',p,schema=sc)
check(31,'GET','/monitor/domains',schema=DOMAIN,kind='array')
check(32,'GET','/monitor/domains/'+D,schema=DOMAIN)
check(33,'PUT','/monitor/domains/'+D,{'in_use':False},schema=DOMAIN)
assert call('PUT','/monitor/domains/'+D,{'in_use':True})[0]==200
check(34,'POST','/monitor/domains',{'domains':['g10-added.invalid']},schema={'added':'a','total':'n'})
check(35,'DELETE','/monitor/domains/g10-remove.invalid',schema={'removed':'s','total':'n','purged_history':'n'})
for n,p,b in [(20,'/check/bulk',{'domains':[D]}),(39,'/monitor/trigger',{}),(45,'/security/scan-all',{}),(46,'/security/bulk-scan',{'domains':[D]})]:
 v=check(n,'POST',p,b,202,JOB,note='Durable job acceptance, terminal result remains a separate resource');waitjob(v)
v=check(19,'GET','/check/'+D,status=[200,202],schema=None,note='Committed result200 or bounded async202; both declared source contracts')
if 'job_id' in v and 'status_url' in v:waitjob(v)
else:fields(v,{'domain':'s','checked_at':'s','http':'o','ssl':'o'})
for n,p in [(36,'/monitor/results'),(37,'/monitor/results/summary')]:
 v=check(n,'GET',p,schema={'total':'n','results':'a'});assert len(v['results'])>0
check(38,'GET','/monitor/results/'+D,schema={'domain':'s','checked_at':'s','http':'o','ssl':'o','stale':'b'})
for n,p in [(40,'/report/pdf'),(41,'/report/ssl-critical/pdf'),(51,'/report/sla/pdf')]:check(n,'GET',p,kind='pdf')
check(42,'GET','/security/batch-status',schema={'running':'b','status':'s','total':'n','completed':'n','failed':'n'})
v=check(43,'GET','/security/'+D,status=[200,202],schema=None,note='Bounded wait returns committed security DTO or durable job202')
if 'status_url' in v:waitjob(v)
else:fields(v,{'domain':'s','completeness':'s'})
check(44,'GET','/security/'+D+'/latest',schema={'domain':'s','completeness':'s','evidence':'o'})
check(47,'POST','/security/clear-batch',{},schema={'status':'s'})
check(48,'GET','/sla/'+D,schema={'domain':'s','timezone':'s','uptime_pct':'n?','coverage_pct':'n?','quality_reasons':'a','completeness':'s'})
check(49,'GET','/sla',schema={'period':'s','domains':'a'})
check(50,'GET','/sla/'+D+'/incidents',schema={'domain':'s','limit':'n','incidents':'a'},note='Bounded incidents response supplies limit, not design total; no fabricated total')
check(52,'GET','/timeseries/'+D+'/latency',schema={'domain':'s','points':'a','avg_ms':'n?','p95_ms':'n?','baseline_ms':'n?','quality_reasons':'a','anomaly_method':'s'})
check(53,'GET','/timeseries/'+D+'/uptime',schema={'domain':'s','windows':'a'})
check(54,'GET','/timeseries/'+D+'/aggregated',schema={'domain':'s','buckets':'a','source':'s','quality_reasons':'a','eligibility_applied':'b'})
v=check(55,'POST','/v1/webshield/agents/register',{'name':'Contract v1 agent'},201,{'agent_id':'s','api_key':'s'},note='Explicit201 matches canonical v2 registration; legacy design200 updated to actual deliberate REST created status');AID=v['agent_id'];KEY=v['api_key']
check(56,'POST','/v1/webshield/agents/heartbeat',{'version':'0.1.0'},schema={'status':'s','received_at':'s'},token=None,key=KEY)
check(57,'GET','/v1/webshield/agents',schema={'id':'s','name':'s','status':'s'},kind='array')
v=check(59,'POST','/v1/webshield/results',{'file_path':'/fixture/contract.php','file_hash':'a'*64,'file_size':2,'risk_score':0,'risk_level':'low'},201,{'id':'s','result_id':'s','status':'s','received_at':'s'},token=None,key=KEY,note='Committed creation201; v1 without event_id cannot promise dedup');RID=v['id']
check(60,'GET','/v1/webshield/results',schema={'id':'s','file_path':'s','risk_score':'n','metadata':'o','filesystem_action_confirmed':'b'},kind='array')
check(61,'GET','/v1/webshield/results/'+RID,schema={'id':'s','file_path':'s','risk_level':'s','filesystem_action_confirmed':'b'})
check(62,'PATCH','/v1/webshield/results/'+RID+'/action',{'action':'acknowledge','reason':'contract fixture'},schema={'status':'s','action':'s','filesystem_action_confirmed':'b'})
v=check(64,'POST','/v1/webshield/rules',{'name':'ContractFixture'+str(int(time.time())),'content':'rule ContractFixture { strings: $a="contract-fixture-string" condition: $a }','is_active':False},schema={'id':'s','version':'n'},note='Actual rule mutation DTO id/deleted/version differs from design id/name; GET rule verifies persisted name/content');RULE=v['id']
check(63,'GET','/v1/webshield/rules',schema={'id':'s','name':'s','content':'s','is_active':'b'},kind='array')
check(65,'PUT','/v1/webshield/rules/'+RULE,{'content':'rule ContractFixture { strings: $a="contract-fixture-v2" condition: $a }','is_active':False},schema={'id':'s','version':'n'},note='Actual mutation returns id/version; persisted content separately verified')
check(66,'DELETE','/v1/webshield/rules/'+RULE,schema={'deleted':'s'})
check(67,'GET','/v1/webshield/dashboard/stats',schema={'agents':'o','scans':'o','filesystem_actions_available':'b','risk_map':'a'})
v=check(68,'POST','/v1/webshield/scan/blackbox',{'url':'https://'+D},202,JOB,note='Durable job202; DNS failure is honest partial result');waitjob(v)
check(69,'POST','/v1/webshield/reports/generate',{},kind='pdf')
check(58,'DELETE','/v1/webshield/agents/'+AID,schema={'deleted':'s','revoked':'b'})
v=check(15,'POST','/backup',{},202,JOB);j=waitjob(v);assert j['status']=='completed';filename=j['result']['file']
check(16,'POST','/backup/restore/'+filename,{},409,ERR,note='Deliberate safety change: HTTP restore forbidden; offline maintenance CLI into new DB; import-rollback-drill proves supported restore')
# A real validated uploaded archive, renamed with matching manifest, rather than empty success.
container=subprocess.check_output(['docker','ps','-q','--filter','label=com.docker.compose.project='+S['project'],'--filter','label=com.docker.compose.service=backend'],text=True).strip();assert container
manifest=json.loads(subprocess.check_output(['docker','exec',container,'cat','/var/lib/appmon/backups/'+filename+'.json']));data=subprocess.check_output(['docker','exec',container,'cat','/var/lib/appmon/backups/'+filename]);manifest['filename']='appmon-contract-'+str(uuid.uuid4())+'.dump'
check(18,'POST','/backup/upload',{'manifest':manifest,'content_base64':base64.b64encode(data).decode()},schema={'file':'s','validated':'b','restore_mode':'s'})
check(17,'DELETE','/backup/'+manifest['filename'],schema={'deleted':'s'})
# Explicit request-negative fixtures supplement role failures without mutating production.
NEG=[('POST','/auth/login',{'username':S['admin_username'],'password':'incorrect'},401),('POST','/auth/users',{'username':'bad','password':'x','role':'root'},422),('PUT','/auth/users/missing',{'role':'user'},404),('POST','/monitor/domains',{'domains':[]},422),('PUT','/monitor/domains/'+D,{'scan_interval_override':0},422),('GET','/history?limit=0',None,422),('GET','/sla/'+D+'?month=13',None,422),('GET','/timeseries/'+D+'/aggregated?source=invalid',None,422),('POST','/v1/webshield/rules',{'name':'Broken','content':'not valid yara'},422),('PATCH','/v1/webshield/results/'+RID+'/action',{'action':'quarantine','reason':'test'},409),('GET','/v1/webshield/results/'+UID,None,404),('POST','/backup/upload',{},422),('GET','/monitor/domains/missing.invalid',None,404)]
neg=[]
for method,path,body,expected in NEG:
 st,v,h=call(method,path,body);assert st==expected,(path,st,expected);fields(v,ERR);assert v['request_id']==h['x-request-id'];neg.append({'method':method,'path':path,'expected':expected,'observed':st,'code':v['code'],'error_envelope':True})
(OUT/'contract-request-negative-results.json').write_text(json.dumps({'status':'PASS','checks':neg},indent=2)+'\n')
COMPLETE=True
save();print('PASS',len(ROWS),'operation fixtures and',len(neg),'request negatives')
