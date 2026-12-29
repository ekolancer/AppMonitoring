// Disposable repository Compose lifecycle regression. Never targets appmon-restore-test/appmon-repo.
const cp = require('node:child_process');
const fs = require('node:fs');
const path = require('node:path');
const assert = require('node:assert/strict');
const crypto = require('node:crypto');
const root = path.resolve(__dirname, '../../..');
const project = process.env.APPMON_TEST_PROJECT || 'appmon-compose-check-' + Date.now();
assert.match(project, /^appmon-compose-check-[a-z0-9-]+$/);
const port = process.env.APPMON_TEST_PORT || '39224';
assert.match(port, /^\d+$/);
const env = {...process.env, APPMON_HTTP_PORT: port, APPMON_BIND_IP: '127.0.0.1'};
const reportPath = process.env.APPMON_TEST_REPORT || '/tmp/appmon-repository-compose-result.json';
function docker(args, options = {}) {
  return (cp.execFileSync('docker', args, {cwd: root, env, encoding: 'utf8', ...options}) || '').trim();
}
function dc(args, options) { return docker(['compose', '-p', project, ...args], options); }
function sql(query) { return dc(['exec', '-T', 'db', 'psql', '-X', '-qAt', '-U', 'appmon', '-d', 'appmon', '-c', query]); }
function checkMigrations() {
  const expected = fs.readdirSync(path.join(root, 'backend', 'migrations'))
    .filter(name => /^\d+_.*\.sql$/.test(name) && !name.endsWith('.down.sql'))
    .map(name => Number(name.split('_')[0]))
    .sort((a, b) => a - b);
  assert(expected.length > 0);
  const applied = sql('SELECT json_agg(version ORDER BY version) FROM _sqlx_migrations WHERE success');
  assert.deepEqual(JSON.parse(applied), expected, 'Applied migrations differ from the backend source');
}
function keyFingerprint() {
  dc(['exec', '-T', 'backend', 'test', '-s', '/run/appmon/credentials/runtime.env']);
  return dc(['exec', '-T', 'backend', 'sh', '-c', 'find /run/appmon/credentials -type f -exec sha256sum {} + | sort | sha256sum']).split(' ')[0];
}
function mounts() {
  return JSON.parse(docker(['inspect', dc(['ps', '-q', 'db'])]))[0].Mounts.filter(m => m.Type === 'volume').map(m => m.Name).sort();
}
function fixtureTotp(setupKey) {
  const alphabet = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567';
  const bits = [...setupKey].map(char => alphabet.indexOf(char).toString(2).padStart(5, '0')).join('');
  const key = Buffer.from(bits.match(/.{8}/g).map(byte => parseInt(byte, 2)));
  const counter = Buffer.alloc(8);
  counter.writeBigUInt64BE(BigInt(Math.floor(Date.now() / 30000)));
  const digest = crypto.createHmac('sha1', key).update(counter).digest();
  const offset = digest.at(-1) & 15;
  return String((digest.readUInt32BE(offset) & 0x7fffffff) % 1_000_000).padStart(6, '0');
}
(async () => {
  dc(['config', '--quiet']);
  dc(['up', '-d', '--build', '--wait', '--wait-timeout', '180'], {stdio: 'inherit'});
  checkMigrations();
  const beforeKeys = keyFingerprint(), beforeMounts = mounts();
  assert(beforeMounts.every(n => n.startsWith(project + '_')));
  const marker = 'compose-' + crypto.randomUUID() + '.invalid';
  sql(`INSERT INTO check_history(domain, checked_at, http_online, http_status_code) VALUES ('${marker}', clock_timestamp(), true, 200)`);
  dc(['exec', '-T', 'backend', 'sh', '-c', 'printf compose-backup-marker > /var/lib/appmon/backups/compose-smoke-marker.txt']);
  const password = dc(['run', '--rm', '--no-deps', 'config-init', 'initial-admin-password']);
  const enrollment = JSON.parse(dc([
    'run', '--rm', '--no-deps', '-T', '-e', 'APPMON_MAINTENANCE=1',
    'maintenance', 'configured', 'mfa-enroll', 'admin',
  ]));
  const recoveryCodes = [];
  let ruleVersion;
  async function checkHTTP(mfaCode) {
    const base = 'http://127.0.0.1:' + port;
    assert.equal((await fetch(base, {headers: {Connection: 'close'}})).status, 200);
    assert.equal((await fetch(base + '/api/health/ready', {headers: {Connection: 'close'}})).status, 200);
    const login = await fetch(base + '/api/auth/login', {method: 'POST', headers: {'Content-Type': 'application/json', Connection: 'close'}, body: JSON.stringify({username: 'admin', password, mfa_code: mfaCode})});
    assert.equal(login.status, 200);
    const session = await login.json();
    if (session.recovery_codes) recoveryCodes.push(...session.recovery_codes);
    const token = session.access_token;
    assert(token);
    const manifest = () => sql('SELECT version FROM webshield_rule_manifest WHERE singleton');
    if (ruleVersion === undefined) {
      const publish = (name, content) => fetch(base + '/api/v1/webshield/rules', {
        method: 'POST',
        headers: {Authorization: 'Bearer ' + token, 'Content-Type': 'application/json', Connection: 'close'},
        body: JSON.stringify({name, content, is_active: true}),
      });
      const valid = await publish('compose_probe', 'rule compose_probe { condition: filesize < 1024 }');
      assert.equal(valid.status, 200);
      ruleVersion = String((await valid.json()).version);
      const invalid = await publish('compose_invalid', 'rule compose_invalid { condition: }');
      assert.equal(invalid.status, 422);
      assert.equal((await invalid.json()).code, 'RULE_COMPILE_FAILED');
      // Each source is valid on its own. The agent must reject the duplicate in the batch.
      const duplicate = await publish('compose_duplicate', 'rule compose_probe { condition: filesize > 512 }');
      assert.equal(duplicate.status, 422);
      assert.equal((await duplicate.json()).code, 'RULE_COMPILE_FAILED');
      const binary = await publish('compose_binary', 'YARA\u0000');
      assert.equal(binary.status, 422);
      assert.equal((await binary.json()).code, 'VALIDATION_FAILED');
    }
    assert.equal(manifest(), ruleVersion);
    assert.equal(sql("SELECT name FROM yara_rules WHERE name IN ('compose_probe','compose_invalid','compose_duplicate','compose_binary')"), 'compose_probe');
    assert.equal((await fetch(base + '/api/history?limit=1', {headers: {Authorization: 'Bearer ' + token, Connection: 'close'}})).status, 200);
  }
  await checkHTTP(fixtureTotp(enrollment.setup_key));
  assert.equal(recoveryCodes.length, 8);
  dc(['up', '-d', '--build', '--wait', '--wait-timeout', '180'], {stdio: 'inherit'});
  checkMigrations();
  await checkHTTP(recoveryCodes.shift());
  // Recreate all service containers while keeping the same named volumes.
  dc(['up', '-d', '--force-recreate', '--wait', '--wait-timeout', '180'], {stdio: 'inherit'});
  checkMigrations();
  await checkHTTP(recoveryCodes.shift());
  assert.equal(sql(`SELECT count(*) FROM check_history WHERE domain='${marker}'`), '1');
  assert.equal(keyFingerprint(), beforeKeys);
  assert.deepEqual(mounts(), beforeMounts);
  assert.equal(dc(['exec', '-T', 'backend', 'cat', '/var/lib/appmon/backups/compose-smoke-marker.txt']), 'compose-backup-marker');
  for (const service of ['backend', 'db', 'frontend']) dc(['exec', '-T', service, 'sh', '-c', '! command -v python3 && ! command -v python']);
  const report = {status: 'PASS', project, port: Number(port), source_build: true, migrations_match_source: true, repeated_build_up: true, force_recreate: true, history_preserved: true, yara_publish_and_rollback: true, backup_volume_preserved: true, credentials_and_keys_unchanged: true, login_after_recreate: true, history_api: true, production_python_absent: true, server_accessed: false};
  fs.writeFileSync(reportPath, JSON.stringify(report, null, 2) + '\n');
  console.log(JSON.stringify(report, null, 2));
  console.log('Fixture retained. Clean up only this disposable project: docker compose -p ' + project + ' down --volumes');
})().catch(error => {console.error(error.stack, error.cause?.code || ''); process.exitCode = 1;});
