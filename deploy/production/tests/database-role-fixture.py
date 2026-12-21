"""Check database role separation, runtime, and both recovery paths on disposable PostgreSQL."""
import importlib.util
import json
from pathlib import Path
import secrets
import tempfile
import uuid


def fixture_module():
    path = Path(__file__).with_name("restore-roundtrip-fixture.py")
    spec = importlib.util.spec_from_file_location("restore_fixture", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


restore = fixture_module()
SOURCE = "phase3_be20_original"
NATIVE = "appmon_restore_sec09_native"


class RoleFixture(restore.Fixture):
    def __init__(self, root):
        archive = root / "archive"
        archive.mkdir()
        super().__init__(archive, label="sec09")
        self.roles = root / "roles"
        self.roles.mkdir(mode=0o700)
        self.environment = root / "fixture.env"
        self.configuration = root / "configuration"
        (self.configuration / "credentials").mkdir(parents=True)
        self.principal = "fixture"
        self.role_passwords = {f"appmon_{role}": secrets.token_hex(24)
                               for role in ("runtime", "migrator", "recovery")}
        self.worker = self.prefix + "-recovery"

    def role_mount(self, role):
        variable = f"APPMON_{role.upper()}_DATABASE_URL_FILE"
        path = f"/run/appmon-db/{role}-url"
        return ["--mount", f"type=bind,src={self.roles / (role + '-url')},dst={path},readonly",
                "-e", f"{variable}={path}"]

    def cli(self, *args, database=SOURCE):
        container_args = self.command_args(database)
        if args[0] in {"setup-production", "storage-policy"}:
            runtime_config = self.configuration / "credentials" / "runtime.env"
            runtime_config.write_text(self.environment.read_text())
            runtime_config.chmod(0o600)
            container_args += self.role_mount("migration") + [
                "--mount", f"type=bind,src={self.configuration},dst=/run/appmon,readonly",
            ]
            args = ("configured", *args)
        result = restore.docker("run", "--pull", "never", "--rm", *container_args,
                                "-e", "APPMON_MAINTENANCE=1", restore.BACKEND_IMAGE, *args, check=False)
        if result.returncode:
            raise AssertionError((args[0], result.stdout.decode(errors="replace")))
        return result.stdout.decode()

    def command_args(self, database, pause=False):
        args = super().command_args(database, pause)
        if self.principal != "fixture":
            password = self.role_passwords[self.principal]
            values = self.env | {"DATABASE_URL": f"postgres://{self.principal}:{password}@db/{database}"}
            self.environment.write_text("".join(f"{key}={value}\n" for key, value in values.items()))
        return args

    def role_sql(self, principal, sql, database=SOURCE, denied=False):
        command = ["psql", "-X", "-qAt", "-v", "ON_ERROR_STOP=1", "-h", "127.0.0.1",
                   "-U", principal, "-d", database]
        result = restore.docker("exec", "-i", "-e", f"PGPASSWORD={self.role_passwords[principal]}",
                                self.database, *command, data=sql.encode(), check=False)
        if denied:
            assert result.returncode != 0, (principal, sql)
            assert b"permission denied" in result.stderr or b"must be owner" in result.stderr
            return ""
        assert result.returncode == 0, result.stderr.decode(errors="replace")
        return result.stdout.decode().strip()

    def start_recovery(self):
        restore.docker("run", "--pull", "never", "-d", "--name", self.worker,
                       *self.command_args(SOURCE), *self.role_mount("recovery"),
                       restore.BACKEND_IMAGE, "restore-service")

    def restore_native(self, archive, name):
        result = restore.docker("run", "--pull", "never", "--rm", *self.command_args(SOURCE),
                                "-e", "APPMON_MAINTENANCE=1",
                                *self.role_mount("recovery"),
                                restore.BACKEND_IMAGE, "backup-restore", archive, name, "--trusted-archive",
                                check=False)
        if result.returncode:
            raise AssertionError(("native recovery", result.stdout.decode(errors="replace")))
        return json.loads(result.stdout.decode().splitlines()[-1])

    def clean(self):
        restore.docker("rm", "-f", self.worker, check=False)
        super().clean()


def drill(fixture):
    f = fixture
    pg_restore = f.root / "pg" / "pg_restore"
    pg_restore.write_text(pg_restore.read_text().replace('exec /usr/lib/postgresql/16/bin/pg_restore "$@"',
                                                         'exec /usr/lib/postgresql/16/bin/pg_restore "$@" 2>>/archive/pg-restore.log'))
    f.start()
    f.cli("migrate")
    f.cli("bootstrap-admin")
    sql_root = restore.REPO / "deploy/production/database"
    # This starts with objects owned by the original Compose administrator, as on upgrade.
    f.sql((sql_root / "provision-roles.sql").read_text())
    f.sql((sql_root / "provision-restore-template.sql").read_text(), "appmon_restore_template")
    f.sql("\n".join(f"ALTER ROLE {role} PASSWORD '{password}';"
                    for role, password in f.role_passwords.items()))
    path = f.roles / "recovery-url"
    path.touch(mode=0o600)
    path.write_text(f"postgres://appmon_recovery:{f.role_passwords['appmon_recovery']}@db/postgres")
    path = f.roles / "migration-url"
    path.touch(mode=0o600)
    path.write_text(f"postgres://appmon_migrator:{f.role_passwords['appmon_migrator']}@db/{SOURCE}")
    f.principal = "appmon_runtime"
    f.role_sql("appmon_migrator", "BEGIN;\n" +
               (restore.REPO / "backend/src/runtime-grants.sql").read_text() + "\nROLLBACK;")
    f.cli("setup-production")
    f.cli("setup-production")
    assert json.loads(f.cli("storage-policy", "--disable").splitlines()[-1])["raw_retention_days"] is None
    assert f.sql("SELECT proowner::regrole FROM pg_proc WHERE oid="
                 "'public.mark_monitor_result_change(text)'::regprocedure") == "appmon_migrator"
    policy = {"private_target_allowlist": [
        {"host": host, "cidrs": ["172.16.0.0/12", "192.168.0.0/16", "10.0.0.0/8"],
         "ports": [80, 443], "schemes": ["http", "https"]} for host in [restore.NATIVE, restore.LEGACY]
    ]}
    f.sql(f"""
INSERT INTO app_config(key,value) VALUES('network_policy','{json.dumps(policy)}');
INSERT INTO monitored_domains(domain,added_at,in_use,allow_http_fallback)
VALUES('{restore.NATIVE}',now(),false,true);
""")
    f.role_sql("appmon_runtime", "UPDATE alerts_webshield SET acknowledged=true, "
               "acknowledged_by='fixture', acknowledged_at=now() WHERE false")
    for statement in ["CREATE TABLE forbidden_table(id int)", "CREATE DATABASE role_boundary",
                      "CREATE ROLE role_boundary", "ALTER TABLE users ADD COLUMN forbidden int",
                      "UPDATE _sqlx_migrations SET success=false", "DELETE FROM audit_events",
                      "UPDATE alerts_webshield SET scan_result_id=NULL WHERE false",
                      "UPDATE analytics_storage_state SET retention_enabled=true WHERE false",
                      "SET ROLE appmon_migrator", "SET ROLE appmon_recovery"]:
        f.role_sql("appmon_runtime", statement, denied=True)
    for statement in ["CREATE DATABASE role_boundary", "CREATE ROLE role_boundary"]:
        f.role_sql("appmon_migrator", statement, denied=True)
    f.role_sql("appmon_recovery", "SELECT count(*) FROM users", denied=True)
    f.role_sql("appmon_recovery", f"SET ROLE appmon_migrator;\nDROP DATABASE {SOURCE};", "postgres", denied=True)
    for statement in ["CREATE ROLE role_boundary", "ALTER ROLE appmon_recovery SUPERUSER"]:
        f.role_sql("appmon_recovery", statement, "postgres", denied=True)
    assert f.sql("SELECT bool_and(NOT rolsuper AND NOT rolcreaterole AND NOT rolbypassrls) "
                 "FROM pg_roles WHERE rolname IN ('appmon_runtime','appmon_migrator','appmon_recovery')") == "t"

    f.principal = "appmon_runtime"
    f.env["APPMON_SEPARATE_RECOVERY"] = "1"
    f.start_recovery()
    f.start_backend()
    token = f.login()
    f.observe(token, restore.NATIVE, SOURCE)
    f.api("/monitor/results/summary", token)
    f.api("/sla", token)
    f.api("/timeseries/refresh", token, {
        "start": "2025-01-01T00:00:00Z", "end": "2025-01-04T00:00:00Z",
    })
    assert f.request("/report/pdf", token)[0] == 200
    f.stop_backend()

    archive = json.loads(f.cli("backup-create").splitlines()[-1])
    report = f.restore_native(archive["file"], NATIVE)
    assert report["table_counts_and_checksums_match"] and report["sequences_verified"]
    f.start_backend(NATIVE)
    restored = f.login()
    assert f.history(restored, restore.NATIVE)["total"] == 1
    f.stop_backend()
    f.role_sql("appmon_runtime", "CREATE TABLE forbidden_table(id int)", NATIVE, denied=True)
    f.role_sql("appmon_recovery", f"SET ROLE appmon_migrator;\nDROP DATABASE {NATIVE};", "postgres", denied=True)

    source_dump = f.source_dump()
    f.start_backend()
    token = f.login()
    (f.root / "pause-restore").touch()
    abandoned = str(uuid.UUID(f.upload(token, source_dump)))
    restore.until(lambda: (f.root / "paused").exists(), "recovery worker inside pg_restore")
    restore.docker("rm", "-f", f.worker)
    (f.root / "paused").unlink()
    f.start_recovery()
    pending = f.root / "netwatch-restore" / "pending.json"
    restore.until(lambda: not pending.exists(), "recovery worker cleaned an interrupted restore")
    assert f.api(f"/backup/netwatch/{abandoned}", token)["error_code"] == "RESTORE_INTERRUPTED"
    suffix = uuid.UUID(abandoned).hex
    assert f.sql(f"SELECT count(*) FROM pg_database WHERE datname IN "
                 f"('appmon_restore_legacy_{suffix}','appmon_restore_ui_{suffix}')", "postgres") == "0"

    job = str(uuid.UUID(f.upload(token, source_dump)))

    def ready(job_id):
        candidate = f.api(f"/backup/netwatch/{job_id}", token)
        assert candidate["phase"] != "failed", (candidate.get("failed_step"), candidate.get("error_code"))
        return candidate if candidate["phase"] == "ready" else None

    restore.until(lambda: ready(job), "least-privilege NetWatch restoration", timeout=60)
    assert f.api(f"/backup/netwatch/{job}/discard", token, {})["phase"] == "cancelled"
    discarded = "appmon_restore_ui_" + uuid.UUID(job).hex
    assert f.sql(f"SELECT count(*) FROM pg_database WHERE datname='{discarded}'", "postgres") == "0"

    job = str(uuid.UUID(f.upload(token, source_dump)))
    restore.until(lambda: ready(job), "NetWatch restoration following discard", timeout=60)
    f.api("/auth/reauthenticate", token,
          {"password": f.login_password, "mfa_code": f.recovery_codes[token].pop()}, expected=204)
    f.api(f"/backup/netwatch/{job}/activate", token, {"confirmed": True}, expected=202)
    assert restore.docker("wait", f.server).stdout.strip() == b"0"
    restore.docker("rm", f.server)
    f.start_backend(restore_id=job)
    token = f.login("fixture-legacy")
    restore.until(lambda: f.api(f"/backup/netwatch/{job}", token)["phase"] == "completed", "activation receipt")
    assert f.history(token, restore.LEGACY)["total"] == 2
    target = "appmon_restore_ui_" + uuid.UUID(job).hex
    code, _, _ = f.request(f"/monitor/domains/{restore.LEGACY}", token,
                           {"allow_http_fallback": True}, method="PUT")
    assert code == 200, code
    f.observe(token, restore.LEGACY, target)
    f.role_sql("appmon_runtime", "CREATE TABLE forbidden_table(id int)", target, denied=True)
    print(json.dumps({"runtime_limited": True,"migration_without_superuser":True,
                      "recovery_without_superuser":True,"refresh_and_backup":True,
                      "native_restore":True,"netwatch_restart_cleanup":True,"netwatch_activate_and_discard":True}))


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="appmon-sec09-") as root:
        fixture = RoleFixture(Path(root))
        try:
            drill(fixture)
        except Exception:
            logs = restore.docker("logs", fixture.database, check=False).stderr.decode(errors="replace")
            for line in logs.splitlines():
                if "permission denied" in line or "must be owner" in line:
                    print(line)
            for output in (restore.docker("logs", fixture.worker, check=False).stdout,
                           restore.docker("logs", fixture.worker, check=False).stderr):
                for line in output.decode(errors="replace").splitlines():
                    if "row count differs" in line:
                        print(line)
            restore_log = fixture.root / "pg-restore.log"
            if restore_log.exists():
                for line in restore_log.read_text(errors="replace").splitlines():
                    if line.startswith("pg_restore: error:"):
                        print(line)
            raise
        finally:
            fixture.clean()
