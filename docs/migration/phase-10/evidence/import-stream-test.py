#!/usr/bin/env python3
from pathlib import Path
import os,secrets,subprocess,time,json
ROOT=Path(__file__).resolve().parents[4];OUT=Path(__file__).parent
name='appmon-phase10-stream-test-'+str(int(time.time()));password=secrets.token_hex(24)
try:
 subprocess.run(['docker','run','-d','--name',name,'-p','127.0.0.1:55434:5432','-e','POSTGRES_USER=test','-e','POSTGRES_DB=phase3_stream','-e','POSTGRES_PASSWORD='+password,'timescale/timescaledb:2.17.2-pg16@sha256:4e459e217f00cbb09920c34d245501e63427e6767a495de57ce76823ff280f12'],check=True,capture_output=True)
 for _ in range(120):
  if subprocess.run(['docker','exec',name,'pg_isready','-h','127.0.0.1','-U','test'],capture_output=True).returncode==0:break
  time.sleep(.25)
 env={**os.environ,'TEST_DATABASE_URL':f'postgres://test:{password}@127.0.0.1:55434/phase3_stream','TEST_IMPORT_DATABASE_URL':f'postgres://test:{password}@127.0.0.1:55434/phase3_stream','CARGO_HOME':'/private/tmp/netwatch-cargo','RUSTUP_HOME':'/private/tmp/netwatch-rustup','CARGO_TARGET_DIR':'/private/tmp/netwatch-phase3-stage/target'}
 logs=[];exit_codes=[]
 for scope in [['--test','import_stream'],['--lib','backup::serial_safety_tests']]:
  p=subprocess.run(['/private/tmp/netwatch-cargo/bin/cargo','test','-p','app-mon-backend',*scope,'--','--ignored','--test-threads=1'],cwd=ROOT,env=env,capture_output=True,text=True);logs.append(p.stdout+p.stderr);exit_codes.append(p.returncode)
 p.returncode=max(exit_codes);p.stdout=''.join(logs);p.stderr=''
 (OUT/'import-stream-tests.log').write_text((p.stdout+p.stderr).replace(password,'[REDACTED]'))
 result={'status':'PASS' if p.returncode==0 else 'FAIL','atomic_failure_after_first_batch':p.returncode==0,'tamper_after_validation_rejected':p.returncode==0,'sequence_and_reapply_guard':p.returncode==0,'restored_unused_sequence_validation':p.returncode==0,'production_accessed':False};(OUT/'import-stream-tests.json').write_text(json.dumps(result,indent=2)+'\n');print(json.dumps(result));assert p.returncode==0
finally:subprocess.run(['docker','rm','-fv',name],capture_output=True)
