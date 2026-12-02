#!/usr/bin/env python3
"""Regression suite in a new owned PostgreSQL namespace, with actual YARA compiler."""
from pathlib import Path
import json,os,secrets,subprocess,tempfile,time,re
ROOT=Path(__file__).resolve().parents[4];OUT=Path(__file__).parent
name='appmon-phase9-regression-'+str(int(time.time()));password=secrets.token_hex(24)
def run(args,**kw):return subprocess.run(args,cwd=ROOT,capture_output=True,text=True,check=True,**kw)
try:
 run(['docker','run','-d','--name',name,'-p','127.0.0.1:55433:5432','-e','POSTGRES_USER=test','-e','POSTGRES_DB=phase3_g9','-e','POSTGRES_PASSWORD='+password,'timescale/timescaledb:2.17.2-pg16@sha256:4e459e217f00cbb09920c34d245501e63427e6767a495de57ce76823ff280f12'])
 for _ in range(120):
  if subprocess.run(['docker','exec',name,'pg_isready','-h','127.0.0.1','-U','test'],capture_output=True).returncode==0:break
  time.sleep(.25)
 else:raise RuntimeError('isolated DB readiness timeout')
 run(['docker','exec',name,'createdb','-U','test','phase3_g9_import'])
 with tempfile.TemporaryDirectory(prefix='appmon-g9-compiler-') as td:
  wrapper=Path(td)/'yarac'
  wrapper.write_text('''#!/usr/bin/python3
import pathlib,subprocess,sys
source=pathlib.Path(sys.argv[-2]).read_bytes()
p=subprocess.run(['/usr/local/bin/docker','-H','unix:///Users/yodhi/.orbstack/run/docker.sock','run','--rm','-i','--network','none','--user','0:0','--entrypoint','sh','app-mon-rust-backend:phase9','-c','cat > /tmp/fixture.yar; yarac --fail-on-warnings /tmp/fixture.yar /tmp/fixture.yarc'],input=source,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL)
sys.exit(p.returncode)
''');wrapper.chmod(0o700)
  env={**os.environ,'CARGO_HOME':'/private/tmp/netwatch-cargo','RUSTUP_HOME':'/private/tmp/netwatch-rustup','CARGO_TARGET_DIR':'/private/tmp/netwatch-phase3-stage/target','TEST_DATABASE_URL':f'postgres://test:{password}@127.0.0.1:55433/phase3_g9','TEST_IMPORT_DATABASE_URL':f'postgres://test:{password}@127.0.0.1:55433/phase3_g9_import','APPMON_YARAC_PATH':str(wrapper)}
  p=subprocess.run(['/private/tmp/netwatch-cargo/bin/cargo','test','--locked','--workspace','--','--ignored','--test-threads=1'],cwd=ROOT,env=env,capture_output=True,text=True)
  log=(p.stdout+p.stderr).replace(password,'[REDACTED]').replace(str(wrapper),'[OWNED_REAL_YARAC_WRAPPER]');(OUT/'postgres-tests.log').write_text(log)
  counts=[int(x) for x in re.findall(r'test result: ok\. (\d+) passed',log)]
  result={'status':'PASS' if p.returncode==0 else 'FAIL','passed':sum(counts),'exit_code':p.returncode,'compiler':'actual container YARA via stdin, no fixture simulator','production_accessed':False};(OUT/'postgres-results.json').write_text(json.dumps(result,indent=2)+'\n');print(json.dumps(result));assert p.returncode==0
finally:
 subprocess.run(['docker','rm','-f',name],capture_output=True)
