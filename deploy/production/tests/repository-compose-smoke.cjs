// Disposable repository Compose lifecycle regression. Never targets appmon-prod/appmon-repo.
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
function keyFingerprint() {
  dc(['exec', '-T', 'backend', 'test', '-s', '/run/appmon/credentials/runtime.env']);
  return dc(['exec', '-T', 'backend', 'sh', '-c', 'find /run/appmon/credentials -type f -exec sha256sum {} + | sort | sha256sum']).split(' ')[0];
}
function checksum(file) { return crypto.createHash('sha256').update(fs.readFileSync(path.join(root, file))).digest('hex'); }
function mounts() {
  return JSON.parse(docker(['inspect', dc(['ps', '-q', 'db'])]))[0].Mounts.filter(m => m.Type === 'volume').map(m => m.Name).sort();
}
(async () => {
  const offlineBefore = checksum('deploy/production/compose.yaml');
  dc(['config', '--quiet']);
  dc(['up', '-d', '--build', '--wait', '--wait-timeout', '180'], {stdio: 'inherit'});
  const beforeKeys = keyFingerprint(), beforeMounts = mounts();
  assert(beforeMounts.every(n => n.startsWith(project + '_')));
  const marker = 'compose-' + crypto.randomUUID() + '.invalid';
  sql(`INSERT INTO check_history(domain, checked_at, http_online, http_status_code) VALUES ('${marker}', clock_timestamp(), true, 200)`);
  dc(['exec', '-T', 'backend', 'sh', '-c', 'printf compose-backup-marker > /var/lib/appmon/backups/compose-smoke-marker.txt']);
  const password = dc(['run', '--rm', '--no-deps', 'config-init', 'initial-admin-password']);
  async function checkHTTP() {
    const base = 'http://127.0.0.1:' + port;
    assert.equal((await fetch(base, {headers: {Connection: 'close'}})).status, 200);
    assert.equal((await fetch(base + '/api/health/ready', {headers: {Connection: 'close'}})).status, 200);
    const login = await fetch(base + '/api/auth/login', {method: 'POST', headers: {'Content-Type': 'application/json', Connection: 'close'}, body: JSON.stringify({username: 'admin', password})});
    assert.equal(login.status, 200);
    const token = (await login.json()).access_token;
    assert(token);
    assert.equal((await fetch(base + '/api/history?limit=1', {headers: {Authorization: 'Bearer ' + token, Connection: 'close'}})).status, 200);
  }
  await checkHTTP();
  dc(['up', '-d', '--build', '--wait', '--wait-timeout', '180'], {stdio: 'inherit'});
  await checkHTTP();
  // Recreate all service containers while keeping the same named volumes.
  dc(['up', '-d', '--force-recreate', '--wait', '--wait-timeout', '180'], {stdio: 'inherit'});
  await checkHTTP();
  assert.equal(sql(`SELECT count(*) FROM check_history WHERE domain='${marker}'`), '1');
  assert.equal(keyFingerprint(), beforeKeys);
  assert.deepEqual(mounts(), beforeMounts);
  assert.equal(dc(['exec', '-T', 'backend', 'cat', '/var/lib/appmon/backups/compose-smoke-marker.txt']), 'compose-backup-marker');
  for (const service of ['backend', 'db', 'frontend']) dc(['exec', '-T', service, 'sh', '-c', '! command -v python3 && ! command -v python']);
  assert.equal(checksum('deploy/production/compose.yaml'), offlineBefore);
  const report = {status: 'PASS', project, port: Number(port), source_build: true, repeated_build_up: true, force_recreate: true, history_preserved: true, backup_volume_preserved: true, credentials_and_keys_unchanged: true, login_after_recreate: true, history_api: true, production_python_absent: true, offline_compose_unchanged: true, server_accessed: false};
  fs.writeFileSync(reportPath, JSON.stringify(report, null, 2) + '\n');
  console.log(JSON.stringify(report, null, 2));
  console.log('Fixture retained. Clean up only this disposable project: docker compose -p ' + project + ' down --volumes');
})().catch(error => {console.error(error.stack, error.cause?.code || ''); process.exitCode = 1;});
