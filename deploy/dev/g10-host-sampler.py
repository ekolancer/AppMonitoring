#!/usr/bin/env python3
"""Read-only Linux IO/CPU samples beside one existing G10 run."""
import argparse
import datetime
import json
import os
from pathlib import Path
import subprocess
import time

p = argparse.ArgumentParser(description=__doc__)
p.add_argument('--run-dir', type=Path, required=True)
a = p.parse_args()
root = a.run_dir.resolve(strict=True)
status = root / 'public/status.json'
if json.loads(status.read_text())['run_id'] != root.name:
    raise SystemExit('Run identity mismatch')
os.umask(0o077)
output = root.with_name(root.name + '-host-io.jsonl')


def container_io():
    result = subprocess.run(
        ['docker', 'ps', '--no-trunc', '--format', '{{.ID}} {{.Names}}'],
        capture_output=True, text=True, timeout=10, check=True)
    rows = {}
    for line in result.stdout.splitlines():
        ident, name = line.split()
        path = Path('/sys/fs/cgroup/system.slice') / ('docker-' + ident + '.scope/io.stat')
        try:
            rows[name] = path.read_text().splitlines()
        except FileNotFoundError:
            pass
    return rows


with output.open('x') as stream:
    for _ in range(2400):
        state = json.loads(status.read_text())
        sample = {
            'run_id': root.name,
            'at': datetime.datetime.now(datetime.timezone.utc).isoformat(),
            'monotonic': time.monotonic(),
            'status': state['status'],
            'phase': state.get('phase'),
            'cpu': Path('/proc/stat').read_text().splitlines()[0],
            'diskstats': Path('/proc/diskstats').read_text().splitlines(),
        }
        try:
            sample['container_io'] = container_io()
        except (OSError, subprocess.SubprocessError, ValueError):
            sample['container_io_unavailable'] = True
        stream.write(json.dumps(sample) + '\n')
        stream.flush()
        if state['status'] not in ('STARTING', 'RUNNING'):
            break
        time.sleep(15)
