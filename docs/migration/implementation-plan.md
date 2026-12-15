> **Keputusan pengguna15Desember2026: G10 DITUTUP/DITERIMA untuk deployment internal sementara.** appmon-dev sudah aktif pada http://10.224.18.154:3223. Fase11 belum diotorisasi/dimulai; NetWatch produksi tidak diubah. [Rencana dan dampak Fase11](phase-11-plan.md). Status historis di bawah tidak menggantikan keputusan terbaru ini.

# Rencana Implementasi NetWatch Rust

> Keputusan terbaru15Des2026: URL/domain publik, TLS aplikasi dan reverse proxy eksternal dihapus sebagai prasyarat deployment internal sementara melalui IP/domain kantor. Routing API bawaan frontend dipertahankan; validasi sertifikat target monitoring tetap. Readiness deployment internal dinilai siap berdasarkan bukti G10/drill; deployment dan Fase11 belum dijalankan atau diotorisasi oleh keputusan prasyarat ini.


> **Document Type:** Implementation Plan / dasar Technical Design Specification (TDS)
> **Status:** Fase0–9 selesai; Fase10 belum lolos G10, Fase11 belum dimulai
> **Owner:** Pengembang NetWatch; keputusan perpindahan/rollback oleh pengguna (anggaran 18+6 jam)
> **Last Updated:** 2026-12-01
> **Related Documents:** [Indeks](README.md), [Assessment awal](../../Optimization_Report.md), [Arsitektur lama](../../../NetWatch/ARCHITECTURE.md)
> **Baseline:** branch `master`, commit `8d7cb4a`; working tree bersih sebelum penambahan dokumentasi ini.

## Checkpoint pelaksanaan per fase

> Pembaruan15Desember2026: [daftar status lengkap](g10-checklist-status-20261215.md) menggantikan status load/agent/storage lama pada snapshot di bawah. Normal/mixed/agent native12Des dan key/sender/rollback lokal15Des lulus. Minimum nominal200GB dibatalkan; URL/TLS final merupakan preflight sebelum traffic produksi. Keputusan G10 final dan izin Fase11 belum dicatat.

Sesuai instruksi pengguna, setelah setiap fase selesai, hasil dan keterbatasannya disampaikan untuk konfirmasi sebelum fase berikutnya.

| Fase | Status | Bukti |
|---|---|---|
| 0 — Baseline | Selesai pada 2026-11-26; inventory dan test terisolasi | [Laporan G0](phase-0/README.md) |
| 1 — TDS | Desain selesai untuk review pada2026-11-26 | [Laporan G1 dan TDS](phase-1/README.md) |
| 2 — Fondasi | Selesai pada 2026-11-26; G2 diuji lokal ARM64 | [Laporan G2 dan bukti](phase-2/README.md) |
| 3 — Baseline/auth/config/domain | Selesai pada2026-11-26; G3 diuji lokal ARM64 dengan fixture | [Laporan G3 dan bukti](phase-3/README.md) |
| 4 — HTTP/TLS dan histori | Selesai pada 2026-11-26; G4 diuji lokal ARM64 dengan fixture jaringan dan PostgreSQL | [Laporan G4 dan bukti](phase-4/README.md) |
| 5 — Scheduler/incident/alert | Selesai pada2026-11-27; sender bersyarat disetujui, G5 diverifikasi lokalARM64 | [Laporan G5](phase-5/README.md) |
| 6 — Frontend pilot | Selesai pada 2026-11-27; G6 diverifikasi lokal ARM64 | [Laporan G6](phase-6/README.md) |
| 7 — SLA/time-series/report/backup | Selesai lokal pada2026-11-28; G7 diverifikasi | [Laporan G7](phase-7/README.md) |
| 8 — Security/WebShield backend | Selesai lokal pada2026-11-28; G8 diverifikasi | [Laporan G8](phase-8/README.md) |
| 9 — WebShield Agent Rust | Selesai lokal pada2026-11-29; G9 LinuxARM64 diverifikasi | [Laporan G9](phase-9/README.md) |
| 10 — Rehearsal dan pilot | Perbaikan dan regresi kandidat lulus lokal; G10 BELUM LULUS (profil penuh dev server/OPS terbuka) | [Laporan Fase10](phase-10/README.md) |
| 11 | Belum dimulai | Menunggu G10 dan konfirmasi pengguna |

> **Pembaruan pengguna Fase10 (2026-11-29):** server deployment Ubuntu24.04LTS AMD64/x86_64,4vCPU/8GBRAM/200GBstorage; minimum50domain dan50hostagent,10file/host serta10perubahanfile/menit/host. Backup lokal terpilih; timestamp naive dikonfirmasi WIB/Asia-Jakarta. Allowlist private kosong sampai admin memasukkan inventory nyata. Ini menggantikan envelope kapasitas awal di paragraf berikut; [keputusan pengguna](phase-10/evidence/operator-decisions.json).

Kebutuhan dari pengguna: **50 domain, interval 60 detik, server 2 vCPU/4 GB RAM/100 GB storage, downtime maksimal 24 jam**. Pengguna menerima reset/restore database karena memiliki backup. Timestamp backup, delta sesudah backup dan batas kehilangan data kuantitatif dilengkapi sebelum cutover; tidak menjanjikan RPO nol. Target internal/private dikonfirmasi dan memakai allowlist admin dengan CIDR/port aktual menyusul. Source agent Python tersedia di `git@github.com:ekolancer/NetWatch-Agent.git`, commit baseline `f5fb569`. Lihat [profil operasional](phase-0/operational-profile.md) dan [baseline agent](phase-0/agent-baseline.md).

Pernyataan analisis/test belum dilakukan di bawah adalah konteks ketika rencana awal ditulis; hasil pelaksanaan terbaru berada pada checkpoint dan bukti Fase 0. Schema/data produksi dan benchmark kapasitas produksi belum diverifikasi; browser/PDF lokal serta runtime agent Linux lokal sudah memiliki bukti pada fase terkait. Dokumentasi baseline dan desain Fase1 juga disalin ke folder proyek tujuan; fondasi Rust dan repositori Git mandiri telah dibuat pada Fase 2. CI hosted/AMD64 belum dijalankan; bukti G2 tersedia pada laporan fase.

## 1. Tujuan dan batas pekerjaan

Membangun ulang backend NetWatch menggunakan Rust di proyek terpisah sambil mempertahankan kemampuan aplikasi lama yang dibutuhkan. Perbaikan keandalan dan keamanan menjadi bagian desain, bukan pekerjaan setelah migrasi selesai. Rust sendiri tidak menjamin monitoring lebih cepat atau lebih akurat; keberhasilan dibuktikan melalui hasil uji dan pengukuran.

Rencana ini berasal dari pemeriksaan statis source lokal. Belum dilakukan pengujian runtime, pemeriksaan database aktif, benchmark, pemindaian advisory dependency, atau perubahan produksi. Isi chat sebelumnya dan dokumentasi lama diperlakukan sebagai konteks, bukan bukti perilaku aplikasi.

Hasil yang harus dicapai:

- API dan dashboard untuk autentikasi, domain, HTTP/TLS, histori, incident, SLA, alert, security scan, backup, dan WebShield memiliki status migrasi yang eksplisit.
- Hasil check yang dinyatakan tersimpan benar-benar committed ke database.
- Restart tidak membuat pekerjaan yang sudah diterima menghilang tanpa status.
- Koneksi ke target mengikuti kebijakan jaringan, termasuk resolusi DNS dan redirect.
- Deployment baru dapat dipindahkan dan dikembalikan dengan prosedur data yang sudah diuji.

Tidak termasuk dalam pekerjaan awal: redesign UI menyeluruh, Kubernetes, microservices, message broker, machine learning, atau janji executable statis untuk semua platform. Komponen tambahan hanya masuk bila kebutuhan dan pengujiannya jelas.

## 2. Lokasi proyek dan isolasi

```text
Project Odin/
├── NetWatch/                 # Source Python, baseline, dan dokumen rencana ini
└── App-Mon-Rust/             # Folder sudah dibuat pengguna; tujuan implementasi Rust
    ├── Cargo.toml
    ├── backend/
    ├── webshield-agent/      # Ditambahkan saat fase agent dimulai
    ├── frontend/netwatch-ui/ # Salinan terpilih frontend; tanpa secrets/node_modules
    ├── migrations/
    ├── tests/fixtures/
    ├── deploy/
    └── docs/
```

Folder proyek baru sudah dibuat oleh pengguna dengan nama `App-Mon-Rust` dan telah diverifikasi kosong pada awal Fase 0. Setelah Fase 0, folder tersebut menerima salinan dokumentasi baseline; repositori Git dan source aplikasi belum diinisialisasi. Dokumen tetap disimpan di repo lama agar keputusan awal dapat ditinjau. Pada fase 2, gunakan folder tersebut sebagai proyek Rust terpisah, siapkan repositori Git mandiri bila belum ada, lalu salin versi rencana yang disepakati dan catat commit sumbernya. Perubahan Python setelah baseline dicatat dalam migration ledger agar tidak tertinggal.

Aturan lingkungan:

| Area | Lama | Baru — usulan awal |
|---|---|---|
| Project Compose | Existing | `netwatch-rust-dev` |
| Backend host port | 8123 | 8223, cek ketersediaan sebelum dipakai |
| Frontend host port | 3123 | 3223, cek ketersediaan sebelum dipakai |
| PostgreSQL host port | 5432 | 55432 atau tanpa host exposure |
| Database | Existing | `netwatch_rust_dev` |
| Volume database | Existing | Volume baru dengan nama terpisah |
| Backup | Existing | Direktori/volume baru |
| Telegram | Existing | Mock sink saat development; staging sink terpisah |
| Scheduler | Aktif sesuai environment | Off pada import dan replay; aktif hanya untuk target uji |

Jangan mount volume database lama ke container baru atau menjalankan dua scheduler/alert sender pada data produksi yang sama. Snapshot untuk uji harus disanitasi; token, akun bootstrap, API key agent, dan konfigurasi webhook tidak disalin sebagai konfigurasi aktif.

## 3. Fakta source yang memengaruhi rencana

Referensi berikut relatif terhadap root repo lama. Nomor baris merujuk baseline, bukan hasil verifikasi runtime.

| ID | Fakta terverifikasi | Bukti | Implikasi implementasi |
|---|---|---|---|
| E01 | Backend FastAPI dan router terpisah; scheduler dimulai dalam lifecycle aplikasi | `backend/main.py:88`, `:303–315` | Satu backend modular cukup; background worker harus memiliki lifecycle eksplisit |
| E02 | Scheduler sudah membatasi concurrency, mendukung pause/override, dan shutdown | `backend/scheduler.py:83`, `:210`, `:340–407` | Pertahankan, jangan mulai dari scheduler naif |
| E03 | Due time ada di `_next_due` dalam memori, berbasis monotonic clock | `backend/scheduler.py:112`, `:347–371` | Persist deadline UTC dan kebijakan catch-up; monotonic hanya untuk timer proses |
| E04 | History, incident, dan alert diproses melalui jalur/transaksi berbeda | `backend/scheduler.py:311–330`, `:374`, `backend/sla.py:46–86` | Satu transaksi per hasil untuk history, state incident, alert state, dan outbox |
| E05 | Penulis history manual menyimpan subset field dibanding scheduler | `backend/routers/deps.py:73–165`, `backend/scheduler.py:567` | Satu layanan persistensi dan satu mapping hasil |
| E06 | `_clean()` memeriksa input/IP literal; HTTP client mengikuti redirect; lookup DNS checker terpisah dari koneksi | `backend/routers/deps.py:51–70`, `backend/main.py:95–97`, `backend/checker.py:19–37`, `:77–87` | Kebijakan koneksi yang sama untuk seluruh checker/scanner dan setiap redirect |
| E07 | Blackbox sudah memvalidasi hasil DNS, mematikan redirect, dan membatasi body 5 MB | `backend/webshield.py:395–454` | Laporan lama yang menyebut guard/body cap tidak ada sudah tidak sesuai source sekarang; pin IP koneksi tetap perlu dirancang |
| E08 | HTTP checker membaca seluruh body melalui `aread()` | `backend/checker.py:98–110` | Batas byte terdekompresi dan total deadline untuk menjaga memori |
| E09 | Schema dibuat lewat model, perubahan startup, dan SQL migration | `backend/models.py:180–245`, `backend/main.py:192–268`, `backend/migrations/` | Baseline schema harus menggabungkan ketiganya dan dibandingkan dengan DB staging |
| E10 | Alert outbox dan retry sudah ada; worker membaca pending tanpa claim/lease pada query tersebut | `backend/alerts.py:282–329` | Pertahankan debounce/flap/digest; tambah claim dan sender yang independen dari siklus check |
| E11 | Auth memakai bcrypt; identitas/role diambil dari JWT; UI menyimpan token dalam memori | `backend/auth.py:35–75`, `frontend/netwatch-ui/src/context/AuthContext.jsx` | Kompatibilitas hash, revocation, role change, dan perilaku refresh halaman harus eksplisit |
| E12 | GET config mengembalikan AppConfig kepada role user; model berisi field token Telegram | `backend/routers/config.py:15–17`, `backend/models.py:474–475` | Pisahkan DTO konfigurasi publik dan secret; nilai token aktif belum diperiksa |
| E13 | Update config mengubah runtime sebelum persist; error save hanya dicatat lalu respons sukses | `backend/routers/config.py:34–64` | Commit terlebih dahulu, lalu publish konfigurasi runtime |
| E14 | WebShield action mengubah status temuan di DB | `backend/webshield.py:277–287` | Status 'quarantined' belum membuktikan file dipindahkan pada server agent |
| E15 | Source agent tidak berada dalam repo hub, tetapi repo Python eksternal sudah diberikan dan diperiksa pada Fase 0; YARA/AST/FIM ada, protocol mismatch tercatat | [Baseline agent](phase-0/agent-baseline.md), commit `f5fb569` | Port agent mengikuti inventory aktual; perbaiki kontrak hub–agent dan uji akurasi/runtime, jangan menganggap parity sudah terbukti |
| E16 | Ada test pytest; conftest memilih SQLite; frontend menggunakan JSX dan Vite beta | `backend/tests/conftest.py`, `backend/tests/`, `frontend/netwatch-ui/package.json` | Tambah baseline PostgreSQL nyata dan evaluasi toolchain frontend sebelum salinan dibuild |

## 4. Arsitektur target dan keputusan awal

Satu backend Rust berisi modul domain dan worker. Database menjadi sumber kebenaran; cache hanya percepatan baca. Worker bisa dipisah proses kelak tanpa merombak kontrak pekerjaan.

```mermaid
flowchart LR
    UI[React dashboard] --> Proxy[Reverse proxy]
    Proxy --> API[Axum API dan RBAC]
    API --> Core[Layanan aplikasi]
    Core --> DB[(PostgreSQL dan TimescaleDB)]
    DB --> Worker[Scheduler dan worker terbatas]
    Worker --> Net[Kebijakan koneksi keluar]
    Net --> Targets[Target yang diizinkan]
    Worker --> Commit[Transaksi hasil dan incident dan outbox]
    Commit --> DB
    DB --> Sender[Alert sender]
    Sender --> Sink[Mock sink atau Telegram]
    Agent[Agent Rust] --> API
```

| Keputusan | Pilihan awal | Alasan / batas |
|---|---|---|
| HTTP API/runtime | Axum + Tokio | Sesuai workload asynchronous; lifecycle dan cancellation eksplisit |
| DB | SQLx + PostgreSQL | SQL tetap terlihat, transaksi dan migrasi terkontrol |
| HTTP keluar | Reqwest dengan policy wrapper | Resolver, redirect, timeout, proxy, TLS, dan batas body harus diuji sebagai satu jalur |
| Serialization/logging | Serde, tracing | DTO bertipe dan log terstruktur dengan redaction |
| Password | Verifikasi bcrypt lama; hash baru Argon2id | Rehash setelah login berhasil, tanpa reset massal atau konversi hash offline |
| API specification | OpenAPI; generator ditentukan saat fondasi | Spec harus sesuai runtime dan test, bukan hanya dokumen |
| Frontend | Salin React yang ada; TypeScript bertahap | Hindari rewrite UI dan backend serentak; tidak otomatis menambah state library |
| Time-series | Pertahankan PostgreSQL + TimescaleDB pada target staging | Inventaris hypertable, aggregate, retention dan compression sebelum migrasi |
| Queue | Tabel PostgreSQL dengan status dan lease | Tidak menambah broker sebelum ada kebutuhan terbukti |
| Agent detection | Filesystem watcher + hashing; YARA-X dievaluasi pada fase 8 | Kompatibilitas rules dan batas resource perlu proof of concept |

Versi compiler/crate/container dikunci saat fase 2 setelah build kompatibilitas; tidak memilih semua versi terbaru secara otomatis. Rujukan primer yang diperiksa 2026-11-26: [Axum](https://docs.rs/axum/latest/axum/), [SQLx](https://docs.rs/sqlx/latest/sqlx/), [Tokio shutdown](https://tokio.rs/tokio/topics/shutdown), [Reqwest ClientBuilder](https://docs.rs/reqwest/latest/reqwest/struct.ClientBuilder.html). Pilihan integrasi di atas adalah rancangan proyek, bukan jaminan library otomatis menyediakan semua kontrol.

## 5. Prinsip kompatibilitas

1. Buat matriks endpoint: method, path backend, path proxy, role, request, response, error, side effect, consumer UI, test, fase migrasi.
2. Pertahankan `/auth`, `/monitor`, `/check`, `/history`, `/sla`, `/timeseries`, `/alerts`, `/config`, `/backup`, `/report`, `/security`, dan `/v1/webshield` selama transisi yang relevan. `/api` adalah prefix proxy; jangan menggandakan prefix pada route backend.
3. Pisahkan DTO kompatibilitas dari tipe internal. Beda null/absent, enum, urutan, pagination, timestamp, MIME, filename unduhan, dan HTTP status harus tercatat.
4. Perubahan keamanan tidak wajib meniru perilaku lama: secret config harus disembunyikan; kegagalan persist tidak boleh sukses; role revocation harus berlaku. Catat intentional difference beserta perubahan UI dan test.
5. Snapshot API memakai fixture yang sama untuk Python dan Rust; normalkan hanya field nondeterministik seperti ID/time yang disepakati. Jangan menghapus perbedaan bisnis dari pembandingan.
6. Endpoint scan GET yang menghasilkan side effect dievaluasi menjadi POST dengan job ID. Bila diperlukan, adapter lama diberi batas waktu deprecation dan tidak dapat memicu scan tanpa izin/rate limit.
7. Semua fitur memiliki keputusan `port`, `ubah`, `tunda`, atau `hapus dengan alasan`. Belum tersedia di Rust tidak boleh tampil sebagai sukses kosong.

## 6. Urutan implementasi dan gerbang selesai

Estimasi di bawah adalah hari kerja aktif satu engineer yang memahami Rust dan aplikasi ini, bukan durasi yang sudah terukur. Rentang tidak mencakup waktu menunggu akses, review, atau observasi pilot. Setiap fase selesai berdasarkan bukti gerbang, bukan sekadar berhasil compile.

### Fase 0 — Baseline dan inventaris lengkap (3–5 hari)

**Dependensi:** tidak ada. **Prioritas:** P1.

- Catat commit, konfigurasi contoh tanpa nilai secret, struktur service dan alur startup/shutdown.
- Inventaris seluruh endpoint termasuk route yang dideklarasikan di luar routers; petakan consumer frontend dan role yang benar-benar diperiksa.
- Daftar tabel/kolom/index/constraint/view/extension dari model, startup DDL dan migration. Bandingkan dengan schema-only dump dari salinan DB yang disediakan kemudian.
- Jalankan test Python pada lingkungan disposable; rekam pass/fail dan error dependency sebagai baseline. Jangan mengganti SQLite test dengan DB produksi.
- Rekam HTTP status semantics: source saat ini menganggap HTTP <500 online; bedakan reachability, healthy status dan TLS validity pada target.
- Kumpulkan fixture sintetis HTTP/TLS, incident timeline, alert state, report dan WebShield; mock semua pengiriman Telegram.
- Konfirmasi lokasi source agent eksternal, jumlah domain, interval terkecil, ukuran history, server target, retention dan downtime yang diterima.

**Output:** `existing-system.md`, `feature-parity.csv`, `api-contract.yaml`, `database-baseline.md`, `baseline-test-results.md`, dan baseline agent/operasional di `docs/migration/phase-0/`; salinan diberikan ke `App-Mon-Rust`. Lihat [hasil dan checklist G0](phase-0/README.md).

**Gerbang G0:** semua route dan tabel yang ditemukan punya entry; unknown ditandai; test baseline dapat direproduksi atau blocker tercatat; tidak ada klaim live schema hanya dari model.

### Fase 1 — TDS dan kontrak operasional (3–5 hari)

**Dependensi:** G0. **Prioritas:** P1.

- Tulis batas modul, tipe hasil check, kontrak API dan decision record untuk perubahan perilaku.
- Tentukan model schedule/job: due time UTC, status pending/running/completed/failed/cancelled, attempt, lease expiry, owner, dan idempotency key.
- Tentukan missed-run policy: satu catch-up terbaru per domain untuk check berkala, bukan ledakan semua interval yang terlewat. Job manual yang diterima tetap punya status sampai terminal.
- Tetapkan urutan hasil check per domain; hasil lama yang selesai terlambat tidak boleh menimpa latest state atau membuka incident palsu.
- Tentukan semantics downtime/unknown/paused, pembulatan SLA, timezone, dan batas bulan.
- Catat keputusan jaringan: target publik default; target internal hanya melalui allowlist administrator yang eksplisit. Daftar allowlist aktual masih TBD.
- Tetapkan target kapasitas dan performa berdasarkan baseline dan profil server, serta RPO/RTO (batas kehilangan data/waktu pemulihan).

**Output:** [TDS](phase-1/technical-design-specification.md), [decision records](phase-1/decisions.md), [test matrix](phase-1/test-matrix.csv), [capacity profile](phase-1/capacity-profile.md), kontrak API69operasi, desain network/data/migrasi dan [hasil G1](phase-1/README.md).

**Gerbang G1:** desain API, transaksi, scheduler, network policy, import/export dan rollback saling konsisten. Tidak ada angka kapasitas yang dipasarkan sebagai hasil pengukuran.

### Fase 2 — Fondasi repositori baru (3–5 hari)

**Dependensi:** G1. **Prioritas:** P1.

- Gunakan folder `App-Mon-Rust` yang sudah dibuat pengguna; periksa isinya dan siapkan repositori Git mandiri bila belum ada tanpa menimpa pekerjaan existing. Salin hanya frontend/source/fixture terpilih dan catat asal commit. Jangan salin `.env`, backups aktif atau `.git` lama.
- Buat workspace minimal dengan satu crate backend; modul di dalam crate. Tambah crate agent saat benar-benar dikerjakan.
- Kunci toolchain dan dependency; implementasi config validation, secret redaction, error mapping, request ID dan structured logging.
- Siapkan pool DB, migration runner terpisah dari startup normal, `/health/live`, `/health/ready`, dan metrics dasar.
- Siapkan Compose terisolasi; kredensial berbeda; build repeatable dan pipeline continuous integration (CI).
- Terapkan cancellation dan drain worker pada SIGTERM; operasi blocking/CPU berat memakai worker terbatas.

**Output:** backend dapat hidup, terhubung DB baru, shutdown, dan dibuild CI.

**Gerbang G2:** DB unavailable menghasilkan readiness gagal; config wajib invalid menggagalkan startup; migration dapat dijalankan pada DB kosong; `fmt`, `clippy`, tests dan image build lulus.

### Fase 3 — Database baseline, auth, config dan domain (5–8 hari)

**Dependensi:** G2. **Prioritas:** P1, kontrol akses wajib sebelum pilot bersama.

- Tulis migration baseline dari hasil fase 0; pertahankan ID dan makna data lama, bukan sekadar nama tabel.
- Buat importer dengan dry-run, mapping timestamp, sequence, UUID, JSON, config, role dan hash password; gunakan snapshot disposable.
- Implement login, `/auth/me`, user administration dan RBAC (role-based access control: pembatasan hak berdasarkan peran).
- Verifikasi bcrypt untuk akun lama; rehash Argon2id setelah compatibility gate/rollback window ditutup sesuai ADR-006; batasi kerja hashing agar runtime tidak tersaturasi.
- Definisikan TTL token, rotasi signing key, akun dinonaktifkan/dihapus, perubahan role, last-admin protection dan rate limit login.
- Implement config public/admin DTO; secret hanya write-only atau masked marker, bukan nilai aslinya. Commit config sebelum mengganti snapshot runtime.
- Implement domain CRUD, canonicalization, metadata, pause/is_active/in_use, interval override dan remove/purge sesuai kontrak.

**Gerbang G3:** user/admin/anonymous diuji pada semua aksi; invalid/expired/revoked token ditolak; config tidak membocorkan secret; kegagalan DB tidak mengubah runtime atau memberi respons sukses; imported user dapat login dengan password lama pada fixture.

### Fase 4 — Monitoring HTTP/TLS dan histori lengkap (6–10 hari)

**Dependensi:** G3. **Prioritas:** P1.

- Bangun satu primitive koneksi keluar untuk checker dan scanner: scheme/port/host parsing, IDNA/IPv4/IPv6, seluruh jawaban DNS dan larangan alamat non-global sesuai policy.
- Gunakan IP tervalidasi pada koneksi aktual sambil menjaga Host dan Server Name Indication (SNI, nama host saat TLS); jangan validasi DNS lalu membiarkan client resolve ulang bebas.
- Validasi setiap redirect dan HTTPS→HTTP fallback; batasi hop, deadline total, ukuran body terdekompresi dan ukuran header. Proxy environment dinonaktifkan atau ditetapkan eksplisit.
- Pisahkan reachability, kode HTTP, validitas sertifikat, dan failure stage. TLS diagnostic yang tidak terverifikasi tidak boleh diberi label verified.
- Ukur latency dengan definisi sama seperti baseline: time-to-first-byte pada jalur yang disepakati; simpan durasi total terpisah.
- Satukan manual, bulk dan scheduled result melalui layanan yang sama. Commit history sebelum menyatakan result durable; latest cache diperbarui setelah commit.
- Implement histori, summary, detail dan pagination dengan batas query.

**Gerbang G4:** alur login → tambah domain → check → history → reload API bekerja; schema field parity diuji; DNS campuran, redirect internal, rebinding simulasi, huge body, slow body, cert invalid dan koneksi timeout punya hasil yang terkontrol tanpa akses jaringan uji yang dilarang.

Checkpoint G4: satu jalur manual single/bulk/trigger memakai checker dan commit service bersama; pending job tersimpan dan hasil/history/latest/ledger/completion atomik. Renewable lease/fencing, scheduler durable, incident dan outbox dilanjutkan di G5. Hasil uji, perbedaan latency/DN/headers, dan batas lingkungan ada pada [laporan G4](phase-4/README.md).

Checkpoint G5: scheduler/queue/fencing/recovery, transaksi hasil/incident/outbox, MAD/digest07WIB, sender bersyarat, durable alert jobs, webhook dan audit selesai serta diuji lokal. Semua status authoritative berada di jobs; alert_jobs hanya SQL view. Bukti crash/restart, socketSIGTERM dan sinkTelegram lokal ada pada [laporanG5](phase-5/README.md). Pengiriman Telegram nyata/hostedCI/AMD64/benchmarkproduksi tidak dijalankan.

### Fase 5 — Scheduler tahan restart, incident dan alert (7–12 hari)

**Dependensi:** G4. **Prioritas:** P1.

- Persist next due dan job state; worker mengambil job dengan transaksi singkat serta lease. Jangan menahan row lock selama request jaringan.
- Jalankan bounded queue/concurrency, total deadline, jitter, retry terbatas, cancellation dan expired-lease recovery.
- Terapkan idempotency untuk satu logical check; duplicate execution boleh terjadi setelah crash tetapi tidak menggandakan history/state. Unique key harus kompatibel dengan constraint hypertable TimescaleDB; jika perlu gunakan tabel ledger biasa.
- Dalam satu transaksi: insert hasil, update latest/domain state, buka/tutup incident, update alert state, enqueue outbox, tandai job selesai, perbarui due time. Jangan menahan transaksi selama HTTP check atau Telegram send.
- Sender outbox berjalan independen dari monitor cycle; claim/lease, retry-after, backoff, throttling, dead-letter dan admin retry yang diaudit. Wajib memfilter `import_hold=false`; outbox legacy yang di-hold saat import Fase3 hanya dilepas sesudah rekonsiliasi operator.
- Pertahankan debounce, recovery, flap detection, mute, latency anomaly dan SSL digest sesuai fixture.
- Dedup lokal mengurangi duplikasi, tetapi Telegram tidak dijanjikan exactly-once: crash sesudah send sebelum commit dapat menghasilkan pesan ganda. Tandai event ID untuk investigasi.

**Gerbang G5:** simulasi restart sebelum/sesudah commit, DB down, duplicate trigger, dua worker, expired lease, Telegram 429/5xx dan shutdown lulus; accepted manual job tetap dapat ditelusuri; tidak ada incident ganda untuk domain/timeline yang sama; alert backlog tetap diproses tanpa menunggu check berikutnya.

### Fase 6 — Frontend untuk pilot inti (4–7 hari)

**Dependensi:** G5; salinan frontend dapat disiapkan sejak G3. **Prioritas:** P1.

- Hubungkan salinan UI ke Rust melalui adapter API; dashboard, login, domain, detail, history dan incident dahulu.
- Pertahankan gaya dan alur existing; migrasikan DTO/API client ke TypeScript bertahap bila membantu kontrak. Jangan memaksa konversi seluruh JSX sebelum pilot.
- Perbaiki incompatibility config secret dan perilaku error; uji 401/403, refresh halaman, pending/stale result, empty state dan loading.
- Sembunyikan/disable menu belum dimigrasi dengan penjelasan status; jangan mengembalikan data palsu.
- Build frontend pada Node/toolchain kompatibel; evaluasi Vite beta existing melalui build dan dependency review, bukan upgrade otomatis.

**Gerbang G6 — Pilot inti:** pengguna uji menyelesaikan alur domain sampai incident/alert pada DB terisolasi; consumer API cocok; tidak ada request UI ke backend lama secara tidak sengaja. Ini milestone pilot, belum pengganti semua fitur produksi.

Checkpoint G6: UI pilot memakai API Rust same-origin; login/session/RBAC, domain/metadata, check 202 dan pemulihan job, history, incident/outbox serta config revision/secret telah diuji pada DB terisolasi. Tidak ada request backend lama atau Telegram nyata. Lint hanya graph pilot; batas toolchain, chunk build dan audit manual ada pada [laporan G6](phase-6/README.md).

### Fase 7 — SLA, time-series, report dan backup (7–12 hari)

**Dependensi:** G5; integrasi UI mengikuti G6. **Prioritas:** P2, wajib sebelum cutover jika dipakai produksi.

- Port SLA, Mean Time To Repair (MTTR), Mean Time Between Failures (MTBF), uptime window dan anomaly sesuai definisi fase 1.
- Uji bulan/timezone Asia/Jakarta, incident lintas bulan, domain paused, missing samples, no-data, open incident dan hasil terlambat.
- Migrasi hypertable, continuous aggregate, refresh, retention dan compression berdasarkan snapshot; uji raw vs aggregate di rentang terbaru dan historis.
- Port PDF monitoring/SSL/SLA/WebShield sesuai scope; pilih renderer setelah spike kecil pada contoh laporan, font dan pagination. Validasi angka dan tampilan.
- Backup: pg_dump, checksum, metadata schema/version, retention, jadwal timezone, batas disk dan subprocess timeout. Jangan mengeksekusi shell dari input user.
- Restore hanya melalui maintenance workflow, validasi format/path/ukuran dan dry-run pada DB disposable; tidak boleh menimpa DB aktif sambil worker berjalan.

**Gerbang G7:** SLA cocok pada dataset sintetis dengan toleransi pembulatan tercatat; laporan visual diperiksa; backup dapat direstore ke DB bersih dan diverifikasi data/integritasnya. Keberhasilan membuat file dump saja belum cukup.

Checkpoint G7: analitik oracle/qualityflags, raw/CAGG termasuk rawterhapus, PDF numerik/visual, jobbackup dan restore maintenance keDBbaru dengan proof/audit lulus lokal. Batas, perbedaan kontrak dan artefak ada pada [laporan G7](phase-7/README.md).

### Fase 8 — Security scanning dan WebShield backend (5–9 hari)

**Dependensi:** G4/G5 dan policy jaringan fase 1. **Prioritas:** P2.

- Port TLS/header/path/port scanner dengan allowlist target/port, concurrency lintas job, body cap dan rate limit. Scan hanya target yang diotorisasi.
- Persist scan job/progress/result agar restart tidak menghapus status; request manual mengembalikan status yang jujur.
- Port blackbox detection, rules CRUD, agent registry, heartbeat, hasil, dashboard dan report; pertahankan proteksi yang sudah ada.
- Pisahkan evidence, score, severity dan keputusan operator. Tidak semua keyword otomatis membuktikan malware.
- Validasi action enum dan audit actor/time/reason; jangan tampilkan quarantine berhasil bila baru mengubah status DB.
- Definisikan protocol agent: version, event ID, hash, observed time, ack, credential rotation/revocation dan payload limit.

**Gerbang G8:** fixture clean/malicious sintetis menghasilkan expected evidence; pengujian false positive/negative dicatat per corpus; job progress tahan restart; API key agent yang dicabut ditolak; triage tidak mengklaim aksi filesystem yang belum dikonfirmasi.

### Fase 9 — WebShield Agent Rust (8–15 hari)

**Dependensi:** G8 dan [baseline agent Python eksternal](phase-0/agent-baseline.md) yang sudah diperiksa pada Fase 0. **Prioritas:** P2; port fitur yang terkonfirmasi, tambah spool/ack/reconciliation sesuai requirement target.

- Tetapkan target awal Linux; API/backend di macOS boleh untuk development. Build/test arsitektur server nyata ditentukan pada fase 0.
- Watcher melakukan initial scan, debounce, rename/delete handling dan periodic reconciliation; overflow watcher memicu rescan.
- Batasi watch root, symlink traversal, ukuran file, hashing/scan CPU, exclusion, jumlah open file dan antrean.
- Gunakan spool lokal berbatas ukuran untuk event offline; ack setelah server commit, resend dengan event ID sama, server dedup. Tetapkan kebijakan spool penuh dan tampilkan health degraded.
- Evaluasi YARA-X terhadap rules aktual, compile errors, timeout/resource budget dan distribusi rule version. Jangan mengeksekusi file yang diperiksa.
- Untuk quarantine nyata, pisahkan command lifecycle requested/running/succeeded/failed, allowlist root, verifikasi hash sebelum aksi, backup/restore dan audit; default pilot hanya deteksi sampai workflow ini diuji.
- Paket systemd, konfigurasi, permission minimum, upgrade/rollback, onboarding dan pengelolaan credential.

**Gerbang G9:** heartbeat, event offline→online, reboot, watcher overflow, duplikasi, symlink dan file berubah saat scan diuji; resource berada dalam budget fase 1; revoke credential berlaku; tidak ada klaim karantina sukses tanpa ack agent.

Checkpoint G9: agent detection-only, watcher bounded, spool/ack/recovery, YARA-X/PHP AST dan paket systemd selesai serta diuji lokal LinuxARM64. Reboot host nyata, workload produksi dan AMD64 tetap untuk pilot. [Laporan G9 dan bukti](phase-9/README.md).

### Fase 10 — Rehearsal migrasi, hardening dan pilot penuh (5–8 hari + observasi)

> **Status 5 Desember 2026: G10 belum lulus; Fase 11 ditahan.** COMMITFIX meluluskan commit SLO250ms, normal, agent, resource, dan cleanup. Mixed masih gagal karena empat API503 STORAGE_UNAVAILABLE dan satu job dengan error sama di luar fault. Pengguna melaporkan kemungkinan pg_dump bersamaan; penyebab pasti belum terbukti. Guard backup host dan diagnosis PostgreSQL diperbaiki tanpa mengubah image atau mengizinkan error. [Review terbaru](phase-10/g10-review-20261205.md).

Gunakan [update BACKUPGUARD untuk COMMITFIX](../../../artifacts/devserver-validation/JALANKAN-UPDATE-BACKUPGUARD-20261205.md) setelah mengatur jendela tanpa backup. Dev100GB dan produksi200GB tetap sesuai klarifikasi pengguna. Penerimaan operator/produksi masih terbuka; keputusan18jam percobaan+6jam pemulihan tidak diminta ulang.

Riwayat bukti tetap tersedia: [review COMMITFIX sebelumnya](phase-10/g10-review-20261204.md), [izin CA](phase-10/ca-permissions-fix-20261203.md), [transisi drain](phase-10/drain-transition-fix-20261203.md), dan [port restart](phase-10/restart-ports-fix-20261204.md).

**Dependensi:** seluruh fitur wajib pada parity matrix sudah lulus. **Prioritas:** P1 untuk rilis.

- Jalankan full import pada salinan data; cocokkan count per tabel/periode, ID/sequence, foreign key, unresolved incident, latest history dan sampel SLA/report.
- Inventaris ulang perubahan Python sejak baseline; klasifikasikan patch untuk dibawa ke Rust atau dianggap tidak relevan.
- Regression test lintas role, contract diff, browser smoke, load/soak, fault injection dan restore drill.
- Profil uji: domain cepat, lambat, timeout, TLS gagal, body besar, DNS gagal, backlog saat restart; tentukan angka domain dari kapasitas nyata, bukan angka demo.
- Ukur CPU/RSS, connection count, p95 API, scheduler lag, queue age, commit failures, outbox age, missed deadline dan agent spool usage.
- Replay fixture/snapshot dengan scheduler/send off; shadow live hanya untuk subset target dan rate yang disetujui agar tidak menggandakan beban/alert.
- Lengkapi runbook deploy, incident, schema migration, credential rotation, backup/restore dan rollback.

**Pelaksanaan uji panjang:** sesuai arahan pengguna1Desember2026, soak dan50agent dijalankan mandiri di dev server; chat tidak perlu aktif. Gunakan [paket validasi dev server](phase-10/devserver-validation/README.md), serahkan arsip bukti untuk review. Uji singkat integrasi tidak menggantikan durasi penerimaan.

**Gerbang G10:** seluruh test wajib lulus; tidak ada P0/P1 terbuka untuk scope rilis; selisih data/perilaku dijelaskan; resource sesuai budget; operator dapat menjalankan rollback drill.

### Fase 11 — Cutover dan observasi (1–2 hari + jendela observasi disepakati)

**Dependensi:** G10, backup teruji dan operator siap. **Prioritas:** P1.

- Catat waktu freeze; hentikan mutasi UI lama dan penerimaan job baru. Drain worker lama dan outbox; simpan ledger job belum selesai.
- Hentikan scheduler/sender/backup scheduler lama; ambil final snapshot beserta manifest dan checksum.
- Import ke DB Rust, restore sequence/config dengan secret dari environment baru, jalankan validasi data otomatis.
- Jalankan Rust dalam maintenance, lakukan read smoke dan internal synthetic check; baru pindahkan proxy/traffic dan buka writer baru.
- Aktifkan satu scheduler/sender; re-enroll atau rotasi credential agent sesuai keputusan fase 8. Jangan memindahkan API key diam-diam dengan asumsi kompatibel.
- Pantau error, job lag, state incident dan alert duplikat pada jendela observasi yang meliputi batas periode penting seperti digest/backup. Durasi final ditetapkan dari jadwal operasional.

**Gerbang G11:** owner operasional menerima bukti parity dan health; monitoring/alert/backup berjalan; versi lama dipertahankan read-only selama masa rollback. Penghapusan data lama merupakan pekerjaan terpisah setelah retention disepakati.

## 7. Matriks tanggung jawab modul

| Modul | Tanggung jawab | Kontrak penting | Fase |
|---|---|---|---|
| auth/users | Identitas, role dan revocation | Token/claims dan izin aktual | 3 |
| config | Konfigurasi tervalidasi dan secret policy | Commit-before-publish, DTO terpisah | 3 |
| domains | Metadata dan lifecycle domain | Canonical name, pause/delete/purge | 3 |
| network | Resolusi dan koneksi target | Policy berlaku untuk setiap koneksi/hop | 4 |
| monitoring | HTTP/TLS dan result normalization | Satu result model dan error stage | 4 |
| history | Penyimpanan dan query hasil | Durable commit, bounded reads | 4–5 |
| scheduler | Due time, job, lease dan recovery | Idempotency dan status accepted job | 5 |
| incidents | Transisi sehat/gagal/pulih | Satu active incident per domain sesuai rule | 5 |
| alerts | Evaluasi state dan outbox | State/outbox satu transaksi, sender terpisah | 5 |
| sla/timeseries | Perhitungan periodik | Unknown/paused/timezone eksplisit | 7 |
| reports | Export dokumen | Angka konsisten dengan API dan layout benar | 7 |
| backup | Snapshot/restore maintenance | Dump terverifikasi dan versi schema | 7 |
| security/webshield | Job scan, evidence dan triage | Target terotorisasi, action jujur | 8 |
| agent | Observasi filesystem dan pelaporan | Event dedup, ack setelah commit | 9 |

Jangan membuat repository trait, event bus atau lapisan domain/application/infrastructure untuk setiap modul secara otomatis. Mulai dengan function/module biasa; abstraksi ditambah bila ada batas substitusi atau kompleksitas yang nyata.

## 8. Migrasi database dan konsistensi data

Strategi utama adalah copy/import ke database baru pada cutover terkontrol. Tidak ada dual-write Python/Rust. Nama tabel dapat dipertahankan untuk memudahkan mapping, tetapi skema target boleh mendapat kolom/constraint baru yang dimigrasikan eksplisit.

Inventaris minimum: `check_history`, `app_config`, `monitored_domains`, `incidents`, `alert_state`, `alert_outbox`, `users`, `security_scans`, `agents`, `scan_jobs`, `scan_results`, `yara_rules`, `file_baselines`, `alerts_webshield`, serta `backup_log` dari startup DDL. Views, policies dan extension berada dalam manifest terpisah.

Aturan import:

1. Validasi schema source/version dan ukuran; tolak schema tak dikenal sebelum menulis.
2. Tentukan dependency order parent→child; preserve ID, checksum manifest, reset sequence sesuai ID maksimum.
3. Tentukan konversi timestamp naive secara eksplisit dari baseline; jangan menambahkan offset WIB dua kali.
4. Audit duplicate/open incident dan orphan data sebelum menambah constraint. Data bermasalah masuk laporan rekonsiliasi, bukan dibuang diam-diam.
5. Outbox sent tidak dikirim ulang; pending dipindahkan hanya setelah sender lama berhenti dan policy retry tercatat. Pesan yang status send-nya ambigu ditandai untuk review.
6. Import job in-flight dengan status/recovery policy yang ditentukan; lease proses lama tidak berlaku di server baru.
7. Restore rule source/config tetap memerlukan validasi; token dan credential yang sudah dicabut tidak diaktifkan kembali.
8. Validasi count, key/foreign key, min/max timestamp, sample checksum, latest result, incident state dan SLA; simpan laporan sebelum writer dibuka.

## 9. Pengujian dan Definition of Done

| Tingkat | Fokus | Bukti wajib |
|---|---|---|
| Unit | Parsing target, classifier, SLA, transition, retry | Input/output deterministik; clock terkontrol |
| Integrasi PostgreSQL | Transaksi, lock/lease, unique, import | Database ephemeral; bukan SQLite pengganti PostgreSQL |
| Integrasi TimescaleDB | Hypertable, aggregate, retention, restore | Extension/image target yang dikunci |
| Contract | Endpoint Python vs Rust | Fixture sama; semua intentional difference tercatat |
| HTTP/TLS lokal | Redirect, mixed DNS, cert, timeout, body cap | Target sintetis; bukti policy koneksi aktual |
| Fault/restart | Crash, DB fail, duplicate, lost ack | Tidak ada sukses palsu, state dapat direkonsiliasi |
| UI | Login, role, domain, history, incident, export | Browser smoke dan frontend build |
| Detection | Clean/malicious corpus sintetis | Confusion counts; tidak mengklaim akurasi umum dari corpus kecil |
| Performance | Kapasitas sesuai server | Baseline dan Rust memakai fixture/hardware setara |
| Operasi | Backup, restore, cutover, rollback | Rehearsal disposable dan runbook dapat diikuti |

Definition of Done untuk setiap modul: requirement/parity ID terpenuhi; test positif/negatif lulus; errors/metrics tersedia; permission diuji; schema/config terdokumentasi; tidak ada secret di log/response; build CI lulus; perubahan perilaku dan rollback tercatat. Coverage angka saja bukan gerbang kualitas.

Pipeline target: format → lint → unit → PostgreSQL/Timescale integration → contract → frontend build → container build. Dependency advisory/license review dilakukan terhadap versi terkunci sebelum rilis; tidak ada klaim vulnerability berdasarkan nomor versi saja.

## 10. Prioritas perbaikan

| ID | Prioritas | Perbaikan | Dependensi | Risiko regresi / mitigasi |
|---|---|---|---|---|
| FIX-01 | P1, sebelum pilot | Network policy dan bounded HTTP read | G1/G3 | Internal target bisa terblok; allowlist eksplisit dan fixture redirect |
| FIX-02 | P1, sebelum pilot | Public config tanpa secret; commit-before-publish | G2 | Form config harus memakai marker, bukan round-trip secret |
| FIX-03 | P1, sebelum pilot | History/incident/alert/outbox satu transaksi | G4 | Uji crash/duplicate/out-of-order |
| FIX-04 | P1, sebelum pilot | Durable schedule/job dan lease recovery | G4 | Catch-up storm dicegah; load test restart |
| FIX-05 | P1, sebelum cutover | Bcrypt compatibility dan token revocation | G2 | Fixture akun lama; invalidasi sesi saat cutover terdokumentasi |
| FIX-06 | P1, sebelum cutover | Baseline schema + importer + restore rehearsal | G0 | Constraint/Timescale compatibility diuji pada snapshot |
| FIX-07 | P2 | Histori manual/scheduled memakai mapping sama | G3 | Contract fixture semua field |
| FIX-08 | P2 | Agent protocol dan action acknowledgment | G8 | Aksi filesystem hanya setelah workflow command teruji |
| FIX-09 | P2 | Frontend typed client dan reproducible toolchain | G3 | Konversi bertahap, browser smoke |
| FIX-10 | P3 | Pemisahan worker proses atau optimasi tambahan | Data benchmark | Hanya bila batas kapasitas terbukti |

Tidak ada P0 yang dinyatakan terkonfirmasi dari pemeriksaan statis terbatas ini. Bila aplikasi aktif mengembalikan secret terisi kepada role yang tidak berhak, memakai kredensial default, atau dapat menjangkau jaringan terlarang, jadwalkan containment pada Python terpisah dari rewrite. Validasi deployment diperlukan untuk menentukan urgensi aktual.

## 11. Kapasitas, observability dan target awal

Angka final ditetapkan pada fase 1 dari kebutuhan aktual. Proposal yang bisa diuji: tidak ada kehilangan acknowledged/committed record dalam crash test; nol duplicate logical result untuk key sama; semua job accepted memiliki status; seluruh unauthorized request ditolak. Profil dan batas penerimaan Fase10 kini tercatat pada phase-10/pilot-load.md serta paket devserver-validation; hasil aktual tetap dinilai terhadap batas tersebut.

Metrics wajib: check_total per outcome, check_duration, scheduler_due_lag, queue_depth/oldest_age, lease_recovery_total, commit_failures, incident_transition_total, outbox_pending_age, alert_send_failure, DB pool wait, active network request, blocked target, body_limit_hit, dan agent spool depth. Domain/URL tidak dijadikan label metrik tanpa batas karena cardinality; detail masuk log yang disanitasi.

Liveness berarti proses hidup; readiness mensyaratkan DB/schema siap. Ketika persistence unavailable, jangan terus mengumpulkan hasil tak terbatas di memori atau menandai check tersimpan. Readiness dan backpressure harus menjelaskan kondisi degraded.

## 12. Cutover gagal dan rollback

**Pemicu:** kegagalan auth massal, data mismatch, monitoring berhenti, kebocoran secret, incident/alert salah berulang, atau resource melampaui budget yang disepakati.

| Waktu kegagalan | Tindakan | Konsekuensi data |
|---|---|---|
| Sebelum writer Rust dibuka | Hentikan Rust; pulihkan proxy dan scheduler lama dari titik freeze | Tidak ada data baru Rust yang perlu direkonsiliasi |
| Sesudah writer Rust dibuka | Bekukan mutasi Rust; stop worker/sender; snapshot DB Rust; rekonsiliasi delta sebelum buka writer Python | Mengembalikan proxy saja tidak cukup; record Rust perlu export mapping atau gap eksplisit |
| Reverse import tidak aman | Pertahankan maintenance; prioritaskan fix-forward atau terima gap hanya lewat keputusan operasional | Tidak mengklaim zero-data-loss rollback |

Exporter delta untuk tabel yang berubah harus dibuat dan diuji sebelum cutover bila RPO menuntut tidak kehilangan mutasi baru. Record yang tidak kompatibel (job baru, format config, hash Argon2id) memerlukan strategi khusus: adapter, mapping, atau pembatasan rollback. Python lama tidak diasumsikan dapat membaca hash Argon2id; opsi awal adalah menunda rehash produksi sampai jendela rollback berakhir atau menyediakan verifier kompatibel yang diuji. Jangan mengubah hash kembali tanpa plaintext password.

Downtime maksimal24jam. Pengguna menjadi pengambil keputusan dan menyetujui18jam percobaan serta6jam cadangan pemulihan. Migrasi berbasis backup/reset diterima; backup18Juni2026 terpilih dengan waktu lama WIB/Asia-Jakarta. Ini bukan RPO nol maupun hasil ukur RTO native. Setelah write Rust, jalur teruji adalah restore Rust/fix-forward; belum ada exporter delta balik ke Python. Bukti server/operator tetap diperlukan sebelum G10 penuh.

## 13. Estimasi dan milestone

| Milestone | Fase | Estimasi kumulatif aktif |
|---|---|---|
| Desain siap implementasi | 0–1 | 6–10 hari |
| Fondasi dan auth/data/domain | 0–3 | 14–23 hari |
| Pilot monitoring inti dan UI | 0–6 | 31–52 hari |
| Fitur lanjutan backend | 0–8 | 43–73 hari |
| Agent dan rehearsal penuh | 0–10 | 56–96 hari |
| Cutover | 0–11 | 57–98 hari + observasi |

Dengan satu engineer, keseluruhan sekitar 12–20 minggu kerja aktif, belum termasuk buffer 20–30% untuk kompleksitas data/agent dan waktu observasi. Ini perkiraan perencanaan dengan confidence rendah sampai G0/G1 selesai. Jika agent tersedia di repo lain atau fitur tertentu tidak wajib, scope dan estimasi dihitung ulang. Tidak ada tanggal selesai kalender yang dijanjikan.

Jalur utama: baseline → TDS → fondasi → auth/data/domain → network/check/history → durable scheduler/incident/alert → UI pilot → fitur wajib → rehearsal → cutover. Agent dapat menjadi rilis lanjutan bila parity matrix menyatakan demikian; keputusan ini tidak diasumsikan sekarang.

## 14. Keputusan yang harus dilengkapi dan pekerjaan pertama

| Pertanyaan | Default perencanaan | Batas keputusan |
|---|---|---|
| Jumlah domain, interval minimum, volume data | 50 domain/60detik; backup terpilih570.670baris histori; profil30hari2.160.000baris | Sebelum G1 untuk sizing sementara; snapshot sebelum importer |
| Target internal dan CIDR yang diizinkan | Internal dikonfirmasi; allowlist admin wajib, nilai aktual TBD | Sebelum uji target nyata |
| Linux/arsitektur agent dan source existing | Python source eksternal sudah diperiksa; target Ubuntu24.04 AMD64,4vCPU/8GB/200GB | Sebelum fase 9 |
| SLA saat pause/no-data | Harus dijelaskan, jangan hitung sebagai uptime diam-diam | Sebelum fase 7 |
| Downtime, RPO/RTO, rollback window | Pengguna pemilik keputusan;18jam percobaan+6jam pemulihan; backup/reset diterima, bukan RPO nol; RTO native belum diukur | Sebelum G10 |
| Fitur produksi yang wajib pada rilis pertama | Semua existing punya keputusan parity eksplisit | Sebelum G1 dan cek ulang G10 |
| Pemilik review dan operasi | Pengguna pemilik keputusan; pelaksana pemulihan key dan drill server perlu dicatat | Sebelum pilot bersama dan cutover |

Fase0–9 selesai berdasarkan verifikasi lokal terisolasi. Scheduler durable, lease/fencing/recovery, incident, MAD/digest SSL, sender bersyarat dan webhook telah diimplementasikan. Bukti G5 mencakup 41 tes workspace, 15 tes PostgreSQL, 14 pemeriksaan proses, lint, build dan Compose. G6 menambahkan UI pilot, 42 tes workspace, 16 tes PostgreSQL, 8 tes kontrak API, 17 alur browser dan 12 audit axe tanpa violation (pemeriksaan manual incomplete tetap dicatat). G7 menambahkan SLA/coverage, Timescale, PDF dan backup/restore dengan57tes Rust,19tes PostgreSQL,10tes frontend,18alur browser serta cleanrestore/audit terverifikasi. G8 menambahkan scanner/security jobs dan WebShield backend/protocol,66tes Rust,21tes PostgreSQL,13tes frontend,10alur browser dan11audit axe tanpa violation; actualprocessrestart serta PDF terverifikasi lokal. G9 menambahkan agent Rust Linux,89tes workspace normal,23tes agent Linux,21tes PostgreSQL dan10skenario integrasi release; resource1.000file+200perubahan lulus pada0,25CPU/256MiB. Fase10 sedang dituntaskan: rehearsal backup terpilih serta regresi kandidat105Rust+30PostgreSQL lulus lokal; pengujian penuh berpindah ke dev server sesuai arahan pengguna. Image LinuxAMD64 telah dibangun/diuji lokal melalui emulasi. Telegram nyata, database/target produksi, hostedCI, penerimaan native Ubuntu dan cutover belum dijalankan. Fase11 menunggu G10 dan konfirmasi pengguna.


### Pembaruan Fase 10, 6 Desember 2026

Profil penuh BACKUPGUARD run `appmon-dev-pilot-20261205065740-91ba1b` lulus seluruh kriteria teknis; 42 file bukti diverifikasi. Penerimaan produksi tetap terpisah. Pengguna mengonfirmasi menjadi pemilik keputusan, eksekutor pemulihan dan pengelola key. Prioritas yang diotorisasi adalah instalasi dev Ubuntu permanen dengan data backup dan UI operasional, tanpa memulai Fase 11. Paket dan urutan instalasi: [deploy/dev/README.md](../../deploy/dev/README.md). Import 570.670 histori, persistensi stop/start, HTTP UI/readiness dan restore drill 35 tabel lulus lokal; login serta penggunaan nyata oleh operator pada dev server masih perlu dikonfirmasi. Tidak ada server produksi diakses.


### Pembaruan operasional Fase 10 — 8 Desember 2026

Perbaikan SLA >50 domain, Visual Timeline dan diagnostik monitoring tersedia pada [review SMOKEFIX](phase-10/smokefix/README.md). Regresi lokal tidak menggantikan verifikasi monitoring nyata pada Ubuntu. Paket update mempertahankan database/kunci dan tidak menerapkan allowlist otomatis. G10 belum disahkan; Fase 11 tetap ditahan.

### Rencana penyederhanaan monitoring BNPB — 8 Desember 2026

Pengguna meminta alur cukup menambahkan bnpb.go.id atau subdomainnya tanpa host/CIDR tambahan. [Rencana detail dan handoff](phase-10/domain-monitoring-simplification/README.md) menetapkan izin domain otomatis untuk HTTP80/HTTPS443, DNS private yang tervalidasi, penolakan alamat khusus serta validasi setiap redirect. Status masih rencana, belum ada perubahan kode/izin dev. Pekerjaan tetap Fase10; G10 belum disahkan dan Fase11 ditahan.

### Implementasi penyederhanaan BNPB — 9 Desember 2026

[Laporan dan bukti lokal](phase-10/domain-monitoring-simplification/implementation-report-20261209.md) mencatat konfigurasi suffix admin, batas HTTP80/HTTPS443, DNS pinning/redirect, UI sederhana serta paket update/rollback dev. Root BNPB nyata lokal menghasilkan HTTP200/TLS verified pada dua slot scheduler baru; private memakai fixture. Backup/restore35tabel dan rollback image/kebijakan lulus pada instalasi sintetis terpisah. Ubuntu belum diperbarui; seluruh domain, target private nyata, kapasitas/operasi serta agent nyata masih perlu penerimaan. G10 belum disahkan; Fase11 belum dimulai.
