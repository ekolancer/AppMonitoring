"""Run browser permission and recovery checks against a real disposable Compose backend."""
import importlib.util
import json
from pathlib import Path
import subprocess
import tempfile


spec = importlib.util.spec_from_file_location(
    "compose_fixture", Path(__file__).with_name("compose-isolation-fixture.py")
)
compose_fixture = importlib.util.module_from_spec(spec)
spec.loader.exec_module(compose_fixture)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="appmon-phase2-browser-") as directory:
        fixture = compose_fixture.ComposeFixture(Path(directory), roles=False, previous=None)
        try:
            fixture.up()
            fixture.sql(
                "INSERT INTO users(username,password_hash,role,is_active) "
                "SELECT 'phase2-operator',password_hash,'user',true FROM users WHERE username='admin'"
            )
            password = fixture.compose("run", "--rm", "--no-deps", "-T", "config-init",
                                       "initial-admin-password").stdout.decode().strip()
            seed = fixture.maintenance("mfa-enroll", "admin")["setup_key"]
            result = subprocess.run(
                ["node", str(Path(__file__).with_name("phase2-browser.cjs"))],
                input=json.dumps({"origin": f"http://127.0.0.1:{fixture.port}", "password": password,
                                  "totp": compose_fixture.restore.fixture_totp(seed)}),
                text=True,
                timeout=120,
            )
            result.check_returncode()
            audits = json.loads(fixture.sql(
                "SELECT COALESCE(json_agg(to_jsonb(a)),'[]') FROM audit_events a "
                "WHERE action='auth.revoke_all_sessions'"
            ))
            assert all(row["actor"] == row["object_id"] == "admin" and row["created_at"] for row in audits)
            assert [row["details"]["outcome"] for row in audits].count("denied") == 1
            succeeded, = [row for row in audits if row["details"]["outcome"] == "succeeded"]
            assert succeeded["details"]["changed"]["sessions_revoked"] == 2
            assert password not in json.dumps(audits) and seed not in json.dumps(audits)
            for service in ("backend", "frontend"):
                logs = fixture.compose("logs", "--no-color", service)
                assert password.encode() not in logs.stdout + logs.stderr
                assert seed.encode() not in logs.stdout + logs.stderr
        finally:
            fixture.compose("down", "--volumes", "--remove-orphans", check=False)
