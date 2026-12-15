#!/usr/bin/env python3
"""Offline integrity and criteria checks; never executes evidence or starts Docker."""
import argparse
import datetime
import hashlib
import json
import math
import os
import re
import stat
import sys
import tarfile
from pathlib import Path, PurePosixPath

LIMIT = 256 * 1024 * 1024
FILE_LIMIT = 64 * 1024 * 1024
HASH = re.compile(r"[0-9a-f]{64}\Z")
IMAGE = re.compile(r"sha256:[0-9a-f]{64}\Z")
ROLES = {"normal", "mixed", "agent50", "raw_failures", "cleanup", "host_profile", "ops"}

class Invalid(ValueError):
    pass

def require(ok, message):
    if not ok:
        raise Invalid(message)

def digest(data):
    return hashlib.sha256(data).hexdigest()

def safe_name(name):
    p = PurePosixPath(name)
    require(not p.is_absolute() and '\\' not in name and ':' not in name, "unsafe member path")
    require(all(x not in ('', '.', '..') for x in name.split('/')), "unsafe member path")
    require(all(re.fullmatch(r'[A-Za-z0-9_.-]+', x) for x in p.parts), "unsafe member name")
    require(name == 'bundle-manifest.json' or (len(p.parts) == 2 and p.parts[0] == 'public'), "member outside public inventory")
    require(not re.search(r'(^|[._-])(private|secret|secrets|credential|credentials|password|token|key|keys|env)([._-]|$)', p.name, re.I), "secret-looking member name")
    return name

def json_data(data, name):
    def unique(pairs):
        out = {}
        for key, value in pairs:
            require(key not in out, 'duplicate JSON field: ' + name)
            out[key] = value
        return out
    try:
        result = json.loads(data, object_pairs_hook=unique)
    except (ValueError, UnicodeError, RecursionError) as error:
        raise Invalid('invalid JSON: ' + name) from error
    require(isinstance(result, dict), 'JSON object required: ' + name)
    return result

class BoundedTarInfo(tarfile.TarInfo):
    def _proc_pax(self, archive):
        require(self.size <= 64 * 1024, 'oversized PAX metadata')
        return super()._proc_pax(archive)

    def _proc_gnulong(self, archive):
        require(self.size <= 16 * 1024, 'oversized GNU metadata')
        return super()._proc_gnulong(archive)

def load_files(path):
    files = {}
    total = 0
    def add(name, data):
        nonlocal total
        safe_name(name)
        require(name not in files, 'duplicate member')
        require(len(data) <= FILE_LIMIT, 'member exceeds size limit')
        total += len(data)
        require(total <= LIMIT and len(files) < 256, 'bundle exceeds limits')
        files[name] = data
    if path.is_dir():
        require(hasattr(os,'O_NOFOLLOW') and hasattr(os,'O_DIRECTORY'), 'directory review requires POSIX no-follow support; use a tar archive')
        require(not path.is_symlink(), 'symlink input directory')
        def read_regular(directory, name):
            try: fd = os.open(name, os.O_RDONLY | os.O_NOFOLLOW, dir_fd=directory)
            except OSError as error: raise Invalid('unreadable or unsafe regular member') from error
            with os.fdopen(fd, 'rb') as stream:
                state = os.fstat(stream.fileno())
                require(stat.S_ISREG(state.st_mode) and state.st_size <= FILE_LIMIT, 'nonregular or oversized member')
                return stream.read(FILE_LIMIT + 1)
        root_fd = os.open(path, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
        try:
            for name in os.listdir(root_fd):
                if name == 'public':
                    public_fd = os.open(name, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=root_fd)
                    try:
                        for child in os.listdir(public_fd):
                            member = safe_name('public/' + child)
                            add(member, read_regular(public_fd, child))
                    finally: os.close(public_fd)
                else:
                    safe_name(name)
                    add(name, read_regular(root_fd, name))
        finally: os.close(root_fd)
    else:
        require(not path.is_symlink() and path.is_file(), 'regular bundle file required')
        require(path.stat().st_size <= LIMIT, 'archive exceeds limit')
        try:
            with tarfile.open(path, 'r:*', tarinfo=BoundedTarInfo) as archive:
                for position, member in enumerate(archive):
                    require(position < 512, 'too many archive members')
                    if member.isdir():
                        require(member.name.rstrip('/') == 'public', 'unexpected archive directory')
                        continue
                    require(member.isfile() and not member.issym() and not member.islnk() and not member.issparse(), 'nonregular archive member')
                    require(0 <= member.size <= FILE_LIMIT, 'member exceeds size limit')
                    add(member.name, archive.extractfile(member).read(FILE_LIMIT + 1))
        except (tarfile.TarError, OSError) as error:
            raise Invalid('invalid archive') from error
    return files

def verify(path, expected=None):
    expected = expected or {}
    files = load_files(Path(path))
    require('bundle-manifest.json' in files, 'missing bundle manifest')
    manifest_hash = digest(files['bundle-manifest.json'])
    manifest = json_data(files['bundle-manifest.json'], 'bundle manifest')
    require(manifest.get('schema_version') == 1 and isinstance(manifest.get('files'), dict), 'unsupported bundle manifest')
    require(set(manifest['files']) == set(files) - {'bundle-manifest.json'}, 'manifest inventory mismatch')
    for name, record in manifest['files'].items():
        safe_name(name)
        require(isinstance(record, dict) and record.get('size') == len(files[name]) and record.get('sha256') == digest(files[name]), 'file hash or size mismatch: ' + name)
    def get(name):
        require(name in files, 'missing required file: ' + name)
        return json_data(files[name], name)
    run = get('public/run-manifest.json')
    require(run.get('schema_version') == 1 and isinstance(run.get('run_id'), str) and run['run_id'], 'invalid run manifest')
    source_hash = digest(files.get('public/source-manifest.json', b''))
    source = get('public/source-manifest.json')
    require(run.get('source_manifest_sha256') == source_hash, 'source manifest binding mismatch')
    require(isinstance(source.get('files'), dict) and source['files'] and all(HASH.fullmatch(v) for v in source['files'].values() if isinstance(v, str)) and all(isinstance(v,str) for v in source['files'].values()), 'invalid source hash map')
    require(run.get('source_sha256') == source['files'], 'source identity differs across manifests')
    images = run.get('images', {})
    require(isinstance(images, dict) and all(IMAGE.fullmatch(images.get(k, '')) for k in ('backend', 'agent')), 'invalid runtime image identities')
    if 'pilot_backend' in images:
        require(IMAGE.fullmatch(images['pilot_backend']) and run.get('runtime_image') == images['pilot_backend'] and run.get('production_tools_image') == images['backend'], 'pilot/production runtime image binding mismatch')
    image_manifest = get('public/image-manifest.json')
    require(image_manifest.get('images') == images, 'image identity differs across manifests')
    identity = {'run_id': run['run_id'], 'source_manifest_sha256': source_hash, 'images': images}
    failures = []
    pending = []
    def binding(obj, label):
        for key, value in identity.items():
            require(obj.get(key) == value, label + ': cross-run/source/image mismatch')
    def check_status(obj, label):
        require(obj.get('status') in ('PASS', 'FAIL', 'PENDING', 'SMOKE_NOT_G10'), label + ': invalid status')
        if obj['status'] == 'FAIL': failures.append(label + ': failed')
        if obj['status'] in ('PENDING','SMOKE_NOT_G10'): pending.append(label + ': pending')
    status = get('public/status.json')
    binding(status, 'status'); check_status(status, 'status')
    if run.get('mode') != 'g10': pending.append('smoke mode cannot satisfy G10')
    if run.get('platform') != 'linux/amd64': failures.append('unsupported runtime platform')
    pins = {'manifest_sha256': manifest_hash, 'run_id': run['run_id'], 'source_sha256': source_hash, 'backend_image': images['backend'], 'agent_image': images['agent']}
    if 'pilot_backend' in images: pins['pilot_backend_image'] = images['pilot_backend']
    for key, actual in pins.items():
        if not expected.get(key): pending.append('trusted expected ' + key + ' absent')
        else: require(expected[key] == actual, 'trusted expected ' + key + ' mismatch')
    analysis = get('public/analysis.json')
    binding(analysis, 'analysis')
    require(analysis.get('status') in ('PASS_G10_PROFILE', 'FAIL_G10_PROFILE', 'SMOKE_NOT_G10'), 'invalid analysis status')
    require(isinstance(analysis.get('failures'), list), 'analysis failure inventory missing')
    if analysis['status'] == 'FAIL_G10_PROFILE' or (analysis['status'] != 'SMOKE_NOT_G10' and analysis['failures']):
        failures.append('analysis contains failed criteria')
    elif analysis['status'] == 'SMOKE_NOT_G10':
        pending.append('smoke analysis cannot satisfy G10')
    criteria = analysis.get('criteria', {})
    require(isinstance(criteria, dict), 'invalid analysis criteria')
    for role in ('normal', 'mixed', 'agent50', 'cleanup'):
        if not isinstance(criteria.get(role), dict) or criteria[role].get('pass') is not True:
            (pending if analysis['status'] == 'SMOKE_NOT_G10' else failures).append('analysis criterion not passed: ' + role)
    raw_evidence = analysis.get('evidence_files')
    require(isinstance(raw_evidence, dict) and raw_evidence, 'analysis evidence inventory missing')
    for name, expected_hash in raw_evidence.items():
        name = name if name.startswith('public/') else 'public/' + name
        require(name in files and digest(files[name]) == expected_hash, 'analysis evidence hash mismatch')
    index = get('public/proof-index.json')
    require(index.get('schema_version') == 1 and isinstance(index.get('proofs'), dict), 'invalid proof index')
    proofs = {}
    for role in sorted(ROLES):
        spec = index['proofs'].get(role)
        if not spec:
            pending.append('missing mandatory proof: ' + role)
            continue
        require(isinstance(spec, dict) and isinstance(spec.get('file'), str), 'invalid proof reference')
        name = safe_name(spec['file']); obj = get(name); binding(obj, role); check_status(obj, role); proofs[role] = obj
        refs = obj.get('evidence_files', [])
        require(isinstance(refs, list) and refs and all(isinstance(x,str) and x in manifest['files'] and x != name for x in refs), role + ': missing bound raw evidence')
    def fact(role, predicate, reason):
        obj = proofs.get(role)
        if obj is not None:
            try: valid = predicate(obj)
            except (TypeError, ValueError, KeyError): valid = False
            if not valid:
                (pending if obj.get('status') == 'PENDING' else failures).append(role + ': ' + reason)
    def nonnegative(value): return isinstance(value, (int,float)) and not isinstance(value,bool) and math.isfinite(value) and value >= 0
    for role, seconds in [('normal', 3600), ('mixed', 21600)]:
        fact(role, lambda p: nonnegative(p.get('duration_seconds')) and p['duration_seconds'] >= seconds, 'duration incomplete')
        fact(role, lambda p: nonnegative(p.get('sample_count')) and p['sample_count'] > 0 and nonnegative(p.get('max_gap_seconds')) and p['max_gap_seconds'] <= 90, 'sampling continuity unproven')
        fact(role, lambda p: p.get('failed_mandatory') == 0 and not isinstance(p.get('failed_mandatory'),bool), 'mandatory checks failed or missing')
    def timestamp(value):
        require(isinstance(value,str), 'raw timeline timestamp missing')
        try: result = datetime.datetime.fromisoformat(value.replace('Z','+00:00'))
        except ValueError as error: raise Invalid('invalid raw timeline timestamp') from error
        require(result.tzinfo is not None, 'timeline timezone missing')
        return result.timestamp()
    for role in ('normal','mixed'):
        p = proofs.get(role)
        if not p or p.get('status') != 'PASS': continue
        metrics_name = p.get('metrics_file'); events_name = p.get('events_file')
        require(metrics_name in files and events_name in files and metrics_name in p.get('evidence_files',[]) and events_name in p.get('evidence_files',[]), 'raw phase timeline files missing')
        rows = [json_data(line,metrics_name) for line in files[metrics_name].splitlines() if line.strip()]
        rows = [row for row in rows if row.get('phase') == role]
        events = [json_data(line,events_name) for line in files[events_name].splitlines() if line.strip()]
        starts = [row for row in events if row.get('phase') == role and row.get('event') == 'phase_start']
        ends = [row for row in events if row.get('phase') == role and row.get('event') == 'phase_end']
        require(len(starts) == len(ends) == 1 and len(rows) >= 2, 'raw phase start/end/samples incomplete')
        begin = timestamp(starts[0].get('at')); end = timestamp(ends[0].get('at'))
        elapsed = ends[0].get('elapsed_monotonic_seconds')
        require(nonnegative(elapsed) and abs((end-begin)-elapsed) <= 5 and abs(p.get('duration_seconds',-1)-elapsed) < 1e-6 and timestamp(p.get('window_started_at')) == begin and timestamp(p.get('window_ended_at')) == end, 'phase duration summary differs from raw timeline')
        times = [timestamp(row.get('at')) for row in rows]
        monos = [row.get('monotonic') for row in rows]
        require(all(nonnegative(value) for value in monos) and all(begin <= value <= end for value in times), 'invalid/out-of-window raw samples')
        gaps = []
        for i in range(1,len(rows)):
            wall_gap = times[i]-times[i-1]; mono_gap = monos[i]-monos[i-1]
            require(wall_gap > 0 and mono_gap > 0 and abs(wall_gap-mono_gap) <= 5, 'sample timeline discontinuity')
            gaps.append(max(wall_gap,mono_gap))
        require(max([times[0]-begin,end-times[-1],*gaps]) <= 90 and p.get('sample_count') == len(rows) and abs(p.get('max_gap_seconds',-1)-max(gaps)) < 1e-6, 'sampling summary differs from raw timeline')
    fact('agent50', lambda p: p.get('agent_count',0) >= 50 and p.get('min_files_per_agent',0) >= 10 and p.get('min_changes_per_minute_per_agent',0) >= 10, 'agent workload below agreed profile')
    fact('agent50', lambda p: p.get('accepted_sent_equal') is True and p.get('spool_drained') is True and p.get('terminal_failures') == 0, 'agent delivery/recovery incomplete')
    fact('raw_failures', lambda p: isinstance(p.get('raw500_hashes'),list) and isinstance(p.get('raw500_count'),int) and not isinstance(p.get('raw500_count'),bool) and p['raw500_count'] >= 500 and len(p['raw500_hashes']) == p['raw500_count'] and all(isinstance(h,str) and HASH.fullmatch(h) for h in p['raw500_hashes']) and p.get('unclassified_errors') == 0, 'raw500 hashes/count/classification missing')
    if 'raw_failures' in proofs:
        raw = get('public/agent50-hash-proof.json')
        require(raw.get('schema') == 1 and raw.get('run_id') == run['run_id'] and isinstance(raw.get('expected'),list) and isinstance(raw.get('actual'),list), 'mandatory raw agent hash inventory missing')
    if 'raw_failures' in proofs and proofs['raw_failures'].get('status') == 'PASS':
        require(raw.get('schema') == 1 and raw.get('run_id') == run['run_id'], 'agent hash proof schema/run mismatch')
        require(isinstance(raw.get('expected'), list) and isinstance(raw.get('actual'), list), 'agent hash rows missing')
        expected_rows = {}
        for node in raw['expected']:
            require(isinstance(node, dict) and isinstance(node.get('node'), int) and not isinstance(node.get('node'), bool) and isinstance(node.get('files'), dict), 'invalid expected agent hash rows')
            for path, hash_value in node['files'].items():
                key = (node['node'], path)
                require(key not in expected_rows and isinstance(path,str) and isinstance(hash_value,str) and HASH.fullmatch(hash_value), 'invalid/duplicate expected agent file')
                expected_rows[key] = hash_value
        actual_rows = {}
        for row in raw['actual']:
            require(isinstance(row,dict) and isinstance(row.get('node'),int) and not isinstance(row.get('node'),bool) and isinstance(row.get('file_path'),str) and isinstance(row.get('file_hash'),str) and HASH.fullmatch(row['file_hash']), 'invalid actual agent hash rows')
            key = (row['node'], row['file_path'])
            require(key not in actual_rows, 'duplicate actual agent file')
            actual_rows[key] = row['file_hash']
        require(len(expected_rows) == 500 and {key[0] for key in expected_rows} == set(range(50)) and all(sum(key[0] == node for key in expected_rows) == 10 for node in range(50)) and expected_rows == actual_rows, 'actual agent file hashes differ from expected')
        require(raw.get('errors') == [] and raw.get('expected_count') == len(expected_rows) and raw.get('matched_count') == len(actual_rows), 'agent hash proof errors/count mismatch')
        require(sorted(proofs['raw_failures'].get('raw500_hashes', [])) == sorted(actual_rows.values()), 'summary hashes differ from raw actual files')
        require('public/agent50-hash-proof.json' in proofs['raw_failures'].get('evidence_files', []), 'raw hash proof not referenced')
    fact('cleanup', lambda p: p.get('resources_cleaned') is True, 'resource cleanup unverified')
    fact('host_profile', lambda p: p.get('host_os') == 'Ubuntu 24.04 LTS' and p.get('host_architecture') == 'x86_64' and p.get('runtime_architecture') == 'amd64' and p.get('emulated') is False and p.get('cpu_count',0) >= 4 and p.get('memory_bytes',0) >= 7_000_000_000 and nonnegative(p.get('disk_bytes')) and p['disk_bytes'] > 0, 'native target profile not established')
    fact('host_profile', lambda p: nonnegative(p.get('minimum_free_fraction')) and .20 <= p['minimum_free_fraction'] <= 1 and p.get('disk_io_measured') is True and p.get('actual_data_mount_verified') is True, 'storage/IO/mount evidence incomplete')
    if 'host_profile' in proofs and proofs['host_profile'].get('status') == 'PASS':
        host = get('public/host-observations.json'); binding(host, 'host observations')
        os_release = host.get('os_release', {})
        require(os_release.get('ID') == 'ubuntu' and os_release.get('VERSION_ID') == '24.04' and host.get('architecture') == 'x86_64' and host.get('runtime_architecture') == 'amd64' and host.get('docker', {}).get('architecture') in ('amd64','x86_64'), 'raw native host profile mismatch')
        require(nonnegative(host.get('cpu_count')) and host['cpu_count'] >= 4 and nonnegative(host.get('memory_bytes')) and host['memory_bytes'] >= 7_000_000_000, 'raw host resource observations incomplete')
        samples = host.get('disk_samples')
        require(isinstance(samples,list) and len(samples) >= 2, 'raw disk sample timeline missing')
        fractions = []; totals = []
        for sample in samples:
            require(isinstance(sample,dict) and sample.get('scope') == 'postgres_data_volume' and sample.get('mountpoint') == '/var/lib/postgresql/data' and nonnegative(sample.get('total_bytes')) and sample['total_bytes'] > 0 and nonnegative(sample.get('free_bytes')) and sample['free_bytes'] <= sample['total_bytes'], 'invalid raw data-volume sample')
            totals.append(sample['total_bytes']); fractions.append(sample['free_bytes']/sample['total_bytes'])
        p = proofs['host_profile']
        require(p.get('disk_bytes') == min(totals) and nonnegative(p.get('minimum_free_fraction')) and abs(p['minimum_free_fraction']-min(fractions)) < 1e-9 and p.get('cpu_count') == host['cpu_count'] and p.get('memory_bytes') == host['memory_bytes'], 'profile summary differs from raw host observations')
        mount = host.get('actual_data_mount', {})
        require(mount.get('verified') is True and mount.get('volume') and mount.get('host_mountpoint') and mount.get('container_destination') == '/var/lib/postgresql/data', 'actual data mount identity missing')
        io = host.get('io_probe', {})
        require(io.get('status') == 'PASS' and io.get('fsync') is True and nonnegative(io.get('bytes')) and io['bytes'] >= 64*1024*1024 and nonnegative(io.get('write_seconds')) and io['write_seconds'] > 0 and nonnegative(io.get('read_seconds')) and io['read_seconds'] > 0 and isinstance(io.get('sha256_written'),str) and HASH.fullmatch(io['sha256_written']) and io['sha256_written'] == io.get('sha256_read') and io.get('container_image') == images.get('fixture'), 'actual disk IO proof incomplete')
        require('public/host-observations.json' in p.get('evidence_files', []), 'raw host observations not referenced')
    fact('ops', lambda p: isinstance(p.get('decision_owner'),str) and bool(p['decision_owner'].strip()) and isinstance(p.get('key_recovery_owner'),str) and bool(p['key_recovery_owner'].strip()) and p.get('attempt_budget_hours') == 18 and p.get('recovery_budget_hours') == 6 and p.get('key_restore_verified') is True and p.get('internal_allowlist_reviewed') is True and p.get('single_writer_sender_verified') is True, 'operator acceptance incomplete')
    outcome = 'FAIL' if failures else 'PENDING' if pending else 'PASS'
    return {'status':outcome,'scope':'offline_devserver_evidence_review','authenticity':'not authenticated; trusted pins establish expected identity, not truth of host measurements','production_gate_passed':False,'bundle_manifest_sha256':manifest_hash,**identity,'failures':failures,'pending':pending,'files_verified':len(files)-1}

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('bundle', type=Path)
    for key in ['manifest-sha256','run-id','source-sha256','backend-image','agent-image','pilot-backend-image']:
        parser.add_argument('--expected-'+key)
    args = parser.parse_args()
    expected = {k: getattr(args, 'expected_'+k) for k in ['manifest_sha256','run_id','source_sha256','backend_image','agent_image','pilot_backend_image']}
    try: result = verify(args.bundle, expected)
    except (Invalid, OSError, TypeError, KeyError) as error: result = {'status':'FAIL','scope':'offline_devserver_evidence_review','production_gate_passed':False,'failures':[str(error)]}
    print(json.dumps(result, indent=2))
    return {'PASS':0,'FAIL':1,'PENDING':2}[result['status']]
if __name__ == '__main__':
    sys.exit(main())
