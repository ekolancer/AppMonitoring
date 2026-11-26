# Baseline Test — Fase 0

> **Document Type:** Verification Report
> **Status:** PASS untuk suite terisolasi; PARTIAL untuk runtime/integrasi produksi
> **Owner:** Pengembang NetWatch
> **Last Updated:** 2026-11-26
> **Related Documents:** [Indeks](README.md), [Fixture](fixtures/README.md), [Schema DB](database-baseline.md)

## Kontrak verifikasi

Baseline backend commit `8d7cb4aa9e36efadc8c7040c2f7b7cd7e2ef9701`. Jalankan existing test tanpa mengubah source, tanpa database produksi dan tanpa pengiriman Telegram. Verifikasi inventaris API dengan schema generation terisolasi, lalu simpan classifier behavior sintetis sebagai acuan port. Bukti ini tidak mencakup deployment atau seluruh acceptance target Rust.

## Lingkungan dan isolasi

- CPython 3.12.13; venv sementara `/private/tmp/netwatch-phase0-venv`.
- Dependency sesuai `backend/requirements.txt`; resolved versions disimpan di [python-dependencies.txt](evidence/python-dependencies.txt). Ini hasil resolve pada pemeriksaan, bukan lockfile original.
- Salinan backend di `/private/tmp/netwatch-phase0-baseline/backend`; hash sumber di [source-manifest.json](evidence/source-manifest.json).
- Existing conftest memakai SQLite file relatif; karena working directory pindah ke salinan temporary, drop/create table hanya mengenai data test.
- Environment aplikasi dibersihkan dan diganti nilai sintetis; backup dir temporary. File `.env`/backups produksi tidak disalin.
- Hook audit Python menolak socket connect/DNS/sendto. Existing mocks tetap berlaku. Enam usaha lookup DNS diblokir; test yang menangkap error resolver tetap dapat lulus. Dengan demikian ini bukan bukti DNS produksi bekerja.
- Lifespan FastAPI tidak dimulai; tidak ada scheduler server, port listen, database PostgreSQL atau bot Telegram aktif.

## Perintah dan hasil

| Pemeriksaan | Perintah | Exit | Hasil |
|---|---|---:|---|
| Dependency | `uv --cache-dir /private/tmp/netwatch-phase0-uv-cache pip install --python /private/tmp/netwatch-phase0-venv/bin/python -r backend/requirements.txt` | 0 setelah akses jaringan disediakan | Dependency terpasang pada venv sementara; percobaan restricted network sebelumnya gagal DNS |
| Existing suite | `/private/tmp/netwatch-phase0-venv/bin/python docs/migration/phase-0/evidence/run-baseline.py` | 0 | **116 passed, 0 failures/errors/skipped, 25,52 detik**, 2 warnings pada ringkasan pytest |
| Fixture replay | `/private/tmp/netwatch-phase0-venv/bin/python docs/migration/phase-0/evidence/probe-fixtures.py` | 0 | **19 observasi** sesuai legacy expectations; rerun lulus sesudah runner dibuat repeatable pada DB miliknya |
| OpenAPI generation | `/private/tmp/netwatch-phase0-venv/bin/python docs/migration/phase-0/evidence/export-runtime-schema.py` | 0 | **70 operations / 60 paths**, termasuk `/metrics`; seluruh 69 app operation statis ada |
| Docker availability | `docker version --format ...` | 1 | Client 29.4.0 tersedia; daemon socket OrbStack tidak ada |
| Dokumentasi | link/count/hash/schema/reference cross-check | Dicatat pada final validation | Inventory source dan artifact saling cocok |

Log: [pytest.log](evidence/pytest.log), [JUnit XML](evidence/pytest-results.xml), [summary](evidence/baseline-summary.json), [network guard](evidence/network-guard.json), [dependency install](evidence/dependency-install.log), [fixture results](evidence/fixture-observations.json), [OpenAPI comparison](evidence/openapi-comparison.json).

`app.openapi()` hanya mengeksekusi import dan schema generation pada source copy; tidak menjalankan HTTP server, authentication flow, lifespan atau query DB. [openapi-runtime.json](evidence/openapi-runtime.json) merupakan schema aktual dari FastAPI terisolasi dengan credential defaults disunting. [api-contract.yaml](api-contract.yaml) memberi metadata statis tambahan seperti role, consumer, side effect dan bukti source. Schema ini bukan hasil request aplikasi produksi.

## Warning dan interpretasi

1. RuntimeWarning coroutine `_resolve` never awaited: test `test_check_timeout` mem-patch `asyncio.wait_for` dan dapat meninggalkan coroutine yang sudah dibuat; warning terlapor ketika test berikutnya berjalan. Ini indikasi hygiene test/mocking yang perlu ditangani, bukan bukti timeout production rusak.
2. DeprecationWarning modul `crypt` dari passlib pada CPython 3.12; runtime target Rust tidak bergantung padanya tetapi kompatibilitas hash tetap perlu diuji.
3. Sebelum suite, pytest-asyncio memperingatkan `asyncio_default_fixture_loop_scope` belum ditetapkan. Warning setup ini terpisah dari dua warning summary pytest.

Tidak ada test yang diedit untuk memperoleh hasil hijau. Test berorientasi implementation introspection (misalnya assert helper dihapus) tidak diperlakukan sebagai proof perilaku runtime.

## Observasi tambahan yang harus dibawa ke desain

| Observasi dieksekusi | Implikasi |
|---|---|
| HTTP404/429 diklasifikasikan online | Legacy semantics berbeda dari status sehat aplikasi |
| TLS valid=true dapat bersamaan verified=false | Validity di source berdasarkan sisa hari; target harus membedakan trust |
| No-data SLA uptime_pct=0 | Jangan diam-diam menghitung missing observation sebagai sehat |
| Incident mulai sebelum periode dikeluarkan dari downtime/count | Algoritma overlap interval perlu perubahan terencana |
| Link `/beta` dipandang suspicious karena substring `bet` | Corpus false positive dan evidence-based verdict diperlukan |

## Yang belum diverifikasi

PostgreSQL/TimescaleDB DDL/locking/CAGG/retention dan actual schema, concurrent workers, real HTTP/TLS/DNS, browser/UI, PDF layout, performance server2vCPU4GB, deployment, data import/restore/cutover, serta runtime/test agent eksternal. Docker daemon tidak diaktifkan otomatis. Fase 0 hanya menginventarisasi agent; tidak menginstal/memulai scanner pada filesystem pengguna.

## Reproduksi

Dari root NetWatch, dengan source baseline yang sama, buat venv/dependency seperti perintah di atas dan salin `backend/` ke `/private/tmp/netwatch-phase0-baseline/backend` tanpa `.env`, database, cache atau backups. Runner [run-baseline.py](evidence/run-baseline.py) berisi parameter pytest, environment sintetis dan network hook; script menyimpan XML pada direktori evidence tempat script berada; log stdout diarahkan ke file saat eksekusi. Lakukan pada filesystem disposable karena existing test memang melakukan drop/create table.

Tidak ada pass decision untuk kesiapan produksi. Verdict Fase 0 adalah baseline test tersedia dan batas coverage diketahui; test suite hijau bukan alasan melewati pengujian integrasi fase berikutnya.
