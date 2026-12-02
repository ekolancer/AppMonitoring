#!/usr/bin/env python3
"""Reread synthetic mutations to distinguish a committed contract from shaped success."""
from pathlib import Path
import datetime,json,secrets,subprocess,time,urllib.request,urllib.error,uuid
OUT=Path(__file__).parent;S=json.loads(Path('/private/tmp/appmon-phase10-state.json').read_text());assert S['project'].startswith('appmon-phase10-smoke-');T=None;checks=[]
def call(method,path,body=None,key=None):
 h={'Authorization':'Bearer '+T} if T else {}
 if key:h={'X-API-Key':key}
 if body is not None:h['Content-Type']='application/json'
 r=urllib.request.Request(S['url']+'/api'+path,data=json.dumps(body).encode() if body is not None else None,headers=h,method=method)
 try:q=urllib.request.urlopen(r,timeout=30)
 except urllib.error.HTTPError as e:q=e
 with q:return q.status,json.loads(q.read())
def ok(ids,name,fn):
 fn();checks.append({'operation_ids':ids,'assertion':name,'status':'PASS'})
def user():
 u='contract-persist-'+uuid.uuid4().hex[:8];pw=secrets.token_urlsafe(24)
 st,v=call('POST','/auth/users',{'username':u,'password':pw,'role':'user'});assert st==200 and v['username']==u and v['role']=='user'
 assert any(x['username']==u for x in call('GET','/auth/users')[1])
 st,v=call('PUT','/auth/users/'+u,{'is_active':False});assert st==200 and v['is_active'] is False
 assert next(x for x in call('GET','/auth/users')[1] if x['username']==u)['is_active'] is False
 assert call('POST','/auth/login',{'username':u,'password':pw})[0]==401
 assert call('DELETE','/auth/users/'+u)[0]==200
 assert not any(x['username']==u for x in call('GET','/auth/users')[1])
def domain():
 d='contract-persist-'+uuid.uuid4().hex[:8]+'.invalid';st,v=call('POST','/monitor/domains',{'domains':[d]});assert st==200 and d in v['added']
 st,v=call('PUT','/monitor/domains/'+d,{'in_use':False});assert st==200 and v['in_use'] is False
 assert call('GET','/monitor/domains/'+d)[1]['in_use'] is False
 db=subprocess.check_output(['docker','ps','-q','--filter','label=com.docker.compose.project='+S['project'],'--filter','label=com.docker.compose.service=db'],text=True).strip();assert db
 subprocess.run(['docker','exec',db,'psql','-U','appmon','-d','appmon','-v','ON_ERROR_STOP=1','-c',"INSERT INTO alert_state(domain,domain_id,consecutive_failures,is_flapping,alerted_offline) SELECT domain,domain_id,5,true,true FROM monitored_domains WHERE domain='"+d+"'"],check=True,capture_output=True)
 assert call('DELETE','/alerts/state/'+d)[1]['reset']==d
 v=next(x for x in call('GET','/alerts/state')[1]['states'] if x['domain']==d);assert v['consecutive_failures']==0 and v['offline'] is False
 assert call('DELETE','/monitor/domains/'+d)[1]['removed']==d
 assert call('GET','/monitor/domains/'+d)[0]==404
def config():
 old=call('GET','/config')[1];before=old['revision'];original=old['settings']['scheduler_interval']
 st,v=call('PUT','/config',{'config':{'scheduler_interval':300}});assert st==200 and v['revision']>before
 reread=call('GET','/config')[1];assert reread['settings']['scheduler_interval']==300 and reread['revision']==v['revision']
 assert call('PUT','/config',{'config':{'scheduler_interval':original}})[0]==200
 assert call('GET','/config')[1]['settings']['scheduler_interval']==original
def agent():
 st,v=call('POST','/v1/webshield/agents/register',{'name':'Persistence agent'});assert st==201;aid,key=v['agent_id'],v['api_key']
 st,hb=call('POST','/v1/webshield/agents/heartbeat',{'version':'0.1.0'},key);assert st==200
 a=next(x for x in call('GET','/v1/webshield/agents')[1] if x['id']==aid);assert a['status']=='online' and datetime.datetime.fromisoformat(a['last_heartbeat'].replace('Z','+00:00'))==datetime.datetime.fromisoformat(hb['received_at'].replace('Z','+00:00')) and 'api_key' not in a and 'api_key_hash' not in a
 st,v=call('POST','/v1/webshield/results',{'file_path':'/fixture/persist.php','file_hash':'b'*64,'file_size':2,'risk_score':0,'risk_level':'low'},key);assert st==201;rid=v['id']
 r=call('GET','/v1/webshield/results/'+rid)[1];assert r['file_hash']=='b'*64 and r['agent_id']==aid and r['filesystem_action_confirmed'] is False
 assert call('PATCH','/v1/webshield/results/'+rid+'/action',{'action':'acknowledge','reason':'Persistence check'})[0]==200
 assert call('GET','/v1/webshield/results/'+rid)[1]['status']=='acknowledge'
 assert call('DELETE','/v1/webshield/agents/'+aid)[1]['revoked'] is True
 assert next(x for x in call('GET','/v1/webshield/agents')[1] if x['id']==aid)['status']=='revoked'
 assert call('POST','/v1/webshield/agents/heartbeat',{'version':'0.1.0'},key)[0]==401
 assert call('GET','/v1/webshield/results/'+rid)[0]==200

def rules():
 name='Persist'+uuid.uuid4().hex[:8];content='rule '+name+' { strings: $a="persistence-v1" condition: $a }'
 st,v=call('POST','/v1/webshield/rules',{'name':name,'content':content,'is_active':False});assert st==200;rid=v['id'];version=v['version']
 row=next(x for x in call('GET','/v1/webshield/rules')[1] if x['id']==rid);assert row['name']==name and row['content']==content
 content2=content.replace('persistence-v1','persistence-v2');st,v=call('PUT','/v1/webshield/rules/'+rid,{'content':content2});assert st==200 and v['version']>version
 assert next(x for x in call('GET','/v1/webshield/rules')[1] if x['id']==rid)['content']==content2
 assert call('PUT','/v1/webshield/rules/'+rid,{'content':'invalid yara'})[0]==422
 assert next(x for x in call('GET','/v1/webshield/rules')[1] if x['id']==rid)['content']==content2
 assert call('DELETE','/v1/webshield/rules/'+rid)[0]==200
 assert not any(x['id']==rid for x in call('GET','/v1/webshield/rules')[1])

try:
 st,v=call('POST','/auth/login',{'username':S['admin_username'],'password':S['admin_password']});assert st==200;T=v['access_token']
 ok(['API-010','API-011','API-012'],'user create/update/delete persisted and inactive login rejected',user)
 ok(['API-005','API-033','API-034','API-035'],'real domain add/pause/reset/remove persisted; subsequent404',domain)
 ok(['API-023'],'legacy config adapter commits revision and reread actual interval',config)
 ok(['API-055','API-056','API-058','API-059','API-061','API-062'],'agent health/evidence/triage persisted; revoke immediately invalidates key and preserves evidence',agent)
 ok(['API-063','API-064','API-065','API-066'],'rule contents/name/version reread; invalid compile rolls back; deletion persisted',rules)
 result={'status':'PASS','checks':checks,'production_accessed':False,'live_telegram':False};print('PASS persistence',len(checks))
except Exception as e:
 result={'status':'FAIL','checks':checks,'error':str(e)};raise
finally:(OUT/'contract-persistence-results.json').write_text(json.dumps(result,indent=2)+'\n')
