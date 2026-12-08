#!/usr/bin/env python3
"""Update images only. Preserve database, volumes, runtime keys and policies."""
import argparse,hashlib,json,subprocess,shutil,datetime
from pathlib import Path
p=argparse.ArgumentParser();p.add_argument('--directory',type=Path,default=Path.home()/'appmon-dev');p.add_argument('--check-only',action='store_true');a=p.parse_args();root=a.directory.expanduser().resolve();bundle=Path(__file__).resolve().parent
manifest=json.loads((bundle/'update-manifest.json').read_text())
for name,digest in manifest['files'].items():
 file=bundle/name
 if file.is_symlink() or not file.is_file():raise SystemExit('Invalid update member: '+name)
 h=hashlib.sha256()
 with file.open('rb') as f:
  for block in iter(lambda:f.read(1048576),b''):h.update(block)
 if h.hexdigest()!=digest:raise SystemExit('Checksum mismatch: '+name)
if not(root/'private/installed.json').is_file() or not(root/'private/runtime.env').is_file():raise SystemExit('Existing dev installation required')
compose_file=root/'compose.yaml'
if compose_file.is_symlink():raise SystemExit('Symlink compose refused')
config=json.loads(compose_file.read_text())
expected={'backend':'sha256:e64b08499d3e86a960bbf366a13ddb9c1a2e20e9bb7468e2e4fc2a33aa986973','frontend':'sha256:1be3c1c2fbf74cc7bf912b61ab8ed661bae6a9e8e3aad4bcaebc3c474cb22218'}
for service,old in expected.items():
 if config['services'][service]['image'] not in [old,manifest['images'][service]]:raise SystemExit('Unexpected installed '+service+' image; review before updating')
r=subprocess.run(['docker','ps','-q','--filter','label=appmon.validation.run'],capture_output=True,text=True,check=True)
if r.stdout.strip():raise SystemExit('A validation workload is running. Stop that run before updating dev.')
print('Update checks passed; data, keys and network policy will be retained')
if a.check_only:raise SystemExit(0)
subprocess.run(['python3',str(root/'dev.py'),'backup'],cwd=root,check=True)
stamp=datetime.datetime.now().strftime('%Y%m%dT%H%M%S');backup=root/'private'/('before-smokefix-'+stamp);backup.mkdir(mode=0o700)
for name in ['compose.yaml','manifest.json']:shutil.copy2(root/name,backup/name)
base=['docker','compose','--env-file',str(root/'private/runtime.env'),'-p','appmon-dev','-f',str(compose_file)]
subprocess.run(base+['stop','frontend','backend'],cwd=root,check=True)
subprocess.run(['docker','load','-i',str(bundle/'images-smokefix.tar')],check=True)
for service,image in manifest['images'].items():config['services'][service]['image']=image
compose_file.write_text(json.dumps(config,indent=2)+'\n')
# Keep dev.py verify valid for the original installer inventory; original images.tar remains unchanged.
installed=json.loads((root/'manifest.json').read_text());installed['files']['compose.yaml']=hashlib.sha256(compose_file.read_bytes()).hexdigest();(root/'manifest.json').write_text(json.dumps(installed,indent=2)+'\n')
subprocess.run(['python3',str(root/'dev.py'),'start'],cwd=root,check=True)
print(json.dumps({'status':'UPDATED','phase':10,'config_backup':str(backup),'images':manifest['images'],'database_reimported':False,'network_policy_changed':False}))
