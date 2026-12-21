"""Verify runtime rotation and historical backup recovery with disposable credentials."""
import base64
import importlib.util
import json
import os
from pathlib import Path
import secrets
import tempfile
import time


def fixture_module():
    path = Path(__file__).with_name("restore-roundtrip-fixture.py")
    spec = importlib.util.spec_from_file_location("restore_fixture", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


restore = fixture_module()
SOURCE = "phase3_be20_original"
DESTINATION = "appmon_restore_sec06_history"
CONFIG_ROOT = "/run/appmon"
ADMIN = "fixture-native"


def random_key():
    return base64.b64encode(secrets.token_bytes(32)).decode()


def stage(fixture, name, values):
    path = fixture.root / name
    with open(path, "x", opener=lambda name, flags: os.open(name, flags, 0o600)) as stream:
        for key, value in values.items():
            stream.write(f"{key}={value}\n")
    return "/archive/" + name


def exercise(fixture, volume):
    fixture.start()
    config_mount = f"type=volume,src={volume},dst={CONFIG_ROOT}"
    fixture.cli("migrate")
    fixture.cli("bootstrap-admin")
    source_url = f"postgres://fixture:{fixture.db_password}@db/{SOURCE}"
    runtime = {key: value for key, value in fixture.env.items() if not key.startswith("BOOTSTRAP_")}
    runtime["DATABASE_URL"] = source_url
    current = stage(fixture, "current.env", runtime)
    new_jwt = random_key()
    overlap = runtime | {
        "CONFIG_MASTER_KEY_ID": "fixture-v2",
        "CONFIG_MASTER_KEY_B64": random_key(),
        "JWT_ACTIVE_KID": "fixture-v2",
        "JWT_SIGNING_KEYS_JSON": json.dumps(json.loads(runtime["JWT_SIGNING_KEYS_JSON"]) | {"fixture-v2": new_jwt}),
    }
    candidate = stage(fixture, "next.env", overlap)
    retired_values = overlap | {"JWT_SIGNING_KEYS_JSON": json.dumps({"fixture-v2": new_jwt})}
    retired = stage(fixture, "retire.env", retired_values)
    wrong = stage(fixture, "wrong.env", runtime | {"CONFIG_MASTER_KEY_B64": random_key()})
    wrong_target = stage(fixture, "wrong-target.env", overlap | {"DATABASE_URL": source_url + "_different"})
    exposed = stage(fixture, "exposed.env", overlap)
    (fixture.root / "exposed.env").chmod(0o644)
    output = []

    def maintenance(*args, error=None, mode=True):
        env = ["-e", "APPMON_MAINTENANCE=1"] if mode else []
        command = restore.docker(
            "run", "--pull", "never", "--rm", *fixture.command_args(SOURCE),
            "--mount", config_mount, "-e", "BACKUP_DIR=/tmp/fixture-backups", *env, restore.BACKEND_IMAGE, *args, check=False,
        )
        output.append(command.stdout + command.stderr)
        if error is not None:
            assert command.returncode != 0 and error.encode() in (command.stdout + command.stderr), (args[0], error)
            return None
        assert command.returncode == 0, (args[0], "fixture maintenance command failed")
        return command.stdout.decode()

    def report(*args):
        return json.loads(maintenance("config-key", *args).splitlines()[-1])

    def start_configured():
        restore.docker("run", "--pull", "never", "-d", "--name", fixture.server,
                       *fixture.command_args(SOURCE), "--mount", config_mount,
                       restore.BACKEND_IMAGE, "configured")

        def ready():
            try:
                return fixture.api("/health/ready", expected=None)[0] == 200
            except ConnectionError:
                return False
        restore.until(ready, "configured backend ready")

    maintenance("import-config", current)
    def runtime_fingerprint():
        return restore.docker("run", "--pull", "never", "--rm", "--network", "none",
                              "--platform", "linux/amd64", "--user", "0:0", "--mount", config_mount,
                              "--entrypoint", "/bin/sh", restore.BACKEND_IMAGE, "-c",
                              "sha256sum /run/appmon/credentials/runtime.env && stat -c %a /run/appmon/credentials/runtime.env").stdout

    original_runtime = runtime_fingerprint()
    maintenance("config-key", "verify", current, mode=False, error="CONFIG_KEY_REQUIRES_MAINTENANCE")
    maintenance("publish-runtime-config", exposed, error="PRIVATE_RUNTIME_FILE_REQUIRED")
    maintenance("publish-runtime-config", wrong_target, error="RUNTIME_DATABASE_URL_CHANGED")
    assert runtime_fingerprint() == original_runtime

    start_configured()
    setup = json.loads(fixture.cli("mfa-enroll", ADMIN).splitlines()[-1])
    seed = setup["setup_key"]
    first_code = restore.fixture_totp(seed)
    first_session = fixture.api("/auth/login", payload={
        "username": ADMIN, "password": fixture.login_password, "mfa_code": first_code,
    })
    old_token = first_session["access_token"]
    revision = fixture.api("/config", old_token)["revision"]
    names = ["telegram_bot_token", "telegram_chat_id", "telegram_webhook_secret"]
    secret_values = {name: secrets.token_hex(20) for name in names}
    patch = {"secrets": {name: {"op": "set", "value": secret} for name, secret in secret_values.items()}}
    status, _, raw = fixture.request("/config", old_token, patch, {"If-Match": f'"{revision}"'}, method="PATCH")
    assert status == 200 and all(json.loads(raw)["secret_status"][f"{name}_configured"] for name in names)
    fixture.sql("INSERT INTO check_history(domain,checked_at,http_online) VALUES('historical.fixture.test',now(),true)")
    fixture.stop_backend()
    assert report("verify", current)["mfa_factors"] == 1
    backup = json.loads(fixture.cli("backup-create").splitlines()[-1])
    digest_before = backup["sha256"]

    def encrypted_values(database=SOURCE):
        return json.loads(fixture.sql(
            "SELECT json_object_agg(key,value ORDER BY key) FROM app_config "
            "WHERE key IN ('telegram_bot_token','telegram_chat_id','telegram_webhook_secret')", database))

    prior = encrypted_values()
    assert set(prior) == set(names)

    # Force the second phase (MFA rewrap) to fail after the configuration rows have been processed.
    enrolled = fixture.sql("SELECT seed_envelope FROM admin_mfa")
    assert "'" not in enrolled
    fixture.sql("UPDATE admin_mfa SET seed_envelope='{}'")
    maintenance("config-key", "rotate", current, candidate, error="CONFIG_KEY_MISMATCH")
    assert encrypted_values() == prior
    fixture.sql(f"UPDATE admin_mfa SET seed_envelope='{enrolled}'")
    maintenance("config-key", "verify", wrong, error="CONFIG_KEY_MISMATCH")
    maintenance("config-key", "rotate", current, wrong_target, error="RUNTIME_DATABASE_URL_CHANGED")

    rotation = report("rotate", current, candidate)
    assert rotation["database"] == SOURCE and rotation["settings_rotated"] == 3 and rotation["mfa_factors_rotated"] == 1
    assert runtime_fingerprint() == original_runtime
    rewrapped = encrypted_values()
    assert rewrapped != prior and {json.loads(item)["key_id"] for item in rewrapped.values()} == {"fixture-v2"}
    maintenance("config-key", "verify", current, error="CONFIG_KEY_MISMATCH")
    assert report("verify", candidate)["settings"] == 3
    assert report("rotate", current, candidate)["changed"] is False
    assert encrypted_values() == rewrapped

    maintenance("publish-runtime-config", candidate)
    assert runtime_fingerprint().splitlines()[-1] == b"600"
    maintenance("init-config")
    start_configured()
    assert fixture.api("/auth/me", old_token)["username"] == ADMIN
    restore.until(lambda: restore.fixture_totp(seed) != first_code, "next authenticator window", timeout=35)
    next_session = fixture.api("/auth/login", payload={
        "username": ADMIN, "password": fixture.login_password, "mfa_code": restore.fixture_totp(seed),
    })
    new_token = next_session["access_token"]
    header = new_token.split(".")[0]
    assert json.loads(base64.urlsafe_b64decode(header + "=" * (-len(header) % 4)))["kid"] == "fixture-v2"
    assert all(fixture.api("/config", new_token)["secret_status"][f"{name}_configured"] for name in names)
    fixture.stop_backend()
    maintenance("publish-runtime-config", retired)
    start_configured()
    fixture.api("/auth/me", old_token, expected=401)
    assert fixture.api("/auth/me", new_token)["username"] == ADMIN
    fixture.stop_backend()

    fixture.env.update({key: retired_values[key] for key in
                        ("JWT_SIGNING_KEYS_JSON", "JWT_ACTIVE_KID", "CONFIG_MASTER_KEY_B64", "CONFIG_MASTER_KEY_ID")})
    recovery = json.loads(fixture.cli("backup-restore", backup["file"], DESTINATION, "--trusted-archive").splitlines()[-1])
    assert recovery["table_counts_and_checksums_match"]
    recovered_url = source_url.removesuffix(SOURCE) + DESTINATION
    archive_key = stage(fixture, "archive-key.env", runtime | {"DATABASE_URL": recovered_url})
    recovered_key = stage(fixture, "recovered-key.env", retired_values | {"DATABASE_URL": recovered_url})
    maintenance("config-key", "verify", recovered_key, error="CONFIG_KEY_MISMATCH")
    archive_check = report("verify", archive_key)
    assert archive_check["database"] == DESTINATION and archive_check["settings"] == 3
    assert report("rotate", archive_key, recovered_key)["settings_rotated"] == 3
    assert report("verify", recovered_key)["verified"]
    assert encrypted_values() == rewrapped
    verified_archive = json.loads(fixture.cli("backup-verify", backup["file"]).splitlines()[-1])
    assert verified_archive["valid"] and verified_archive["sha256"] == digest_before
    fixture.start_backend(DESTINATION)
    recovered_token = fixture.login()
    assert all(fixture.api("/config", recovered_token)["secret_status"][f"{name}_configured"] for name in names)
    assert fixture.history(recovered_token, "historical.fixture.test")["total"] == 1
    logs = restore.docker("logs", fixture.server)
    output.extend([logs.stdout, logs.stderr])
    for value in [runtime["CONFIG_MASTER_KEY_B64"], overlap["CONFIG_MASTER_KEY_B64"], new_jwt,
                  fixture.login_password, fixture.db_password, seed, old_token, new_token, *secret_values.values()]:
        assert all(value.encode() not in chunk for chunk in output)
    print(json.dumps({"private_files_verified": True, "atomic_rotation_verified": True, "retry_verified": True,
                      "jwt_overlap_and_retirement_verified": True, "mfa_preserved": True,
                      "historical_backup_recovered": True, "secret_output_absent": True}))


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="appmon-sec06-") as root:
        fixture = restore.Fixture(Path(root), label="sec06")
        volume = fixture.prefix + "-configuration"
        restore.docker("volume", "create", volume)
        try:
            exercise(fixture, volume)
        finally:
            fixture.clean()
            restore.docker("volume", "rm", volume)
