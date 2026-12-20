"""Verify persistent capacity sampling and the authenticated forecast response."""
import importlib.util
import json
from pathlib import Path
import tempfile


spec = importlib.util.spec_from_file_location(
    "restore_fixture", Path(__file__).with_name("restore-roundtrip-fixture.py")
)
tools = importlib.util.module_from_spec(spec)
spec.loader.exec_module(tools)


def forecast(fixture, token):
    return fixture.api("/health", token).get("storage_forecast")


def drill(fixture):
    fixture.cli("migrate")
    fixture.cli("bootstrap-admin")
    # Native dump and sidecar count. NetWatch staging and unrelated files are outside this series.
    (fixture.root / "appmon-forecast.dump").write_bytes(b"x" * 2_000_000)
    (fixture.root / "appmon-forecast.dump.json").write_text("{}")
    (fixture.root / "upload.dump").write_bytes(b"x" * 5000)
    fixture.start_backend()
    token = fixture.login()
    first = tools.until(lambda: forecast(fixture, token), "initial persisted storage sample")
    assert first["horizon_days"] == 30
    assert first["min_samples"] == 3 and first["min_span_hours"] == 48
    series = {item["scope"]: item for item in first["series"]}
    assert set(series) == {"database", "native_backup", "backend_root_filesystem", "backup_filesystem"}
    assert all(item["sample_count"] == 1 and item["estimate"] is None for item in series.values())
    assert all(item["status"] == "insufficient_samples" for item in series.values())
    assert series["native_backup"]["current_bytes"] == 2_000_002
    assert series["database"]["current_bytes"] > 1_000_000
    assert series["backup_filesystem"]["current_bytes"] > 0

    # Use historical fixture snapshots to exercise the real sampler without waiting 48 hours.
    # The restart records today's actual measurements and must replace today's existing slot.
    tools.docker("stop", "-t", "15", fixture.server)
    fixture.sql("""
        INSERT INTO storage_capacity_samples(scope,source_key,sample_day,sampled_at,sample_bytes)
        SELECT s.scope,s.source_key,(history.at AT TIME ZONE 'UTC')::date,history.at,
               CASE s.scope
                 WHEN 'database' THEN s.sample_bytes - step * 250000
                 WHEN 'native_backup' THEN s.sample_bytes - step * 20000
                 ELSE s.sample_bytes + step * 1000000
               END
        FROM storage_capacity_samples s
        CROSS JOIN (VALUES (1,interval '25 hours'),(2,interval '50 hours')) offsets(step,age)
        CROSS JOIN LATERAL (SELECT s.sampled_at-offsets.age AS at) history
        WHERE s.scope IN ('database','native_backup','backup_filesystem');

        INSERT INTO storage_capacity_samples(scope,source_key,sample_day,sampled_at,sample_bytes)
        VALUES ('database','other-database',current_date-1,clock_timestamp()-interval '1 day',1),
               ('database','expired-source',current_date-61,clock_timestamp()-interval '61 days',1);
    """)
    tools.docker("start", fixture.server)

    def ready():
        try:
            code, _ = fixture.api("/health/ready", expected=None)
            return code == 200
        except ConnectionError:
            return False

    tools.until(ready, "backend ready after storage fixture restart")
    later = tools.until(lambda: forecast(fixture, token), "forecast from persisted history")
    result = {item["scope"]: item for item in later["series"]}
    assert result["backend_root_filesystem"]["status"] == "insufficient_samples"
    assert result["backend_root_filesystem"]["estimate"] is None
    for scope in ("database", "native_backup", "backup_filesystem"):
        item = result[scope]
        assert item["status"] == "estimated" and item["sample_count"] == 3, item
        assert item["span_hours"] >= 50
        estimate = item["estimate"]
        assert estimate["lower_bytes"] <= estimate["projected_bytes"] <= estimate["upper_bytes"]
    assert result["database"]["estimate"]["bytes_per_day"] > 0
    backup_estimate = result["native_backup"]["estimate"]
    assert 18_000 < backup_estimate["bytes_per_day"] < 20_000, backup_estimate
    assert backup_estimate["projected_bytes"] > result["native_backup"]["current_bytes"]
    assert result["native_backup"]["current_bytes"] == 2_000_002
    assert fixture.sql("SELECT count(*) FROM storage_capacity_samples WHERE source_key='expired-source'") == "0"
    assert fixture.sql("""
        SELECT count(*) FROM storage_capacity_samples
        WHERE scope='database' AND source_key=current_database() AND sample_day=current_date
    """) == "1"
    assert fixture.api("/health", expected=401)["code"] == "INVALID_TOKEN"
    print(json.dumps({"baseline_series": len(series), "estimated_after_restart": 3,
                      "insufficient_series": 1, "daily_slot_deduplicated": True,
                      "unrelated_series_excluded": True, "old_samples_removed": True,
                      "backup_sample_bytes": result["native_backup"]["current_bytes"]}))


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="appmon-be24-") as temporary:
        fixture = tools.Fixture(Path(temporary), label="be24")
        try:
            fixture.start()
            drill(fixture)
        finally:
            fixture.clean()
