# Technical Design Specification — App-Mon-Rust

> **Document Type:** TDS / High-Level Design dan kontrak modul
> **Status:** In Review — keluaran Fase 1, belum diimplementasikan
> **Owner:** Pengembang NetWatch; owner operasional TBD
> **Last Updated:** 2026-11-26
> **Related Documents:** [Indeks dan G1](README.md), [Keputusan](decisions.md), [API](api-design.md), [Data/scheduler](scheduler-and-data-design.md), [Network](network-and-security-design.md), [Kapasitas](capacity-profile.md), [Migrasi](migration-and-rollback-design.md), [Test matrix](test-matrix.csv)

Istilah teknis dijelaskan pada [glossary](glossary.md).

## 1. Dasar dan cakupan

Target adalah recreate terpisah di `App-Mon-Rust`, dengan source hub Python commit `8d7cb4a` dan agent Python commit `f5fb569` sebagai baseline. Source repository tetap menjadi bukti implementasi lama; desain di dokumen ini adalah keputusan untuk aplikasi baru. [Baseline Fase 0](../phase-0/README.md) memuat 69 app handler, 45 fitur/alur, 15 tabel/161 kolom, 116 existing tests lulus di SQLite terisolasi, dan 19 observasi replay. Angka tersebut tidak membuktikan desain Rust sudah berjalan.

Requirement pengguna: 50 domain setiap 60 detik, host 2 vCPU/4 GB RAM/100 GB storage, planned downtime maksimal 24 jam. Pengguna mengonfirmasi target internal melalui allowlist admin dan menerima reset/restore DB dari backup yang dimilikinya. Daftar CIDR/port, usia backup/delta yang harus dipertahankan, OS/arsitektur dan workload filesystem agent masih perlu dilengkapi; jawaban dicatat pada [decision ledger](decisions.md). Tidak membuat source Rust, migration SQL, container berjalan atau Git repository pada fase ini.

Fase 1 menetapkan desain cukup konkret untuk fondasi berikutnya: batas modul, alur transaksi, protokol API, model job, kapasitas, verifikasi dan migrasi. Detail DDL/implementasi baru diwujudkan dan diuji pada fase terkait. Keputusan per fitur mengikuti [feature-parity](../phase-0/feature-parity.csv); setiap handler diberi keputusan pada [API migration map](api-migration-map.csv).

## 2. Kebutuhan dan traceability

| ID | Kebutuhan normatif target | Kontrak utama | Fase implementasi |
|---|---|---|---|
| FR-ARCH | Backend modular tunggal; dependency sederhana dan lifecycle terkontrol | Bagian 3–5, ADR-001 | 2 |
| FR-AUTH | Login bcrypt lama, role admin/user, akun inactive dan token revocation berlaku | Security design, ADR-006 | 3 |
| FR-CONFIG | Secret tidak keluar; konfigurasi durable sebelum runtime berubah | API config contract | 3 |
| FR-API | Seluruh69 handler punya keputusan; accepted dan completed berbeda | API map dan DTO | 3–8 |
| FR-NET | Policy berlaku pada IP koneksi aktual, setiap hop, fallback dan scanner | Network design | 4,8 |
| FR-JOB | Job accepted durable, lease fenced, restart/catch-up tidak membuat storm | Scheduler/data design | 5 |
| FR-DATA | History/latest/incident/alert/outbox/job commit atomik | Scheduler/data design | 4–5 |
| FR-ALERT | Evaluasi state sama untuk semua check; sender retry independen | Scheduler/data design; API alert | 5 |
| FR-SLA | Unknown/paused/timezone/interval overlap dinyatakan eksplisit | Bagian 7, ADR-005 | 7 |
| FR-AGENT | Protokol versi, scoped credential, event dedup dan ack setelah commit | API agent, ADR-008 | 8–9 |
| FR-OPS | Readiness jujur, observability bounded, resource cap dan restore maintenance | Kapasitas; bagian 8 | 2,7,10 |
| FR-MIG | Snapshot/import/reverse export diuji; rollback tidak menghilangkan mutasi diam-diam | Migration design | 3,10–11 |
| FR-UI | Pertahankan React; tangani202/pending/error/secret markers sesuai kontrak | API map; bagian 9 | 6–8 |

Matriks test mengacu pada ID ini; setiap testcase berstatus planned sampai bukti implementasi tersedia. ID feature baseline dan endpoint source tidak diubah untuk mengejar kesamaan dengan target.

## 3. Komponen dan stack

```mermaid
flowchart LR
    Browser[React dashboard] --> Proxy[Reverse proxy]
    Proxy --> API[Axum dan middleware auth]
    API --> App[Application modules]
    App --> DB[(PostgreSQL dan TimescaleDB)]
    DB --> Dispatch[Scheduler dan lease dispatcher]
    Dispatch --> Check[HTTP dan TLS checker]
    Check --> Policy[Connection-bound policy]
    Policy --> Target[Authorized targets]
    Check --> Commit[Atomic result commit]
    Commit --> DB
    DB --> Sender[Outbox sender]
    Sender --> Telegram[Mock sink atau Telegram]
    Agent[Rust agent pada fase9] --> API
```

| Area | Pilihan | Batas keputusan |
|---|---|---|
| Backend | Rust stable, Axum, Tokio | Toolchain dan compatible crate versions dikunci fase2, tidak otomatis latest |
| Database | PostgreSQL16 baseline, SQLx, TimescaleDB existing sebagai baseline compatibility | Upgrade image/extension hanya setelah build/restore matrix; jangan memakai SQL fitur PG19 tanpa uji PG16 |
| HTTP | Reqwest + shared network policy | Tidak menyebut client default sebagai SSRF protection |
| Types/logging | Serde, tracing dan error enums | Secret redaction dan limits wajib |
| Auth | JWT dengan signing key tervalidasi; bcrypt verifier dan Argon2id | Rehash/password compatibility mengikuti rollback window |
| Frontend | React/Vite existing, TypeScript pada API boundary bertahap | Tidak menambahkan state framework secara otomatis |
| Deployment | Compose dan Nginx | Satu backend process awal, tidak ada Kubernetes/broker/cache service |
| Agent | Rust watcher/hash/reporting; YARA-X setelah compatibility spike | Tidak menganggap PHP AST/ML setara hanya karena engine berhasil compile |

Struktur yang dibangun fase2: satu workspace, satu crate backend dengan module biasa (`app`, `auth`, `config`, `domains`, `network`, `monitoring`, `jobs`, `incidents`, `alerts`, `sla`, `reports`, `backup`, `webshield`). Crate agent ditambah fase9. Tidak membuat trait repository, event bus atau lapisan tiga tingkat untuk setiap module tanpa kebutuhan substitusi nyata.

## 4. Batas dan kontrak modul

Nama operasi berikut adalah kontrak logis, bukan Rust code/API library yang sudah diimplementasikan.

| Modul | Operasi input → output | Owner state dan aturan dependency |
|---|---|---|
| app | start(validated settings) → running services; shutdown(signal) → drained status | Router/state/cancellation; tidak berisi logika incident |
| auth | authenticate(bearer) → Principal; authorize(principal, capability) | DB user state dan auth revision; tidak mempercayai role token stale |
| config | update(expected_revision, patch) → committed config snapshot | Commit lalu publish snapshot; network policy revision terpisah bila perlu |
| domains | upsert/pause/delete(principal, input) → persisted metadata + generation | Lifecycle event dan schedule invalidation; tidak menulis result cache dulu |
| network | prepare(target, policy_revision, deadline) → approved connection plan | Host/IP/port/TLS/redirect constraints; satu jalan untuk semua consumer |
| monitoring | execute(job context, immutable snapshot) → CheckObservation | HTTP/TLS parallel di bawah satu deadline; tidak commit sendiri atau kirim alert |
| jobs | accept(request, idempotency_key) → job reference; claim → fenced attempt | DB source-of-truth; in-memory wakeup hanya optimasi |
| result commit | commit(observation, fenced context) → committed receipt atau conflict | Satu transaksi yang memanggil fungsi state incident/alert |
| incidents | transition(previous state, accepted observation) → state changes | Tidak membuka koneksi DB/HTTP atau commit terpisah dari orchestrator |
| alerts | evaluate(state, observation, effective config) → state + outbox envelopes | Evaluator deterministik; sender melakukan efek eksternal terpisah |
| sla | summarize(period, observations, lifecycle, incidents) → report values | Pure arithmetic + bounded query; PDF memakai nilai yang sama |
| reports | render(report data, format) → artifact reference | CPU/I/O bounded worker; tidak merekomputasi angka berbeda dari API |
| backup | create/verify/restore(maintenance context) → tracked outcome | Subprocess fixed argv, timeout, storage budget; restore hanya maintenance |
| webshield | ingest(agent,event) → durable receipt; triage(actor, action) → audited state | Bukan remote quarantine kecuali command protocol implementasi terbukti |

Satu DB pool maksimal10 koneksi awal. Transaksi DB singkat; tidak memegang lock sambil memanggil target, Telegram, renderer atau subprocess. Domain result latest cache hanya diperbarui setelah commit dan dapat direbuild dari DB; hilangnya cache tidak menghilangkan observasi.

## 5. Alur write dan job

```mermaid
sequenceDiagram
    participant Client
    participant API
    participant DB
    participant Worker
    participant Target
    participant Sender
    participant Sink as Telegram atau mock sink
    Client->>API: POST monitoring + Idempotency-Key
    API->>DB: Validate and commit job admission
    DB-->>API: Durable job_id
    API-->>Client: 202 Accepted + Location
    Worker->>DB: Short claim with lease/fencing
    Worker->>Target: Bounded HTTP/TLS via policy
    Target-->>Worker: Observation or network failure
    Worker->>DB: Commit observation + state + outbox + job status
    DB-->>Worker: Commit receipt
    Sender->>DB: Short outbox claim
    Sender->>Sink: Send queued alert
    Client->>API: GET job status/result
    API->>DB: Read committed state
```

Kontrak rinci dan state machine berada di [scheduler-and-data-design](scheduler-and-data-design.md). `completed` berarti pengukuran committed, termasuk pengukuran target down; tidak berarti target sehat. Job infrastructure/policy gagal tidak diubah menjadi HTTP down palsu.

Parameter awal yang sama pada semua dokumen: 8 logical monitoring slots total termasuk maksimal2 manual aktif, 16 outbound TCP probe permits target (12 reserved monitoring dan4 shared dengan manual/security gabungan maksimal4), security batch1, network hard deadline20 detik termasuk DNS/redirect/read/retry, maksimal2 attempts per probe dalam deadline yang sama dan2 ownership claims per logical job, redirect maksimal3 hop, lease45 detik dan renewal10 detik, bounded result commit5 detik. Legacy synchronous adapter menunggu maksimal20 detik termasuk antrean dan commit; jika belum committed, respons202 dengan job ID. Commit window bukan tambahan tunggu pada HTTP adapter.

Batas admission:100 job rows nonterminal termasuk parent+children, maksimal20 top-level manual submissions, dan payload bulk maksimal50 domain. Bulk50 memerlukan51rows yang diadmit atomik; children bukan20submissiontambahan. Tidak ada partial admission atau respons accepted untuk anak yang belum durable.

Status pause/disable/delete dan generation dicheck ulang dalam transaksi commit. Pengamatan lama yang selesai terlambat tidak mengubah latest/incident/alert yang lebih baru; fencing melindungi write, bukan menjanjikan tepat satu efek jaringan eksternal di semua kondisi partition. Runtime socket yang sudah dibuat dapat masih overlap sesaat pada pergantian owner; desain membatasi dan mencatatnya.

## 6. Model observasi dan klasifikasi

CheckObservation logis membawa: schema version, job ID/logical key, canonical domain, generation, per-domain sequence, config/policy revision, scheduled/started/observed UTC, duration monotonic, HTTP fields, TLS fields, outcome dan failure stage. Detail tipe/kolom di desain data dan JSON wire di desain API.

| Kondisi | State canonical | Compatibility/current behavior |
|---|---|---|
| HTTP response sesuai healthy policy | known_up | Default `legacy_lt500` mempertahankan4xx online; healthy2xx3xx opt-in admin |
| HTTP5xx atau response di luar policy | known_down | HTTP5xx offline pada baseline |
| DNS NXDOMAIN, connection refused, network timeout | known_down, failure stage tercatat | Measurement committed walau target down |
| TLS trust/hostname failure pada HTTPS required | known_down + TLS diagnostic | Tidak melakukan fetch konten unverified diam-diam |
| DNS/policy terlarang | Job failed policy_blocked, tanpa request yang dilarang | Tidak membuat incident down palsu dari blok kebijakan |
| DB/probe infrastructure failure sebelum measurement durable | Unknown gap dan job failed/recoverable sesuai aturan | Tidak menyatakan history sudah tersimpan |
| Domain paused/inactive | paused/excluded dari evaluasi | Last result diberi stale/paused, bukan healthy baru |
| Response body melewati cap tetapi header valid | Reachability/status tersedia; body_truncated=true | Classifier keamanan tidak menandai clean dari body parsial |

Default secure protocol adalah HTTPS tanpa silent HTTP fallback. Fallback HTTP hanya opt-in per target oleh admin dan selalu dicatat; tidak membawa credential ke destination baru. TLS metadata diagnostic boleh membaca sertifikat tanpa trust untuk pelaporan, namun `verified=false` selalu terlihat. Canonical certificate time validity memakai exact notAfter; adapter SSL.valid legacy dapat mempertahankan floor-days>0, dengan intentional difference terdokumentasi.

## 7. Semantics incident dan SLA

SLA (Service Level Agreement) dalam API existing adalah metrik, bukan janji kontraktual baru. Desain memisahkan sample availability, time availability dan coverage agar unknown tidak disamarkan.

- Waktu tersimpan UTC dengan timezone; bulan laporan default Asia/Jakarta. Rentang selalu half-open `[start,end)`, batas lokal dikonversi ke UTC satu kali. Misalnya November2026 mulai `2026-10-31T17:00:00Z`, berakhir `2026-11-30T17:00:00Z`.
- Timestamp observation logis ditetapkan dari DB clock saat claim, diurutkan per-domain sequence; actual_started_at/actual_finished_at merekam probe aktual dan monotonic dipakai untuk elapsed duration. `checked_at` target mengacu logical observation start ini, berbeda dari completion time source lama; compatibility test mencatat perubahan tersebut. Data agent yang time-nya tidak wajar tetap disimpan sebagai metadata, server receipt time tidak diganti begitu saja.
- Known state ditahan sampai next accepted observation atau maksimal2 kali effective interval dari observation, mana yang lebih dahulu. Setelah itu unknown. Pada interval60s, freshness cap120s. Lifecycle pause/inactive memotong eligible intervals.
- `uptime_pct = 100 * known_up_samples / (known_up_samples + known_down_samples)`. Unknown/paused tidak dimasukkan. No known samples menghasilkan null, bukan0 atau100. Pembulatan persentase4 decimal pada API, UI boleh2 decimal.
- `availability_time_pct = 100 * known_up_seconds / (known_up_seconds + known_down_seconds)`; tidak ada known duration menghasilkan null. `coverage_pct = 100 * known_seconds / eligible_seconds`, null bila tidak ada eligible duration. Keduanya field tambahan; jangan mengganti makna legacy `uptime_pct` tanpa nama/version yang jelas.
- Incident dibuka oleh known_down pertama, tidak digandakan oleh down selanjutnya; closes hanya ketika known_up diterima. Unknown/paused tidak otomatis menyatakan recovery. Episode yang melintasi batas periode tetap dilibatkan dengan clipping overlap.
- `downtime_secs` adalah durasi known_down eligible dalam periode; jangan menjumlahkan seluruh umur open incident melewati unknown, pause atau end periode. Incident wall-clock duration juga ditampilkan terpisah untuk audit.
- `mttr_secs` (Mean Time To Repair) adalah rata-rata wall-clock repair duration incident resolved yang overlap periode, dengan masing-masing durasi dipotong ke periode; tidak memasukkan open incident sebagai repair completed. Angka ini bisa lebih besar dari counted downtime karena unknown/paused; UI/report menyatakan metodenya. Tidak ada incident resolved → null.
- `mtbf_secs` (Mean Time Between Failures) menggunakan known_up eligible seconds dibagi jumlah failure transitions yang mulai dalam periode; bila count0 → null. `incident_count` mencakup incident overlap; `started_incident_count` terpisah untuk denominator MTBF.
- Latency average memakai seluruh nilai known sample yang relevan; p95 menggunakan continuous percentile yang sama dengan PostgreSQL percentile_cont. SQLite baseline memakai approximation berbeda; target/test oracle harus mencatat intentional difference.
- CAGG (continuous aggregate TimescaleDB) menghitung sum/count, bukan average-of-percentages. Bucket penuh dapat dari CAGG, partial boundary dari raw atau finer-grained retained summary. Bila data resolusi diperlukan sudah terhapus, tandai completeness parsial; jangan menghasilkan angka exact palsu.

Keputusan legacy differences: no-data null, overlap incident, clipping unknown/paused, timezone local month, dan p95 percentile disertai API schema/client/report updates. Corpus Fase0 berisi old behavior; target tests memakai oracle independen berdasarkan rumus di atas.

## 8. Operasi dan pemulihan

Startup: parse/validate config → connect DB/check schema version → initialize state → readiness → start workers/sender. Startup normal tidak menjalankan ALTER TABLE atau membuat admin default. CLI migration/bootstrap admin merupakan langkah eksplisit dengan credential wajib. DB/schema gagal membuat readiness503; liveness tetap menunjukkan proses hidup bila dapat memulihkan DB, dengan timeout startup yang jelas pada deploy.

Shutdown: readiness off → stop admissions/claims → cancel network work → await bounded active commit/drain hingga30 detik → close clients/pool. Grace period container minimal40 detik. Job tak selesai pulih lewat lease dan fencing, bukan mengandalkan flush in-memory selamanya. Alur cancel dan await mengikuti [panduan Tokio](https://tokio.rs/tokio/topics/shutdown).

Observability: request_id, job_id, attempt, domain identifier terkontrol, phase/error code; tanpa credential/body target. Metrics outcome/latency/lag/oldest queue age/commit failures/lease reclaim/outbox age/pool wait/RSS/storage. Label metrik tidak memuat URL/domain tanpa batas. Health publik tidak membeberkan schema atau credential. Metrics diproteksi jaringan internal scrape, bukan dipublikasikan bebas.

Threshold/caps dan acceptance profile berada pada capacity profile. Backup terpisah failure domain diusulkan; snapshot disk yang sama saja tidak menjamin pemulihan jika disk host hilang. Restore hanya maintenance, sender/checker/purge berhenti, dan rehearse pada DB disposable dahulu.

## 9. UI dan kompatibilitas

React existing disalin fase2/6 tanpa redesign. API client diubah untuk202 job polling, enum/status/coverage, masked-secret configured markers, revoked session401 dan action WebShield PATCH yang benar. Poll job minimum1 detik dengan backoff maksimal5 detik; halaman tidak terlihat menghentikan polling; action tetap pending sampai terminal. Jangan mengirim ulang POST saat poll gagal; retry memakai idempotency key yang sama.

Auth token tetap memory-only pada port awal sehingga refresh halaman kehilangan login seperti source; tidak menambah refresh cookie tanpa desain CSRF terpisah. Ad-hoc manual check yang tidak terdaftar ditandai managed=false: dapat menyimpan history diagnostik, tetapi tidak memicu SLA/incident/alert domain terkelola; semua jalur memakai evaluator yang sama dengan predicate managed yang eksplisit. Semua domain view existing tetap single-organization/global read untuk role user; tidak menjanjikan tenant isolation yang belum diminta. Admin melakukan mutation/network scan; API job detail user hanya milik user itu sesuai API contract. Backend tidak mengandalkan hidden menu sebagai authorization.

Agent protocol v2 diperkenalkan agar event ID, ack dan rule sync tidak dipaksakan ke kontrak lama yang sudah mismatch. v1 adapter aman diberi status migration yang eksplisit; jika fitur tidak dapat diadaptasi aman, client menerima error/deprecation, bukan success kosong.

## 10. Gerbang desain dan perubahan lanjutan

G1 memerlukan:69 route mendapat target decision; semua45 fitur terkait requirement/fase; scheduler/lease/fencing/transaction/time semantics dapat diimplementasikan tanpa tebakan; capacity profile memiliki budget dan overload scenario; import dan reverse rollback merinci data baru serta hash; testcase terhubung ke requirement. Bukti validation dicatat pada indeks Fase1.

Dokumen ini tidak menyatakan target production-ready. Masih perlu: accepted backup freshness/delta, CIDR/port allowlist aktual, schema snapshot, server OS/arch/free disk, corpus agent dan pengukuran kapasitas. Parameter operasional terbuka bukan alasan mengarang fakta; sebelum cutover seluruh release gate yang memerlukannya harus selesai.
