#!/usr/bin/env python3
"""Build a relocatable offline validation handoff; Docker images remain explicit immutable inputs."""
import argparse,hashlib,json,os,shutil,subprocess,tarfile,tempfile
from pathlib import Path
BASE=Path(__file__).resolve().parent
from runner import validate_config,source_manifest,digest,pin_local_daemon

def build(args):
 pin_local_daemon()
 config=validate_config(json.loads(args.config.read_text()),'g10');build_source=json.loads(args.build_source_manifest.read_text());assert build_source.get('status')=='PASS_NATIVE_SOURCE_MATCH','capture_source proof must match completed native regression before full handoff';runtime_sources=build_source.get('source_sha256',build_source.get('files',{}));assert runtime_sources and all(isinstance(v,str) and len(v)==64 for v in runtime_sources.values()),'release build source SHA map required';assert not args.output.is_symlink();output=args.output.expanduser().resolve();assert BASE not in output.parents,'handoff output must be outside package';assert not output.exists(),'output already exists';output.parent.mkdir(parents=True,exist_ok=True)
 with tempfile.TemporaryDirectory(prefix='appmon-handoff-',dir=output.parent) as temp:
  folder=Path(temp)/'appmon-devserver-validation';folder.mkdir(mode=0o700)
  for name in source_manifest()['files']:
   source=BASE/name;target=folder/name;target.parent.mkdir(parents=True,exist_ok=True);shutil.copy2(source,target)
  for role,image in config['images'].items():
   info=json.loads(subprocess.check_output(['docker','image','inspect',image]))[0];assert info['Id']==image and info['Os']=='linux' and info['Architecture']=='amd64',role+' image identity/platform mismatch'
  # The handoff config has no token, password, endpoint, or existing database fields.
  clean={'images':config['images'],'durations':config['durations'],'build_source_sha256':runtime_sources,'build_source_manifest_sha256':digest(args.build_source_manifest.read_bytes())};(folder/'profile.json').write_text(json.dumps(clean,indent=2)+'\n')
  imagefile=folder/'images.tar'
  subprocess.run(['docker','save','--output',str(imagefile),*sorted(set(config['images'].values()))],check=True)
  files={}
  for path in sorted(folder.rglob('*')):
   if path.is_file():
    h=hashlib.sha256()
    with path.open('rb') as f:
     while chunk:=f.read(1048576):h.update(chunk)
    files[str(path.relative_to(folder))]={'sha256':h.hexdigest(),'size':path.stat().st_size}
  (folder/'handoff-manifest.json').write_text(json.dumps({'schema_version':1,'purpose':'offline devserver validation; no production activation','images':clean['images'],'files':files},indent=2)+'\n')
  fd=os.open(output,os.O_WRONLY|os.O_CREAT|os.O_EXCL|getattr(os,'O_NOFOLLOW',0),0o600)
  with os.fdopen(fd,'wb') as archive_file,tarfile.open(fileobj=archive_file,mode='w:gz',format=tarfile.PAX_FORMAT) as tar:tar.add(folder,arcname=folder.name,recursive=True,filter=lambda info: _sanitize(info))
  h=hashlib.sha256()
  with output.open('rb') as f:
   while chunk:=f.read(1048576):h.update(chunk)
  print(json.dumps({'handoff':str(output),'sha256':h.hexdigest(),'images':clean['images'],'handoff_manifest_sha256':digest((folder/'handoff-manifest.json').read_bytes())}))
def _sanitize(info):
 assert not info.issym() and not info.islnk();info.uid=info.gid=0;info.uname=info.gname='';info.mode=0o700 if info.isdir() else 0o600;return info

def load(args):
 # Run after extraction; verify all bytes BEFORE docker load.
 folder=args.directory.resolve();assert digest((folder/'handoff-manifest.json').read_bytes())==args.expected_manifest_sha256,'handoff manifest does not match trusted pin';m=json.loads((folder/'handoff-manifest.json').read_text());assert 'images.tar' in m['files'] and 'profile.json' in m['files']
 for name,spec in m['files'].items():
  p=Path(name);assert not p.is_absolute() and '..' not in p.parts
  path=folder/p;assert path.is_file() and not path.is_symlink() and path.resolve().is_relative_to(folder)
  h=hashlib.sha256()
  with path.open('rb') as f:
   while chunk:=f.read(1048576):h.update(chunk)
  assert h.hexdigest()==spec['sha256'] and path.stat().st_size==spec['size'],'handoff file integrity mismatch'
 pin_local_daemon()
 subprocess.run(['docker','load','--input',str(folder/'images.tar')],check=True)
 for role,image in m['images'].items():
  v=json.loads(subprocess.check_output(['docker','image','inspect',image]))[0];assert v['Id']==image and v['Architecture']=='amd64'
 print('Offline handoff verified and immutable images loaded')
if __name__=='__main__':
 p=argparse.ArgumentParser(description=__doc__);s=p.add_subparsers(dest='cmd',required=True)
 a=s.add_parser('build');a.add_argument('--config',type=Path,required=True);a.add_argument('--output',type=Path,required=True);a.add_argument('--build-source-manifest',type=Path,required=True);a.set_defaults(fn=build)
 a=s.add_parser('load');a.add_argument('--directory',type=Path,required=True);a.add_argument('--expected-manifest-sha256',required=True);a.set_defaults(fn=load)
 args=p.parse_args();args.fn(args)
