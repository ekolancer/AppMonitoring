# Fase 2 — Fondasi Rust

Status: implementasi fondasi; hasil G2 dicatat di bawah. Fase 3 memerlukan konfirmasi pengguna.

## Lingkup hasil

Workspace berisi satu crate `backend` dengan modul `app`, `config`, dan `database`. Modul bisnis ditambahkan pada fase implementasinya; tidak dibuat stub, crate agent, atau abstraction repository sebelum digunakan. Stack yang benar-benar berhasil dikompilasi: Rust 1.100.0, Axum 0.8.9, Tokio dan SQLx 0.8.6. Seluruh dependency transitif dikunci `Cargo.lock`; Docker base image dikunci digest. PostgreSQL 16.6 dan TimescaleDB 2.17.2 menjadi baseline kompatibilitas lokal, bukan bukti kesiapan produksi.

- Config wajib: `DATABASE_URL` PostgreSQL dengan password minimal 16 byte. `BIND_ADDR` default `127.0.0.1:8000`, `METRICS_BIND_ADDR` default `127.0.0.1:9000`. Alamat kedua listener harus berbeda. Tidak membaca `.env` otomatis pada binary.
- Config invalid menghasilkan exit 1 sebelum listener dibuka. Debug settings meredaksi DB; error config, API, migration dan server tidak mencetak credential atau error driver mentah.
- Setiap request mendapat UUID `x-request-id` dari server. Error 404/405/503 memakai `code`, `detail`, `request_id`. Log JSON memuat method/status/durasi/ID, tanpa URI, query, header auth atau body. Log driver SQLx dinonaktifkan pada filter tetap; kegagalan DB dipublikasikan sebagai kode aman.
- Pool SQLx maksimal 10 koneksi, acquire timeout 2 detik. Startup normal tidak menjalankan migration atau membuat akun admin. DB yang belum tersedia dapat pulih tanpa restart proses.
- `GET /health/live`: proses melayani; `GET /health/ready`: DB dapat diakses dan keseluruhan versi/checksum/success migration cocok, dengan timeout 2 detik. Schema kosong/dirty/berbeda dan DB unavailable menghasilkan 503 tanpa rincian schema publik.
- Migration hanya melalui `app-mon-backend migrate`. Migration pertama membuat metadata fondasi dan SQLx ledger; schema bisnis baru pada Fase 3.
- Metrics Prometheus berada pada listener terpisah: request/error counters, uptime, jumlah koneksi pool dan draining flag. Tidak memiliki label domain/URL. Compose tidak mempublikasikan port metrics ke host; scraper internal belum ditambahkan.
- Runtime memiliki 2 async workers dan maksimal 2 blocking workers. Belum ada task CPU atau scheduler bisnis. SIGTERM/Ctrl-C membatalkan token, menghentikan pelayanan, menunggu request dan penutupan pool maksimal 29 detik, lalu shutdown runtime maksimal 1 detik (total budget 30 detik); grace container 40 detik.
- Frontend React existing disalin sebagai snapshot 81 tracked files, tanpa `.env`, `.git`, node_modules, backup atau build output. Hash dan commit asal ada di [frontend-origin.json](frontend-origin.json). API frontend belum kompatibel dengan backend fondasi; belum disajikan sebagai aplikasi lengkap.

## Menjalankan fondasi di proyek tujuan

Rust stable yang dipilih dikunci melalui `rust-toolchain.toml`. Instal toolchain tersebut dengan rustup bila belum tersedia. Toolchain untuk verifikasi sesi ini dipasang terisolasi di `/private/tmp/netwatch-cargo` dan `/private/tmp/netwatch-rustup`, tanpa mengubah PATH/profile pengguna.

Dari root `App-Mon-Rust`:

```sh
cp .env.example .env
# Isi APPMON_DB_PASSWORD di .env dengan password BARU URL-safe >=16 byte.
# Contoh generator: openssl rand -hex 24.
docker compose --env-file .env -f deploy/compose.yaml build
docker compose --env-file .env -f deploy/compose.yaml up -d --wait db
docker compose --env-file .env -f deploy/compose.yaml run --rm migrate
docker compose --env-file .env -f deploy/compose.yaml up -d backend
curl --fail http://127.0.0.1:8223/health/live
curl --fail http://127.0.0.1:8223/health/ready
docker compose --env-file .env -f deploy/compose.yaml down
```

Nama Compose `app-mon-rust`, volume baru `app-mon-rust_appmon_pgdata`, DB loopback port `55432`, backend loopback port `8223`. Kredensial dan volume NetWatch lama tidak dipakai. Jangan menjalankan `down --volumes` pada instance yang datanya perlu disimpan. Belum ada proxy/frontend runtime; port 3223 disiapkan pada fase integrasi UI/deployment.

Untuk development binary, export `DATABASE_URL` sendiri ke DB baru lalu:

```sh
cargo run --locked -p app-mon-backend -- migrate
cargo run --locked -p app-mon-backend
```

## Verifikasi dan G2

| Gerbang | Bukti | Status |
|---|---|---|
| Config invalid menggagalkan startup | Rust config test dan [runtime-results](evidence/runtime-results.json) | Lulus |
| Liveness berbeda dari readiness DB | Router tests, runtime dan [Compose results](evidence/compose-results.json) | Lulus |
| Migration DB kosong dan ulang aman | [Migration test](evidence/migration-test.log), runtime dan Compose | Lulus |
| Checksum schema tidak cocok ditolak | Integration test dengan DB khusus `phase2_` | Lulus |
| Formatter dan strict lint | [fmt](evidence/fmt.log), [clippy](evidence/clippy.log) | Lulus |
| Tests | [Rust tests](evidence/tests.log): 4 lulus; 1 DB test dijalankan terpisah dan lulus | Lulus |
| Image release dan pelayanan image | [Build log](evidence/image-build.log), Compose smoke | Lulus |
| Shutdown SIGTERM | Runtime exit 0, container log drain selesai | Lulus |
| Source lama dan frontend snapshot terjaga | [Hash source](evidence/source-preservation.json) dan manifest publikasi | Lulus |

Perintah dasar CI:

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
# DB harus KOSONG, khusus pengujian, namanya diawali phase2_.
TEST_DATABASE_URL='<URL DB uji>' cargo test --locked --test foundation migration_and_schema_readiness -- --ignored
docker build -t app-mon-rust-backend:phase2 .
python3 docs/migration/phase-2/evidence/compose-check.py
```

Integration test sengaja merusak checksum SQLx di database disposable terakhir untuk membuktikan readiness menolak schema tidak cocok. Jangan gunakan database produksi. Script Compose memakai project khusus `appmon-phase2-smoke`, password acak, kemudian menghapus hanya container/network/volume miliknya. Script runtime juga memerlukan DB kosong bernama `phase2_` dan binary debug sudah dibuild.

CI disediakan di `.github/workflows/ci.yml`, tetapi belum dipush/dijalankan pada GitHub. Build dan runtime lokal adalah macOS ARM64 serta container Linux ARM64; Linux AMD64 melalui hosted CI belum dibuktikan. Tidak ada benchmark 50 domain, auth/domain/history/job/alert, restore backup produksi, UI browser, atau agent yang diklaim selesai pada fase fondasi. HTTP schema/error business endpoints baru diuji pada fase terkait.

REA digunakan sesuai routing source lengkap: implementasi memakai coding tools biasa; tidak ada capture/dekompilasi/Evidence ID REA baru. Referensi library: [Axum middleware/graceful shutdown](https://github.com/tokio-rs/axum/tree/main/examples/graceful-shutdown), [SQLx migrations](https://docs.rs/sqlx/0.8.6/sqlx/migrate/index.html), [Rust release](https://blog.rust-lang.org/releases/).

## Checkpoint berikutnya

Fase 3 membangun database baseline, auth, config dan domain sesuai [implementation plan](../implementation-plan.md). Menunggu konfirmasi pengguna sebelum dimulai. Seluruh pengujian fase ini terisolasi dan tidak mengubah DB aplikasi lama.
