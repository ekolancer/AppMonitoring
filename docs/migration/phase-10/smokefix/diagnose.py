#!/usr/bin/env python3
"""Read-only deployment evidence. Does not grant network access or start checks."""
import argparse,json,subprocess,datetime,ipaddress,concurrent.futures
from pathlib import Path
p=argparse.ArgumentParser();p.add_argument('--directory',type=Path,default=Path.home()/'appmon-dev');p.add_argument('--output',type=Path,required=True);a=p.parse_args();root=a.directory.expanduser().resolve()
if not (root/'private/installed.json').is_file():raise SystemExit('Not an installed appmon-dev directory')
base=['docker','compose','--env-file',str(root/'private/runtime.env'),'-p','appmon-dev','-f',str(root/'compose.yaml')]
def sql(q):
 r=subprocess.run(base+['exec','-T','db','psql','-X','-At','-v','ON_ERROR_STOP=1','-U','appmon','-d','appmon','-c',q],capture_output=True,text=True,timeout=20)
 if r.returncode:raise SystemExit('Database diagnostic failed; no credentials printed')
 return json.loads(r.stdout)
report={'phase':10,'collected_at':datetime.datetime.now(datetime.timezone.utc).isoformat(),'read_only':True}
report['database']=sql("SELECT json_build_object('domains',(SELECT count(*) FROM monitored_domains WHERE managed AND retired_at IS NULL),'eligible',(SELECT count(*) FROM monitored_domains WHERE managed AND is_active AND in_use AND retired_at IS NULL),'schedules',(SELECT count(*) FROM monitor_schedules),'latest_history',(SELECT max(checked_at) FROM check_history),'recent_observations',(SELECT count(*) FROM check_history WHERE checked_at>now()-interval '15 minutes'),'jobs',(SELECT json_agg(j) FROM (SELECT status,error_code,count(*) FROM jobs WHERE submitted_at>now()-interval '24 hours' GROUP BY 1,2) j),'active_policy',(SELECT value::jsonb FROM app_config WHERE key='network_policy'))")
hosts=sql("SELECT coalesce(json_agg(domain),'[]') FROM monitored_domains WHERE managed AND is_active AND in_use AND retired_at IS NULL")
def lookup(host):
 try:
  r=subprocess.run(base+['exec','-T','backend','getent','ahosts',host],capture_output=True,text=True,timeout=5)
  addresses=sorted({line.split()[0] for line in r.stdout.splitlines() if line.strip()})
  return {'host':host,'addresses':addresses,'dns_resolved':bool(addresses)}
 except subprocess.TimeoutExpired:return {'host':host,'addresses':[],'dns_resolved':False,'timeout':True}
with concurrent.futures.ThreadPoolExecutor(max_workers=4) as executor:report['dns']=list(executor.map(lookup,hosts))
private_ranges=[ipaddress.ip_network(n) for n in ['10.0.0.0/8','172.16.0.0/12','192.168.0.0/16','fc00::/7']]
suggestions=[]
for row in report['dns']:
 cidrs=[]
 for text in row['addresses']:
  ip=ipaddress.ip_address(text)
  if any(ip.version==net.version and ip in net for net in private_ranges):cidrs.append(str(ip)+'/'+str(ip.max_prefixlen))
 if cidrs:suggestions.append({'host':row['host'],'cidrs':cidrs,'ports':[443],'schemes':['https']})
report['review_only_private_allowlist_candidates']=suggestions
report['policy_note']='Review hosts, IPs and HTTPS port 443 before applying via admin UI. This script never applies candidates. HTTP/redirect destinations need separate review.'
if a.output.exists() or a.output.is_symlink():raise SystemExit('Output exists; choose a new filename')
a.output.write_text(json.dumps(report,indent=2)+'\n');a.output.chmod(0o600)
print(json.dumps({'output':str(a.output),'eligible':report['database']['eligible'],'recent_observations':report['database']['recent_observations'],'dns_resolved':sum(r['dns_resolved'] for r in report['dns']),'private_candidates':len(suggestions)}))
