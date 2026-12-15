#!/usr/bin/env python3
"""Read-only phase 10 evidence; never creates jobs, changes policy, or grants access."""
import argparse
import datetime
import json
import os
from pathlib import Path
import re
import subprocess


def main():
    os.umask(0o077)
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--directory', type=Path, default=Path.home() / 'appmon-dev')
    p.add_argument('--domain', default='bnpb.go.id')
    p.add_argument('--output', type=Path, required=True)
    p.add_argument('--baseline', type=Path)
    args = p.parse_args()
    if not re.fullmatch(r'[a-z0-9]+(?:[.-][a-z0-9]+)*', args.domain) or len(args.domain) > 253:
        raise SystemExit('Use a canonical hostname')
    if args.output.exists() or args.output.is_symlink():
        raise SystemExit('Output exists; use a new filename')
    root = args.directory.expanduser().resolve()
    base = ['docker', 'compose', '--env-file', str(root / 'private/runtime.env'),
            '-p', 'appmon-dev', '-f', str(root / 'compose.yaml')]
    def query(sql):
        result = subprocess.run(base + ['exec', '-T', 'db', 'psql', '-X', '-qAt', '-v',
                                       'ON_ERROR_STOP=1', '-U', 'appmon', '-d', 'appmon', '-c', sql],
                                check=True, capture_output=True, text=True, timeout=30)
        return json.loads(result.stdout.strip())
    # Host is restricted to ASCII DNS characters above, excluding SQL metacharacters.
    host = args.domain
    report = {'phase': 10, 'read_only': True, 'domain': host,
              'collected_at': datetime.datetime.now(datetime.timezone.utc).isoformat()}
    report['database'] = query("SELECT json_build_object('revision',(SELECT revision FROM config_state WHERE singleton), 'policy',(SELECT value::jsonb FROM app_config WHERE key='network_policy'), 'history_rows',(SELECT count(*) FROM check_history), 'latest_history',(SELECT max(checked_at) FROM check_history), 'errors_15min',(SELECT json_agg(e) FROM (SELECT http_error,count(*) FROM check_history WHERE checked_at>now()-interval '15 minutes' GROUP BY 1) e), 'outbox',(SELECT json_agg(o) FROM (SELECT status,count(*) FROM alert_outbox GROUP BY 1) o))")
    report['samples'] = query(f"SELECT coalesce(json_agg(s),'[]') FROM (SELECT h.id,h.checked_at,h.job_id,h.http_online,h.http_status_code,h.http_latency_ms,h.http_error,h.ssl_verified,h.ssl_error,j.source_kind,j.status,j.scheduled_for FROM check_history h LEFT JOIN jobs j ON j.job_id=h.job_id WHERE h.domain='{host}' ORDER BY h.checked_at DESC,h.id DESC LIMIT 30) s")
    report['jobs'] = query(f"SELECT coalesce(json_agg(j),'[]') FROM (SELECT job_id,status,error_code,source_kind,submitted_at,finished_at,scheduled_for FROM jobs WHERE domain='{host}' AND submitted_at>now()-interval '15 minutes' ORDER BY submitted_at DESC LIMIT 30) j")
    if args.baseline:
        before = json.loads(args.baseline.read_text())
        if before['domain'] != host:
            raise SystemExit('Baseline domain differs')
        cutoff = before['collected_at']
        new = [s for s in report['samples'] if datetime.datetime.fromisoformat(s['checked_at']) > datetime.datetime.fromisoformat(cutoff)]
        scheduled = {s['scheduled_for'] for s in new if s['source_kind'] == 'scheduled' and s['status'] == 'completed'}
        successful = [s for s in new if s['http_online'] and s['http_error'] is None]
        report['comparison'] = {'baseline_collected_at': cutoff, 'new_samples': len(new),
                                'distinct_completed_scheduler_slots': len(scheduled),
                                'new_online_samples': len(successful),
                                'two_scheduler_slots_with_online_samples': len({s['scheduled_for'] for s in successful if s['source_kind'] == 'scheduled' and s['status'] == 'completed'}) >= 2,
                                'g10_approved': False}
    with args.output.open('x') as stream:
        json.dump(report, stream, indent=2)
        stream.write('\n')
    print(json.dumps({'output': str(args.output), 'domain': host, 'comparison': report.get('comparison'), 'g10_approved': False}))


if __name__ == '__main__':
    main()
