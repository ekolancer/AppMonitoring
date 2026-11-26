"""Run only in an isolated Phase 2 working copy; owns its uniquely named resources."""
import subprocess,os,time,json,urllib.request,urllib.error,secrets
from pathlib import Path
root=Path(__file__).resolve().parents[4]
env={**os.environ,'APPMON_DB_PASSWORD':secrets.token_hex(24)}
base=['docker','compose','-p','appmon-phase2-smoke','-f',str(root/'deploy/compose.yaml')]
log=[]
def command(*args):
 p=subprocess.run(base+list(args),env=env,cwd=root,capture_output=True,text=True)
 log.append({'args':list(args),'exit':p.returncode,'output':(p.stdout+p.stderr).replace(env['APPMON_DB_PASSWORD'],'[REDACTED]')})
 assert p.returncode==0,log[-1]
 return p.stdout
def status(path):
 try:
  with urllib.request.urlopen('http://127.0.0.1:8223'+path,timeout=4) as r:return r.status
 except urllib.error.HTTPError as e:return e.code
 except OSError:return None
def wait(path,expected):
 for _ in range(100):
  if status(path)==expected:return
  time.sleep(.15)
 raise AssertionError((path,expected,status(path)))
try:
 command('config','--quiet')
 command('up','-d','--wait','db')
 command('up','-d','backend')
 wait('/health/live',200);wait('/health/ready',503)
 command('run','--rm','migrate')
 wait('/health/ready',200)
 command('stop','db')
 wait('/health/ready',503);wait('/health/live',200)
 command('start','--wait','db')
 wait('/health/ready',200)
 command('stop','backend')
 logs=command('logs','--no-color','backend')
 assert 'shutdown complete' in logs
 assert env['APPMON_DB_PASSWORD'] not in logs
 result={'compose_config':True,'image_live':200,'before_migration':503,'after_migration':200,'db_unavailable_ready':503,'db_unavailable_live':200,'db_recovered_ready':200,'container_sigterm_drained':True}
finally:
 command('down','--volumes')
 (Path(__file__).parent/'compose-commands.json').write_text(json.dumps(log,indent=2)+'\n')
(Path(__file__).parent/'compose-results.json').write_text(json.dumps(result,indent=2)+'\n')
print(json.dumps(result,indent=2))
