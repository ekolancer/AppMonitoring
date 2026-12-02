#!/usr/bin/env python3
"""Export a reviewed local Linux image into an installable detection-only bundle."""
import argparse,hashlib,json,pathlib,shutil,subprocess,tarfile,tempfile
p=argparse.ArgumentParser();p.add_argument('--image',default='appmon-agent:phase9-release');p.add_argument('--output',required=True,type=pathlib.Path);args=p.parse_args()
root=pathlib.Path(__file__).resolve().parents[2]
def command(*v):return subprocess.run(v,check=True,capture_output=True,text=True).stdout.strip()
def digest(path):
 h=hashlib.sha256()
 with path.open('rb') as f:
  for b in iter(lambda:f.read(1024*1024),b''):h.update(b)
 return h.hexdigest()
identity=json.loads(command('docker','image','inspect',args.image))[0]
if identity['Os']!='linux':raise SystemExit('Linux image required')
container=command('docker','create',args.image,'--version')
try:
 with tempfile.TemporaryDirectory(prefix='appmon-agent-package-') as td:
  folder=pathlib.Path(td)/'appmon-agent';folder.mkdir()
  command('docker','cp',container+':/usr/local/bin/appmon-agent',str(folder/'appmon-agent'))
  (folder/'appmon-agent').chmod(0o755)
  for file in ['appmon-agent.service','config.example.json']:shutil.copyfile(root/'agent/deploy'/file,folder/file)
  (folder/'INSTALL.md').write_text('App-Mon WebShield Agent 0.1.0\n\nLinux '+identity['Architecture']+'; detection only.\n\nRead docs/migration/phase-9/packaging.md in the source project before installation. Create a dedicated unprivileged user, use credential_file with mode0600/0640, configure approved readable watch roots, and preserve durable state. This bundle contains no credential and does not install/start a service. Quarantine and remote commands are unavailable.\n')
  (folder/'release.json').write_text(json.dumps({'version':'0.1.0','os':'linux','architecture':identity['Architecture'],'image_id':identity['Id'],'binary_sha256':digest(folder/'appmon-agent')},indent=2)+'\n')
  (folder/'SHA256SUMS').write_text(''.join(digest(f)+'  '+f.name+'\n' for f in sorted(folder.iterdir())))
  args.output.parent.mkdir(parents=True,exist_ok=True)
  with tarfile.open(args.output,'x:gz') as tar:tar.add(folder,arcname='appmon-agent')
  print(json.dumps({'status':'PASS','archive':str(args.output.resolve()),'sha256':digest(args.output),'image_id':identity['Id'],'architecture':identity['Architecture'],'binary_sha256':digest(folder/'appmon-agent'),'files':sorted(f.name for f in folder.iterdir())},indent=2))
finally:command('docker','rm','-v',container)
