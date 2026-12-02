#!/usr/bin/env python3
"""Sample process-owned physical TCP sockets around an existing mixed auxiliary batch."""
from pathlib import Path
import argparse,datetime,json,re,socket,subprocess,time
p=argparse.ArgumentParser();p.add_argument('--state',required=True,type=Path);p.add_argument('--seconds',type=int,default=60);args=p.parse_args();state=json.loads(args.state.read_text());out=Path(__file__).resolve().parent;events=out/'pilot-events.jsonl'
def stamp():return datetime.datetime.now(datetime.timezone.utc).isoformat()
def event(name,**fields):
 with events.open('a') as f:f.write(json.dumps({'at':stamp(),'phase':'mixed','event':name,**fields})+'\n')
def count_aux():return sum(json.loads(s).get('event')=='auxiliary_jobs' for s in events.read_text().splitlines() if s.strip())
initial=count_aux();deadline=time.monotonic()+360
while count_aux()==initial and time.monotonic()<deadline:time.sleep(.25)
started=stamp();event('physical_socket_witness_start',seconds=args.seconds,scope='Existingauxiliarybatch; noextraadmission')
script="for f in /proc/1/fd/*; do value=$(readlink \"$f\"); case \"$value\" in socket:*) printf '%s\\n' \"$value\";; esac; done; cat /proc/1/net/tcp"
rows=[];until=time.monotonic()+args.seconds
while time.monotonic()<until:
 process=subprocess.run(['docker','exec',state['backend'],'sh','-c',script],capture_output=True,text=True)
 if process.returncode:rows.append({'at':stamp(),'unavailable':True});time.sleep(1);continue
 fds=set(re.findall(r'socket:\[(\d+)\]',process.stdout));connections=[]
 for line in process.stdout.splitlines():
  columns=line.split()
  if len(columns)<10 or not columns[0].endswith(':') or columns[9] not in fds:continue
  address,port=columns[2].split(':');ip=socket.inet_ntoa(bytes.fromhex(address)[::-1]);port=int(port,16)
  if ip==state['fixture_ip'] and port in (80,443):connections.append({'remote_port':port,'kernel_state_hex':columns[3],'inode':columns[9]})
 rows.append({'at':stamp(),'open_target_tcp_fds':len(connections),'connections':connections});time.sleep(1)
result={'status':'PASS_SAMPLED_PHYSICAL_BOUND' if all(r.get('open_target_tcp_fds',0)<=16 for r in rows) else 'FAIL_PHYSICAL_BOUND','run':state['run'],'started_at':started,'finished_at':stamp(),'samples':len(rows),'peak_open_target_tcp_fds':max((r.get('open_target_tcp_fds',0) for r in rows),default=0),'cap':16,'method':'Intersect /proc/1/fd socketinodes with /proc/1/net/tcp remote fixtureIP ports80/443. Includes process-owned handshake/established/closing sockets, excludes TIME_WAIT after fdclose. Existingjobs only.','scope':'60second sampled witness; not continuous proof or per-class wait histogram. Combine with G4/G5 hardcap/cancellation integrationtests and limiter source.','rows':rows}
(out/'pilot-physical-socket-witness.json').write_text(json.dumps(result,indent=2)+'\n');event('physical_socket_witness_end',status=result['status'],peak=result['peak_open_target_tcp_fds'],samples=len(rows));print(json.dumps({k:v for k,v in result.items() if k!='rows'},indent=2))
