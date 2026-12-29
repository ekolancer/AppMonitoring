"""Verify an enrolled administrator across a backend upgrade on disposable volumes."""
import os
import runpy
import tempfile
from pathlib import Path

module = runpy.run_path(str(Path(__file__).with_name("compose-isolation-fixture.py")))
previous = os.environ["APPMON_MFA_PREVIOUS_BACKEND"]
candidate = os.environ["APPMON_COMPOSE_FIXTURE_BACKEND"]
assert candidate != previous
with tempfile.TemporaryDirectory(prefix="appmon-mfa-upgrade-") as directory:
    app = module["ComposeFixture"](Path(directory), roles=False, previous=None)
    overlay = app.overlay.read_text()
    try:
        app.overlay.write_text(overlay.replace(candidate, previous))
        app.up()
        password = app.compose("run", "--rm", "--no-deps", "-T", "config-init",
                               "initial-admin-password").stdout.decode().strip()
        seed = app.maintenance("mfa-enroll", "admin")["setup_key"]
        session = app.login("admin", password, module["restore"].fixture_totp(seed))
        assert len(session["recovery_codes"]) == 8
        before = app.sql("SELECT seed_envelope FROM admin_mfa WHERE enrolled_at IS NOT NULL")
        assert before
        app.overlay.write_text(overlay)
        app.up(force=True)
        assert app.sql("SELECT seed_envelope FROM admin_mfa WHERE enrolled_at IS NOT NULL") == before
        assert app.request("/auth/sessions", session["access_token"])["mfa_enabled"]
        creds = {"username": "admin", "password": password}
        assert app.request("/auth/login", payload=creds, expected=403)["code"] == "MFA_CODE_REQUIRED"
        code = session["recovery_codes"][0]
        assert app.login("admin", password, code)["mfa_enabled"]
        assert app.request("/auth/login", payload=creds | {"mfa_code": code}, expected=403)["code"] == "MFA_CODE_INVALID"
        print("PASS preserved seed, session, mandatory second factor and one-time recovery")
    finally:
        app.compose("down", "--volumes", "--remove-orphans", check=False)
