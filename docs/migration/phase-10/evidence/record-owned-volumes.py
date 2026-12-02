#!/usr/bin/env python3
"""Record mount identities of task-owned containers; never prune or read database content."""
import argparse,json,os,pathlib,re,subprocess,time
parser=argparse.ArgumentParser();parser.add_argument('--pid',type=int,required=True);args=parser.parse_args();assert args.pid>1
out=pathlib.Path(__file__).parent/'owned-volume-ledger.json';pid=args.pid
pattern=re.compile(r'^appmon-phase10-(?:pilot|agent50|agent50-preflight|smoke|import|regression)-\d+(?:-|_|$)')
known={}
if out.exists():known=json.loads(out.read_text()).get('containers',{})
while True:
 p=subprocess.run(['docker','ps','-a','--format','{{.ID}} {{.Names}}'],capture_output=True,text=True)
 candidates=[line.split()[0] for line in p.stdout.splitlines() if len(line.split())==2 and pattern.match(line.split()[1])]
 if candidates:
  p=subprocess.run(['docker','inspect',*candidates],capture_output=True,text=True)
  if p.returncode==0:
   for c in json.loads(p.stdout):known[c['Id']]={'name':c['Name'].lstrip('/'),'volumes':[{'name':m['Name'],'destination':m['Destination']} for m in c.get('Mounts',[]) if m['Type']=='volume']}
 value={'controller_pid':pid,'scope':'Exact mount identities of task-owned names observed while active; no global prune authorization','containers':known}
 tmp=out.with_suffix('.tmp');tmp.write_text(json.dumps(value,indent=2)+'\n');tmp.replace(out)
 try:os.kill(pid,0)
 except ProcessLookupError:break
 time.sleep(10)
