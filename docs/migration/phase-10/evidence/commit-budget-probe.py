#!/usr/bin/env python3
"""Run one staged lock budget test on a separate disposable database."""
from pathlib import Path
import datetime,json,os,secrets,subprocess,time
root=Path(__file__).resolve().parents[4];out=Path(__file__).parent;name='appmon-phase10-commit-probe-'+str(int(time.time()));password=secrets.token_hex(24)
def run(args,**kw):return subprocess.run(args,cwd=root,capture_output=True,text=True,check=True,**kw)
try:
 run(['docker','run','-d','--name',name,'--cpus','.5','--memory','768m','--memory-swap','768m','-p','127.0.0.1::5432','-e','POSTGRES_USER=test','-e','POSTGRES_DB=phase3_commit_probe','-e','POSTGRES_PASSWORD='+password,'timescale/timescaledb@sha256:d592c3111392bf8f6ea82651cc581c5dc650ecb543eef6637c2bf19eeb7e37a2'])
 for _ in range(120):
  if subprocess.run(['docker','exec',name,'pg_isready','-h','127.0.0.1','-U','test'],capture_output=True).returncode==0:break
  time.sleep(.25)
 else:raise RuntimeError('probeDBreadiness timeout')
 binding=json.loads(run(['docker','inspect',name]).stdout)[0]['NetworkSettings']['Ports']['5432/tcp'][0];port=binding['HostPort']
 env={**os.environ,'CARGO_HOME':'/private/tmp/netwatch-cargo','RUSTUP_HOME':'/private/tmp/netwatch-rustup','CARGO_TARGET_DIR':'/private/tmp/netwatch-phase3-stage/target','TEST_DATABASE_URL':f'postgres://test:{password}@127.0.0.1:{port}/phase3_commit_probe'}
 p=subprocess.run(['/private/tmp/netwatch-cargo/bin/cargo','test','--locked','-p','app-mon-backend','--test','phase10_commit_budget','--','--ignored','--nocapture','--test-threads=1'],cwd=root,env=env,capture_output=True,text=True)
 log=(p.stdout+p.stderr).replace(password,'[REDACTED]');(out/'commit-budget-probe.log').write_text(log)
 result={'status':'PASS' if p.returncode==0 else 'FAIL','exit_code':p.returncode,'scope':'OwnisolatedPG; no pilotmutations; actualhistory::commit_job withsequentialrowlockwaits','at':datetime.datetime.now(datetime.timezone.utc).isoformat()};(out/'commit-budget-probe-results.json').write_text(json.dumps(result,indent=2)+'\n');print(json.dumps(result))
finally:subprocess.run(['docker','rm','-f','-v',name],capture_output=True)
