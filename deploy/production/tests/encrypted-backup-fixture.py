"""Exercise native age backup and recovery on disposable PostgreSQL."""
import base64
from hashlib import sha256
import importlib.util
import json
from pathlib import Path
import shutil
import tempfile


def load_restore_fixture():
    path = Path(__file__).with_name("restore-roundtrip-fixture.py")
    spec = importlib.util.spec_from_file_location("restore_fixture", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


restore = load_restore_fixture()
TARGET = "appmon_restore_sec13"


def check(root):
    archive = root / "archive"
    archive.mkdir()
    keys = root / "keys"
    keys.mkdir(mode=0o700)
    fixture = restore.Fixture(archive, label="sec13")
    copy_volume = fixture.prefix + "-copy"

    def mounts(identity):
        if not identity:
            return []
        key = keys / identity
        return ["--mount", f"type=bind,src={key},dst=/keys/identity,readonly",
                "-e", "APPMON_BACKUP_IDENTITY_FILE=/keys/identity"]

    def maintenance(*args, identity=None, error=None, extra=()):
        result = restore.docker("run", "--pull", "never", "--rm",
                                *fixture.command_args("phase3_be20_original"),
                                "-e", "APPMON_MAINTENANCE=1", *mounts(identity), *extra,
                                restore.BACKEND_IMAGE, *args, check=False)
        if error:
            assert result.returncode != 0 and error.encode() in result.stdout, (
                args[0], error, result.stdout.decode(errors="replace"),
            )
            return
        assert result.returncode == 0, (args[0], result.stdout.decode(errors="replace"))
        return json.loads(result.stdout.decode().splitlines()[-1])

    def generate_identity(name):
        path = keys / name
        result = restore.docker("run", "--pull", "never", "--rm", "--platform", "linux/amd64",
                                "--network", "none", "--entrypoint", "/usr/bin/age-keygen",
                                restore.BACKEND_IMAGE)
        path.touch(mode=0o600)
        path.write_bytes(result.stdout)
        recipient = restore.docker(
            "run", "--pull", "never", "--rm", "--platform", "linux/amd64",
            "--network", "none", "--entrypoint", "/usr/bin/age-keygen",
            "--mount", f"type=bind,src={path},dst=/keys/identity,readonly",
            restore.BACKEND_IMAGE, "-y", "/keys/identity",
        )
        return recipient.stdout.decode().strip()

    def reject_restore(name, key, error, extra=()):
        maintenance("backup-restore", name, TARGET, "--trusted-archive",
                    identity=key, error=error, extra=extra)
        assert fixture.sql(f"SELECT count(*) FROM pg_database WHERE datname='{TARGET}'") == "0"
        assert not fixture.pointer().exists()

    try:
        fixture.start()
        fixture.cli("migrate")
        fixture.cli("bootstrap-admin")
        fixture.sql(f"""
          INSERT INTO monitored_domains(domain,added_at,in_use) VALUES('{restore.NATIVE}',now(),false);
          INSERT INTO check_history(domain,checked_at,http_online,http_status_code)
          VALUES('{restore.NATIVE}','2025-01-01T00:30:00Z',true,200);
        """)
        baseline = fixture.original_history()
        legacy = maintenance("backup-create")["file"]
        assert legacy.endswith(".dump")
        assert maintenance("backup-verify", legacy)["valid"]
        public = generate_identity("correct")
        generate_identity("wrong")
        fixture.env["APPMON_BACKUP_ENCRYPTION_REQUIRED"] = "true"
        maintenance("backup-create", error="BACKUP_ENCRYPTION_RECIPIENT_REQUIRED")
        fixture.env["APPMON_BACKUP_AGE_RECIPIENT"] = public
        fixture.env["APPMON_BACKUPS_ENABLED"] = "true"

        restore.docker("volume", "create", copy_volume)
        copy_args = ["--mount", f"type=volume,src={copy_volume},dst=/copy",
                     "-e", "APPMON_BACKUP_COPY_DIR=/copy"]
        name = maintenance("backup-create", extra=copy_args)["file"]
        assert name.endswith(".dump.age")
        contents = (archive / name).read_bytes()
        assert contents.startswith(b"age-encryption.org/v1\n")
        assert {path.name for path in archive.glob("*.dump")} == {legacy}
        assert not list(archive.glob(".scratch-*"))
        sidecar = json.loads((archive / (name + ".json")).read_bytes())
        assert sidecar["sha256"] == sha256(contents).hexdigest()
        assert sidecar["size_bytes"] == len(contents)
        copied = restore.docker("run", "--pull", "never", "--rm", "--platform", "linux/amd64",
                                "--network", "none", "--user", "0:0", "--entrypoint", "/bin/cat",
                                "--mount", f"type=volume,src={copy_volume},dst=/copy,readonly",
                                restore.BACKEND_IMAGE, f"/copy/{name}").stdout
        assert copied == contents
        assert maintenance("backup-verify", name, identity="correct")["valid"]
        reject_restore(name, None, "BACKUP_IDENTITY_REQUIRED")
        reject_restore(name, "wrong", "BACKUP_DECRYPT_FAILED")
        shutil.copyfile(keys / "correct", archive / "misplaced-identity")
        (archive / "misplaced-identity").chmod(0o600)
        reject_restore(name, None, "BACKUP_IDENTITY_NOT_SEPARATE",
                       extra=["-e", "APPMON_BACKUP_IDENTITY_FILE=/archive/misplaced-identity"])
        (archive / "misplaced-identity").unlink()

        tampered = bytearray(contents)
        tampered[-1] ^= 1
        damaged = "appmon-damaged.dump.age"
        (archive / damaged).write_bytes(tampered)
        damaged_manifest = sidecar | {"filename": damaged}
        damaged_sidecar = archive / (damaged + ".json")
        damaged_sidecar.write_text(json.dumps(damaged_manifest))
        reject_restore(damaged, "correct", "BACKUP_CHECKSUM_MISMATCH")
        damaged_manifest["sha256"] = sha256(tampered).hexdigest()
        damaged_sidecar.write_text(json.dumps(damaged_manifest))
        reject_restore(damaged, "correct", "BACKUP_DECRYPT_FAILED")

        proof_name = "appmon-invalid-proof.dump.age"
        (archive / proof_name).write_bytes(contents)
        proof_manifest = json.loads((archive / (name + ".json")).read_bytes())
        proof_manifest["filename"] = proof_name
        proof_manifest["tables"]["check_history"]["rows"] += 1
        (archive / (proof_name + ".json")).write_text(json.dumps(proof_manifest))
        maintenance("backup-restore", proof_name, TARGET + "_bad_proof", "--trusted-archive",
                    identity="correct", error="RESTORE_INTEGRITY_MISMATCH")
        assert not fixture.pointer().exists()

        assert fixture.original_history() == baseline
        assert maintenance("backup-restore", legacy, TARGET + "_legacy", "--trusted-archive")[
            "table_counts_and_checksums_match"
        ]
        report = maintenance("backup-restore", name, TARGET, "--trusted-archive", identity="correct")
        assert report["table_counts_and_checksums_match"] and report["sequences_verified"]
        assert not fixture.pointer().exists()
        assert fixture.original_history() == baseline

        fixture.start_backend()
        token = fixture.login()
        job = fixture.api("/backup", token, {}, expected=202)["job_id"]
        completed = restore.until(lambda: fixture.completed_job(token, job), "encrypted backup job")
        manual = completed["result"]["file"]
        assert manual.endswith(".dump.age")
        assert maintenance("backup-verify", manual, identity="correct")["valid"]

        uploaded = "appmon-upload-sec13.dump"
        old_sidecar = json.loads((archive / (legacy + ".json")).read_bytes())
        content_base64 = base64.b64encode((archive / legacy).read_bytes()).decode()
        result = fixture.api("/backup/upload", token, {
            "manifest": old_sidecar | {"filename": uploaded},
            "content_base64": content_base64,
        })
        assert result["file"] == uploaded + ".age" and not (archive / uploaded).exists()
        assert maintenance("backup-verify", result["file"], identity="correct")["valid"]
        fixture.stop_backend()

        fixture.start_backend(TARGET)
        assert fixture.history(fixture.login(), restore.NATIVE)["total"] == 1
        assert fixture.original_history() == baseline
        assert not list(archive.glob(".scratch-*"))
        print(json.dumps({"runtime_public_key_only": True, "secondary_encrypted_copy": True,
                          "missing_and_wrong_key_rejected": True, "misplaced_key_rejected": True,
                          "tamper_with_recomputed_checksum_rejected": True,
                          "legacy_restore": True, "manual_job_encrypted": True, "upload_encrypted": True,
                          "correct_key_verified_before_activation": True}))
    finally:
        fixture.clean()
        restore.docker("volume", "rm", copy_volume, check=False)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="appmon-sec13-") as directory:
        check(Path(directory))
