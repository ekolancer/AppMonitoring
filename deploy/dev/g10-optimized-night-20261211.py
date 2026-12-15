#!/usr/bin/env python3
"""One-shot, pinned G10 launch for the operator-approved overnight window."""
import argparse
import datetime as dt
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess

START = dt.datetime.fromisoformat('2026-12-11T20:00:00+07:00')
DEADLINE = dt.datetime.fromisoformat('2026-12-12T07:00:00+07:00')
PROFILE_SHA = '5fb3c46099a0c84b6a34de08c8b291aacd1a4286ffccbf9a8472ef669a56e32c'
CRON_SHA = '60443c1c658de1527b51be39ac55bcb23bfa6cbf26b52930f8e10b27c8dedc32'


def command(args):
    result = subprocess.run(args, capture_output=True, text=True, timeout=60)
    if result.returncode:
        raise RuntimeError('PREFLIGHT_COMMAND_FAILED')
    return result.stdout.strip()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--check-only', action='store_true')
    args = parser.parse_args()
    os.umask(0o077)
    home = Path.home()
    package = home / 'devserver-validation/appmon-commitopt-20261211'
    profile = package / 'profile.json'
    if hashlib.sha256(profile.read_bytes()).hexdigest() != PROFILE_SHA:
        raise RuntimeError('CANDIDATE_PROFILE_CHANGED')
    # Preserve crontab's trailing newline when comparing the reviewed schedule.
    cron = subprocess.run(['crontab', '-l'], capture_output=True, check=True).stdout
    if hashlib.sha256(cron).hexdigest() != CRON_SHA:
        raise RuntimeError('REVIEWED_CRON_CHANGED')
    now = dt.datetime.now(dt.timezone.utc)
    reference = START if args.check_only else now
    if not args.check_only and now < START:
        raise RuntimeError('BEFORE_APPROVED_WINDOW')
    finish = reference + dt.timedelta(hours=9)
    if finish >= DEADLINE:
        raise RuntimeError('INSUFFICIENT_WINDOW_BEFORE_CRON')
    processes = command(['ps', '-eo', 'comm=']).splitlines()
    if any(p.strip() in ('pg_dump', 'pg_dumpall', 'pg_restore', 'pg_basebackup') for p in processes):
        raise RuntimeError('HOST_BACKGROUND_BACKUP_DETECTED')
    if command(['docker', 'ps', '-q', '--filter', 'label=appmon.validation.run']):
        raise RuntimeError('OTHER_VALIDATION_ACTIVE')
    disk = shutil.disk_usage(home)
    if disk.free - 8 * 1024**3 < disk.total * .20:
        raise RuntimeError('INSUFFICIENT_PEAK_DISK_HEADROOM')
    memory = {line.split(':')[0]: int(line.split()[1]) for line in
              Path('/proc/meminfo').read_text().splitlines() if line.startswith('MemAvailable:')}
    if memory['MemAvailable'] < 3 * 1024**2:
        raise RuntimeError('INSUFFICIENT_AVAILABLE_MEMORY')
    config = json.loads(profile.read_text())
    for name in ('g10-host-sampler.py', 'g10-final-review.py'):
        if not (home / 'devserver-validation' / name).is_file():
            raise RuntimeError('MONITORING_SCRIPT_MISSING')
    for image in config['images'].values():
        observed = json.loads(command(['docker', 'image', 'inspect', image]))[0]
        if observed['Id'] != image or observed['Architecture'] != 'amd64' or observed['Os'] != 'linux':
            raise RuntimeError('IMAGE_IDENTITY_OR_PLATFORM_CHANGED')
    dev = home / 'appmon-dev'
    base = ['docker', 'compose', '--env-file', str(dev / 'private/runtime.env'),
            '-p', 'appmon-dev', '-f', str(dev / 'compose.yaml')]
    sql = "SELECT json_build_object('last',(SELECT last_scheduled_at FROM backup_clock WHERE singleton),'settings',(SELECT jsonb_object_agg(key,value::jsonb) FROM app_config WHERE key LIKE 'auto_backup_%'),'outstanding',(SELECT count(*) FROM jobs WHERE job_type='backup' AND status IN ('pending','running')))"
    backup = json.loads(command(base + ['exec', '-T', 'db', 'psql', '-X', '-qAt',
                                        '-v', 'ON_ERROR_STOP=1', '-U', 'appmon', '-d', 'appmon', '-c', sql]))
    settings = backup['settings']
    if (settings.get('auto_backup_enabled') is not True
            or settings.get('auto_backup_schedule_mode') != 'interval'
            or settings.get('auto_backup_interval_hours') != 24
            or settings.get('auto_backup_on_startup') is not False):
        raise RuntimeError('REVIEWED_BACKUP_SCHEDULE_CHANGED')
    if backup['outstanding']:
        raise RuntimeError('BACKUP_JOB_OUTSTANDING')
    next_backup = dt.datetime.fromisoformat(backup['last']) + dt.timedelta(hours=24)
    if args.check_only:
        while next_backup <= reference:
            next_backup += dt.timedelta(hours=24)
    if next_backup <= finish:
        raise RuntimeError('BACKUP_WINDOW_OVERLAP_OR_OVERDUE')
    report = {'checked_at': now.isoformat(), 'planned_start': reference.isoformat(),
              'budget_end': finish.isoformat(), 'next_backup': next_backup.isoformat(),
              'profile_sha256': PROFILE_SHA, 'crontab_sha256': CRON_SHA,
              'disk_free_bytes': disk.free, 'memory_available_kib': memory['MemAvailable'],
              'check_only': args.check_only, 'g10_approved': False, 'phase11_authorized': False}
    destination = home / 'devserver-validation/optimized-night-20261211-preflight.json'
    destination.write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps(report), flush=True)
    if args.check_only:
        return
    result = json.loads(command(['python3', str(package / 'runner.py'), 'launch',
                                 '--config', str(profile), '--run-root', str(home / 'appmon-validation-runs'),
                                 '--namespace', 'appmon-dev-opt-full', '--mode', 'g10']).splitlines()[-1])
    run = Path(result['run_dir'])
    try:
        for suffix, script in [('io', 'g10-host-sampler.py'), ('review', 'g10-final-review.py')]:
            command(['systemd-run', '--user', '--unit', run.name + '-' + suffix, '--collect',
                     '/usr/bin/python3', str(home / 'devserver-validation' / script), '--run-dir', str(run)])
    except Exception:
        command(['python3', str(package / 'runner.py'), 'stop', '--run-dir', str(run)])
        raise
    report['launch'] = result
    report['monitoring_units'] = [run.name + '-io.service', run.name + '-review.service']
    destination.write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps(result), flush=True)


if __name__ == '__main__':
    main()
