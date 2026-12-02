from pathlib import Path
import json,subprocess,urllib.request,time,hashlib
OUT=Path(__file__).parent;s=json.loads(Path('/private/tmp/appmon-phase8-state.json').read_text());assert s['project'].startswith('appmon-phase8-smoke-');base=s['url']+'/api';token=None
commands=[]
def docker(*args):
 p=subprocess.run(['docker',*args],capture_output=True,text=True,timeout=30);commands.append({'command':['docker',*args],'exit':p.returncode});assert p.returncode==0,p.stderr;return p.stdout.strip()
def call(method,path,body=None):
 h={'Content-Type':'application/json'}
 if token:h['Authorization']='Bearer '+token
 with urllib.request.urlopen(urllib.request.Request(base+path,method=method,headers=h,data=json.dumps(body).encode() if body is not None else None),timeout=25) as r:return json.loads(r.read())
token=call('POST','/auth/login',{'username':s['admin_username'],'password':s['admin_password']})['access_token'];stamp=str(int(time.time()));domains=['phase8-restart-a-'+stamp+'.invalid','phase8-restart-b-'+stamp+'.invalid'];call('POST','/monitor/domains',{'domains':domains});job=call('POST','/jobs/security',{'domains':domains});jid=job['job_id'];import uuid;uuid.UUID(jid)
for _ in range(160):
 before=call('GET','/jobs/'+jid)
 if before['completed']==1:break
 time.sleep(.25)
else:raise RuntimeError('first item not committed')
first=next(r for r in before['results'] if r['domain']==domains[0]);digest=lambda v:hashlib.sha256(json.dumps(v,sort_keys=True).encode()).hexdigest();first_hash=digest(first)
backend=s['project']+'-backend-1';db=s['project']+'-db-1';docker('kill','--signal','KILL',backend);docker('start',backend)
for _ in range(120):
 try:
  after=call('GET','/jobs/'+jid);break
 except Exception:time.sleep(.25)
else:raise RuntimeError('backend restart unavailable')
assert after['completed']>=1 and digest(next(r for r in after['results'] if r['domain']==domains[0]))==first_hash
# Accelerate only this fixture lease after verifying actual process restart persisted state.
docker('exec',db,'psql','-U','appmon','-d','appmon','-v','ON_ERROR_STOP=1','-c',f"UPDATE jobs SET lease_until=clock_timestamp()-interval '1 second' WHERE job_id='{jid}' AND status='running'")
for _ in range(200):
 final=call('GET','/jobs/'+jid)
 if final['status'] in ('completed','failed','cancelled'):break
 time.sleep(.25)
else:raise RuntimeError('recovered job did not terminate')
assert final['completed']==2 and final['recovery_count']>=1 and digest(next(r for r in final['results'] if r['domain']==domains[0]))==first_hash
result={'status':'PASS','job_id':jid,'actual_process_sigkill_and_start':True,'first_committed_item_sha256':first_hash,'first_item_preserved':True,'final_completed':final['completed'],'recovery_count':final['recovery_count'],'fixture_lease_expiry_accelerated_after_restart':True,'production_accessed':False,'commands':commands};(OUT/'restart-results.json').write_text(json.dumps(result,indent=2)+'\n');print(json.dumps(result,indent=2))
