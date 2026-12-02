#!/usr/bin/env python3
"""Controlled image upgrade for one owned disposable pilot backend, retaining its state and address."""
import argparse,datetime,hashlib,json,re,subprocess,time
from pathlib import Path
p=argparse.ArgumentParser();p.add_argument('--state',required=True,type=Path);p.add_argument('--image',required=True);p.add_argument('--check-only',action='store_true');args=p.parse_args();s=json.loads(args.state.read_text());out=Path(__file__).resolve().parent
if not re.fullmatch(r'appmon-phase10-pilot-\d+',s['run']) or s['backend']!=s['run']+'-backend':raise SystemExit('owned pilot namespace required')
name=s['backend'];secrets=list(s['env'].values())+[s['admin_password']];events=out/'pilot-events.jsonl'
def event(kind,**fields):
 with events.open('a') as f:f.write(json.dumps({'at':datetime.datetime.now(datetime.timezone.utc).isoformat(),'phase':'mixed','event':kind,**fields})+'\n')
def cmd(*a):
 q=subprocess.run(a,capture_output=True,text=True)
 if q.returncode:
  text=q.stderr[-2000:]
  for v in secrets:
   if len(v)>12:text=text.replace(v,'[REDACTED]')
  raise RuntimeError('pilot upgrade command failed '+repr(a[:3])+': '+text)
 return q.stdout.strip()
old=json.loads(cmd('docker','inspect',name))[0];h=old['HostConfig'];c=old['Config'];ip=old['NetworkSettings']['Networks'][s['network']]['IPAddress'];new=json.loads(cmd('docker','image','inspect',args.image))[0]
if new['Architecture']!='amd64':raise SystemExit('AMD64 pilot upgrade image required')
private=args.state.with_suffix('.upgrade-inspect.json');private.write_text(json.dumps(old));private.chmod(0o600)
mounts=[]
for m in old['Mounts']:
 if m['Type']=='bind':mounts+=['-v',m['Source']+':'+m['Destination']+('' if m['RW'] else ':ro')]
 elif m['Type']=='volume':mounts+=['-v',m['Name']+':'+m['Destination']+('' if m['RW'] else ':ro')]
 else:raise SystemExit('unexpected pilot mount type')
args_common=['--platform','linux/amd64','--name',name,'--network',s['network'],'--ip',ip,'--user',c['User'],'--cpus',str(h['NanoCpus']/1e9),'--memory',str(h['Memory']),'--memory-swap',str(h['MemorySwap']),'--pids-limit',str(h['PidsLimit'])]
if h['ReadonlyRootfs']:args_common+=['--read-only']
for dns in h['Dns']:args_common+=['--dns',dns]
for cap in h['CapDrop'] or []:args_common+=['--cap-drop',cap]
for opt in h['SecurityOpt'] or []:args_common+=['--security-opt',opt]
for target,options in (h['Tmpfs'] or {}).items():args_common+=['--tmpfs',target+':'+options]
for target,bindings in (h['PortBindings'] or {}).items():
 for b in bindings:args_common+=['-p',b['HostIp']+':'+b['HostPort']+':'+target.split('/')[0]]
for env in c['Env']:args_common+=['-e',env]
args_common+=mounts
if args.check_only:
 private.unlink();print(json.dumps({'status':'PASS_CHECK_ONLY','owned_name':name,'old_image':old['Image'],'new_image':new['Id'],'preserved_private_ip':ip,'environment_count':len(c['Env']),'mounts':len(old['Mounts']),'resource_caps_preserved':True}));raise SystemExit(0)
old_image=old['Image'];created=False;start=time.monotonic();event('controlled_upgrade_start',old_image=old_image,new_image=new['Id'],private_ip=ip)
def recreate(image):
 cmd('docker','run','-d',*args_common,image);cmd('docker','network','connect','bridge',name)
def ready():
 import urllib.request
 opener=urllib.request.build_opener(urllib.request.ProxyHandler({}))
 for _ in range(180):
  try:
   with opener.open('http://127.0.0.1:8323/health/ready',timeout=3) as r:
    if r.status==200:return
  except OSError:pass
  time.sleep(.25)
 raise RuntimeError('upgraded pilot did not become ready')
try:
 cmd('docker','stop','-t','40',name);cmd('docker','rm',name)
 try:recreate(args.image);created=True;ready()
 except Exception:
  subprocess.run(['docker','rm','-f',name],capture_output=True);recreate(old_image);ready();event('controlled_upgrade_rolled_back',old_image=old_image);raise
 actual=json.loads(cmd('docker','inspect',name))[0]
 assert actual['NetworkSettings']['Networks'][s['network']]['IPAddress']==ip
 assert dict(e.split('=',1) for e in actual['Config']['Env'])==dict(e.split('=',1) for e in c['Env'])
 assert actual['HostConfig']['Memory']==h['Memory'] and actual['HostConfig']['NanoCpus']==h['NanoCpus']
 result={'status':'PASS','run':s['run'],'old_image':old_image,'new_image':actual['Image'],'same_private_ip':True,'same_environment':True,'same_resource_caps':True,'same_ports':actual['HostConfig']['PortBindings']==h['PortBindings'],'duration_seconds':time.monotonic()-start,'scope':'L4 controlled upgrade duringmixed; normalwindow remains bound toprevious immutabletestimage; v1privacyfilter changed, validv2/monitoring unchanged','production_accessed':False}
 (out/'pilot-upgrade-results.json').write_text(json.dumps(result,indent=2)+'\n');event('controlled_upgrade_end',**result);print(json.dumps(result,indent=2));private.unlink()
except BaseException as e:event('controlled_upgrade_failure',exception_type=type(e).__name__);raise
