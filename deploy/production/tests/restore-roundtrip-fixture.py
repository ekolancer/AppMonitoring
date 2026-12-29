"""Exercise both restore paths with synthetic data in disposable Docker resources."""
import base64
import hmac
import json
import os
from pathlib import Path
import secrets
import subprocess
import sys
import tempfile
import time
import uuid


REPO = Path(__file__).resolve().parents[3]
BACKEND_IMAGE = os.environ.get("APPMON_RESTORE_FIXTURE_IMAGE", "appmon-repo-backend:local")
DB_IMAGE = os.environ.get("APPMON_RESTORE_FIXTURE_DATABASE", "appmon-repo-db:local")
PROBE_IMAGE = "appmon-repo-frontend:local"
REQUIRE_AUDIT = os.environ.get("APPMON_RESTORE_FIXTURE_REQUIRE_AUDIT") == "1"
REQUIRE_NETWORK_POLICY = os.environ.get("APPMON_RESTORE_FIXTURE_REQUIRE_NETWORK_POLICY") == "1"
NATIVE = "native.fixture.test"
LEGACY = "legacy.fixture.test"


def docker(*args, data=None, check=True):
    result = subprocess.run(["docker", *args], input=data, capture_output=True, check=False, timeout=150)
    if check and result.returncode:
        raise RuntimeError(f"docker {args[0]} failed: {result.stderr.decode(errors='replace').strip()}")
    return result


def until(predicate, description, timeout=35):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        value = predicate()
        if value:
            return value
        time.sleep(0.15)
    raise AssertionError(f"Timeout: {description}")


def wait_for_staging(fixture, token, job):
    """Allow slow hosts to make progress, but never retry a failed restore."""
    started = changed = time.monotonic()
    previous = None
    while True:
        status = fixture.api(f"/backup/netwatch/{job}", token)
        phase = status["phase"]
        now = time.monotonic()
        if phase == "failed":
            raise AssertionError((status.get("failed_step"), status.get("error_code")))
        if now - changed >= 50 or now - started >= 150:
            raise AssertionError(f"NetWatch staging timeout: {previous}, elapsed={now-started:.1f}s")
        if phase != previous:
            print(f"NetWatch staging {phase} after {now-started:.1f}s", file=sys.stderr, flush=True)
            previous, changed = phase, now
        if phase == "ready":
            return status
        time.sleep(0.15)


def legacy_schema():
    tables = json.loads((REPO / "backend/src/import-schema.json").read_text())
    statements = []
    for table in tables:
        columns = []
        for column in table["columns"]:
            kind = "TIMESTAMP" if column["naive_source"] else column["kind"]
            nullable = "" if column["nullable"] else " NOT NULL"
            columns.append(f'"{column["name"]}" {kind}{nullable}')
        statements.append(f'CREATE TABLE "{table["name"]}" ({",".join(columns)});')
    return "\n".join(statements)


def fixture_totp(seed):
    key = base64.b32decode(seed)
    step = int(time.time()) // 30
    digest = hmac.digest(key, step.to_bytes(8, "big"), "sha1")
    offset = digest[-1] & 15
    value = int.from_bytes(digest[offset:offset + 4], "big") & 0x7fffffff
    return f"{value % 1_000_000:06d}"


class Fixture:
    def __init__(self, root, label="be20"):
        self.root = root
        self.prefix = f"appmon-{label}-" + uuid.uuid4().hex[:10]
        self.database = self.prefix + "-db"
        self.server = self.prefix + "-backend"
        self.probe = self.prefix + "-probe"
        self.maintenance = self.prefix + "-maintenance"
        self.network = self.prefix
        self.db_password = secrets.token_hex(16)
        self.login_password = secrets.token_hex(10)
        self.environment = root / "fixture.env"
        self.admin_sessions = {}
        self.recovery_codes = {}
        self.login_scope = ("phase3_be20_original", None)
        self.env = {
            "JWT_SIGNING_KEYS_JSON": json.dumps({"fixture": base64.b64encode(secrets.token_bytes(32)).decode()}),
            "JWT_ACTIVE_KID": "fixture",
            "CONFIG_MASTER_KEY_B64": base64.b64encode(secrets.token_bytes(32)).decode(),
            "CONFIG_MASTER_KEY_ID": "fixture",
            "BOOTSTRAP_ADMIN_USERNAME": "fixture-native",
            "BOOTSTRAP_ADMIN_PASSWORD": self.login_password,
            "BIND_ADDR": "0.0.0.0:8000",
            "APPMON_UI_RESTORE_ENABLED": "true",
            "BACKUP_DIR": "/archive",
            "APPMON_PG_BIN_DIR": "/archive/pg",
        }
        (root / "pg").mkdir()
        for name in ["pg_dump", "pg_restore"]:
            script = root / "pg" / name
            pause = '''if [ -f /archive/pause-restore ] && [ "$1" != "--file" ]; then
  touch /archive/paused
  exec sleep 600
fi
''' if name == "pg_restore" else ""
            script.write_text(f"#!/bin/sh\n{pause}exec /usr/lib/postgresql/16/bin/{name} \"$@\"\n")
            script.chmod(0o700)

    def command_args(self, database, pause=False):
        variables = self.env | {"DATABASE_URL": f"postgres://fixture:{self.db_password}@db/{database}"}
        flag = self.root / "pause-restore"
        if pause:
            flag.touch()
        else:
            flag.unlink(missing_ok=True)
        self.environment.write_text("".join(f"{key}={value}\n" for key, value in variables.items()))
        self.environment.chmod(0o600)
        return ["--platform", "linux/amd64", "--network", self.network, "--user", "0:0",
                "--env-file", str(self.environment), "--mount", f"type=bind,src={self.root},dst=/archive"]

    def start(self, probe_config=None):
        docker("network", "create", "--internal", self.network)
        docker("run", "--pull", "never", "-d", "--platform", "linux/amd64", "--network", self.network,
               "--network-alias", "db", "--name", self.database, "--tmpfs", "/var/lib/postgresql/data",
               "-e", "POSTGRES_USER=fixture", "-e", "POSTGRES_DB=phase3_be20_original",
               "-e", f"POSTGRES_PASSWORD={self.db_password}", DB_IMAGE)
        until(lambda: docker("exec", self.database, "pg_isready", "-h", "127.0.0.1", "-U", "fixture",
                             check=False).returncode == 0, "fixture database")
        probe_root = self.root / "probe"
        probe_root.mkdir()
        nginx = probe_root / "nginx.conf"
        nginx.write_text(probe_config or
                         "pid /tmp/fixture-nginx.pid; events {} http { server { listen 80; location / { return 200 'fixture'; } } }")
        docker("run", "--pull", "never", "-d", "--platform", "linux/amd64", "--network", self.network,
               "--network-alias", NATIVE, "--network-alias", LEGACY, "--name", self.probe,
               "--user", "0:0", "--mount", f"type=bind,src={probe_root},dst=/fixture,readonly",
               "--entrypoint", "nginx", PROBE_IMAGE, "-g", "daemon off;", "-c", "/fixture/nginx.conf")

    def clean(self):
        for name in [self.server, self.maintenance, self.probe, self.database]:
            docker("rm", "-f", name, check=False)
        docker("network", "rm", self.network, check=False)

    def sql(self, sql, database="phase3_be20_original"):
        return docker("exec", "-i", self.database, "psql", "-XqAt", "-v", "ON_ERROR_STOP=1",
                      "-U", "fixture", "-d", database, data=sql.encode()).stdout.decode().strip()

    def audits(self, database="phase3_be20_original"):
        return json.loads(self.sql(
            "SELECT COALESCE(json_agg(to_jsonb(a) ORDER BY id),'[]') FROM audit_events a", database))

    def cli(self, *args, database="phase3_be20_original"):
        return docker("run", "--pull", "never", "--rm", *self.command_args(database),
                      "-e", "APPMON_MAINTENANCE=1", BACKEND_IMAGE, *args).stdout.decode()

    def start_backend(self, database="phase3_be20_original", pause=False, restore_id=None, network_alias=None):
        self.login_scope = (database, restore_id)
        aliases = ["--network-alias", network_alias] if network_alias else []
        docker("run", "--pull", "never", "-d", "--name", self.server,
               *self.command_args(database, pause), *aliases, BACKEND_IMAGE)

        def ready():
            try:
                status, response = self.api("/health/ready", expected=None)
                return status == 200 and response.get("restore_id") == restore_id
            except ConnectionError:
                return False

        until(ready, "backend ready with expected restore identity")

    def stop_backend(self):
        docker("stop", "-t", "15", self.server)
        docker("rm", self.server)

    def request(self, path, token=None, payload=None, headers=None, port=8000, method=None):
        request_headers = dict(headers or {})
        if token:
            request_headers["Authorization"] = f"Bearer {token}"
        if payload is not None and not isinstance(payload, bytes):
            payload = json.dumps(payload).encode()
            request_headers["Content-Type"] = "application/json"
        method = method or ("GET" if payload is None else "POST")
        payload = payload or b""
        request_headers |= {"Host": "localhost", "Connection": "close", "Content-Length": str(len(payload))}
        lines = [f"{method} {path} HTTP/1.1", *(f"{name}: {value}" for name, value in request_headers.items())]
        request = ("\r\n".join(lines) + "\r\n\r\n").encode() + payload
        response = docker("exec", "-i", self.server, "timeout", "6", "bash", "-c",
                          f"exec 3<>/dev/tcp/127.0.0.1/{int(port)} && cat >&3 && cat <&3",
                          data=request, check=False)
        if response.returncode:
            raise ConnectionError("backend fixture API unavailable")
        head, raw = response.stdout.split(b"\r\n\r\n", 1)
        response_headers = dict(line.decode().split(": ", 1) for line in head.split(b"\r\n")[1:])
        return int(head.split()[1]), response_headers, raw

    def api(self, path, token=None, payload=None, headers=None, expected=200):
        code, _, raw = self.request(path, token, payload, headers)
        body = json.loads(raw) if raw else None
        if expected is None:
            return code, body
        assert code == expected, (path, code, (body or {}).get("code"))
        return body

    def login(self, username="fixture-native"):
        scope = (self.login_scope, username)
        if scope in self.admin_sessions:
            return self.admin_sessions[scope]
        payload = {"username": username, "password": self.login_password}
        status, auth = self.api("/auth/login", payload=payload, expected=None)
        if (status == 200 and not auth.get("mfa_enabled")) or (status == 403 and auth["code"] == "MFA_ENROLLMENT_REQUIRED"):
            result = self.cli("mfa-enroll", username, database=self.login_scope[0])
            setup = json.loads(result.splitlines()[-1])
            payload["mfa_code"] = fixture_totp(setup["setup_key"])
            auth = self.api("/auth/login", payload=payload)
        else:
            assert status == 200, (status, auth.get("code"))
        self.admin_sessions[scope] = auth["access_token"]
        self.recovery_codes[auth["access_token"]] = auth.get("recovery_codes", [])
        return self.admin_sessions[scope]

    def observe(self, token, domain, database):
        job = self.api("/jobs/monitoring", token, {"domains": [domain], "override_pause": True},
                       {"Idempotency-Key": uuid.uuid4().hex}, expected=202)["job_id"]
        result = until(lambda: self.completed_job(token, job), "new observation")
        assert result["result"]["http"]["status_code"] == 200, result["result"].get("evidence")
        assert self.sql(f"SELECT count(*) FROM check_history WHERE job_id='{uuid.UUID(job)}' AND http_online", database) == "1"

    def completed_job(self, token, job):
        result = self.api("/jobs/" + job, token)
        assert result["status"] not in {"failed", "cancelled"}, result.get("error_code")
        return result if result["status"] == "completed" else None

    def history(self, token, domain):
        return self.api(f"/history?domain={domain}&with_total=true", token)

    def original_history(self):
        return self.sql("SELECT coalesce(json_agg(to_jsonb(h) ORDER BY id,checked_at),'[]') FROM check_history h")

    def upload(self, token, contents):
        return self.api("/backup/netwatch", token, contents, {
            "Content-Type": "application/octet-stream", "X-Backup-Trusted": "true",
            "X-Backup-Filename": "netwatch-backup-20250102-120000.dump",
        }, expected=202)["job_id"]

    def pointer(self):
        return self.root / "ui-active-database.json"

    def source_dump(self):
        self.sql("CREATE DATABASE phase3_be20_legacy TEMPLATE template0;", "postgres")
        password_hash = self.sql("SELECT password_hash FROM users WHERE username='fixture-native'")
        assert password_hash.startswith("$2") and "'" not in password_hash
        self.sql(legacy_schema() + f"""
CREATE EXTENSION IF NOT EXISTS timescaledb;
SELECT create_hypertable('check_history','checked_at',chunk_time_interval=>interval '1 day');
INSERT INTO users(username,password_hash,role,is_active) VALUES
    ('fixture-legacy','{password_hash}','admin',true),
    ('fixture-operator','{password_hash}','user',true),
    ('fixture-disabled','{password_hash}','user',false),
    ('fixture-unknown-role','{password_hash}','viewer',true);
INSERT INTO monitored_domains(domain,added_at,is_public,is_active,in_use)
VALUES('{LEGACY}','2025-01-01 08:00',true,true,false);
INSERT INTO check_history(id,domain,checked_at,http_online,http_status_code,http_latency_ms)
VALUES(101,'{LEGACY}','2025-01-01 00:30 UTC',true,200,37.5),
      (102,'{LEGACY}','2025-01-02 00:30 UTC',false,503,45);
INSERT INTO alert_outbox(id,domain,payload,severity,status,attempts,created_at)
VALUES(1,'{LEGACY}','fixture legacy pending','info','pending',0,'2025-01-02 08:00');
ALTER TABLE check_history SET(timescaledb.compress, timescaledb.compress_segmentby='domain', timescaledb.compress_orderby='checked_at DESC');
SELECT compress_chunk(c) FROM show_chunks('check_history',older_than=>'2025-01-02 UTC'::timestamptz) c;
""", "phase3_be20_legacy")
        return docker("exec", self.database, "pg_dump", "-U", "fixture", "--no-owner",
                      "--no-privileges", "--format=custom", "phase3_be20_legacy").stdout


def drill(fixture):
    original = "phase3_be20_original"
    native = "appmon_restore_be20_native"
    interrupted_native = "appmon_restore_be20_interrupted"
    f = fixture
    f.cli("migrate")
    f.cli("bootstrap-admin")
    policy = {
        "private_target_allowlist": [
            {"host": host, "cidrs": ["172.16.0.0/12", "192.168.0.0/16", "10.0.0.0/8"],
             "ports": [80, 443], "schemes": ["http", "https"]} for host in [NATIVE, LEGACY]
        ],
        "domain_suffix_allowlist": [{"root": "fixture.test"}],
    }
    f.sql(f"""
INSERT INTO app_config(key,value) VALUES('network_policy','{json.dumps(policy)}');
INSERT INTO monitored_domains(domain,added_at,in_use,allow_http_fallback) VALUES('{NATIVE}',now(),false,true);
INSERT INTO alert_outbox(domain,payload,severity,status) VALUES('{NATIVE}','fixture native pending','info','pending');
""")
    f.start_backend()
    token = f.login()
    if REQUIRE_NETWORK_POLICY:
        def set_policy(value):
            revision = f.api("/config", token)["revision"]
            status, _, raw = f.request("/config", token, {"settings": {"network_policy": value}},
                                       {"If-Match": f'"{revision}"'}, method="PATCH")
            assert status == 200, (status, json.loads(raw).get("code"))

        def denied(**options):
            rejected = f.api("/jobs/monitoring", token,
                             {"domains": [NATIVE], "override_pause": True, **options},
                             {"Idempotency-Key": uuid.uuid4().hex}, expected=403)
            assert rejected["code"] == "TARGET_NOT_ALLOWED"

        set_policy({"private_target_allowlist": []})
        denied()
        set_policy(policy | {"private_target_allowlist": [
            {"host": NATIVE, "cidrs": ["192.0.2.0/24"], "ports": [443], "schemes": ["https"]},
        ]})
        denied()
        set_policy(policy)
        denied(tls_port=8443)
        assert f.sql("SELECT count(*) FROM jobs WHERE job_type='monitoring'") == "0"
    f.observe(token, NATIVE, original)
    f.stop_backend()
    f.sql("""INSERT INTO jobs(job_id,job_role,job_type,source_kind,owner_id,owner_name,payload_hash,status,timeout_seconds,tls_port)
             VALUES(gen_random_uuid(),'standalone','backup','manual','00000000-0000-0000-0000-000000000000',
                    'fixture','fixture-interrupted','pending',20,443);""")
    origin = f.original_history()
    baseline = len(json.loads(origin))
    backup = json.loads(f.cli("backup-create").splitlines()[-1])
    marker = f.root / "paused"

    docker("run", "--pull", "never", "-d", "--name", f.maintenance,
           *f.command_args(original, pause=True), "-e", "APPMON_MAINTENANCE=1", BACKEND_IMAGE,
           "backup-restore", backup["file"], interrupted_native, "--trusted-archive")
    until(marker.exists, "native restore reached pg_restore after creating destination")
    docker("rm", "-f", f.maintenance)
    marker.unlink()
    assert f.sql(f"SELECT count(*) FROM pg_database WHERE datname='{interrupted_native}'") == "1"
    assert not f.pointer().exists() and f.original_history() == origin

    native_report = json.loads(f.cli("backup-restore", backup["file"], native, "--trusted-archive").splitlines()[-1])
    assert native_report["table_counts_and_checksums_match"] and native_report["sequences_verified"]
    if REQUIRE_AUDIT:
        failed_target = "appmon_restore_be20_missing_archive"
        failed = docker("run", "--pull", "never", "--rm", *f.command_args(original),
                        "-e", "APPMON_MAINTENANCE=1", BACKEND_IMAGE, "backup-restore",
                        "synthetic-sensitive-filename.dump", failed_target, "--trusted-archive", check=False)
        assert failed.returncode != 0
        for target, outcomes in [(native, ["started", "succeeded"]),
                                 (interrupted_native, ["started"]),
                                 (failed_target, ["started", "failed"])]:
            events = [e for e in f.audits() if e["action"] == "backup.restore" and e["object_id"] == target]
            assert [e["details"]["outcome"] for e in events] == outcomes
            assert all(e["actor"] == "maintenance-cli" and e["created_at"] for e in events)
            assert len({e["details"]["attempt_id"] for e in events}) == 1
        verified = next(e for e in f.audits(native) if e["action"] == "backup.restore_verified")
        assert verified["details"]["outcome"] == "succeeded"
        assert verified["details"]["attempt_id"] == native_report["attempt_id"]
        assert verified["object_id"] == native and verified["details"]["changed"]["outbox_held"]

    if native_report.get("admin_mfa_reenrollment_required"):
        assert int(f.sql("SELECT count(*) FROM admin_mfa", native)) > 0
        assert f.sql("SELECT count(*) FROM admin_mfa WHERE enrolled_at IS NOT NULL OR setup_expires_at>now()", native) == "0"
        assert f.sql("SELECT count(*) FROM admin_mfa_recovery_codes", native) == "0"
        assert int(f.sql("SELECT count(*) FROM admin_mfa")) > 0
    if native_report["schema_version"] >= 17:
        assert f.sql("SELECT count(*) FROM auth_sessions WHERE revoked_at IS NULL AND expires_at > now()", native) == "0"
        assert int(f.sql("SELECT count(*) FROM auth_sessions WHERE revoked_at IS NULL AND expires_at > now()")) > 0
    assert f.sql("SELECT count(*) FROM alert_outbox WHERE import_hold", native) == "1"
    assert f.sql("SELECT error_code FROM jobs WHERE job_type='backup'", native) == "RESTORE_RECONCILIATION_REQUIRED"
    assert f.sql("SELECT status FROM jobs WHERE job_type='backup'") == "pending"
    assert not f.pointer().exists() and f.original_history() == origin
    f.start_backend(native)
    token = f.login()
    assert f.history(token, NATIVE)["total"] == baseline
    f.observe(token, NATIVE, native)
    assert f.history(token, NATIVE)["total"] == baseline + 1
    f.stop_backend()
    assert f.original_history() == origin

    legacy_dump = f.source_dump()
    f.start_backend(pause=True)
    token = f.login()
    assert f.history(token, NATIVE)["total"] == baseline
    abandoned = str(uuid.UUID(f.upload(token, legacy_dump)))
    until(marker.exists, "NetWatch worker reached pg_restore")
    docker("rm", "-f", f.server)
    marker.unlink()
    f.start_backend()
    status = f.api(f"/backup/netwatch/{abandoned}", f.login())
    assert status["phase"] == "failed" and status["error_code"] == "RESTORE_INTERRUPTED"
    abandoned_suffix = uuid.UUID(abandoned).hex
    assert f.sql(f"SELECT count(*) FROM pg_database WHERE datname IN ('appmon_restore_legacy_{abandoned_suffix}','appmon_restore_ui_{abandoned_suffix}')") == "0"
    abandoned_files = f.root / "netwatch-restore" / abandoned
    assert not (abandoned_files / "work").exists() and not (abandoned_files / "upload.dump").exists()
    assert not (abandoned_files.parent / "pending.json").exists()
    assert not f.pointer().exists() and f.original_history() == origin

    if REQUIRE_AUDIT:
        events = [e for e in f.audits() if e["object_id"] == abandoned]
        stage = next(e for e in events if e["action"] == "backup.netwatch.stage")
        assert stage["details"]["outcome"] == "failed" and stage["details"]["error_code"] == "RESTORE_INTERRUPTED"
        assert stage["actor"] == "fixture-native" and stage["created_at"]
        f.api("/backup/netwatch", f.login(), b"synthetic-sensitive-upload-body", {
            "X-Backup-Filename": "synthetic-sensitive-filename.dump",
            "X-Backup-Trusted": "true",
        }, expected=400)
        broken = str(uuid.UUID(f.upload(f.login(), b"PGDMPsynthetic-sensitive-upload-body")))
        pending_path = f.root / "netwatch-restore" / "pending.json"
        until(lambda: not pending_path.exists(), "invalid archive worker exits and releases its reservation")
        broken_stage = next(e for e in f.audits() if e["object_id"] == broken and e["action"] == "backup.netwatch.stage")
        assert broken_stage["details"]["outcome"] == "failed"
        assert broken_stage["details"]["error_code"] == "RESTORE_WORKER_FAILED"
        discarded = str(uuid.UUID(f.upload(f.login(), legacy_dump)))
        wait_for_staging(f, f.login(), discarded)
        removed = f.api(f"/backup/netwatch/{discarded}/discard", f.login(), {})
        assert removed["phase"] == "cancelled"
        discard = [e for e in f.audits() if e["object_id"] == discarded and e["action"] == "backup.netwatch.discard"]
        assert [e["details"]["outcome"] for e in discard] == ["started", "succeeded"]
        assert discard[-1]["actor"] == "fixture-native" and discard[-1]["details"]["changed"]["phase"] == "cancelled"
    token = f.login()
    job = str(uuid.UUID(f.upload(token, legacy_dump)))

    ready = wait_for_staging(f, token, job)
    restored = ready["result"]
    target = "appmon_restore_ui_" + uuid.UUID(job).hex
    assert restored["database"] == target and restored["history_rows"] == 2
    assert restored["history_content_verified"] is True and restored["compressed_history_rows"] == 1
    assert not f.pointer().exists() and f.original_history() == origin
    assert f.sql("SELECT to_char(added_at AT TIME ZONE 'UTC','HH24:MI') FROM monitored_domains", target) == "01:00"
    assert f.sql("SELECT count(*) FROM alert_outbox WHERE import_hold", target) == "1"
    f.api(f"/backup/netwatch/{job}/activate", token, {"confirmed": False}, expected=422)
    assert not f.pointer().exists()
    sessions_status, _ = f.api("/auth/sessions", token, expected=None)
    if sessions_status == 200:
        activation = f.api(f"/backup/netwatch/{job}/activate", token, {"confirmed": True}, expected=403)
        assert activation["code"] == "REAUTH_REQUIRED" and not f.pointer().exists()
        f.api("/auth/reauthenticate", token,
              {"password": f.login_password, "mfa_code": f.recovery_codes[token].pop()}, expected=204)
    f.api(f"/backup/netwatch/{job}/activate", token, {"confirmed": True}, expected=202)
    assert docker("wait", f.server).stdout.strip() == b"0"
    docker("rm", f.server)
    chosen = json.loads(f.pointer().read_text())
    assert chosen["database"] == target and chosen["previous_database"] == original
    f.start_backend(restore_id=job)
    if REQUIRE_AUDIT:
        origin_events = [e for e in f.audits() if e["object_id"] == job]
        for action, outcomes in [("upload", ["accepted"]), ("stage", ["succeeded"]),
                                 ("activate", ["rejected", "denied", "prepared"])]:
            entries = [e for e in origin_events if e["action"] == "backup.netwatch." + action]
            assert [e["details"]["outcome"] for e in entries] == outcomes
            assert all(e["actor"] == "fixture-native" and e["created_at"] for e in entries)
        completed = [e for e in f.audits(target) if e["action"] == "backup.netwatch.complete" and e["object_id"] == job]
        assert len(completed) == 1 and completed[0]["actor"] == "fixture-native"
        assert completed[0]["details"]["changed"]["active_database"] == target
        network = next(e for e in f.audits(target) if e["action"] == "config.network_policy" and e["details"].get("restore_id") == job)
        assert network["details"]["changed"]["private_target_allowlist"]["added"] == 2
        logged = json.dumps(f.audits() + f.audits(native) + f.audits(target))
        for secret in (f.login_password, token, "synthetic-sensitive-upload-body",
                       "synthetic-sensitive-filename.dump", "netwatch-backup-20250102-120000.dump",
                       "172.16.0.0/12", "$2b$"):
            assert secret not in logged
    f.api("/auth/me", token, expected=401)
    assert f.sql("SELECT username||':'||role||':'||is_active FROM users ORDER BY username", target).splitlines() == [
        "fixture-disabled:user:false",
        "fixture-legacy:admin:true",
        "fixture-operator:user:true",
        "fixture-unknown-role:user:false",
    ]
    operator = f.api("/auth/login", payload={"username": "fixture-operator", "password": f.login_password})
    assert operator["role"] == "user"
    operator_token = operator["access_token"]
    assert f.history(operator_token, LEGACY)["total"] == 2
    for endpoint in ("/auth/users", "/backup", "/backup/netwatch", "/check/" + LEGACY):
        f.api(endpoint, operator_token, expected=403)
    for username in ("fixture-disabled", "fixture-unknown-role"):
        f.api("/auth/login", payload={"username": username, "password": f.login_password}, expected=401)
    legacy_token = f.login("fixture-legacy")
    assert f.api(f"/backup/netwatch/{job}", legacy_token)["phase"] == "completed"
    history = f.history(legacy_token, LEGACY)
    assert history["total"] == 2
    assert {record["id"] for record in history["results"]} == {101, 102}
    f.observe(legacy_token, LEGACY, target)
    assert f.history(legacy_token, LEGACY)["total"] == 3
    assert f.sql("SELECT max(id) FROM check_history", target) not in {"101", "102"}
    f.stop_backend()

    if REQUIRE_AUDIT:
        # Simulate a retry after audit committed but before the pending receipt was removed.
        pending_path = f.root / "netwatch-restore" / "pending.json"
        pending_path.write_text(json.dumps({"job_id": job}))
        f.start_backend(restore_id=job)
        f.stop_backend()
        assert not pending_path.exists()
        assert sum(e["action"] == "backup.netwatch.complete" and e["object_id"] == job for e in f.audits(target)) == 1
        assert sum(e["action"] == "backup.netwatch.stage" and e["object_id"] == job for e in f.audits()) == 1

    # The prior selection had no pointer. Quiesce before restoring that selection.
    docker("run", "--pull", "never", "--platform", "linux/amd64", "--rm", "--network", "none",
           "--user", "0:0", "--mount", f"type=bind,src={f.root},dst=/archive",
           "--entrypoint", "/bin/sh", BACKEND_IMAGE, "-c",
           "mv /archive/ui-active-database.json /archive/fixture-activation-receipt.json"
           " && test ! -e /archive/ui-active-database.json")
    f.start_backend()
    f.api("/auth/me", legacy_token, expected=401)
    assert f.history(f.login(), NATIVE)["total"] == baseline
    assert f.original_history() == origin
    assert f.sql("SELECT count(*) FROM check_history", target) == "3"
    assert f.sql("SELECT count(*) FROM check_history", native) == str(baseline + 1)
    print(json.dumps({"native_baseline": baseline, "native_new_observation": 1, "native_interrupted": True,
                      "netwatch_imported": 2, "netwatch_compressed": 1, "netwatch_new_observation": 1,
                      "netwatch_interrupted_cleaned": True, "activation_verified": True,
                      "rollback_verified": True, "audit_verified": REQUIRE_AUDIT,
                      "network_policy_verified": REQUIRE_NETWORK_POLICY}))


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="appmon-be20-") as temporary:
        fixture = Fixture(Path(temporary))
        try:
            fixture.start()
            drill(fixture)
        finally:
            fixture.clean()
