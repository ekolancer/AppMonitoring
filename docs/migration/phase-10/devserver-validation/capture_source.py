#!/usr/bin/env python3
"""Capture runtime/build source hashes and match the completed native regression proof."""
import argparse,datetime,hashlib,json,subprocess
from pathlib import Path

def capture(repository,native_proof,output):
 root=repository.resolve();native=json.loads(native_proof.read_text());native_sources=native.get('source_sha256',{})
 runtime_names=subprocess.check_output(['rg','--files','backend','agent'],cwd=root,text=True).splitlines()+['Cargo.toml','Cargo.lock','rust-toolchain.toml']
 files=[root/name for name in runtime_names if '/dist/' not in name]
 files.extend(root/name for name in ['Dockerfile','.dockerignore','docs/migration/phase-10/evidence/Dockerfile.pilot','docs/migration/phase-10/evidence/Dockerfile.agent-handoff','docs/migration/phase-10/evidence/Dockerfile.backend-commitfix'] if (root/name).exists())
 hashes={str(p.relative_to(root)):hashlib.sha256(p.read_bytes()).hexdigest() for p in sorted(set(files))}
 mismatches=[name for name,sha in native_sources.items() if name in hashes and hashes[name]!=sha]
 compared=[name for name in native_sources if name in hashes]
 missing_native=[name for name in runtime_names if name in hashes and name not in native_sources]
 removed_native=[name for name in native_sources if name not in hashes]
 proof={'schema_version':1,'captured_at':datetime.datetime.now(datetime.timezone.utc).isoformat(),'status':'PASS_NATIVE_SOURCE_MATCH' if native.get('status')=='PASS_FINAL_SOURCE_REGRESSION' and compared and not mismatches and not missing_native and not removed_native else 'PENDING_NATIVE_SOURCE_MATCH','source_sha256':hashes,'native_regression_artifact_sha256':hashlib.sha256(native_proof.read_bytes()).hexdigest(),'native_regression_status':native.get('status'),'native_compared_files':len(compared),'native_source_mismatches':mismatches,'runtime_files_absent_from_native_proof':missing_native,'native_files_absent_from_current_source':removed_native,'build_inputs':{name:hashes[name] for name in ['Dockerfile','docs/migration/phase-10/evidence/Dockerfile.pilot','docs/migration/phase-10/evidence/Dockerfile.agent-handoff','docs/migration/phase-10/evidence/Dockerfile.backend-commitfix','agent/Dockerfile.verify','agent/Dockerfile','Cargo.lock','rust-toolchain.toml'] if name in hashes},'production_deployed':False}
 assert not output.exists(),'source capture output already exists';output.parent.mkdir(parents=True,exist_ok=True);output.write_text(json.dumps(proof,indent=2)+'\n');print(json.dumps({'file':str(output),'status':proof['status'],'sha256':hashlib.sha256(output.read_bytes()).hexdigest(),'source_files':len(hashes)}));return proof
if __name__=='__main__':
 p=argparse.ArgumentParser(description=__doc__);p.add_argument('--repository',type=Path,required=True);p.add_argument('--native-proof',type=Path,required=True);p.add_argument('--output',type=Path,required=True);a=p.parse_args();capture(a.repository,a.native_proof,a.output)
