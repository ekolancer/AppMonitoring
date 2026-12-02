#!/usr/bin/env python3
"""Exercise the 69 legacy operation paths with fresh disposable role fixtures."""
from pathlib import Path
import csv,json,secrets,urllib.request,urllib.error,uuid
ROOT=Path(__file__).resolve().parents[4];OUT=Path(__file__).parent
s=json.loads(Path('/private/tmp/appmon-phase10-state.json').read_text());assert s['project'].startswith('appmon-phase10-smoke-')
def call(method,path,body=None,token=None,key=None):
 h={}
 if token:h['Authorization']='Bearer '+token
 if key:h['X-API-Key']=key
 if body is not None:h['Content-Type']='application/json'
 req=urllib.request.Request(s['url']+'/api'+path,data=json.dumps(body).encode() if body is not None else None,headers=h,method=method)
 try:
  with urllib.request.urlopen(req,timeout=35) as q:
   b=q.read();return q.status,(json.loads(b) if 'json' in q.headers.get('Content-Type','') else {'binary':len(b),'pdf':b.startswith(b'%PDF-')}),dict(q.headers)
 except urllib.error.HTTPError as q:return q.code,json.loads(q.read()),dict(q.headers)
status,login,_=call('POST','/auth/login',{'username':s['admin_username'],'password':s['admin_password']});assert status==200;admin=login['access_token']
username='g10-reader-'+uuid.uuid4().hex[:8];password=secrets.token_urlsafe(24)
assert call('POST','/auth/users',{'username':username,'password':password,'role':'user'},admin)[0] in (200,201)
reader=call('POST','/auth/login',{'username':username,'password':password})[1]['access_token']
status,agent,_=call('POST','/v2/webshield/agents',{'name':'Role contract fixture'},admin);assert status==201
key=agent['api_key'];domain='phase10-compose.invalid';missing=str(uuid.uuid4());findings=[];rows=[]
with (ROOT/'docs/migration/phase-1/api-migration-map.csv').open() as f:operations=list(csv.DictReader(f))
for op in operations:
 method=op['existing_method'];path=op['existing_backend_path'];role=op['target_role'];body=None if method in ('GET','DELETE') else {}
 for name,value in {'domain':domain,'username':'nonexistent-role-user','filename':'netwatch-backup-20000101-000000.sql.gz','agent_id':missing,'result_id':missing,'rule_id':missing}.items():path=path.replace('{'+name+'}',value)
 if op['id']=='API-007':body={'username':'not-a-user','password':'incorrect-fixture'}
 if op['id']=='API-010':body={'username':'g10-created-'+uuid.uuid4().hex[:8],'password':secrets.token_urlsafe(24),'role':'user'}
 if op['id']=='API-023':body={'config':{}}
 if op['id']=='API-020':body={'domains':[domain],'timeout':1}
 if op['id']=='API-034':body={'domains':['g10-added.invalid']}
 if op['id'] in ('API-046',):body={'domains':[domain]}
 if op['id']=='API-055':body={'name':'Role contract registration'}
 if op['id']=='API-056':body={'version':'0.1.0'}
 if op['id']=='API-059':body={'file_path':'/fixture/role.php','file_hash':'a'*64,'file_size':2,'risk_score':0,'risk_level':'low'}
 if op['id']=='API-062':body={'action':'acknowledge','reason':'role fixture'}
 if op['id'] in ('API-064','API-065'):body={'name':'RoleFixture','content':'rule RoleFixture { strings: $a="role-fixture-100920" condition: $a }','is_active':False}
 if op['id']=='API-068':body={'url':'https://'+domain}
 if op['id']=='API-035':path=path.replace(domain,'g10-added.invalid')
 result={'id':op['id'],'method':method,'path_template':op['existing_backend_path'],'decision':op['decision'],'target_role':role,'responses':{}}
 for principal,token in [('anonymous',None),('user',reader),('admin',admin)]:
  status,value,headers=call(method,path,body,token)
  result['responses'][principal]={'status':status,'code':value.get('code') if isinstance(value,dict) else None}
  if isinstance(value,dict) and value.get('detail')=='Route not found':findings.append({'id':op['id'],'principal':principal,'problem':'missing route'})
  if status>=500:findings.append({'id':op['id'],'principal':principal,'problem':'server error','status':status,'code':value.get('code')})
  public=role.startswith('public');agent_only=role.startswith('agent ');webhook=op['id']=='API-006';admin_only=role.startswith('admin')
  if not public and not webhook and principal=='anonymous' and status!=401:findings.append({'id':op['id'],'principal':principal,'problem':'expected401','status':status})
  if admin_only and principal=='user' and status!=403:findings.append({'id':op['id'],'principal':principal,'problem':'expected403','status':status})
  if agent_only and status!=401:findings.append({'id':op['id'],'principal':principal,'problem':'agentkeyrequired','status':status})
 if role.startswith('agent '):
  status,_,_=call(method,path,body,key=key);result['responses']['agent']={'status':status}
  if status not in (200,201):findings.append({'id':op['id'],'principal':'agent','problem':'positive agent fixture failed','status':status})
 rows.append(result)
result={'status':'PASS' if not findings else 'FAIL','operations':len(rows),'checks':rows,'findings':findings,'scope':'69 source operations role/route/explicit error checks; positive feature behavior linked to phase tests/browser/import, not all DTO schema equivalence','production_accessed':False,'live_telegram':False}
(OUT/'role-contract-results.json').write_text(json.dumps(result,indent=2)+'\n');print(json.dumps({'status':result['status'],'operations':len(rows),'findings':findings},indent=2))
if findings:raise SystemExit(1)
