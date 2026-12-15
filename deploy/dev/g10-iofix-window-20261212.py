#!/usr/bin/env python3
"""Pinned G10 launch after the reviewed daytime backup window."""
import argparse
import datetime as dt
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess

START = dt.datetime.fromisoformat('2026-12-12T14:30:00+07:00')
DEADLINE = dt.datetime.fromisoformat('2026-12-13T00:00:00+07:00')

CRON_SHA = '60443c1c658de1527b51be39ac55bcb23bfa6cbf26b52930f8e10b27c8dedc32'


def command(args):
    result = subprocess.run(args, capture_output=True, text=True, timeout=60)
    if result.returncode:
        raise RuntimeError('PREFLIGHT_COMMAND_FAILED')
    return result.stdout.strip()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--check-only', action='store_true')
    parser.add_argument('--profile-sha256', required=True)
    args = parser.parse_args()
    profile_sha = args.profile_sha256
    os.umask(0o077)
    home = Path.home()
    package = home / 'devserver-validation/appmon-iofix-20261212'
    profile = package / 'profile.json'
    if hashlib.sha256(profile.read_bytes()).hexdigest() != profile_sha:
        raise RuntimeError('CANDIDATE_PROFILE_CHANGED')
    smoke_launch = json.loads((home / 'devserver-validation/iofix-smoke-launch.json').read_text())
    smoke = Path(smoke_launch['run_dir']) / 'public'
    smoke_status = json.loads((smoke / 'status.json').read_text())
    smoke_analysis = json.loads((smoke / 'analysis.json').read_text())
    normal = json.loads((smoke / 'pilot-normal-results.json').read_text())
    metrics = json.loads((smoke / 'pilot-metrics-evaluation.json').read_text())
    # Five-second smoke normal may contain no scheduler slot. It cannot prove its SLO.
    missing_samples = (normal.get('scheduled_jobs') == 0
                       and metrics['normal']['commit_success']['count'] == 0)
    missing_checks = {
        'normal': {'terminal_allowed', 'start_lag_p95_seconds', 'start_lag_max_seconds',
                   'freshness_p95_seconds', 'freshness_max_seconds'},
        'resources': {'normal_commit_p95_upper_le250ms'},
    } if missing_samples else {}
    unexpected = [failure for failure in smoke_analysis.get('failures', [])
                  if not failure.get('failed_checks') or
                  not set(failure['failed_checks']) <= missing_checks.get(failure['criterion'], set())]
    if (smoke_status.get('status') != 'SMOKE_NOT_G10'
            or smoke_status.get('images') != json.loads(profile.read_text())['images']
            or unexpected):
        raise RuntimeError('CANDIDATE_SMOKE_NOT_ACCEPTED')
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
    # The previous run was interrupted by NetWatch's separate 02:00 scheduler.
    prod = command(['docker', 'exec', 'netwatch-db-prod', 'psql', '-X', '-qAt',
                    '-v', 'ON_ERROR_STOP=1', '-U', 'netwatch', '-d', 'netwatch',
                    '-c', "SELECT value FROM app_config WHERE key='auto_backup_enabled'"])
    if prod != 'false':
        raise RuntimeError('NETWATCH_BACKUP_NOT_DISABLED')
    dev = home / 'appmon-dev'
    base = ['docker', 'compose', '--env-file', str(dev / 'private/runtime.env'),
            '-p', 'appmon-dev', '-f', str(dev / 'compose.yaml')]
    sql = "SELECT json_build_object('last',(SELECT last_scheduled_at FROM backup_clock WHERE singleton),'settings',(SELECT jsonb_object_agg(key,value::jsonb) FROM app_config WHERE key LIKE 'auto_backup_%'),'outstanding',(SELECT count(*) FROM jobs WHERE job_type='backup' AND status IN ('pending','running')))"
    backup = json.loads(command(base + ['exec', '-T', 'db', 'psql', '-X', '-qAt',
                                        '-v', 'ON_ERROR_STOP=1', '-U', 'appmon', '-d', 'appmon', '-c', sql]))
    settings = backup['settings']
    enabled = settings.get('auto_backup_enabled')
    if type(enabled) is not bool or settings.get('auto_backup_on_startup') is not False:
        raise RuntimeError('REVIEWED_BACKUP_SCHEDULE_CHANGED')
    if enabled and (settings.get('auto_backup_schedule_mode') != 'interval'
                    or settings.get('auto_backup_interval_hours') != 24):
        raise RuntimeError('REVIEWED_BACKUP_SCHEDULE_CHANGED')
    if backup['outstanding']:
        raise RuntimeError('BACKUP_JOB_OUTSTANDING')
    next_backup = (dt.datetime.fromisoformat(backup['last']) + dt.timedelta(hours=24)
                   if enabled else None)
    if args.check_only and next_backup is not None:
        while next_backup <= reference:
            next_backup += dt.timedelta(hours=24)
    if next_backup is not None and next_backup <= finish:
        raise RuntimeError('BACKUP_WINDOW_OVERLAP_OR_OVERDUE')
    report = {'checked_at': now.isoformat(), 'planned_start': reference.isoformat(),
              'budget_end': finish.isoformat(),
              'next_backup': next_backup.isoformat() if next_backup is not None else None,
              'appmon_auto_backup_enabled': enabled,
              'profile_sha256': profile_sha, 'crontab_sha256': CRON_SHA, 'netwatch_auto_backup_enabled': False,
              'candidate_smoke_run_id': smoke_launch['run_id'],
              'smoke_normal_slo_proven': not missing_samples,
              'disk_free_bytes': disk.free, 'memory_available_kib': memory['MemAvailable'],
              'check_only': args.check_only, 'g10_approved': False, 'phase11_authorized': False}
    destination = home / 'devserver-validation/iofix-20261212-preflight.json'
    destination.write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps(report), flush=True)
    if args.check_only:
        return
    result = json.loads(command(['python3', str(package / 'runner.py'), 'launch',
                                 '--config', str(profile), '--run-root', str(home / 'appmon-validation-runs'),
                                 '--namespace', 'appmon-dev-iofix-full', '--mode', 'g10']).splitlines()[-1])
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
