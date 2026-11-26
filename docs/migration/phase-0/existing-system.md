# Baseline Sistem Existing NetWatch

> **Document Type:** Existing System Inventory — Fase 0
> **Status:** Source inventory selesai; verifikasi runtime/data operasional terpisah
> **Owner:** Pengembang NetWatch
> **Last Updated:** 2026-11-26
> **Related Documents:** [Rencana migrasi](../implementation-plan.md), [Feature parity](feature-parity.csv), [API contract](api-contract.yaml), [Database baseline](database-baseline.md), [Hasil baseline test](baseline-test-results.md), [Baseline agent eksternal](agent-baseline.md)
> **Source:** `master`, commit `8d7cb4aa9e36efadc8c7040c2f7b7cd7e2ef9701`.

## 1. Jenis bukti dan batas klaim

Dokumen ini menjelaskan implementasi source lokal, bukan perilaku deployment produksi yang sudah disaksikan. Path/baris di bawah relatif terhadap root repositori NetWatch. `Observed source` berarti cabang kode ditemukan; tidak berarti fitur lulus uji end-to-end. Bukti eksekusi terpisah: suite existing pada salinan disposable mencatat 116 passed, 2 warnings; jaringan aktual diblokir. Export OpenAPI tanpa lifespan/server/koneksi DB memuat 70 operasi/60 path, termasuk metrics, dan cocok dengan 69 route aplikasi statis. Replay fixture menjalankan classifier/handler dengan network mock, bukan request ke target nyata. Lihat [hasil baseline test](baseline-test-results.md), `evidence/openapi-runtime.json`, `evidence/fixture-observations.json` dan [fixtures](fixtures/README.md) untuk provenance serta batas bukti.

Skill REA membatasi analisis aplikasi yang source-nya lengkap ke alat repositori biasa. Karena target ini adalah source FastAPI/React lengkap, inventaris memakai pembacaan source dan analisis AST, bukan dekompilasi. Tidak ada REA Evidence ID yang diklaim untuk output ini. REA runtime capture/package analysis dapat digunakan kelak ketika artefak/aplikasi berjalan yang relevan tersedia.

Proyek Rust tujuan adalah folder `../App-Mon-Rust`, telah dibuat pengguna. Saat inventaris dimulai, folder kosong. Status isi dan Git tersebut bukan bukti implementasi Rust sudah dibuat. Pada fase ini tidak ada service Rust, pemindahan database, atau perubahan source produksi.

## 2. Stack source saat ini

| Bagian | Bukti | Kondisi source |
|---|---|---|
| Backend | `backend/requirements.txt`, `backend/Dockerfile` | Python, FastAPI 0.115.5, Uvicorn, Pydantic 2.10.3 |
| Persistence | `backend/models.py:156–252` | SQLAlchemy 2.0.36; sync engine dan asyncpg engine opsional |
| HTTP/TLS | `backend/checker.py`, `backend/security.py` | httpx, asyncio TLS streams, cryptography |
| Auth | `backend/auth.py:35–75` | bcrypt, JWT HS256, bearer header |
| Frontend | `frontend/netwatch-ui/package.json`, `src/main.jsx` | React 19.2 range, JSX, Vite 8 beta range, Tailwind, Radix, Recharts |
| Database | `docker-compose.yml`, `docker-compose.prod.yml` | TimescaleDB 2.17.2 image dengan PostgreSQL 16 |
| PDF | `backend/routers/report.py`, `backend/sla.py`, `backend/webshield.py:492` | ReportLab |
| Deployment | Compose files, kedua Dockerfile, `nginx.conf` | Container backend, frontend, database; proxy HTTP |
| Tests | `backend/pytest.ini`, `backend/tests/conftest.py` | pytest, pytest-asyncio; SQLite file untuk tests |
| Observability | `backend/main.py:46–78`, `:270–301` | Structured-format logs, correlation ID, optional Prometheus instrumentation |

Versi manifest tidak membuktikan versi package/container yang sedang berjalan. Tidak ada Rust source dalam baseline lama. React tetap dipertahankan dalam target, backend diganti Rust/Axum/Tokio/SQLx sesuai rencana pengguna.

## 3. Topologi dan dependency flow

```mermaid
flowchart LR
    Browser[React SPA] -->|/api/*| Proxy[Vite dev proxy atau Nginx]
    Proxy -->|prefix /api dibuang| API[FastAPI routers]
    API --> Auth[Bearer JWT guard]
    API --> Shared[Config dan results_store runtime]
    API --> DB[(PostgreSQL / TimescaleDB)]
    API --> Checks[HTTP dan TLS checker]
    Checks --> Targets[Target domain]
    Scheduler[MonitorScheduler] --> Checks
    Scheduler --> SLA[Incident dan SLA]
    Scheduler --> Alerts[Alert state dan outbox]
    SLA --> DB
    Alerts --> DB
    Alerts --> Telegram[Telegram API]
    Backup[BackupScheduler] --> PgTools[pg_dump / pg_restore / psql]
    PgTools --> DB
    Agent[Python Agent eksternal] -->|X-API-Key| API
```

`/api` adalah prefix proxy frontend, bukan prefix seluruh backend. Route WebShield backend memakai `/v1/webshield`; contoh request melalui UI menjadi `/api/v1/webshield`. Kedua proxy menghapus `/api`. `src/lib/api.js` memakai `VITE_API_BASE` atau default `/api`, sedangkan `src/lib/webshield_api.js` memiliki base `/api/v1/webshield` tetap.

Backend adalah satu aplikasi dengan router terpisah dan beberapa modul service besar. Scheduler dan backup berjalan dalam proses aplikasi, bukan service daemon terpisah. Menambah proses backend tanpa koordinasi scheduler/worker dapat menggandakan aktivitas; ini risiko desain yang perlu diuji, bukan observasi deployment multi-worker.

## 4. Lifecycle aplikasi existing

### Startup (`backend/main.py:88–178`)

1. Membuat dua shared HTTP client: verified dan insecure; keduanya mengikuti redirect. Pool maksimum 200 connections/50 keepalive.
2. Menjalankan `init_db()`, `_init_extra_tables()` dan seed admin bila belum ada user. Error initialization dicatat sebagai warning lalu startup berlanjut.
3. Memuat config dari tabel key/value dan domain `is_active` ke scheduler. Ada cabang migrasi port config legacy di lifecycle.
4. Mengisi `results_store` dari latest history: PostgreSQL memakai `DISTINCT ON`, fallback lain query latest per domain.
5. Memulai MonitorScheduler dan BackupScheduler. Backup startup hanya bila config opt-in.
6. Bila Telegram token di config ada, mendaftarkan bot commands melalui API Telegram.

Initialization yang gagal tidak otomatis menghentikan semua fase berikutnya. Readiness memeriksa DB dan scheduler, tetapi bukan bukti migration schema lengkap atau worker mampu commit.

### Shutdown (`backend/main.py:180–187`, `backend/scheduler.py:219–247`)

Lifecycle memanggil scheduler stop dan backup stop, lalu menutup verified HTTP client. Scheduler mencoba menunggu main task dan membatalkan cleanup/digest. Insecure HTTP client tidak tampak ditutup dalam blok shutdown ini. Pending history writes dan global HTTP client alerts perlu drain/closure eksplisit pada target Rust; keberhasilan shutdown/crash belum disimpulkan dari kode saja.

## 5. Identitas dan hak akses

- Login membaca user DB, memverifikasi bcrypt, menolak inactive, mencatat last login dan menerbitkan JWT (`routers/auth.py:14–26`).
- `Role` yang diterima model auth adalah `admin`/`user` (`auth.py:32`). Model DB masih memiliki default/comment `viewer/operator` (`models.py:150`), sehingga data legacy perlu inventaris aktual sebelum import.
- `get_current_user()` mengambil username/role dari token; guard normal tidak membaca ulang status akun dari DB (`auth.py:70–88`). Penghapusan, disable, atau perubahan role di DB belum dibuktikan membatalkan token lama.
- User dapat membaca sebagian besar monitoring/history/report dan memulai single security scan melalui GET. Admin diperlukan untuk domain mutation, manual HTTP check/bulk, config mutation, backup dan batch security scan. API inventory adalah referensi lengkap per endpoint.
- Protected frontend actions memakai flag `isAdmin`; ini UX guard, bukan pengganti backend authorization.
- `AuthContext` menyimpan token di memori React; refresh halaman kehilangan sesi. Preferensi bahasa disimpan di localStorage, token tidak.
- Endpoint webhook Telegram tidak memiliki JWT dependency; validasi actor/chat dalam command handler perlu dinilai per command sebelum menganggap webhook aman.
- Agent menggunakan `X-API-Key`; registry menyimpan hash key, bukan source executable agent (`webshield.py:83–111`).

## 6. Domain, HTTP, TLS dan status

### Domain lifecycle

`is_active=false` menghapus domain dari scheduler/cache. `in_use=false` mempertahankan domain di daftar runtime tetapi tidak dijadwalkan dan diberi `monitoring_paused`. `scan_interval_override` memperbarui cache override dan due time. Kedua flag bukan sinonim (`routers/monitor.py:75–128`).

Create domain mendaftarkan runtime dan menambahkan row bila belum ada, lalu immediate check background. Bila DB gagal, cabang fallback masih dapat mendaftarkan runtime. Delete juga menghapus runtime dahulu dan menelan DB error. Target Rust perlu sukses setelah persistence, bukan meniru sukses semu (`routers/monitor.py:132–184`).

### Semantik HTTP existing (`checker.py:64–148`)

| Kondisi source | Hasil existing |
|---|---|
| Response HTTP status `<500` | `online=true`, termasuk 3xx/4xx |
| Status `>=500` | `online=false` |
| Timeout | Offline dengan error |
| HTTPS certificate error | Mencoba diagnostic unverified bila client tersedia, kemudian HTTP fallback bila gagal |
| HTTPS connection error lainnya | Dapat fallback ke HTTP |
| Latency | Elapsed sebelum response header diterima; bukan full body download time |
| Body | Dibaca seluruhnya pada `_fetch`; size adalah panjang bytes hasil baca |
| Resolved IP | Lookup/cache terpisah yang dilampirkan ke hasil; bukan bukti IP tersebut dipakai httpx |

Replay fixture terisolasi juga mengamati 404 dan 429 sebagai online pada classifier existing. Rust harus membedakan reachability, healthy status dan TLS trust. Perubahan semantik yang diperlukan dicatat sebagai intentional difference, bukan sekadar mengganti nama `online`.

### Semantik TLS existing (`checker.py:153–250`)

DNS lookup memiliki budget terpisah dari inner TLS timeout. TLS verified memakai SNI domain dengan IP hasil resolver. Jika sertifikat tidak terverifikasi, source membuka koneksi ulang diagnostic tanpa certificate verification. `valid` disetel berdasarkan `days_remaining > 0`, sementara `verified` terpisah; karena itu `valid=true` tidak menjamin trusted chain/hostname. Expiry memakai floor jumlah hari. Grade berbasis TLS version/cipher/expiry melalui config. Replay builder fixture menunjukkan `valid=true` dan `verified=false` dapat bersamaan; tidak ada handshake target nyata pada replay itu.

### Network boundary

`_clean()` membatasi hostname/IP literal tetapi tidak memverifikasi semua DNS answer. General HTTP client mengikuti redirect. Blackbox sudah mempunyai DNS guard semua answer, redirect off dan body cap 5 MiB; guard terpisah dari koneksi masih menyisakan kebutuhan desain connection-bound resolution (`deps.py:51–70`, `webshield.py:399–454`). Kebijakan target internal aktual belum diketahui.

## 7. Scheduler, hasil dan incident

MonitorScheduler menyimpan domains/results/due time dalam memori proses. Concurrency memakai clamp berdasarkan domain count dan config min/max/divisor. Interval pilihan source dari 1 menit hingga daily; default config 5 menit. Pengguna menetapkan interval minimum 60 detik untuk 50 domain pada target; config live deployment belum dibaca. Due time monotonic tidak persisted, startup force-all (`scheduler.py:30–62`, `:83–180`, `:340–422`).

Per check: HTTP dan TLS concurrent → update runtime latest → incident processing → alert processing. History dibatch setelah cycle. Postprocessing dan history tidak satu transaksi. Manual single check, bulk check, immediate add dan scheduler mempunyai perbedaan mapping/proses; bulk handler yang diperiksa tidak memanggil incident/alert processing (`routers/check.py:15–83`, `routers/monitor.py:241`, `scheduler.py:311–374`).

SLA incident dibuka bila hasil HTTP offline, ditutup bila HTTP online, diabaikan bila `http` tidak ada (`sla.py:89–115`). Guard existing mencari satu incident open tetapi belum ada bukti concurrency uniqueness/replay protection. Target Rust memerlukan atomic persistence dan idempotency.

Result list menyediakan full, summary dan detail. Sebelum check pertama, `checked_at=null`, bukan timestamp palsu. Summary memang membuang field berat; polling UI tidak boleh menganggap summary sebagai full result (`routers/monitor.py:187–231`).

## 8. SLA dan time-series

SLA uptime existing adalah rasio online check / total check, dibulatkan empat desimal; no-data menghasilkan 0%. Ini bukan kalkulasi uptime berbobot durasi. Incident yang dipilih hanya yang `started_at` di dalam periode. Resolved downtime dijumlah dari durasi tersimpan; open downtime memakai `now-started_at`. Incident lintas periode dan open incident pada historical month memerlukan definisi target yang eksplisit (`sla.py:201–264`).

MTTR dihitung dari resolved incident duration; MTBF memakai `(period_secs-total_downtime)/incident_count` dengan uptime seconds clamp nonnegative. Nilai ini perlu oracle independen dalam fixture, tidak hanya menyalin rumus.

PostgreSQL menggunakan continuous aggregates untuk count bila tersedia dan raw fallback bila query view gagal. Avg/p95 berasal raw query; SQLite fallback percentile memakai indexed sorted sample, sehingga percentile continuous PostgreSQL tidak otomatis identik (`sla.py:127–198`). Histori raw yang sudah terhapus dan aggregate yang masih ada dapat memberi beda horizon angka. Time-series menyediakan latency trend/anomaly, uptime windows dan aggregate (`timeseries.py`, `routers/timeseries.py`).

Schema/policy Timescale bersumber SQL opsional dan startup DDL; status extension/hypertable/views live belum diperiksa. App retention dapat dinonaktifkan lewat `history_retention_days=0` bila penghapusan diatur Timescale. Jangan menjalankan keduanya tanpa keputusan retention.

## 9. Alert dan integrasi Telegram

Source mempunyai state machine offline/recovery, failure debounce, flap suppression opt-in, maintenance mute, latency MAD atau multiplier, sustained anomalies dan grace setelah recovery. Alert state+outbox ditulis dalam transaksi fungsi alert; ini belum mencakup transaksi history/incident (`alerts.py:430–644`).

Outbox worker membaca maksimal 50 pending, mengirim per pesan, menghormati retry/backoff/rate limit melalui helper, menandai sent atau failed setelah batas attempt. Query claim tidak menunjukkan row lease/lock. Worker dipanggil di akhir monitoring cycle; tidak berdiri sebagai loop sender independen (`alerts.py:282–329`, `scheduler.py:373–380`). Ini perlu diperbaiki agar backlog tidak bergantung pada durasi cycle dan worker overlap tidak menggandakan send.

SSL digest berjalan 07:00 WIB, dengan catch-up setelah restart dan last digest date di alert state (`scheduler.py:448–503`). Admin dapat trigger manual. Jangan mengasumsikan Telegram exactly-once: crash sesudah send sebelum marking sent tetap dapat duplikasi pada desain apa pun tanpa idempotency upstream.

Development dan baseline harus memakai fake/mocked sender; tidak ada izin mengirim test message nyata yang diasumsikan dari inventaris ini.

## 10. Backup, restore dan report

Backup menggunakan PostgreSQL CLI tools, file metadata/log dan retention. Scheduler mendukung interval atau daily HH:MM/timezone, dynamic config dan startup opt-in. `keep_days=0` berarti simpan seluruh backup (`backup.py:53–191`, `:589–768`).

Restore memvalidasi file, membuat safety snapshot, menjalankan restore dan mencoba rollback jika gagal. Format `.dump` dan `.sql.gz` didukung. Operasi reset schema adalah destruktif; wrapper backup tidak membuktikan maintenance/no-writer gate atau restore rehearsal nyata (`backup.py:317–464`). Migrasi Rust perlu maintenance workflow dan pengujian DB disposable.

PDF monitoring, critical SSL, monthly SLA/incidents, dan WebShield memakai ReportLab. UI mengunduh blob/filename; pemilihan renderer Rust harus mempertahankan angka, MIME/filename, font dan pagination yang diuji visual. Keberadaan export handler belum membuktikan tampilan report benar.

## 11. Security scanner dan WebShield

Security engine menjalankan TLS, header, port dan sensitive-path subscan secara concurrent dengan limits/timeouts config. Path scanning memberi informasi, tetapi overall score function memakai komponen headers/TLS/ports, bukan path. Batch runner memakai tasks concurrent dan progress global dalam memori; laporan historis yang menyebut batch selalu sequential tidak sesuai source sekarang (`security.py:273–330`, `routers/security.py:72–120`).

WebShield existing:

- Registry key, heartbeat, agents/status, ingest findings, list/detail/filter, triage status, rules CRUD/version, dashboard dan PDF.
- Blackbox berbasis heuristic HTML: hidden iframes, keyword konten judi, substring link; setiap finding membuat risk level high. Bukan bukti malware classifier tervalidasi.
- Ingest menyimpan risk score, YARA matches, AST findings, entropy dan ML confidence yang **diberikan oleh agent**. Field tersebut bukan bukti server menjalankan AST/ML/YARA engine.
- Rule text tersimpan/versioned tidak membuktikan rule compiled/distributed/executed.
- Triage backend hanya mengubah DB status (`webshield.py:277–287`). Tidak ada operasi filesystem dalam handler itu.
- Frontend `wsApi.updateResultAction` mengirim `PUT /api/v1/webshield/results/{id}`, sedangkan backend tersedia `PATCH /v1/webshield/results/{id}/action`. Ketidakcocokan source terkonfirmasi; browser reproduction belum dilakukan.
- Source agent tidak berada di repo Hub ini, tetapi pengguna memberikan repo terpisah `ekolancer/NetWatch-Agent`. Source Python pada commit `f5fb569fdbd4e5c84e73a9797ac4f0c05b03d63f` telah diperiksa statis di salinan sementara. Ada watchdog watcher PHP/.htaccess, SHA256 baseline, YARA, phply AST, entropy/metadata, optional ML loader, daily/on-demand full scan dan API client. Ini port Python→Rust yang nyata; kemampuan runtime belum diverifikasi.
- Agent dan Hub belum cocok secara kontrak: auto-register mengirim API key sementara Hub meminta admin Bearer, returned key tidak diadopsi; heartbeat mengirim id/status sementara Hub mengharapkan version/watch_dirs; agent meminta `/rules/sync` yang tidak ada; hasil YARA nonempty menjadi string list sementara Hub meminta dict list. Tidak ditemukan command/ack quarantine. Detail dan bukti source di [agent-baseline.md](agent-baseline.md).

## 12. Antarmuka dan pengalaman existing

App memakai local React page state untuk dashboard/detail, domain management, SLA, reports, security, WebShield dan help. Modal config juga mengatur backup dan Telegram; modal user administration berada dalam App. WebShield memiliki enam tab overview/agents/results/rules/blackbox/reports.

Dashboard polling: results summary 15 detik, status 10 detik, health 30 detik. Ada inflight guards, pause polling ketika document hidden, dan refresh saat visible. Bahasa ID/EN melalui dictionary/localStorage; App menambah dark class secara langsung. Auth header disetel ke dua API client setelah login (`src/App.jsx`, `src/lib/api.js`, `src/lib/webshield_api.js`).

Aksi optimistik UI dan exception swallowing dapat membuat kegagalan tak tampak; ini perlu uji state error dalam port. Inventaris tidak mengubah desain visual. TypeScript belum menjadi bahasa source UI existing, sehingga transisi typed DTO dilakukan bertahap sesuai fase 6, bukan migrasi JSX massal sebelum pilot.

## 13. Observability dan operasi

- Correlation middleware menerima/membuat X-Request-ID dan mengembalikannya di response.
- JSON-like log formatter memakai string interpolation; parseability/escaping perlu validasi runtime.
- `/health/live` public menandakan proses hidup; `/health/ready` memeriksa DB SELECT1 dan scheduler running.
- `/health` authenticated mencakup disk/system/user count; `active_now=1` hardcoded dan bukan metrik session aktif. Setelah check DB gagal masih ada query user count yang dapat gagal.
- Prometheus endpoint dibuat bila import instrumentator tersedia. Ini conditional source, bukan endpoint yang pasti hidup di setiap installation.
- Production Compose mengatur read-only, tmpfs, no-new-privileges dan limit resource; kondisi real deployment belum diperiksa. Dev credentials tidak diperlakukan sebagai bukti secret produksi.

## 14. Inventaris fitur dan keputusan target

[feature-parity.csv](feature-parity.csv) memuat **45 fitur/alur** yang dikelompokkan menjadi auth, config, domain, monitoring, history, incident, SLA/time-series, alerts, backup/report, security, WebShield, UI dan operasi. Ini tingkat kemampuan/alur, bukan satu baris per route; endpoint inventory terpisah memberi cakupan route lengkap.

Keputusan `port`: pertahankan fungsi, masih perlu test. `ubah`: fungsi dipertahankan dengan perbaikan perilaku/keamanan. `conditional`: dipakai bila scope membutuhkan konfirmasi; source agent kini telah tersedia dan fitur agent ditandai `ubah` untuk port dengan perbaikan kontrak. Tidak ada fitur dihapus diam-diam. Semua fase adalah rujukan rencana implementasi, bukan status pekerjaan sudah selesai.

## 15. Unknown dan handoff Fase 1

| Pertanyaan | Yang diketahui dari source | Yang belum diketahui |
|---|---|---|
| Skala domain/history | Pengguna menetapkan 50 domain dan interval minimum 60 detik | Ukuran data/history aktual dan distribusi target |
| Server | Pengguna menetapkan 2 vCPU, RAM 4 GB, disk 100 GB | OS/arsitektur dan budget resource per service |
| Jaringan internal | Ada config DNS internal dalam Compose | Target/CIDR mana yang diotorisasi |
| Agent | Repo `ekolancer/NetWatch-Agent`, source Python commit f5fb569 diperiksa; lihat agent-baseline.md | Versi deployed, health runtime dan artefak model ML aktual |
| Database | Model/startup/migration tersedia | Schema dump actual, migration history, extension/policy state |
| Telegram | Integrasi dan config keys tersedia | Konfigurasi aktif, webhook verification policy, sink staging |
| Operasi | Backup/restore paths tersedia; pengguna mengizinkan downtime maksimal 24 jam | RPO (batas kehilangan data), target RTO lebih ketat bila perlu, rollback window, owner |
| Feature scope | Route dan UI inventory tersedia | Fitur produksi wajib, fitur yang boleh rilis susulan |

Fase 1 harus mengubah unknown menjadi keputusan atau keputusan default yang ditandai. Dataset snapshot yang dibutuhkan harus disanitasi, quiescent, dan disediakan lewat alur yang disepakati. Source inventory ini tidak menjadi izin mengambil atau memodifikasi data produksi.
