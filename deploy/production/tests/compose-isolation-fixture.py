"""Verify resource and privilege limits through disposable Compose projects."""
import argparse
import base64
import importlib.util
import json
import os
import re
from pathlib import Path
import secrets
import subprocess
import tempfile
from urllib.error import HTTPError, URLError
from urllib.request import Request, urlopen
import uuid


ROOT = Path(__file__).resolve().parents[3]
spec = importlib.util.spec_from_file_location(
    "restore_fixture", Path(__file__).with_name("restore-roundtrip-fixture.py")
)
restore = importlib.util.module_from_spec(spec)
spec.loader.exec_module(restore)


class ComposeFixture:
    def __init__(self, directory, roles, previous):
        self.project = "appmon-sec12-" + uuid.uuid4().hex[:12]
        self.roles = roles
        self.previous = previous
        if previous:
            self.validate_previous(previous)
        self.legacy_volumes = set()
        self.directory = directory
        self.overlay = directory / "images.yaml"
        images = {
            "backend": os.environ.get("APPMON_COMPOSE_FIXTURE_BACKEND", "appmon-repo-backend:local"),
            "frontend": os.environ.get("APPMON_COMPOSE_FIXTURE_FRONTEND", "appmon-repo-frontend:local"),
            "db": os.environ.get("APPMON_COMPOSE_FIXTURE_DATABASE", "appmon-repo-db:local"),
        }
        services = {name: images["backend"] for name in ("config-init", "setup", "maintenance")}
        if roles:
            services["recovery"] = images["backend"]
        services.update(images)
        lines = ["services:"]
        for name, image in services.items():
            lines.extend([f"  {name}:", f"    image: {json.dumps(image)}"])
            if name == "frontend":
                lines.extend(["    ports: !override", '      - "127.0.0.1::8080"'])
        self.overlay.write_text("\n".join(lines) + "\n")
        self.env = directory / "fixture.env"
        self.env.write_text(
            f"APPMON_DB_ROLE_DIR={directory}\nAPPMON_ROLE_CONFIG_VOLUME={self.project}_runtime\n"
        )
        self.port = None

    @staticmethod
    def validate_previous(path):
        text = path.read_text()
        start = text.index("{")
        config = json.loads(text[start:])
        assert set(config) <= {"name", "services", "volumes"}
        assert config["volumes"] == {"database": {}, "backups": {}, "configuration": {}}
        assert set(config["services"]) == {"db", "backend", "frontend", "setup", "config-init", "maintenance"}
        for service in config["services"].values():
            assert not {"container_name", "network_mode", "volumes_from", "extends", "external_links"} & service.keys()
            for mount in service.get("volumes", []):
                assert isinstance(mount, str) and mount.split(":", 1)[0] in config["volumes"]

    def compose(self, *args, old=False, data=None, check=True):
        base = self.previous if old else ROOT / "compose.yaml"
        files = ["-f", str(base)]
        if self.roles:
            files.extend(["-f", str(ROOT / "compose.database-roles.yaml")])
        env = {key: value for key, value in os.environ.items()
               if not key.startswith(("COMPOSE_", "APPMON_"))}
        result = subprocess.run(
            ["docker", "compose", "--project-directory", str(ROOT), "--env-file", str(self.env),
             "-p", self.project, *files, "-f", str(self.overlay), *args],
            env=env, input=data, capture_output=True, timeout=120,
        )
        if check and result.returncode:
            raise RuntimeError(f"Compose {args[0]} failed: {result.stderr.decode(errors='replace')}")
        return result

    def sql(self, statement, database="appmon"):
        return self.compose("exec", "-T", "db", "psql", "-XqAt", "-v", "ON_ERROR_STOP=1",
                            "-U", "appmon", "-d", database, data=statement.encode()).stdout.decode().strip()

    def maintenance(self, *args):
        result = self.compose("run", "--rm", "--no-deps", "-T", "maintenance", "configured", *args)
        return json.loads(result.stdout.decode().strip().splitlines()[-1])

    def up(self, old=False, force=False, renew_anonymous=False):
        flags = ["--force-recreate"] if force else []
        if renew_anonymous:
            flags.append("--renew-anon-volumes")
        self.compose("up", "-d", "--no-build", "--wait", "--wait-timeout", "75", *flags, old=old)
        address = self.compose("port", "frontend", "8080", old=old).stdout.decode().strip()
        self.port = int(address.rsplit(":", 1)[1])

    def request(self, path, token=None, payload=None, headers=None, expected=200):
        arguments = dict(headers or {})
        if token:
            arguments["Authorization"] = f"Bearer {token}"
        if payload is not None and not isinstance(payload, bytes):
            arguments["Content-Type"] = "application/json"
            payload = json.dumps(payload).encode()
        request = Request(f"http://127.0.0.1:{self.port}/api{path}", data=payload, headers=arguments)
        try:
            response = urlopen(request, timeout=8)
        except HTTPError as error:
            response = error
        with response:
            body = response.read()
            assert response.code == expected, (path, response.code)
            return json.loads(body) if body else None

    def login(self, username, password, code):
        return self.request("/auth/login", payload={"username": username, "password": password,
                                                   "mfa_code": code})

    def inspect(self, service, old=False):
        identifier = self.compose("ps", "-aq", service, old=old).stdout.decode().strip()
        return json.loads(restore.docker("inspect", identifier).stdout)[0]

    def fingerprint(self):
        return self.compose("exec", "-T", "backend", "sha256sum",
                            "/run/appmon/credentials/runtime.env").stdout.decode().split()[0]

    def provision_roles(self):
        passwords = {role: secrets.token_hex(24) for role in ("runtime", "migrator", "recovery")}
        files = {
            "postgres-password": secrets.token_hex(24),
            "runtime.env": (
                f"DATABASE_URL=postgres://appmon_runtime:{passwords['runtime']}@db:5432/appmon\n"
                f"JWT_SIGNING_KEYS_JSON={json.dumps({'fixture': base64.b64encode(secrets.token_bytes(32)).decode()})}\n"
                "JWT_ACTIVE_KID=fixture\n"
                f"CONFIG_MASTER_KEY_B64={base64.b64encode(secrets.token_bytes(32)).decode()}\n"
                "CONFIG_MASTER_KEY_ID=fixture\nAPPMON_BACKUPS_ENABLED=true\n"
                "BIND_ADDR=0.0.0.0:8000\n"
            ),
            "migration-url": f"postgres://appmon_migrator:{passwords['migrator']}@db:5432/appmon",
            "recovery-url": f"postgres://appmon_recovery:{passwords['recovery']}@db:5432/postgres",
        }
        for name, text in files.items():
            path = self.directory / name
            path.write_text(text)
            path.chmod(0o444)
        self.compose("run", "--rm", "--no-deps", "-T", "-v",
                     f"{self.directory / 'runtime.env'}:/input/runtime.env:ro",
                     "config-init", "import-config", "/input/runtime.env")
        self.compose("up", "-d", "--no-build", "--wait", "--wait-timeout", "75", "db")
        migrations = ROOT / "deploy/production/database"
        self.sql((migrations / "provision-roles.sql").read_text())
        self.sql((migrations / "provision-restore-template.sql").read_text(), "appmon_restore_template")
        self.sql("\n".join(f"ALTER ROLE appmon_{role} PASSWORD '{password}';"
                           for role, password in passwords.items()), "postgres")

    @staticmethod
    def assert_closed_data_mount(config):
        assert any(item["Type"] == "tmpfs" and item["Target"] == "/var/lib/postgresql/data"
                   and item["ReadOnly"] for item in config.get("Mounts") or [])

    def policy(self):
        expected = {"backend": 128, "frontend": 64, "db": 256, "config-init": 32, "setup": 64}
        if self.roles:
            expected["recovery"] = 128
        for service, limit in expected.items():
            container = self.inspect(service)
            config = container["HostConfig"]
            caps = {cap.removeprefix("CAP_") for cap in config["CapAdd"] or []}
            assert config["ReadonlyRootfs"] and not config["Privileged"], service
            assert config["PidsLimit"] == limit and config["Memory"] > 0 and config["NanoCpus"] > 0, service
            assert "no-new-privileges:true" in config["SecurityOpt"], service
            assert "ALL" in config["CapDrop"], service
            expected_caps = {
                "config-init": {"CHOWN", "DAC_OVERRIDE"},
                "db": {"CHOWN", "DAC_OVERRIDE", "FOWNER", "SETGID", "SETUID"},
            }.get(service, set())
            assert caps == expected_caps, (service, caps)
            mounts = {mount["Destination"]: mount["RW"] for mount in container["Mounts"]
                      if mount["Type"] != "tmpfs"}
            assert "/var/run/docker.sock" not in mounts
            expected_mounts = {
                "backend": {"/run/appmon": False, "/var/lib/appmon/backups": True},
                "frontend": {},
                "config-init": {"/run/appmon": True, "/var/lib/appmon/backups": True},
                "setup": {"/run/appmon": False, "/var/lib/appmon/backups": False},
                "recovery": {"/run/appmon": False, "/var/lib/appmon/backups": True,
                             "/run/appmon-db/recovery-url": False},
                "db": {
                    "/var/lib/postgresql/data": True,
                    ("/run/appmon-db/postgres-password" if self.roles else "/run/appmon"): False,
                },
            }[service]
            if self.roles and service == "setup":
                expected_mounts["/run/appmon-db/migration-url"] = False
            assert mounts == expected_mounts, (service, mounts)
            if service in {"backend", "config-init", "setup", "recovery"}:
                self.assert_closed_data_mount(config)
            if service == "db":
                assert config["ShmSize"] == 128 * 1024 * 1024
            if service in {"backend", "frontend", "db", "recovery"}:
                values = self.compose("exec", "-T", service, "cat", "/proc/1/status").stdout.decode()
                status = dict(line.split(":", 1) for line in values.splitlines() if ":" in line)
                assert int(status["Uid"].split()[1]) != 0, service
                assert int(status["CapEff"].strip(), 16) == 0 and status["NoNewPrivs"].strip() == "1", service
                denied = self.compose("exec", "-T", service, "touch", "/appmon-sec12-denied", check=False)
                assert denied.returncode != 0 and b"read-only" in denied.stderr.lower(), service
                self.compose("exec", "-T", service, "sh", "-ec", "touch /tmp/sec12; rm /tmp/sec12")
                if service in {"backend", "recovery"}:
                    denied = self.compose("exec", "-T", service, "touch",
                                          "/var/lib/postgresql/data/sec12", check=False)
                    assert denied.returncode != 0 and b"read-only" in denied.stderr.lower(), service
                for controllers, setting, bound in (
                    ("/sys/fs/cgroup/pids.max /sys/fs/cgroup/pids/pids.max", "pids", limit),
                    ("/sys/fs/cgroup/memory.max /sys/fs/cgroup/memory/memory.limit_in_bytes",
                     "memory", config["Memory"]),
                ):
                    value = self.compose("exec", "-T", service, "sh", "-ec",
                                         'for file; do if test -r "$file"; then cat "$file"; exit; fi; done; exit 1',
                                         "check-limit", *controllers.split()).stdout.decode().strip()
                    assert int(value) == bound, (service, setting, value)

        created = self.compose("run", "--rm", "--no-deps", "-d", "--entrypoint", "sleep",
                               "maintenance", "30").stdout.decode().strip()
        try:
            maintenance = json.loads(restore.docker("inspect", created).stdout)[0]
            config = maintenance["HostConfig"]
            assert config["PidsLimit"] == 128 and config["ReadonlyRootfs"]
            assert config["Memory"] > 0 and config["NanoCpus"] > 0
            assert "ALL" in config["CapDrop"] and "no-new-privileges:true" in config["SecurityOpt"]
            assert maintenance["Config"]["User"] == "65532:65532"
            self.assert_closed_data_mount(config)
            mounts = {mount["Destination"]: mount["RW"] for mount in maintenance["Mounts"]
                      if mount["Type"] != "tmpfs"}
            expected = {"/run/appmon": False, "/var/lib/appmon/backups": True}
            if self.roles:
                expected["/run/appmon-db/recovery-url"] = False
            assert mounts == expected, mounts
        finally:
            restore.docker("rm", "-f", created, check=False)

    def legacy_dump(self):
        self.sql("CREATE DATABASE sec12_legacy TEMPLATE template0;", "postgres")
        password_hash = self.sql("SELECT password_hash FROM users WHERE username='admin'")
        assert password_hash.startswith("$2") and "'" not in password_hash
        self.sql(restore.legacy_schema() + f"""
          CREATE EXTENSION IF NOT EXISTS timescaledb;
          SELECT create_hypertable('check_history','checked_at',chunk_time_interval=>interval '1 day');
          INSERT INTO users(username,password_hash,role,is_active)
          VALUES('sec12-legacy','{password_hash}','admin',true);
          INSERT INTO monitored_domains(domain,added_at,is_public,is_active,in_use)
          VALUES('sec12-legacy.invalid','2025-01-01 08:00',true,true,false);
          INSERT INTO check_history(id,domain,checked_at,http_online,http_status_code)
          VALUES(101,'sec12-legacy.invalid','2025-01-01 00:30 UTC',true,200);
          ALTER TABLE check_history SET(timescaledb.compress,timescaledb.compress_orderby='checked_at DESC',
                                       timescaledb.compress_segmentby='domain');
          SELECT compress_chunk(c) FROM show_chunks('check_history') c;
        """, "sec12_legacy")
        return self.compose("exec", "-T", "db", "pg_dump", "-U", "appmon", "--no-owner",
                            "--no-privileges", "--format=custom", "sec12_legacy").stdout

    def check(self):
        if self.roles:
            self.provision_roles()
        self.up(old=bool(self.previous))
        if self.previous:
            for service in ("config-init", "setup", "backend"):
                for mount in self.inspect(service, old=True)["Mounts"]:
                    if (mount["Type"] == "volume" and mount["Destination"] == "/var/lib/postgresql/data"
                            and re.fullmatch(r"[0-9a-f]{64}", mount["Name"])):
                        self.legacy_volumes.add(mount["Name"])
        fingerprint = self.fingerprint()
        self.compose("exec", "-T", "backend", "sh", "-ec",
                     "printf sec12 > /var/lib/appmon/backups/sec12-marker")
        self.sql("INSERT INTO check_history(domain,checked_at,http_online,http_status_code) "
                 "VALUES('sec12-original.invalid',now(),true,200)")
        password = self.compose("run", "--rm", "--no-deps", "-T", "config-init",
                                "initial-admin-password").stdout.decode().strip()
        seed = self.maintenance("mfa-enroll", "admin")["setup_key"]
        login = self.login("admin", password, restore.fixture_totp(seed))
        assert self.request("/health/ready")["status"] == "ready"

        self.up(force=True, renew_anonymous=bool(self.previous))
        self.policy()
        marker = self.compose("exec", "-T", "backend", "cat",
                              "/var/lib/appmon/backups/sec12-marker").stdout.decode()
        assert marker == "sec12"
        assert self.fingerprint() == fingerprint
        assert self.sql("SELECT count(*) FROM check_history WHERE domain='sec12-original.invalid'") == "1"
        session = self.login("admin", password, login["recovery_codes"].pop())
        token = session["access_token"]

        self.compose("stop", "frontend", "backend")
        archive = self.maintenance("backup-create")["file"]
        assert self.maintenance("backup-verify", archive)["valid"]
        native = self.maintenance("backup-restore", archive, "appmon_restore_sec12", "--trusted-archive")
        assert native["table_counts_and_checksums_match"] and native["sequences_verified"]
        assert self.sql("SELECT count(*) FROM check_history", "appmon_restore_sec12") == "1"
        self.up()

        # The active database is unchanged by native restore.
        self.request("/auth/reauthenticate", token,
                     {"password": password, "mfa_code": login["recovery_codes"].pop()}, expected=204)
        job = self.request("/backup/netwatch", token, self.legacy_dump(),
                           {"Content-Type": "application/octet-stream", "X-Backup-Trusted": "true",
                            "X-Backup-Filename": "netwatch-backup-20250102-120000.dump"}, expected=202)["job_id"]

        def staged():
            status = self.request(f"/backup/netwatch/{job}", token)
            assert status["phase"] != "failed", status.get("error_code")
            return status.get("result") if status["phase"] == "ready" else None

        result = restore.until(staged, "NetWatch verified under Compose limits", timeout=60)
        assert result["history_rows"] == result["compressed_history_rows"] == 1
        self.request(f"/backup/netwatch/{job}/activate", token, {"confirmed": True}, expected=202)

        def activated():
            try:
                return self.request("/health/ready")["restore_id"] == job
            except (URLError, AssertionError):
                return False

        restore.until(activated, "backend restarted onto verified NetWatch history", timeout=60)
        target = "appmon_restore_ui_" + uuid.UUID(job).hex
        assert self.sql("SELECT count(*) FROM check_history", target) == "1"
        assert self.sql("SELECT count(*) FROM check_history WHERE domain='sec12-original.invalid'") == "1"
        if self.roles:
            assert self.sql(f"SELECT datdba::regrole FROM pg_database WHERE datname='{target}'",
                            "postgres") == "appmon_database_owner"
        self.up(force=True)
        assert self.request("/health/ready")["restore_id"] == job
        assert self.fingerprint() == fingerprint
        print(json.dumps({"separate_roles": self.roles, "cold_start": True,
                          "updated_from_previous_compose": bool(self.previous), "recreated": True,
                          "least_privilege_and_limits": True, "native_restore": True,
                          "netwatch_compressed_and_activated": True}), flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--roles", action="store_true")
    parser.add_argument("--previous-compose", type=Path)
    args = parser.parse_args()
    if args.roles and args.previous_compose:
        parser.error("--previous-compose is only used for the base deployment")
    with tempfile.TemporaryDirectory(prefix="appmon-sec12-") as directory:
        fixture = ComposeFixture(Path(directory), args.roles, args.previous_compose)
        try:
            fixture.check()
        finally:
            fixture.compose("down", "--volumes", "--remove-orphans", check=False)
            if fixture.legacy_volumes:
                restore.docker("volume", "rm", *sorted(fixture.legacy_volumes), check=False)
