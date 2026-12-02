#!/usr/bin/env python3
"""Fifty independent agent processes/credentials/state roots on owned test fixtures."""
import hashlib,json,os,pathlib,resource,signal,subprocess,time
ROOT=pathlib.Path('/fixture');STOP=False
signal.signal(signal.SIGTERM,lambda *_:globals().__setitem__('STOP',True))
signal.signal(signal.SIGINT,lambda *_:globals().__setitem__('STOP',True))
processes={};peak={};started=time.monotonic();last_change=started;round_number=0
for i in range(50):
 path=ROOT/f'node-{i:02}'
 log=(path/'process.log').open('ab',buffering=0)
 processes[i]=subprocess.Popen(['/usr/local/bin/appmon-agent','run','--config',str(path/'config.json')],stdout=log,stderr=log)
 peak[i]=0;time.sleep(.1)
try:
 while not STOP:
  if time.monotonic()-started>7*3600:raise RuntimeError("owned agent profile deadline exceeded")
  rows=[]
  for i,p in processes.items():
   path=ROOT/f'node-{i:02}';health={}
   try:health=json.loads((path/'state/health.json').read_text())
   except (OSError,ValueError):pass
   try:
    text=pathlib.Path(f'/proc/{p.pid}/status').read_text();rss=int(next(l for l in text.splitlines() if l.startswith('VmRSS:')).split()[1])*1024;hwm=int(next(l for l in text.splitlines() if l.startswith('VmHWM:')).split()[1])*1024;peak[i]=max(peak[i],hwm)
   except (OSError,ValueError,StopIteration):rss=0
   rows.append({'node':i,'pid':p.pid,'alive':p.poll() is None,'exit_code':p.poll(),'rss_bytes':rss,'peak_rss_bytes':peak[i],'pending':health.get('spool',{}).get('pending'),'spool_bytes':health.get('spool',{}).get('bytes'),'degraded':health.get('health',{}).get('degraded',[]),'initial_complete':health.get('health',{}).get('initial_complete',False),'scan_count':health.get('health',{}).get('scan_count',0)})
  report={'elapsed_seconds':round(time.monotonic()-started,3),'nodes':rows,'churn_rounds':round_number,'files_per_node':10,'changes_per_minute_per_node':10,'stopped':False}
  (ROOT/'summary.tmp').write_text(json.dumps(report));(ROOT/'summary.tmp').replace(ROOT/'summary.json')
  with (ROOT/'samples.jsonl').open('a') as f:f.write(json.dumps(report)+'\n')
  if any(not r['alive'] for r in rows):raise RuntimeError('an agent process exited; retain fixture for diagnosis')
  if time.monotonic()-last_change>=6 and not (ROOT/'stop-churn').exists():
   round_number+=1;last_change+=6
   for i in range(50):(ROOT/f'node-{i:02}'/'watch'/f'file-{round_number%10}.php').write_text(f'<?php echo "fixture version {round_number}";\n')
  time.sleep(1)
finally:
 for p in processes.values():
  if p.poll() is None:p.terminate()
 for p in processes.values():
  try:p.wait(timeout=30)
  except subprocess.TimeoutExpired:p.kill();p.wait()
 (ROOT/'supervisor-stopped').write_text('all child processes reaped\n')
