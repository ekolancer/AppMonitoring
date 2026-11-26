# Desain Scheduler dan Konsistensi Data

> **Document Type:** Technical Design Specification — Scheduler / Logical Data Model
> **Status:** Proposed design — Fase 1; belum berupa migration SQL atau implementasi
> **Owner:** Pengembang NetWatch
> **Last Updated:** 2026-11-26
> **Related Documents:** [Indeks Fase 1](README.md), [Baseline database](../phase-0/database-baseline.md), [Baseline sistem](../phase-0/existing-system.md), [Rencana implementasi](../implementation-plan.md)

## 1. Dasar desain dan batas bukti

Baseline source `master@8d7cb4aa9e36efadc8c7040c2f7b7cd7e2ef9701` mempunyai 15 tabel sumber/161 kolom. Source ORM, startup DDL dan SQL migration tidak selalu menyatakan schema identik. Schema live, ukuran/isi data serta sukses Timescale policy belum diverifikasi. Dokumen ini menyatakan **rancangan target** yang harus diuji pada fase implementasi, bukan hasil runtime atau DDL yang boleh langsung dijalankan.

Observasi yang mendasari perubahan:

- Due-time `_next_due` berada dalam memori dan diperbarui setelah cycle (`backend/scheduler.py:112`, `:347–371`).
- Latest result diperbarui sebelum history committed; incident dan alert diproses melalui transaksi lain (`backend/scheduler.py:303–330`, `:374`, `backend/sla.py:46–116`).
- Manual/scheduled persistence memiliki field mapping berbeda (`backend/routers/deps.py:73–165`, `backend/scheduler.py:567` dan seterusnya).
- Outbox sudah ada, tetapi pemilihan pending yang diperiksa belum memiliki claim/lease (`backend/alerts.py:282–329`).
- PK check_history menjadi `(id, checked_at)` hanya bila migration Timescale dijalankan (`backend/migrations/001_timescaledb.sql:29–47`). Unique constraint pada hypertable harus mencakup kolom partition.

Desain mempertahankan kemampuan concurrency/pause/override/outbox existing dan mengganti sumber kebenaran jadwal serta transaksi. PostgreSQL menjadi sumber kebenaran; cache hanya proyeksi setelah commit. Tidak menambahkan message broker.

## 2. Invarian yang harus dibuktikan

| ID | Invarian | Bukti implementasi yang diwajibkan |
|---|---|---|
| DATA-01 | Respons job accepted berarti record job sudah committed | Fault injection sebelum/sesudah insert/commit/response |
| DATA-02 | Satu logical job hanya dapat menyumbang satu committed observation | Duplicate execution, replay token, lost commit acknowledgment |
| DATA-03 | History, latest, incident, alert state, outbox dan penyelesaian job berubah atomik | Crash pada setiap boundary transaksi; tidak ada partial state |
| DATA-04 | Latest/state hanya maju pada generation dan observation sequence yang benar | Late result, re-add domain, config change, expired worker |
| DATA-05 | Tidak ada DB lock/transaksi terbuka selama DNS/HTTP/TLS/Telegram I/O | Instrumentasi transaction duration dan concurrency test |
| SCHED-01 | Maksimum satu job monitoring berwenang aktif per domain | Dua worker, scheduled vs manual, lease expiry |
| SCHED-02 | Scheduled backlog dikoalesensi menjadi satu latest slot; manual job tidak dibuang | Restart setelah banyak interval; antrean manual tetap memiliki terminal status |
| SCHED-03 | Pemilik lease lama tidak dapat commit setelah fencing token berubah | Pause process, expire lease, reclaim dan resume stale process |
| ALERT-01 | Event outbox lokal tidak dibuat dua kali untuk transisi yang sama | Unique event key + transaksi; bukan janji send exactly-once eksternal |
| LIFE-01 | Pause/delete/policy replacement membatalkan job generasi lama secara eksplisit | Mutation vs claim/commit race; job tetap dapat ditelusuri |

`SCHED-01` menyatakan satu **otorisasi aktif**, bukan jaminan bahwa socket worker lama yang mengalami process pause/network partition sudah hilang secara fisik. Worker harus membatalkan I/O saat lease renewal gagal; fencing melindungi database dari hasil stale. Request eksternal yang sudah dikirim tidak dapat ditarik kembali dan bisa sesaat overlap sesudah failover. Jangan menjanjikan physical exactly-once probing.

## 3. Budget runtime awal

| Parameter | Proposal target awal | Makna |
|---|---|---|
| Logical monitoring concurrency | 8 total | Scheduled dan manual berbagi 8 slot, bukan 8 scheduled ditambah manual; maksimum 2 manual aktif |
| Global outbound concurrency | 16 active TCP | Setiap attempt memakai tepat 1 pinned IP, tanpa Happy Eyeballs dan tanpa idle connection pool; subtask tidak mendapat pool bebas |
| Lower-priority outbound cap | 4 dari total 16 | Manual dan security berbagi maksimum 4 outgoing probe permits; bukan masing-masing 4; kapasitas rutin tidak ditenggelamkan burst manual |
| Per-domain monitoring | 1 | Persisted active job + lease; manual dan scheduled memakai gate sama |
| Logical network hard deadline | 20 detik | Mencakup permit wait setelah claim, DNS, redirect, connect, TLS, body read, retry/backoff dalam job |
| Network attempts | Maksimum 2 per probe HTTP/TLS | Semua probe tetap berbagi deadline job 20 detik; redirect/fallback bukan cara mereset budget |
| Job/domain lease | 45 detik | Menggunakan waktu PostgreSQL; token monoton per claim/reclaim |
| Heartbeat renewal | Tiap 10 detik | Diperbarui hanya oleh owner/token yang masih valid |
| Result commit | Maksimum 5 detik | Termasuk pool/lock wait dan transaction work; dibatasi pula sisa lease |
| Clock | DB UTC untuk due/lease; monotonic untuk timer proses | Jam OS worker tidak menentukan ownership atau urutan state |

Hub network policy mendukung private/internal target **hanya melalui allowlist administrator** sesuai konfirmasi pengguna; daftar CIDR/hostname/port konkret masih TBD. Policy berlaku pada resolved IP yang benar-benar dikoneksikan, termasuk setiap hop; label domain internal tidak menjadi bypass global.

Ini budget desain, bukan benchmark pada server pengguna. Delapan logical worker bukan delapan koneksi tak terbatas: HTTP dan TLS paralel dari delapan job sudah dapat memakai 16 permit. Redirect melepaskan koneksi sebelumnya sebelum mengambil koneksi baru; body/download tetap dihitung sebagai koneksi aktif. Security/manual probes mengambil permit lower-priority dan permit global sebelum socket dibuat. Satu permit mencakup satu TCP aktif sampai socket ditutup; satu pinned-IP attempt tidak boleh membuat koneksi balapan tersembunyi. Hub outbound untuk agent/rule sync memakai policy/limit yang relevan; koneksi dari agent ke hub adalah inbound dan budget agent sendiri diatur dokumen kapasitas. Implementasi awal satu backend process berbagi limiter in-process; rancangan multi-process tidak boleh mengalikan limit deployment16 diam-diam.

Ambil execution slot lokal sebelum DB claim agar job tidak memakan lease sambil menunggu worker yang belum tersedia. Backpressure/admission bounds antrean diselaraskan dengan dokumen kapasitas fase 1; job yang belum diterima boleh ditolak secara jelas, job committed tidak boleh dihapus karena antrean penuh. Readiness degraded saat DB/persistence tidak tersedia.

## 4. Identitas, waktu dan urutan observation

### 4.1 Domain identity dan generation

Tambahkan `domain_id` UUID immutable pada `monitored_domains`, sementara `domain` canonical tetap unique dan dapat dipakai adapter API lama. Hapus secara operasional memakai tombstone (`retired_at`), bukan langsung menghapus row yang masih dirujuk ledger/job. Tambahkan `monitor_generation` integer positif monoton untuk membedakan incarnation monitoring pada nama/domain yang sama.

Generation bertambah pada pause, resume, retire, re-add, dan perubahan policy pemeriksaan yang membatalkan pekerjaan aktif. Label/PIC/tag tidak menaikkan generation. Interval schedule berubah lewat `schedule_revision`; interval saja tidak membatalkan hasil network yang sudah sah, tetapi hasil jadwal revision lama tidak boleh menulis next_due revision baru.

Setiap job menangkap `domain_id`, `monitor_generation` serta `schedule_id/schedule_revision` bila scheduled. Pada submission, simpan `requested_config_revision` hanya untuk audit; **queued job mengambil snapshot konfigurasi current pada claim**, lalu `check_config_revision` attempt itu immutable sampai selesai. Request body/override yang diotorisasi tetap immutable dan masuk request digest. Config revision menyatakan versi snapshot policy non-secret; credential/config sensitive tidak ditaruh dalam payload job atau log. Policy keamanan yang dicabut harus berlaku segera: bump generation dan cancel job lama, bukan menunggu snapshot lama selesai.

Generation tidak dipakai untuk menyamarkan gap data. Pause/retire dicatat sebagai lifecycle event; SLA tidak menganggap interval tanpa observation otomatis sehat. Pada default interval 60 detik, known-state hanya dihold maksimum 2 interval = 120 detik lalu unknown. Riwayat eligible-time dibentuk dari immutable lifecycle snapshots; unknown/paused tidak dihitung sebagai known_up. Incident tetap open selama unknown/paused dan hanya known_up menutupnya; interval downtime yang dihitung SLA harus di-clip ke known_down yang eligible. Bulan Asia/Jakarta dikonversi menjadi interval UTC half-open `[start,end)`. MTTR dihitung sebagai wall-clock repair duration incident resolved yang di-clip ke periode, sehingga dapat lebih besar dari counted known-down downtime karena unknown/paused. Open incident tidak menjadi completed repair. Keputusan denominator, coverage, timeavailability dan MTBF mengacu TDS induk.

### 4.2 Sequence dan timestamp

Di transaksi claim, setelah mengunci row domain/current state:

1. Alokasikan `observation_seq = last_allocated_seq + 1` pada state generasi domain tersebut.
2. Tetapkan `observed_at = max(DB clock_timestamp UTC, last_allocated_observed_at + 1 microsecond)`; simpan bersama sequence sebelum I/O dimulai.
3. Simpan `actual_started_at`/`actual_finished_at` terpisah untuk latency dan debugging. Timer network memakai monotonic process clock; tidak mengurangi dua timestamp wall clock untuk timeout.
4. Gunakan `(monitor_generation, observation_seq)` sebagai ordering authoritative. `observed_at` adalah waktu observasi logis yang ditetapkan pada awal attempt, bukan waktu completion atau trusted time dari client.
5. `checked_at` pada history target merekam `observed_at`; `completed_at` menyimpan waktu selesai aktual. Ini perubahan timestamp semantics dari source scheduler yang menetapkan checked_at sesudah gather; adapter dan contract test harus mencatatnya.

Sequence boleh berlubang karena cancel/crash; jangan melakukan renumber. Recovery claim yang mengulang network mendapat observation sequence baru, tetapi tetap logical job/slot key yang sama. Hanya hasil attempt dengan lease/fence current yang dapat commit. Retry transient dalam ownership yang sama memakai sequence observation sama; sub-attempt timestamps disimpan sebagai diagnostics terbatas.

Latest boleh maju hanya bila current generation sama dan `candidate_seq > last_applied_seq`. Jika input terlambat/tidak valid, jangan menulis history/result normal atau menimbulkan incident baru. Catat rejection reason pada attempt audit; status terminal job dibaca dari state current owner, bukan diubah stale worker.

## 5. Delta logical schema

Ini model logical; tipe/constraint fisik dan SQLx migrations difinalisasi setelah live schema/snapshot reconciliation. Suffix `_id` UUID/bigint, timestamp UTC ber-timezone, counters non-negative. `CHECK` status/range, index partial dan FK yang disebut di sini adalah **usulan baru**, bukan klaim schema existing.

### 5.1 Tabel current yang dipertahankan/dievolusikan

| Tabel | Delta target | Constraint/invariant |
|---|---|---|
| `monitored_domains` | Tambah `domain_id`, `monitor_generation`, `retired_at`, lifecycle reason; pertahankan metadata/nama legacy | `domain_id` unique immutable; canonical domain unique; generation positif |
| `check_history` | Tambah `job_id`, `domain_id`, `monitor_generation`, `observation_seq`, `completed_at`, `check_config_revision`, normalized outcome/failure stage; field HTTP/TLS lama tetap dipetakan satu jalur | PK sesuai physical baseline; bila hypertable unique mencakup `checked_at`; tidak mengandalkan `UNIQUE(job_id)` di hypertable |
| `incidents` | Tambah `domain_id`, opening/closing generation dan observation seq, suspension/lifecycle reference; timestamp normalisasi explicit | Maksimum satu open incident per domain lintas generation; partial unique pada tabel biasa setelah reconcile legacy duplicates; hanya known_up dapat close |
| `alert_state` | Tambah domain identity/generation, `last_applied_seq`, revision; normalisasi timestamp; pertahankan debounce/flap/mute/digest | State transition pada row yang sama dalam transaksi result; jangan menyamakan mute dengan status sehat |
| `alert_outbox` | Tambah `event_id`, `event_key`, domain identity/generation, source job/seq, `next_attempt_at`, lease owner/token/expiry, last sanitized error, destination reference, terminal reason | Event key unique; pending/deferred/claimed/sent/failed/cancelled dengan transitions tervalidasi |
| `app_config` | Pertahankan key/value compatibility; revision aktif dikelola sebagai satu snapshot versioned | Config save commit-before-publish; secret response write-only; snapshot job tidak menyimpan secret |

Unique open incident dapat dinyatakan `(domain_id) WHERE resolved=false` pada ordinary table, lintas generation. Pause/unknown/retire tidak membuat recovery: incident tetap unresolved dengan lifecycle suspension context; hanya known_up yang menutup. Re-add/resume dapat melanjutkan incident tersebut sampai known_up, sementara eligible-time/SLA mengecualikan interval paused/retired/unknown. Simpan opening dan closing generation agar transisi dapat diaudit; jangan mengalikan incident karena generation berubah.

### 5.2 Tabel ordinary PostgreSQL baru

| Nama | Kolom logical inti | Key/index/tujuan |
|---|---|---|
| `monitor_domain_state` | domain_id, generation, last_allocated_seq, last_allocated_observed_at, last_applied_seq, latest result/history reference, active_job_id, lease_fence_counter, active_lease_token, active_lease_until, normalized status, latest_result_summary, updated_at | PK `(domain_id,generation)`; sumber kebenaran latest + active ownership. Per-domain summary kecil, bukan seluruh response body |
| `monitor_schedules` | schedule_id, domain_id, generation, schedule_revision, enabled, anchor_at, interval_seconds, next_due_at, coalesced_slots_count, last_completed_job_id, retired_at | Schedule ID unique; satu enabled schedule per current generation; index due untuk enabled; interval positif |
| `jobs` | job_id, job_type monitoring/security/backup/report/alert_digest/alert_test, source_kind scheduled/manual, job_role standalone/parent/child, parent_id nullable, domain_id nullable, generation, schedule_id/revision nullable, scheduled_for nullable, slot_key nullable, request_actor/ref, request_key nullable, request_body_hash nullable, accepted_at, status, not_before, claim_count, recovery_count, owner, lease_token, lease_until, network_not_after, observation_seq, observed_at, requested_config_revision, check_config_revision nullable sebelum claim, override_pause, result_ref, terminal_reason, terminal_at | PK job_id; type/role CHECK; parent_id FK jobs; unique slot_key untuk scheduled; unique top-level request identity untuk retry manual; index queued/not_before dan lease expiry; pending/running bukan bukti result tersimpan; accepted adalah acknowledgment setelah insert pending committed |
| `check_commit_ledger` | job_id, domain_id, generation, winning_lease_token, observation_seq, checked_at, history_id, outcome_digest, committed_at | PK job_id pada tabel **biasa**; unique `(domain_id,generation,observation_seq)`; authoritative logical-result dedup sebelum insert hypertable |
| `monitor_job_attempts` | job_id, lease_token, observation_seq, claimed_at, network_not_after, ended_at, outcome, sanitized_failure_stage/reason | PK `(job_id,lease_token)`; bounded audit/recovery diagnostics; bukan pengganti ledger commit |
| `monitor_lifecycle_events` | event_id, domain_id, old_generation/new_generation, effective_at UTC, lifecycle_seq, active, in_use, retired, interval_seconds, schedule_revision, config_revision, action, actor_ref, reason | Immutable full eligibility snapshot pada setiap mutation; unique `(domain_id,lifecycle_seq)` dan ordered effective_at; cukup untuk merekonstruksi eligible-time historical, bukan availability sample |
| `monitor_config_revisions` | revision, normalized_nonsecret_config, policy_digest, created_at, actor_ref | Snapshot immutable untuk reproduksi; reference secret melalui nama/key version yang diotorisasi |

### 5.3 Delta auth, secret dan agent

`users` menambah auth_revision untuk revocation (role/active/password change menaikkan revision); format password hash tetap dapat dibaca verifier rollback selama window. `app_config` secret row memakai versioned AEAD envelope (key_id, nonce, ciphertext) pada value, bukan secret plaintext atau copy ke config snapshot nonsecret. Master key tidak ada di DB; provisioning/recovery terpisah.

Agentv2 menambah ordinary receipt identity `(agent_id,event_id)` unique dengan payload_digest/result_ref/received_at dan compact tombstone saat full receipt expired; replay payload sama menghasilkan receipt sama, payload beda409. Result+receipt+alert outbox commit bersama. Rule bundle published_version dan checksum immutable mengacu snapshot rule yang sudah compile-valid; compile gagal tidak mengganti active version. Penamaan/migration fisik delta ini ditulis fase3/8 setelah reconciliation, bukan table existing yang sudah ada.

### 5.4 Envelope job bersama dan batch

Semua pekerjaan asynchronous memakai tabel ordinary `jobs` yang sama, bukan registry/status duplicate per modul. `job_type` menyatakan operasi, `source_kind` asal scheduled/manual, `job_role` standalone/parent/child. Field domain/generation/sequence/schedule wajib sesuai CHECK untuk monitoring child/standalone, nullable untuk non-monitoring atau parent. Monitoring memakai domain gate dan check_commit_ledger; security/backup/report/alert memakai common job lease/fence dan transaksi hasilnya masing-masing tanpa menciptakan check_history palsu. Tabel existing `scan_jobs` menjadi result extension unique(job_id) yang merujuk jobs; status lama dipensiunkan dari authoritative writes dan hanya compatibility projection bila masih diperlukan.

Parent bulk tidak mempunyai network lease, observation, atau check_commit_ledger. Kolom status/owner/lease parent disimpan NULL dengan CHECK khusus; status canonical parent dihitung dalam satu query snapshot dari child yang committed: completed jika semua completed; cancelled jika semua cancelled; failed/PARTIAL_BATCH_FAILURE bila semua terminal dan ada failure atau campuran cancel/completed; running bila ada running atau campuran terminal dan pending; pending bila semua pending. Progress berasal dari count yang sama; parent tidak membutuhkan worker rekonsiliasi status terpisah. Finished_at parent = maksimum terminal_at children hanya bila semua terminal. Parent tanpa children tidak valid pada bulk admission.

Global limit100 menghitung nonterminal standalone/children dan parent yang masih mempunyai child nonterminal. Manual limit20 menghitung TOP-LEVEL submissions saja (standalone atau parent), bukan jumlah children. Bulk50 =51rows global dan1manualsubmission; active manual children maksimal2di dalam8logicalmonitor. Admission menormalisasi dan memvalidasi seluruh domain lalu mengunci satu PostgreSQL transaction advisory lock dengan key konstan internal sebelum menghitung kapasitas pada READ COMMITTED. Seluruh producer (API, scheduler, digest, backup) memakai guard yang sama; lock ini dilepas saat commit/rollback dan tidak dipegang selama I/O target. Mutation existing job hanya membebaskan kapasitas. Insert parent+semua children dan request idempotency atomik; kapasitas tidak cukup menghasilkan429 tanpa partial tree. Lock admission diambil sebelum domain→state→schedule→job bila admission memerlukan row lock; worker result transaction tidak mengambil admission guard, menghindari lock-order cycle.

Batas request50domain; children memakai deterministic identity `(parent_id, canonical_domain)`, owner diwarisi, parent top-level actor/kind/key menjadi idempotency scope dan payload digest mencakup seluruh domain/overrides. Read GET /jobs/{id} dapat resolve semua tipe langsung dari jobs dan result_ref, tanpa menebak tabel berdasar UUID.

Tidak ada FK dari ordinary ledger/latest yang mengasumsikan `check_history.id` unique sendirian. Simpan pasangan `(history_id, checked_at)` dan tambahkan FK composite hanya jika kompatibel dengan versi/retention Timescale target; jika retention menghapus history, latest summary tetap valid dan API menandai detail expired. Jangan cascading delete ledger ketika raw history habis retensi, karena replay job lama tetap harus tertolak.

Retensi otomatis target awal **dinonaktifkan selama import** untuk menjaga data lama. Proposal sesudah approval/rehearsal adalah raw 30 hari serta aggregate/lifecycle/incident 400 hari; bukan janji menghapus data sekarang. Retention ledger/job terminal harus lebih panjang dari horizon retry/replay dan masa rollback. Sampai horizon operasional ditetapkan, jangan menghapus commit ledger otomatis. Job acceptance/status tidak boleh kehilangan rekam jejak sebelum retention yang disepakati.

## 6. Scheduled slot dan catch-up

`anchor_at` dan `interval_seconds` menentukan slot UTC stabil. Untuk steady-state, anchor tiap domain diberi phase offset deterministik dari hash domain_id/schedule_revision modulo interval, sehingga50domain tidak sengaja diselaraskan pada detik yang sama. Offset ini tetap lintas restart; interval change membuat revision/anchor baru. Startup catch-up tetap dapat memburst50domain dan diuji terpisah dari steady-state SLO, tanpa memalsukan due time. Untuk DB time `t`, latest eligible slot adalah `anchor_at + floor((t-anchor_at)/interval)*interval`, bila `t >= anchor_at`. `next_due_at` menunjukkan slot terdekat yang belum dikonsumsi; manual check tidak menggeser jadwal berkala.

`slot_key` adalah serialisasi canonical dari `(schedule_id, schedule_revision, monitor_generation, scheduled_for_UTC)`; UUID/hash turunan boleh dipakai selama tidak menghilangkan tuple asli. Key tidak berubah saat retry atau restart. Jangan membentuk key dari actual execution time atau random ID baru tiap polling.

Dispatch algorithm:

1. Baca candidate enabled schedules yang due menggunakan DB time; mulai transaksi singkat dan ikuti lock order bagian 8.
2. Jika domain tidak current/enabled, retire/cancel secara eksplisit; jika ada job running berwenang, jangan membuat backlog baru untuk domain itu.
3. Jika ada queued scheduled job untuk slot lama yang belum claimed dan sekarang ada slot lebih baru, tandai job lama `cancelled:coalesced` dan buat hanya satu job latest slot. Ini hanya scheduled jobs; manual jobs tidak ikut coalescing.
4. Insert job latest dengan unique slot_key, atau baca row yang sudah ada pada conflict. Dalam revision yang sama maksimum satu nonterminal scheduled job/domain; partial unique dapat menjadi pengaman.
5. Jangan memajukan `next_due_at` seolah hasil sudah selesai hanya karena job di-enqueue. Existing job/unique constraint menahan dispatcher dari membuat duplikat.
6. Pada result/terminal transaction, advance next_due ke slot aligned pertama **sesudah DB completion time**, conditional pada schedule revision yang masih sama. Interval yang terlewat dicatat `coalesced_slots_count`; tidak diisi synthetic check/uptime.

Contoh interval 60 detik, anchor 12:00, restart 12:07:35 dengan due tertunda 12:01: satu job untuk 12:07:00; slot 12:01–12:06 tidak diulang. Bila result committed 12:07:50, due berikutnya 12:08:00. Bila check sampai 12:08:05, due berikutnya 12:09:00 dan skipped slot dicatat. Ini fixed-rate aligned schedule dengan missed-run coalescing, berbeda dari source yang menjadwalkan relatif terhadap selesai cycle.

Perubahan interval mengubah `schedule_revision`, anchor dan next_due secara atomik; queued scheduled lama cancelled `schedule_reconfigured`. Running job dapat menyimpan result untuk domain generation yang masih valid tetapi tidak boleh mengubah next_due revision baru. Slot baru tidak memakai key revision lama.

## 7. Manual jobs, overlap dan status

Manual job accepted mempunyai identity sendiri dan masuk queue durable. Endpoint job-based memberi acknowledgment setelah insert commit. Bila compatibility handler menunggu hasil sinkron, timeout respons tidak membatalkan job committed; client mendapat job reference/status sesuai kontrak API fase 1.

- Idempotency manual: key dari client + actor/route scope, simpan canonical request digest. Key sama/body sama mengembalikan job sama; key sama/body berbeda ditolak 409. Tanpa key, dua permintaan merupakan dua job berbeda.
- Admission limit/rate limit dicek sebelum accept; overload ditolak 429/503 dengan retry guidance. Setelah accepted tidak berubah menjadi hilang karena queue penuh.
- Scheduled dan manual memakai per-domain ownership gate sama. Manual tidak otomatis diperlakukan sebagai hasil slot scheduled; tidak boleh menandai jadwal selesai tanpa kaitan job/slot eksplisit.
- Claim membagi layanan pada manual dan scheduled agar keduanya tidak starvation. Ordering/fairness harus diuji dengan manual burst; safety tidak bergantung pada siapa didahulukan.
- Manual job tetap pending saat domain sibuk, sampai claimed atau explicit cancel policy. Queue wait bukan network 20 detik; tampilkan accepted_at/not_before/queue age.
- Manual untuk paused hanya diizinkan bila administrator memberikan `override_pause=true` eksplisit; actor/flag dicatat dan divalidasi ulang saat claim. Override tidak mengaktifkan schedule/eligible-time SLA. Manual untuk domain disabled (`is_active=false`) atau retired/deleted tetap ditolak. Job manual yang accepted sebelum perubahan pause/retire diberi terminal cancelled dengan alasan lifecycle, bukan dihapus. Unpause tidak menghidupkan ulang job manual lama; pengguna dapat mengirim request baru.
- Unknown/unmanaged domain untuk ad hoc check memerlukan record identity/state ephemeral yang mengikuti network/RBAC policy sama. Tidak boleh membuat jalur manual bebas per-domain lock; bentuk API/admission rinci ditetapkan kontrak induk.

Status job target:

```mermaid
stateDiagram-v2
    [*] --> pending: insert committed
    pending --> running: claim lease/fence
    running --> running: transient retry or heartbeat
    running --> completed: result transaction committed
    running --> pending: expired lease and recovery eligible
    running --> failed: terminal execution failure
    pending --> cancelled: lifecycle or explicit cancellation
    running --> cancelled: lifecycle invalidates generation
    completed --> [*]
    failed --> [*]
    cancelled --> [*]
```

`completed` berarti observation committed; hasil target boleh known_down. Target network timeout, DNS NXDOMAIN/refused, atau kegagalan TLS menjadi durable known_down measurement sesuai classifier; HTTP4xx tetap reachable dan legacy HTTP<500 adalah up. Body cap setelah valid headers mempertahankan reachability, tetapi hasil diberi `incomplete/body_truncated` dan tidak diklasifikasi security dari partial body. `failed` berarti tidak ada observation target sah: policy_blocked setelah DNS tidak dipalsukan menjadi targetdown; infrastructure failure retry/failed dan gap memengaruhi unknown melalui freshness. Snapshot stale/pause menjadi cancelled. DB outage tidak dijadikan downtime target. Terminal reason membedakan `target_timeout`, `cancelled_by_pause`, `coalesced`, `execution_recovery_exhausted`, dan error sanitized lainnya.

## 8. Claim, lease, fencing dan transaksi hasil

### 8.1 Lock order dan claim

Semua transaksi yang mengubah domain monitoring memakai urutan lock yang konsisten:

`monitored_domains → monitor_domain_state → monitor_schedules (jika terkait) → jobs → incident/alert_state → check_commit_ledger/check_history → alert_outbox`.

Discovery candidate boleh read-only/index scan tanpa lock. Saat claim gunakan `FOR UPDATE SKIP LOCKED` pada row domain/state dan job sesuai urutan, recheck predicate setelah lock; jangan memegang lock job kemudian menunggu domain yang dibutuhkan transaction lain. Dispatcher dan lifecycle mutations mengikuti urutan sama. Lease sender outbox tidak mengambil lock domain/monitor job.

Claim transaction:

1. Pastikan execution slot lokal tersedia; ambil domain/state candidate yang tidak retired/disabled dan tidak punya lease aktif. Domain paused hanya eligible untuk manual job admin dengan override_pause valid; scheduled tetap berhenti.
2. Pilih eligible pending job dengan `not_before <= DB now`, valid generation/config policy; SKIP LOCKED menghindari menunggu worker lain.
3. Ambil current config revision untuk queued job saat claim, simpan snapshot nonsecret immutable; increment fencing token monoton pada domain state dan tulis nilai sama pada job/attempt; alokasikan seq/observed_at.
4. Set owner, lease_until=`DB now+45s`, network_not_after=`DB now+20s`, active_job_id dan status running. Commit transaksi pendek.
5. Jalankan network di luar transaksi. Sebelum setiap attempt/hop, pastikan cancellation belum aktif, budget tersisa dan lease ownership masih diketahui valid; timeout monotonic tidak boleh direset oleh retry/renewal.

Fencing token tidak berasal dari worker process UUID atau timestamp: `lease_fence_counter` DB monoton untuk domain generation dan tidak direset saat active_job di-clear. `job.lease_token`, `domain_state.active_lease_token`, owner dan active_job_id harus cocok pada renewal/commit. Reclaim selalu increment token sebelum memberi ownership baru.

Heartbeat memperbarui job/domain expiry dalam transaksi singkat hanya bila token/owner/current generation cocok dan lease belum expired; tidak boleh menghidupkan kembali lease expired. Renewal gagal/unknown membuat worker membatalkan I/O dan tidak mengumumkan sukses. Heartbeat bukan izin menambah network deadline di luar 20 detik.

### 8.2 Bounded result transaction

Selesai network, jangan membuka transaksi bila budget/pool tidak tersedia. Transaction time limit maksimum `min(5 detik, lease_until - DB now)` dengan safety margin positif; set lock/statement timeout dan cancel keseluruhan transaksi saat deadline tercapai. Lease harus masih valid **ketika predicate update akhir dijalankan**, bukan hanya saat transaksi dibuka.

Dalam satu bounded transaction:

1. Lock domain/state/schedule/job dalam urutan di atas; periksa generation, owner, fencing token, active job, lease, nonterminal status dan config validity.
2. Jika `check_commit_ledger(job_id)` sudah ada, verifikasi outcome reference dan kembalikan status committed existing; jangan insert history atau alert lagi. Client acknowledgment dapat dipulihkan walau respons commit sebelumnya hilang.
3. Pastikan observation_seq lebih besar daripada last_applied_seq. Stale attempt ditolak; jangan memaksa outcome lama sebagai sample normal.
4. Insert ledger dan satu history melalui canonical result mapping. Unique ledger(job_id) di ordinary PostgreSQL menyediakan dedup independent dari partition key Timescale.
5. Update latest/state, lakukan transisi incident, debounce/flap/digest state dan enqueue event outbox yang diperlukan. Event key mencakup domain generation + transition kind + source seq/digest period, sehingga retry transaksi tidak menggandakan event.
6. Mark job completed/result_ref, attempt succeeded; update last_applied_seq, clear active_job lease jika token masih cocok, advance next_due hanya schedule revision terkait yang masih current.
7. Ownership UPDATE akhir yang melakukan clear active_job harus mempunyai fence/lease predicate dengan DB clock dan affected-row count tepat 1 **sebelum lease dibersihkan**; jika tidak cocok rollback seluruh result transaction. Jangan memeriksa token yang sudah di-clear seolah masih aktif. Commit dan baru publish cache/return durable result.

Tidak ada HTTP/TLS, Telegram, file backup atau unbounded query/aggregate dalam transaction ini. Baseline latency-anomaly memakai window terbatas yang terindeks; payload outbox disusun dari data terbatas. Pool/lock timeout tidak menghasilkan respons sukses atau cache latest baru. Crash setelah commit sebelum cache publish aman: API membaca state DB dan cache dapat diisi ulang.

### 8.3 Recovery

Reclaimer memindai expired leases lewat index; lock domain/state/schedule/job dalam urutan yang sama, recheck expiry dengan DB clock. Tunggu sampai `network_not_after` lama telah berlalu sebelum memberi job pengganti; jangan mengandalkan jam OS process lama. Jika ledger sudah committed, reconcile status ke completed tanpa network ulang. Jika domain/generation invalid, cancelled dengan alasan. Jika eligible, increment fence, clear active ownership dan kembalikan job ke pending dengan backoff terbatas; claim berikutnya mengalokasikan seq baru.

Maksimum dua network attempts **per probe HTTP/TLS per claim** tetap berbagi satu deadline job 20 detik; deadline tidak menjadi 40 detik ketika probe dijalankan paralel atau retry. Untuk menghindari infinite retry akibat worker crash, proposal awal maksimal satu recovery claim setelah claim pertama (maksimum dua claims/job); exhaustion menjadi terminal `failed` dengan code `RETRY_EXHAUSTED`, audit/metric, dan operator dapat membuat job baru. Accepted berarti durable dan dapat ditelusuri, bukan guaranteed success; ini juga berlaku untuk manual jobs. Reclaim tidak melipatgandakan manual job ID atau slot key. Rincian budget ini harus konsisten dengan capacity test sebelum menjadi default produksi.

Terminalisasi job tanpa observation sah memakai transaksi pendek dengan lock/fence yang sama: mark failed/cancelled, record reason, clear active owner, advance schedule revision terkait ke next future slot, tanpa history/incident recovery/outbox availability palsu. Kegagalan menulis terminal status direkonsiliasi reclaimer, bukan dianggap sudah tersimpan.

DB unavailable: hentikan claim baru; cancel network bila ownership tak dapat dipastikan/renewal gagal. Hasil boleh berada dalam buffer memori bounded hanya sampai deadline commit, bukan queue durable alternatif. Bila DB kembali sebelum lease expired, owner dapat mencoba commit hasil sama dengan key/token sama dalam bounded budget. Jika lease expired, hasil dibuang sebagai stale attempt diagnostic; recovery menjalankan observation baru. Tidak ada promise bahwa setiap probe jaringan tersimpan, hanya setiap hasil yang diacknowledge durable.

## 9. Pause, retire, re-add, config change dan purge

| Operasi | Transaction target | Dampak job/state |
|---|---|---|
| Pause (`in_use=false`) | Lock domain; increment generation; disable schedule lama; immutable lifecycle snapshot; invalidate token; cancel semua nonterminal generasi lama | Worker cancellation dipicu setelah commit; result lama tak dapat commit; incident tetap unresolved/suspended, tanpa recovery alert; admin override_pause manual baru boleh accepted |
| Disable (`is_active=false`) | Generation bump, schedule off, immutable lifecycle snapshot dan cancel nonterminal lama | Tidak ada manual override; incident tetap unresolved dengan eligibility off |
| Resume | Generation baru, state awal unknown, schedule baru/anchor DB now dengan satu immediate eligible slot | Tidak revive job lama; latest lama tersedia sebagai historical stale bila UI membutuhkannya, bukan latest sehat |
| Retire/remove | Tombstone + generation bump + schedule disabled + immutable lifecycle snapshot + explicit cancellations | History/ledger/job dipertahankan; old domain ID tidak dipakai untuk target berbeda |
| Re-add canonical domain | Gunakan identity yang sama dengan generation baru; lifecycle event | Generasi baru tidak mewarisi ownership/alert debounce aktif yang tidak relevan; open incident domain tetap unresolved sampai known_up |
| Interval-only change | Revision schedule naik; pending scheduled lama cancelled; anchor/due baru | Current running result masih sah bila generation unchanged, tetapi tidak advance due revision baru |
| Critical network/check policy change | Commit config revision, bump affected domain generations, cancel nonterminal lama | Policy revoked berlaku segera; job baru memakai snapshot baru |
| Metadata-only edit | Ubah metadata tanpa generation bump | Tidak membatalkan valid network observation |
| Purge request | Administrative maintenance job terpisah; authorize/audit/retention check, domain retired lebih dahulu | Tidak menghapus ledger yang diperlukan dedup/rollback; scope data delete eksplisit, bukan side effect HTTP request biasa |

Pemindahan domain generation tidak boleh memperlakukan cancelled job sebagai completed check. Setiap eligibility mutation menulis full lifecycle snapshot (`effective_at` dan lifecycle_seq dialokasikan di bawah rowlock domain; tidak boleh update/delete event lama) dalam transaksi yang sama. Interval-only change juga menulis interval/schedule revision snapshot. Mutasi pause/delete baru diacknowledge setelah transaction commit; publish cache/cancellation setelah commit. Worker lama yang masih memegang socket hanya boleh menulis diagnostic sanitized di luar state authoritative.

Policy default lifecycle di atas adalah intentional difference dari source yang menghapus row domain dan opsional history (`backend/routers/monitor.py:163–183`). API compatibility layer harus menjelaskan retained data/tombstone dan kriteria purge, bukan meniru kegagalan DB yang ditelan source.

## 10. Outbox evolution dan batas pengiriman

Outbox event dibuat dalam result transaction; sender berjalan independen dari monitor cycle. Sender claim memakai transaksi singkat `SKIP LOCKED`, menetapkan lease/fence serta destination reference, lalu commit dan mengirim di luar transaksi. Ack sent/failure memeriksa owner/fence dan menyimpan provider message ID bila ada.

- Unique event key mencegah duplicate lokal pada replay transaksi; `next_attempt_at` memakai DB UTC, rate limiter memakai timer monotonic.
- Honor provider retry-after, backoff/jitter terbatas dan terminal error policy; retry tidak mengubah event ID. Dead-letter tetap dapat dilihat/operator retry diaudit.
- Jangan memegang row lock selama Telegram send/sleep. Jangan memuat token ke payload/audit; secret di-resolve dari destination credential revision yang diotorisasi.
- Jika send berhasil lalu worker crash sebelum ack DB, status ambigu; retry dapat membuat pesan ganda. Sertakan event ID/diagnostic, jangan menjanjikan exactly-once Telegram.
- Lifecycle cancel mempengaruhi pending event sesuai kebijakan event type; pesan sudah terkirim tidak ditarik kembali. Pending event generasi lama tidak boleh dikirim sebagai status current tanpa label/time context.
- Digest harian memakai event key `(domain_id/generation, kind, timezone-local-date)` yang diputuskan kontrak alert; UTC record time tetap disimpan terpisah dari tanggal kalender digest WIB.

## 11. Migrasi dan backfill baseline lama

Tidak menjalankan migration di fase 1. Proposal urutan fase 3/rehearsal:

1. Bandingkan snapshot/catalog dengan 15 tabel/161 kolom source; identifikasi apakah check_history ordinary/hypertable, composite PK, sequence aktual, timezone fisik, duplicate open incidents, role legacy dan JSON rusak.
2. Bangun tabel ordinary tambahan dan domain_id mapping pada DB target terisolasi. Preserve nama/ID legacy; domain yang hanya ada di history/incident mendapat identity retired historical, bukan otomatis diaktifkan monitoring.
3. Pertahankan history ID/checked_at; jangan menafsirkan semua timestamp naive sebagai UTC atau WIB tanpa bukti per field/deployment. Source `main.py:235–268` memiliki konversi legacy incident WIB sedangkan `sla._as_utc` memakai asumsi naive UTC; reconciliation wajib.
4. History legacy tidak punya job ID/observation_seq. Tandai origin=`legacy_import`, job_id nullable; assign seq deterministik per domain/generation berdasarkan `(checked_at, id)` hanya sebagai ordering import, bukan klaim urutan network asli. Preserve import mapping/hash manifest untuk rerun idempotent.
5. Tidak membuat satu job/outbox baru untuk setiap historical sample. `check_commit_ledger` diperuntukkan job target; legacy importer memakai manifest/import batch key tersendiri untuk idempotency dan tidak mengirim alert lama.
6. Tambahkan baseline lifecycle snapshot dari state/config source pada import-effective time. Jangan mengarang lifecycle history sebelum snapshot: eligible-time historis yang tidak mempunyai bukti ditandai unknown. Latest state diisi dari sample legacy terbaru yang berhasil divalidasi, diberi stale/imported marker dan generation yang diketahui. Jika pause/retired/unknown, jangan menandai sehat. Alokasikan next target seq lebih besar dari imported max; proses restart tidak meresetnya.
7. Incident/alert state import membutuhkan reconciliation: duplicate open incident diselesaikan dengan laporan keputusan, bukan `DISTINCT` diam-diam. Jangan otomatis menutup/mengirim recovery selama import. Create partial unique setelah data conform.
8. Schedule diinisialisasi dari interval/domain override yang tervalidasi, disabled selama import. Aktivasi membuka satu current eligible slot/domain; tidak merekonstruksi semua due time monotonic source sebagai wall clock yang tidak pernah disimpan.
9. Outbox sent tetap sent, failed tetap failed; pending hanya dipindahkan setelah sender lama berhenti. Ambiguous send state dicatat; sender target default off pada import/replay.
10. Reset sequence integer legacy sesuai maksimum ID melalui katalog aktual. Verifikasi FK, ID/sequence, sample counts/periods, JSON shape dan aggregate. Jangan menambah FK history tunggal yang bertentangan PK Timescale.

Pengguna menyatakan sudah mempunyai backup database dan menerima reset/deletion terhadap data yang telah dicadangkan; pendekatan restore backup terpilih ke **database target baru** dapat dipakai untuk migrasi setelah manifest/integritas/schema diverifikasi. Selama desain database/source original tetap untouched. Perubahan setelah waktu backup harus ditampilkan sebagai delta/gap dan keputusan cutover tersendiri, bukan dibuang atas asumsi izin umum.

RPO (Recovery Point Objective, kehilangan data maksimum yang diterima) belum ditetapkan secara kuantitatif oleh pengguna. Atomic commit dan job acknowledgment melindungi konsistensi aplikasi, tetapi tidak menetapkan RPO terhadap kehilangan disk/server, snapshot tertinggal, database durability setting atau rollback ke Python. Backup cadence, WAL/replication dan delta exporter ditentukan dari keputusan RPO; downtime maksimum tidak sama dengan kehilangan data yang diizinkan.

## 12. Matriks crash dan penerimaan desain

| Skenario | Expected target behavior | Test ID proposal |
|---|---|---|
| Crash sebelum acceptance commit | Tidak ada job accepted; retry request key aman | TEST-021 |
| Commit acceptance berhasil, respons hilang | Request key mengembalikan job yang sama | TEST-021 |
| Crash setelah claim sebelum network | Expiry/reclaimer memberi pending atau failed terminal sesuai recovery bound | TEST-023 |
| Dua worker claim manual/scheduled domain sama | Satu owner aktif; lainnya pending tanpa kehilangan job | TEST-023 |
| Lease expired lalu worker lama selesai | Old fence rejected; tidak ada latest/incident/outbox stale | TEST-023 |
| Crash di setiap langkah result transaction | Semua rollback atau semua commit; ledger tidak parsial | TEST-024 |
| Result commit selesai, ack/cache publish hilang | Status/ledger DB tetap completed; retry membaca existing | TEST-025 |
| DB down saat check | Tidak ada success palsu; cancellation/backpressure; probe dapat tidak tercatat | TEST-012 |
| Lease/DB clock berubah sementara monotonic budget berjalan | Deadline network tidak diperpanjang; owner mengikuti DB predicate | TEST-017 |
| Restart setelah 20 slot overdue | Satu latest scheduled slot, skipped count; tidak 20 probes | TEST-022 |
| Burst manual saat scheduled due | Queue bounded/admission sebelum accept; manual tidak coalesced; fairness terbukti | TEST-046 |
| Pause/remove saat network | Generation invalidated; accepted job cancelled jelas; incident tetap open; tidak ada recovery target palsu | TEST-028 |
| Interval berubah saat old scheduled running | Result domain sah boleh commit; next_due revision baru tidak ditimpa | TEST-028 |
| Timestamp completion out-of-order/replayed | Seq/fence menolak state lama; imported equal-time order deterministik | TEST-026 |
| Timescale raw retention menghapus history | Ledger replay dedup tetap berlaku; latest summary/detail expired jujur | TEST-037 |
| Telegram sent sebelum crash/ack | Ambiguous delivery ditandai; duplicate eksternal mungkin, event lokal tetap tunggal | TEST-031 |
| Import source dua kali | Preserved ID/manifest; tidak membuat job/alert historical baru | TEST-055 |

## 13. Keputusan terbuka dan gerbang implementasi

- Schema live/snapshot diperlukan sebelum SQL migration/importer final; desain logical ini tidak menghapus unknown fase 0.
- RPO kuantitatif, retention ledger/job terminal, jumlah agent/file churn dan daftar allowlist internal konkret belum lengkap; tidak boleh diklaim zero-data-loss production.
- Job fairness/admission defaults dan monitoring status classifier harus selaras dokumen API/kapasitas/TDS; ID test di atas mengacu [test matrix](test-matrix.csv) dan berstatus planned, bukan test yang sudah dijalankan.
- Sebelum fase 5 selesai, buktikan transaksi bounded 5 detik, lease/fence recovery, dua worker, pause/delete race, missed slots dan no false success melalui PostgreSQL/Timescale nyata disposable. SQLite tidak cukup untuk menilai locking/partition constraints.
- Fase 1 berhenti pada desain reviewable. Dokumen ini tidak membuat crate, menjalankan SQL, mengubah source Python atau mengaktifkan service baru; Fase 2 membutuhkan konfirmasi pengguna sesuai alur fase yang diminta.
