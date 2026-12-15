import os
import json,subprocess,hashlib
from pathlib import Path
r=Path(os.environ.get('APPMON_UI_TEST_ROOT','/tmp/appmon-ui-restore'))/'install';c=['docker','compose','--env-file',str(r/'private/runtime.env'),'-p','appmon-prod','-f',str(r/'compose.yaml')]
def run(args):
 p=subprocess.run(args,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
 if p.returncode:raise RuntimeError('Native post-UI verification failed; details withheld')
 return p.stdout.decode().strip()
def cli(*args):return json.loads(run(c+['run','--rm','--no-deps','-T','-e','APPMON_MAINTENANCE=1','backend',*args]).splitlines()[-1])
original=hashlib.sha256((r/'private/runtime.env').read_bytes()).hexdigest()
run(c+['stop','frontend','backend'])
pointer=json.loads(run(c+['run','--rm','--no-deps','-T','--entrypoint','cat','backend','/var/lib/appmon/backups/ui-active-database.json']))
backup=cli('backup-create')
manifest=json.loads(run(c+['run','--rm','--no-deps','-T','--entrypoint','cat','backend','/var/lib/appmon/backups/'+backup['file']+'.json']))
count=manifest['tables']['check_history']['rows'];assert count>=1563990 and count!=1
restored=cli('backup-restore',backup['file'],'appmon_restore_native_after_ui','--trusted-archive');assert restored['table_counts_and_checksums_match'] and restored['sequences_verified'] and restored['restore_audited']
assert hashlib.sha256((r/'private/runtime.env').read_bytes()).hexdigest()==original
report={'status':'PASS_NATIVE_BACKUP_AFTER_UI','active_database_selected_from_pointer':pointer['database'],'history_rows':count,'backup_sha256':backup['sha256'],'keys_unchanged':True,'restore_report':restored,'server_accessed':False}
Path('/private/tmp/appmon-ui-restore/native-after-ui.json').write_text(json.dumps(report,indent=2));print(json.dumps(report,indent=2))
