#!/usr/bin/env python3
"""Summarize numeric commit-stage timings from a completed isolated pilot."""
import argparse
import json
import math
from pathlib import Path
import re
import statistics

p = argparse.ArgumentParser(description=__doc__)
p.add_argument('--run-dir', type=Path, required=True)
a = p.parse_args()
root = a.run_dir.resolve(strict=True)
status = json.loads((root / 'public/status.json').read_text())
if status['run_id'] != root.name or status['status'] in ('RUNNING', 'STARTING'):
    raise SystemExit('Expected a terminal run with matching identity')
keys = ['pool_ms', 'begin_ms', 'revision_domain_lock_ms', 'job_fence_ms',
        'sql_ms', 'commit_ms', 'total_ms']
pattern = '(' + '|'.join(keys) + r')=([0-9.eE+-]+)'
rows = []
for line in (root / 'private/backend-startup.log').read_text().splitlines():
    if 'commit stage timings' in line:
        row = {k: float(v) for k, v in re.findall(pattern, line)}
        if all(k in row and math.isfinite(row[k]) and row[k] >= 0 for k in keys):
            rows.append(row)
if not rows:
    raise SystemExit('No stage timings captured')
report = {
    'run_id': root.name,
    'status': status['status'],
    'samples': len(rows),
    'scope': 'successful commits across setup, warmup and timed fixture phases; not G10 approval',
    'percentile_method': 'nearest rank; individual stage p95 values are not additive',
    'images': status['images'],
    'stages': {k: {'mean': statistics.mean(row[k] for row in rows),
                   'p95': sorted(row[k] for row in rows)[math.ceil(len(rows) * .95) - 1]}
               for k in keys},
}
print(json.dumps(report, indent=2))
