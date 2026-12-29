"""Test MFA self-service without touching operator accounts or shared volumes."""
import json
import runpy
import subprocess
import tempfile
from pathlib import Path

here = Path(__file__).resolve().parent
Fixture = runpy.run_path(str(here / 'compose-isolation-fixture.py'))['ComposeFixture']
with tempfile.TemporaryDirectory(prefix="appmon-mfa-") as directory:
    app = Fixture(Path(directory), roles=False, previous=None)
    try:
        app.up()
        app.sql("INSERT INTO users(username,password_hash,role,is_active) "
                "SELECT 'reader',password_hash,'user',true FROM users WHERE username='admin'")
        password = app.compose("run", "--rm", "--no-deps", "-T", "config-init",
                               "initial-admin-password").stdout.decode().strip()
        subprocess.run(["node", str(here / "mfa-browser.cjs")], text=True, check=True,
                       input=json.dumps(dict(origin=f"http://127.0.0.1:{app.port}", password=password)),
                       timeout=140)
        assert app.sql("SELECT count(*) FROM admin_mfa") == "0"
        assert app.sql("SELECT count(*) FROM audit_events WHERE action IN "
                       "('auth.mfa.enable','auth.mfa.disable')") == "4"
    finally:
        app.compose("down", "--volumes", "--remove-orphans", check=False)
