#!/usr/bin/env python3
"""Measure actual offline scans on owned fixtures; no live Hub or sample execution."""
import argparse
import hashlib
import json
import os
import pathlib
import platform
import subprocess
import tempfile
import time

parser = argparse.ArgumentParser()
parser.add_argument('--binary', required=True, type=pathlib.Path)
parser.add_argument('--output', type=pathlib.Path)
args = parser.parse_args()
binary = args.binary.resolve()

def file_sha256(path):
    digest = hashlib.sha256()
    with path.open('rb') as source:
        for chunk in iter(lambda: source.read(1024 * 1024), b''):
            digest.update(chunk)
    return digest.hexdigest()

def run_scan(config, label):
    with tempfile.TemporaryFile() as stdout, tempfile.TemporaryFile() as stderr:
        started = time.monotonic()
        process = subprocess.Popen([str(binary), 'scan-once', '--config', str(config)], stdout=stdout, stderr=stderr)
        while True:
            pid, status, usage = os.wait4(process.pid, os.WNOHANG)
            if pid:
                process.returncode = os.waitstatus_to_exitcode(status)
                break
            if time.monotonic() - started > 90:
                process.kill()
                process.wait()
                raise RuntimeError('scan deadline exceeded')
            time.sleep(0.05)
        wall = time.monotonic() - started
        stdout.seek(0)
        stderr.seek(0)
        out = stdout.read(65536).decode(errors='replace')
        error = stderr.read(65536).decode(errors='replace')
        peak = usage.ru_maxrss if platform.system() == 'Darwin' else usage.ru_maxrss * 1024
        result = {'label': label, 'exit_code': process.returncode, 'wall_seconds': round(wall, 3), 'user_cpu_seconds': round(usage.ru_utime, 3), 'system_cpu_seconds': round(usage.ru_stime, 3), 'cpu_cores_mean': round((usage.ru_utime + usage.ru_stime) / wall, 4), 'peak_rss_bytes': peak, 'stdout': out.strip(), 'stderr': error.strip()}
        if process.returncode:
            raise RuntimeError(json.dumps(result))
        return result

with tempfile.TemporaryDirectory(prefix='appmon-resource-') as directory:
    base = pathlib.Path(directory).resolve()
    watch = base / 'watch'
    watch.mkdir()
    credential = base / 'api-key'
    credential.write_text('fixture-' + 'b' * 64)
    credential.chmod(0o600)
    prefix, suffix = b'<?php echo "hello"; /*', b' */\n'
    body = prefix + b'a' * (2048 - len(prefix) - len(suffix)) + suffix
    assert len(body) == 2048
    for number in range(1000):
        (watch / f'fixture-{number:04}.php').write_bytes(body)
    config = json.loads((pathlib.Path(__file__).resolve().parents[4] / 'agent/deploy/config.example.json').read_text())
    config.update(hub_url='http://127.0.0.1:9', allow_insecure_loopback=True, credential_file=str(credential), state_dir=str(base / 'state'), watch_roots=[str(watch)], exclusions=[])
    config_path = base / 'config.json'
    config_path.write_text(json.dumps(config))
    runs = [run_scan(config_path, 'initial_1000_files')]
    initial_pending = len(list((base / 'state' / 'spool').glob('*.json')))
    assert initial_pending == 1000, initial_pending
    changed = body.replace(b'hello', b'world')
    for number in range(200):
        (watch / f'fixture-{number:04}.php').write_bytes(changed)
    runs.append(run_scan(config_path, 'reconcile_after_200_changes'))
    final_pending = len(list((base / 'state' / 'spool').glob('*.json')))
    assert final_pending == 1200, final_pending
    report = {'status': 'PASS' if max(r['peak_rss_bytes'] for r in runs) <= 256 * 1024 * 1024 else 'FAIL_MEMORY_BUDGET', 'platform': platform.platform(), 'architecture': platform.machine(), 'binary_sha256': file_sha256(binary), 'fixture': {'files': 1000, 'bytes_per_file': 2048, 'initial_content_sha256': hashlib.sha256(body).hexdigest(), 'changed_files': 200, 'changed_content_sha256': hashlib.sha256(changed).hexdigest()}, 'spool_items': {'after_initial': initial_pending, 'after_200_changes': final_pending}, 'measurement': 'wait4 child rusage; Linux ru_maxrss KiB converted to bytes, Darwin bytes; CPU divided by measured wall is mean cores, not host percent; offline scan-once process, no systemd CPUQuota enforcement', 'budget_peak_rss_bytes': 256 * 1024 * 1024, 'runs': runs, 'limitations': ['Synthetic local workload only; production file count/churn unknown', 'No host reboot or active systemd cgroup verified by this runner', 'Not a six-hour stability or target-server benchmark']}
    encoded = json.dumps(report, indent=2) + '\n'
    if args.output:
        args.output.write_text(encoded)
    print(encoded, end='')
    if report['status'] != 'PASS':
        raise SystemExit(1)
