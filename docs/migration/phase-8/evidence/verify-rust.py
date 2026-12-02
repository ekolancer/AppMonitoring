from pathlib import Path
import json,os,re,subprocess,time
ROOT=Path(__file__).resolve().parents[4];OUT=Path(__file__).parent
cargo='/private/tmp/netwatch-cargo/bin/cargo';env={**os.environ,'APPMON_YARAC_PATH':'/private/tmp/appmon-phase8-yarac','CARGO_HOME':'/private/tmp/netwatch-cargo','RUSTUP_HOME':'/private/tmp/netwatch-rustup','CARGO_TARGET_DIR':'/private/tmp/netwatch-phase3-stage/target'}
commands=[]
def run(label,args,extra=None):
 start=time.monotonic();p=subprocess.run(args,cwd=ROOT,env={**env,**(extra or {})},capture_output=True,text=True);text=p.stdout+p.stderr;(OUT/(label+'.log')).write_text(text);commands.append({'check':label,'command':args,'exit':p.returncode,'duration_seconds':round(time.monotonic()-start,2)});(OUT/'rust-commands.json').write_text(json.dumps(commands,indent=2)+'\n');print(label,p.returncode,flush=True)
 if p.returncode:print(text[-10000:]);raise SystemExit(p.returncode)
 return text
stamp=str(int(time.time()));first='phase3_phase8_final_'+stamp;second='phase3_phase8_import_'+stamp
run('fmt',[cargo,'fmt','--all','--','--check']);run('clippy',[cargo,'clippy','--locked','--offline','--workspace','--all-targets','--','-D','warnings']);normal=run('rust-tests',[cargo,'test','--locked','--offline','--workspace'])
for db in (first,second):run('create-'+db,['docker','exec','appmon-phase8-verification','createdb','-U','test',db])
base='postgres://test:isolated-phase8-password@127.0.0.1:55438/'
integration=run('database-tests',[cargo,'test','--locked','--offline','--workspace','--','--ignored','--test-threads=1'],{'TEST_DATABASE_URL':base+first,'TEST_IMPORT_DATABASE_URL':base+second})
run('native-build',[cargo,'build','--locked','--offline'])
count=lambda text:sum(map(int,re.findall(r'test result: ok\. (\d+) passed',text)))
r={'status':'PASS','normal_passed':count(normal),'database_passed':count(integration),'databases':[first,second],'platform':'local macOS ARM64; PostgreSQL16/Timescale2.17.2 disposable','production_accessed':False};(OUT/'rust-results.json').write_text(json.dumps(r,indent=2)+'\n');print(json.dumps(r,indent=2))
