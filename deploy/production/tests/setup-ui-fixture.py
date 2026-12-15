import os
import json,os,secrets,shutil,subprocess,hashlib
from pathlib import Path
r=Path(__file__).resolve().parents[3];w=Path(os.environ.get('APPMON_UI_TEST_ROOT','/tmp/appmon-ui-restore'))/'install';w.mkdir(mode=0o700,parents=True,exist_ok=True)
for n in ['production.py','prepare-netwatch.py','history_integrity.py','import-schema.json','legacy-latest-index.sql','README-ID.md']:shutil.copy2(r/'deploy/production'/n,w/n)
c=json.loads((r/'deploy/production/compose.yaml').read_text())
images={k:json.loads(subprocess.check_output(['docker','image','inspect',tag]))[0]['Id'] for k,tag in {'backend':'appmon-production:ui-restore-final-20261215','frontend':'appmon-production-frontend:ui-restore-final-20261215','db':'sha256:8b12100d9633f34465d87d96516757f35966087b10b8e97d9ebafdd7ebd1407e'}.items()}
for k,v in images.items():c['services'][k]['image']=v
(w/'compose.yaml').write_text(json.dumps(c,indent=2)+'\n')
(w/'images.tar').write_text('Local fixture: images were built and loaded before setup. Release archive is assembled separately.\n')
files={p.name:hashlib.sha256(p.read_bytes()).hexdigest() for p in w.iterdir() if p.is_file() and p.name!='manifest.json'}
(w/'manifest.json').write_text(json.dumps({'files':files,'fixture_only':True},indent=2))
subprocess.run(['python3',str(w/'production.py'),'init'],check=True)
e=w/'private/runtime.env';s=e.read_text().replace('APPMON_HTTP_PORT=3223','APPMON_HTTP_PORT=39223');e.write_text(s)
password=secrets.token_urlsafe(24);(w/'private/browser-login.json').write_text(json.dumps({'username':'local_restore_admin','password':password}));(w/'private/browser-login.json').chmod(0o600)
x=subprocess.run(['python3',str(w/'production.py'),'setup','--admin-username','local_restore_admin'],env=dict(os.environ,BOOTSTRAP_ADMIN_PASSWORD=password),stdout=subprocess.PIPE,stderr=subprocess.PIPE)
if x.returncode:raise RuntimeError('local setup failed; credential withheld')
# Existing active DB sentinel proves the UI never overwrites its source database.
q="INSERT INTO check_history(domain,checked_at,http_online,http_status_code) VALUES('before-restore.invalid',clock_timestamp(),true,200)"
subprocess.run(['docker','exec','appmon-prod-db-1','psql','-X','-U','appmon','-d','appmon','-c',q],check=True,stdout=subprocess.DEVNULL)
subprocess.run(['python3',str(w/'production.py'),'start'],check=True)
(Path(os.environ.get('APPMON_UI_TEST_ROOT','/tmp/appmon-ui-restore'))/'images.json').write_text(json.dumps(images,indent=2))
print('Local UI fixture ready on http://127.0.0.1:39223; credentials stored privately')
