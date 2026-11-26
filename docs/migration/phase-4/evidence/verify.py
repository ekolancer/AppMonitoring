"""Run fresh checks against disposable, newly created databases only."""
from pathlib import Path
import os,subprocess,json,time,re
root=Path(__file__).resolve().parents[4]; evidence=Path(__file__).parent
cargo='/private/tmp/netwatch-cargo/bin/cargo'
env={**os.environ,'CARGO_HOME':'/private/tmp/netwatch-cargo','RUSTUP_HOME':'/private/tmp/netwatch-rustup','CARGO_TARGET_DIR':'/private/tmp/netwatch-phase3-stage/target'}
commands=[]
def run(name,args):
 start=time.monotonic();p=subprocess.run(args,cwd=root,env=env,capture_output=True,text=True)
 output=p.stdout+p.stderr
 if output or not name.startswith('create-'):(evidence/(name+'.log')).write_text(output)
 commands.append({'check':name,'command':args,'exit':p.returncode,'duration_seconds':round(time.monotonic()-start,2)})
 (evidence/'commands.json').write_text(json.dumps(commands,indent=2)+'\n')
 print(name,p.returncode,flush=True)
 if p.returncode:print(output[-10000:]);raise SystemExit(p.returncode)
 return output
run('fmt',[cargo,'fmt','--all','--','--check'])
run('clippy',[cargo,'clippy','--locked','--offline','--workspace','--all-targets','--','-D','warnings'])
normal=run('tests',[cargo,'test','--locked','--offline','--workspace'])
suffix=str(int(time.time()));testdb='phase3_phase4_final_'+suffix;importdb='phase3_phase4_import_'+suffix
for name in [testdb,importdb]:run('create-'+name,['docker','exec','appmon-phase4-verification','createdb','-U','test',name])
env['TEST_DATABASE_URL']='postgres://test:isolated-phase4-password@127.0.0.1:55434/'+testdb
env['TEST_IMPORT_DATABASE_URL']='postgres://test:isolated-phase4-password@127.0.0.1:55434/'+importdb
integration=run('database-tests',[cargo,'test','--locked','--offline','--workspace','--','--ignored','--test-threads=1'])
run('native-build',[cargo,'build','--locked','--offline'])
counts=lambda output:sum(map(int,re.findall(r'test result: ok\. (\d+) passed',output)))
result={'status':'PASS','platform':'local macOS ARM64; PostgreSQL16/Timescale2.17.2 Docker ARM64','normal_passed':counts(normal),'database_passed':counts(integration),'fmt':'PASS','clippy':'PASS','native_build':'PASS','fresh_disposable_databases':[testdb,importdb],'ci_hosted':'not run','amd64':'not run','production':'not accessed'}
(evidence/'verification-results.json').write_text(json.dumps(result,indent=2)+'\n');print(json.dumps(result,indent=2))
