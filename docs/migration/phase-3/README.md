# Fase 3 — Database baseline, auth, konfigurasi dan domain

**Status:** G3 lulus pada lingkungan lokal terisolasi ARM64, 2026-11-26. Fase 4 menunggu konfirmasi pengguna. Implementasi berada di `App-Mon-Rust`; aplikasi/DB NetWatch lama tidak diubah.

## Hasil implementasi

| Area | Hasil |
|---|---|
| Database | Migration SQLx kedua mempertahankan seluruh15tabel/161kolom source; target memakai timestamptzUTC dan JSONB. Tambahan identitas/revisi user/domain, config revision, audit, lifecycle dan outbox import hold. Metadata aktual: [schema columns](evidence/schema-columns.csv). |
| Import/export | JSON snapshot strict, dry-run tanpa DB, timezone naive perkolom, UUID/FK/ID/sequence, role/status review dan empty-destination guard. Apply atomik; ekspor snapshot read-only dan file0600. [Rincian importer](importer.md). |
| Autentikasi | Login bcrypt lama, JWT HS256 dengan issuer/audience/TTL3600s/skew30s, kid key ring, DB identity/active/role/auth revision diperiksa setiap request. User UUID mencegah token lama hidup kembali setelah username dibuat ulang. |
| Admin user | CRUD dengan DTO tanpa hash, validasi input dan last-active-admin guard transactional. Bootstrap admin merupakan CLI eksplisit, tanpa akun/password bawaan. |
| Config | Seluruh52key lama mempunyai handling; bot token/chat ID/webhook secret terenkripsi AES-256-GCM dengan key deployment terpisah, nonce acak96bit dan nama secret sebagai AAD. GET tidak mengembalikan secret. PATCH memakai If-Match; commit sebelum publish snapshot. |
| Domain | CRUD metadata, canonical IDNA/IP, false/null/omitted, pause/disable, interval override, UUID stabil pada retire/re-add, generation/schedule revision dan immutable lifecycle. [Rincian config/domain](config-domain-implementation.md). |
| Operasi | Startup config initialization maksimal2s; liveness tetap terbuka bila DB down/terkunci. Readiness memeriksa migration dan config yang dapat dibaca/dekripsi. Pool10/acquire2s, SQL statement5s/lock2s, timezoneUTC. Metrics menambah applied config revision. |
| API | [OpenAPI subset Fase3](openapi.json):15operasi bisnis +2health. Error extractor/validation disanitasi dan memiliki request ID. Auth/config memakai Cache-Control:no-store;401 memakai WWW-Authenticate;429 memakai Retry-After. |

Argon2id tersedia untuk verifier dan rehash, tetapi **default penulisan tetap bcrypt** selama rollback ke Python. Aktivasi membutuhkan `PASSWORD_HASH_POLICY=argon2id` **dan** `ROLLBACK_WINDOW_CLOSED=true`; semua jalur login/creation/password change mengikuti policy yang sama. Bcrypt import/verifier mendukung cost4–14; input baru minimal12byte dan maksimal72byte pada bcrypt,1024byte pada Argon2id. Hashing maksimal2 blocking workers; hash yang membutuhkan parameter di luar budget ditolak, bukan dikerjakan tanpa batas.

Login dibatasi10attempt/menit/socketIP dan5failure/menit/username, dengan reservation untuk percobaan concurrent dan map maksimal1024key. Forwarded headers tidak dipercaya. Di belakang proxy, IP tersebut menjadi IP proxy sampai trusted-proxy integration di fase terkait ditetapkan; belum merupakan konfigurasi rate-limit multi-instance.

Perubahan policy jaringan menaikkan generation, perubahan interval menaikkan schedule revision. Lifecycle menyimpan state eligibility, effective interval, config/schedule revision, actor/action dan timestamp monotonik di bawah lock. Import hanya merekam state pada waktu capture; tidak mengarang state pause/active sejak `added_at`.

## Menjalankan pada database baru

Jalankan dari root proyek tujuan. Salin `.env.example` ke `.env`, isi password DB baru dan hasil generator **terpisah** untuk signing key dan master key:

```sh
openssl rand -hex 24
openssl rand -base64 32
openssl rand -base64 32
```

Isi `JWT_SIGNING_KEYS_JSON` dengan object kid→base64, `JWT_ACTIVE_KID`, `CONFIG_MASTER_KEY_B64`, dan `CONFIG_MASTER_KEY_ID`. Key harus berbeda dan bukan nilai kosong/default. Issuer/audience default `app-mon-rust`/`app-mon-dashboard`; TTL3600s. Rotasi JWT dilakukan dengan menambah key baru, mengganti active kid, lalu menghapus key lama saat seluruh token terkait boleh dicabut. Penghapusan kid langsung menolak token bertanda key tersebut. Simpan master key secara terpisah dari backup DB; pemulihan secret memerlukannya.

```sh
docker compose --env-file .env -f deploy/compose.yaml build
docker compose --env-file .env -f deploy/compose.yaml up -d --wait db
docker compose --env-file .env -f deploy/compose.yaml run --rm migrate
# Isi BOOTSTRAP_ADMIN_USERNAME/PASSWORD untuk bootstrap pertama.
docker compose --env-file .env -f deploy/compose.yaml run --rm bootstrap
docker compose --env-file .env -f deploy/compose.yaml up -d backend
curl --fail http://127.0.0.1:8223/health/ready
```

Bootstrap hanya saat belum ada admin aktif; hapus variabel bootstrap setelah berhasil. Tidak ada credential bawaan. Port/volume tetap terisolasi: backend loopback8223, DB loopback55432, volume `app-mon-rust_appmon_pgdata`. Metrics tidak dipublikasikan ke host. UI React masih snapshot; integrasi frontend dilakukan pada Fase6.

## Import rehearsal

**Hanya gunakan salinan DB lama yang direstore dan tujuan baru kosong.** Jalankan migration tujuan dahulu. Jangan menjalankan importer terhadap DB live atau memakai snapshot sintetis untuk deployment.

```sh
# Tanpa DATABASE_URL maupun key: memvalidasi file dan mencetak report tersanitasi.
cargo run --locked -p app-mon-backend -- import-legacy /path/snapshot.json --dry-run
# LEGACY_DATABASE_URL harus menunjuk salinan source; mapping berisi table.column→IANA timezone.
cargo run --locked -p app-mon-backend -- export-legacy /path/new-private-snapshot.json /path/timezones.json
# DATABASE_URL menunjuk tujuan kosong; key deployment diperlukan untuk enkripsi.
cargo run --locked -p app-mon-backend -- import-legacy /path/new-private-snapshot.json --apply
```

Exporter menolak overwrite; snapshot mengandung hash/secret source dan dibuat0600. File maksimal50MiB, exact15tabel dan kolom baseline; schema drift memerlukan rekonsiliasi. Import menolak tujuan yang sudah berisi data, bukan menghapusnya. Semua non-sent outbox hasil import mempunyai `import_hold=true`; sender Fase5 wajib mengecualikannya sampai operator merekonsiliasi. Sequence reset memakai operasi transactional. Role yang tidak dikenal defaultnya menjadi user inactive; mapping eksplisit diperlukan untuk mengaktifkan role hasil review.

## Bukti G3

| Kriteria | Pemeriksaan terbaru | Hasil |
|---|---|---|
| Anonymous/user/admin pada semua aksi fase ini |14protected operations anonymous; auth/config/domain role matrices pada API integration | Lulus |
| Token invalid/expired/revoked ditolak | Signature/alg/kid/issuer/audience/expiry/futureiat, password/role/disable/delete/recreate revocation | Lulus |
| Last admin aman saat concurrent mutation | Dua deletion concurrent dan update last admin | Lulus |
| Secret tidak keluar | Crypto AAD/tampering tests, DTO/mask/null/clear tests, CLI/runtime/container logs tanpa credential | Lulus |
| DB failure tidak memberi sukses/publish runtime | CHECK failure pada config, snapshot/revision tidak berubah, auth fail-closed saat DBstop | Lulus |
| User import dapat login dengan password lama | Python bcrypt fixture, importer integration dan export→import→login runtime | Lulus |
| Import rollback tidak menyisakan partial data | Trigger failure, row/sequence rollback, preserveIDs/UUID/FK/timezone dan repeat-apply refusal | Lulus |
| Liveness saat reachable DB terkunci | Config table ACCESS EXCLUSIVE lock; listener tetap terbuka, ready503 kemudian200 | Lulus |
| Build/lint/tests | fmt, strictClippy,26tests tanpa DB +4DBintegration, releaseimage dan Compose | Lulus lokal ARM64 |

Bukti: [test log](evidence/tests.log), [DB tests](evidence/database-tests.log), [Clippy](evidence/clippy.log), [runtime results](evidence/runtime-results.json), [Compose results](evidence/compose-results.json), [image build](evidence/image-build.log), [verification summary](evidence/verification-results.json). Workflow CI diperbarui, tetapi belum dipush/dijalankan pada GitHub. Build/runtime AMD64 belum dibuktikan.

## Batas fase dan checkpoint

Purge destructive tetap409 sampai jalur administrative job Fase5 tersedia (API-035). Add domain belum menjalankan immediate check, sesuai API-034. Belum ada checker, scheduler/sender, hypertable/CAGG/retention worker, service agent, atau migrasi frontend. Tidak ada request ke target monitoring atau Telegram.

Schema/backup produksi, usia backup/delta, volume data aktual, daftar CIDR/port internal, serta restore/cutover24jam belum diverifikasi; rehearsal backup aktual tetap Fase10. G3 adalah bukti implementasi pada fixture/disposable PostgreSQL16.6/Timescale2.17.2. Manifest evidence fase lama merupakan snapshot pada checkpoint tersebut; hash code lama tidak diharapkan sama sesudah fase implementasi berikutnya.

Routing REA mengikuti source lengkap: coding tools biasa, tanpa capture/dekompilasi/Evidence ID baru. Library primitives diperiksa melalui [jsonwebtoken10.4 docs](https://github.com/keats/jsonwebtoken/tree/v10.4.0), [AES-GCM0.10.3](https://docs.rs/aes-gcm/0.10.3/aes_gcm/) dan source dependency terkunci; bukti runtime dicatat terpisah dari keputusan desain.

**Berikutnya:** Fase4 — monitoring HTTP/TLS dan histori lengkap, setelah konfirmasi pengguna. [Rencana implementasi](../implementation-plan.md).
