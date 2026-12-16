import os,json,subprocess,shutil
from pathlib import Path
r=Path(__file__).resolve().parents[3]
root=Path(os.environ.get('APPMON_UI_TEST_ROOT','/tmp/appmon-ui-restore'))
w=root/'install';w.mkdir(mode=0o700,parents=True,exist_ok=True)
if subprocess.check_output(['docker','ps','-aq','--filter','label=com.docker.compose.project=appmon-prod']).strip():
 raise SystemExit('Fixture requires an unused local appmon-prod namespace')
for volume in ['appmon-prod_database','appmon-prod_backups','appmon-prod_configuration']:
 if subprocess.run(['docker','volume','inspect',volume],stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL).returncode==0:
  raise SystemExit('Fixture refuses existing appmon-prod volumes')
shutil.copy2(r/'deploy/production/compose.yaml',w/'compose.yaml')
(w/'.env').write_text('APPMON_BIND_IP=127.0.0.1\nAPPMON_HTTP_PORT=39223\n')
def compose(*args,**kwargs): return subprocess.check_output(['docker','compose',*args],cwd=w,**kwargs)
compose('up','-d','--wait')
private=w/'private';private.mkdir(mode=0o700,exist_ok=True)
compose('cp','config-init:/run/appmon/credentials/runtime.env',str(private/'runtime.env'))
password=compose('run','--rm','--no-deps','config-init','initial-admin-password').decode().strip()
(private/'browser-login.json').write_text(json.dumps({'username':'admin','password':password}));(private/'browser-login.json').chmod(0o600)
subprocess.run(['docker','exec','appmon-prod-db-1','psql','-X','-U','appmon','-d','appmon','-c',"INSERT INTO check_history(domain,checked_at,http_online,http_status_code) VALUES('before-restore.invalid',clock_timestamp(),true,200)"],check=True,stdout=subprocess.DEVNULL)
print('Rust Compose fixture ready; credentials kept private')
