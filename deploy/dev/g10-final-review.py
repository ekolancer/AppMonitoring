#!/usr/bin/env python3
"""Wait for one G10 run and verify its immutable public evidence hashes."""
import argparse
import datetime
import hashlib
import json
import os
from pathlib import Path
import time

p = argparse.ArgumentParser(description=__doc__)
p.add_argument('--run-dir', type=Path, required=True)
a = p.parse_args()
root = a.run_dir.resolve(strict=True)
public = root / 'public'
os.umask(0o077)
for _ in range(1440):
    status = json.loads((public / 'status.json').read_text())
    if status['run_id'] != root.name:
        raise SystemExit('Run identity mismatch')
    if status['status'] not in ('STARTING', 'RUNNING'):
        break
    time.sleep(30)
else:
    raise SystemExit('Review wait exceeded twelve hours')
analysis = json.loads((public / 'analysis.json').read_text())
mismatches = []
for name, expected in analysis.get('evidence_files', {}).items():
    target = (root / name).resolve()
    if not target.is_relative_to(public) or not target.is_file():
        mismatches.append(name)
    elif hashlib.sha256(target.read_bytes()).hexdigest() != expected:
        mismatches.append(name)
ops = json.loads((public / 'ops-checklist.json').read_text())
report = {
    'run_id': root.name,
    'reviewed_at': datetime.datetime.now(datetime.timezone.utc).isoformat(),
    'status': status,
    'analysis_status': analysis.get('status'),
    'failures': analysis.get('failures'),
    'criteria': {k: {'pass': v.get('pass'), 'checks': v.get('checks')}
                 for k, v in analysis.get('criteria', {}).items()},
    'evidence_hash_mismatches': mismatches,
    'ops_status': ops.get('status'),
    'g10_approved': False,
    'phase11_authorized': False,
}
destination = root.with_name(root.name + '-final-review.json')
with destination.open('x') as stream:
    json.dump(report, stream, indent=2)
    stream.write('\n')
print(destination)
