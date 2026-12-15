"""Operational-only hook executed inside a disposable pilot after its workload drains."""

def rollback_drill():
    started = time.monotonic()
    assert ARGS.mode == 'smoke' and ARGS.namespace.startswith('appmon-dev-opsrb-')
    assert json.loads(docker('inspect', BACKEND))[0]['Config']['Labels']['appmon.validation.run'] == ARGS.namespace
    report = {'status': 'FAIL', 'namespace': ARGS.namespace, 'production_changed': False,
              'phase11_authorized': False, 'live_telegram': False,
              'scope': 'native isolated Rust post-write restore/fix-forward; not Rust-to-Python delta rollback',
              'hook_sha256': hashlib.sha256((ROOT/'g10-rollback-hook.py').read_bytes()).hexdigest(),
              'source_database': 'owned fixture', 'independent_real_key_recovery': False}
    target_name = RUN + '-recovered'
    backups = ARGS.namespace + '-backups'
    restored = 'appmon_restore_ops_' + uuid.uuid4().hex[:12]
    try:
        status, cfg = authorized('GET', '/config')
        assert status == 200
        status, _ = authorized('PATCH', '/config', {'secrets': {
            'telegram_bot_token': {'op': 'set', 'value': 'fixture-recovery-token'},
            'telegram_chat_id': {'op': 'set', 'value': 'fixture-recovery-chat'}}},
            headers={'If-Match': '"' + str(cfg['revision']) + '"'})
        assert status == 200
        docker('stop', '--signal', 'SIGTERM', '-t', '35', BACKEND)
        frozen = json.loads(docker('inspect', BACKEND))[0]['State']
        assert not frozen['Running']
        report['source_stop_exit_code'] = frozen['ExitCode']
        assert frozen['ExitCode'] == 0
        report['freeze_seconds'] = time.monotonic() - started
        sql("INSERT INTO alert_outbox(domain,payload,severity,status,import_hold) VALUES('ops-held.invalid','fixture-pending','info','pending',false),('ops-sent.invalid','fixture-sent','info','sent',false)")

        def query(q, database='appmon'):
            return docker('exec', DB, 'psql', '-X', '-qAt', '-v', 'ON_ERROR_STOP=1',
                          '-U', 'appmon', '-d', database, '-c', q).strip()

        def checkpoint(database='appmon'):
            return {table: query('SELECT count(*)::text || \':\' || coalesce(sum(hashtextextended(to_jsonb(t)::text,0)::numeric),0)::text FROM ' + table + ' t', database)
                    for table in ('check_history', 'check_commit_ledger', 'alert_outbox')}

        original = checkpoint()
        time.sleep(2)
        assert checkpoint() == original
        report['frozen_writer_and_outbox_stable'] = True
        docker('volume', 'create', backups)
        created.append(('volume', backups))
        docker('run', '--rm', '--network', 'none', '--user', '0:0', '-v', backups + ':/owned',
               '--entrypoint', 'chown', ARGS.production_image, '65532:65532', '/owned')
        offline = dict(ENV, APPMON_MAINTENANCE='1', APPMON_BACKUPS_ENABLED='true', BACKUP_DIR='/owned')
        envfile = TMP / 'ops.env'
        envfile.write_text(''.join(k + '=' + v + '\n' for k, v in offline.items()))
        envfile.chmod(0o600)

        def cli(*args):
            output = docker('run', '--rm', '--network', NETWORK, '--env-file', str(envfile),
                            '-v', backups + ':/owned', ARGS.production_image, *args, timeout=660)
            return json.loads(output.strip().splitlines()[-1])

        backup = cli('backup-create')
        verified = cli('backup-verify', backup['file'])
        assert verified['valid']
        recovery_start = time.monotonic()
        result = cli('backup-restore', backup['file'], restored, '--trusted-archive')
        assert all(result[k] for k in ('table_counts_and_checksums_match', 'sequences_verified',
                                      'pending_outbox_held', 'pending_jobs_cancelled',
                                      'active_database_untouched', 'restore_audited'))
        report['restore_report'] = result
        report['backup_sha256'] = backup['sha256']
        report['source_unchanged_after_restore'] = checkpoint() == original
        assert report['source_unchanged_after_restore']
        for table in ('check_history', 'check_commit_ledger'):
            assert checkpoint(restored)[table] == original[table]
        assert query("SELECT count(*) FROM alert_outbox WHERE status='pending' AND NOT import_hold", restored) == '0'
        report['restored_pending_outbox_held'] = True
        query('UPDATE monitored_domains SET in_use=false', restored)
        resume = dict(ENV)
        resume['DATABASE_URL'] = ENV['DATABASE_URL'].rsplit('/', 1)[0] + '/' + restored
        resume_file = TMP/'resume.env'
        resume_file.write_text(''.join(k+'='+v+'\n' for k,v in resume.items()))
        resume_file.chmod(0o600)
        docker('run', '-d', '--name', target_name, '--network', NETWORK, '--dns', fixtureip,
               '--cpus', '1', '--memory', '768m', '--read-only', '--cap-drop', 'ALL',
               '--security-opt', 'no-new-privileges', '--tmpfs', '/tmp:rw,nosuid,noexec,size=32m,mode=1777',
               '-p', '127.0.0.1::8000', '--env-file', str(resume_file),
               '-v', str(TMP/'ca.der')+':/run/pilot-ca.der:ro', ARGS.production_image)
        created.append(('container', target_name))
        docker('network', 'connect', 'bridge', target_name)
        def binding():
            info = json.loads(docker('inspect', target_name))[0]
            ports = info['NetworkSettings'].get('Ports') or {}
            bindings = ports.get('8000/tcp')
            return bindings[0] if info['State']['Running'] and bindings else None
        port = wait(binding, seconds=60)['HostPort']
        host = 'http://127.0.0.1:' + port

        def call(method, path, body=None):
            data = None if body is None else json.dumps(body).encode()
            headers = {'Authorization': 'Bearer '+TOKEN, 'Content-Type': 'application/json'}
            if method == 'POST':
                headers['Idempotency-Key'] = 'ops-recovery-' + uuid.uuid4().hex
            req = urllib.request.Request(host+path, data=data, method=method,
                                         headers=headers)
            with OPEN.open(req, timeout=5) as response:
                return json.loads(response.read())

        wait(lambda: call('GET', '/health/ready'), seconds=90)
        recovered_cfg = call('GET', '/config')
        assert recovered_cfg['secret_status']['telegram_bot_token_configured']
        report['fixture_encrypted_config_and_existing_jwt_recovered'] = True
        sent_before = query("SELECT count(*) FROM alert_outbox WHERE status='sent'", restored)
        call('PUT', '/monitor/domains/'+DOMAINS[0], {'in_use': True})
        job = call('POST', '/jobs/monitoring', {'domains': [DOMAINS[0]], 'timeout_seconds': 20, 'tls_port': 443})
        wait(lambda: call('GET', '/jobs/'+job['job_id']).get('status') == 'completed', seconds=90)
        assert checkpoint()['check_history'] == original['check_history']
        assert query("SELECT count(*) FROM alert_outbox WHERE status='sent'", restored) == sent_before
        assert query("SELECT count(*) FROM alert_outbox WHERE domain='ops-held.invalid' AND status='pending' AND import_hold AND attempts=0", restored) == '1'
        source_rows = int(original['check_history'].split(':', 1)[0])
        recovered_rows = int(query('SELECT count(*) FROM check_history', restored))
        assert recovered_rows > source_rows
        report['history_rows_at_checkpoint'] = source_rows
        report['history_rows_after_resume'] = recovered_rows
        assert not json.loads(docker('inspect', BACKEND))[0]['State']['Running']
        report['single_writer_resume_verified'] = True
        report['no_pending_replay_or_new_sent_receipts'] = True
        report['resumed_job_completed'] = True
        report['recovery_seconds'] = time.monotonic() - recovery_start
        assert report['recovery_seconds'] < 6 * 3600
        docker('stop', '--signal', 'SIGTERM', '-t', '35', target_name)
        report['resumed_stop_exit_code'] = json.loads(docker('inspect', target_name))[0]['State']['ExitCode']
        assert report['resumed_stop_exit_code'] == 0
        report['status'] = 'PASS_NATIVE_POSTWRITE_ROLLBACK_DRILL'
    finally:
        logs = subprocess.run(['docker', 'logs', '--timestamps', target_name], capture_output=True, text=True)
        safe = logs.stdout + logs.stderr
        for secret in ENV.values():
            if len(secret) > 20:
                safe = safe.replace(secret, '[REDACTED]')
        (PRIVATE/'recovered-backend.log').write_text(safe)
        report['total_seconds'] = time.monotonic() - started
        (OUT/'ops-rollback-report.json').write_text(json.dumps(report, indent=2)+'\n')


rollback_drill()
