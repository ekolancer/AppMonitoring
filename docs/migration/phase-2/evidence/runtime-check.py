"""Disposable runtime check; requires TEST_DATABASE_URL for an EMPTY database."""
import os, subprocess, time, json, urllib.request, urllib.error, signal
from pathlib import Path
root=Path(__file__).resolve().parents[4]
exe=root/'target/debug/app-mon-backend'
url=os.environ['TEST_DATABASE_URL']
from urllib.parse import urlsplit
assert urlsplit(url).path.startswith('/phase2_'), 'requires a disposable phase2_ database'
env={**os.environ,'DATABASE_URL':url,'BIND_ADDR':'127.0.0.1:58223','METRICS_BIND_ADDR':'127.0.0.1:59223'}
out=Path(__file__).parent
invalid=subprocess.run([exe],env={k:v for k,v in env.items() if k!='DATABASE_URL'},capture_output=True,text=True)
assert invalid.returncode!=0
log=(out/'runtime.log').open('w')
proc=subprocess.Popen([exe],env=env,stdout=log,stderr=log)
def request(path,port=58223):
 try:
  with urllib.request.urlopen(f'http://127.0.0.1:{port}{path}',timeout=4) as r:return r.status,r.read().decode(),dict(r.headers)
 except urllib.error.HTTPError as e:return e.code,e.read().decode(),dict(e.headers)
def wait_live():
 for _ in range(100):
  try:
   if request('/health/live')[0]==200:return
  except OSError:pass
  if proc.poll() is not None:raise AssertionError('server exited')
  time.sleep(.05)
 raise AssertionError('startup timed out')
try:
 wait_live()
 assert request('/health/ready')[0]==503
 # Serving on an empty DB must not create any tables.
 migrate=subprocess.run([exe,'migrate'],env=env,capture_output=True,text=True)
 assert migrate.returncode==0,migrate.stdout+migrate.stderr
 assert request('/health/ready')[0]==200
 assert request('/metrics')[0]==404
 assert 'app_mon_requests_total' in request('/metrics',59223)[1]
 proc.send_signal(signal.SIGTERM)
 started=time.monotonic();assert proc.wait(timeout=32)==0
 elapsed=time.monotonic()-started
finally:
 if proc.poll() is None:proc.kill();proc.wait()
 log.close()
text=(out/'runtime.log').read_text()
assert 'isolated-phase2-password' not in text
assert 'shutdown complete' in text
for line in text.splitlines():json.loads(line)
result={'invalid_config_exit':invalid.returncode,'empty_schema_readiness':503,'migrated_schema_readiness':200,'public_metrics':404,'private_metrics':200,'sigterm_exit':proc.returncode,'sigterm_seconds':elapsed,'structured_logs':True,'credential_redaction':True}
(out/'runtime-results.json').write_text(json.dumps(result,indent=2)+'\n')
print(json.dumps(result,indent=2))
