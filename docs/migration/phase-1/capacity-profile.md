# Profil Kapasitas dan Budget Operasional Target

> **Document Type:** Capacity Design / Non-functional Requirements
> **Status:** Kandidat desain Fase 1; belum benchmark atau tuning tervalidasi
> **Owner:** Pengembang NetWatch dan operator server
> **Last Updated:** 2026-11-26
> **Related Documents:** [TDS](technical-design-specification.md), [Test matrix](test-matrix.csv), [Profil pengguna Fase 0](../phase-0/operational-profile.md), [Baseline test](../phase-0/baseline-test-results.md)
> **Requirement IDs:** FR-ARCH, FR-NET, FR-JOB, FR-DATA, FR-ALERT, FR-AGENT, FR-OPS, FR-MIG.

## 1. Input pengguna, asumsi dan batas bukti

| Parameter | Nilai | Status |
|---|---|---|
| Domain | 50 | Input pengguna; bukan count hasil query DB |
| Interval minimum | 60 detik | Input pengguna |
| CPU | 2 vCPU | Input pengguna; model CPU dan contention unknown |
| RAM | 4 GB | Input pengguna; untuk tabel budget dibulatkan sebagai **4096 MiB**, bukan klaim physical MemTotal |
| Disk | 100 GB | Input pengguna; free bytes, speed, filesystem dan penggunaan existing unknown |
| Downtime migrasi maksimum | 24 jam | Input pengguna; berbeda dari umur backup dan kehilangan data pascabackup |
| Database reset/restore | Pengguna memiliki backup dan menerima reset/penghapusan DB untuk migrasi | Mode restore dari backup diterima; dokumen ini tidak menghapus atau me-restore database |
| RPO | Backup-restore acceptable; umur backup/batas kehilangan data kuantitatif TBD | Reset dapat kehilangan perubahan sesudah backup; pilih manifest dan freshness backup sebelum rehearsal/cutover |
| Target jaringan internal | Private/internal target dikonfirmasi pengguna | Administrator harus menetapkan allowlist CIDR/host aktual; blok nonallowlisted sampai policy terisi |
| Agent | Source Python eksternal tersedia | Jumlah host, file count, churn dan ukuran file aktual belum diketahui |

Semua angka budget berikut adalah konfigurasi awal yang dapat diukur. Fase 0 hanya menjalankan suite/fixture sintetis pada environment development, bukan load test server 2 vCPU/4 GB. Tidak ada klaim 50 domain pada satu menit sudah terbukti tercapai.

Pengukuran host `MemTotal`, ruang disk bebas dan I/O dilakukan sebelum staging. Bila '4 GB' ternyata 4.000.000.000 bytes, totalnya sekitar 3815 MiB; budget 4096 MiB harus diperkecil minimal sekitar 281 MiB. Container memory limits tidak boleh dipasang menjumlah melampaui memory nyata setelah headroom host.

## 2. Aritmetika workload dan batas concurrency

Satu logical check berarti satu jadwal domain yang menghasilkan gabungan hasil HTTP/TLS, bukan satu socket atau satu request.

- Arrival rata-rata = `50/60 = 0,8333 logical check/detik`.
- Volume = `50 × 1440 = 72.000 logical check/hari`.
- 30 hari = 2.160.000 hasil; 90 hari = 6.480.000 hasil, dengan asumsi semua domain aktif dan tidak ada check tambahan.
- Concurrency monitor awal = 8 logical jobs. Setiap job boleh mempunyai maksimal 2 outbound socket aktif bersamaan untuk HTTP dan TLS.
- Untuk 8 worker, waktu servis rata-rata harus **lebih kecil dari 9,6 detik** agar kapasitas steady-state melampaui arrival. Ini syarat perlu, bukan jaminan tail latency/fairness.
- Pada profil target mean service 6 detik, utilization = `0,8333 × 6 / 8 = 62,5%`; kapasitas teoretis = `8×60/6 = 80 check/menit`, dengan 37,5% slot-time tersisa. Belum termasuk DB/send/CPU contention dan scheduling jitter.
- Bila semua domain menghabiskan deadline 20 detik, kapasitas teoretis hanya `8×60/20 = 24 check/menit`, lebih rendah dari 50. Angka24/min adalah upper bound bila slot hanya dipakai20s; bila setiap job juga menghabiskan seluruh commit5s sambil menahan slot, kapasitas turun menjadi8×60/25=19,2/min. Freshness60detik **tidak dapat dijanjikan** dalam profil ini. Sistem harus menunjukkan degraded/missed deadline, tidak menambah concurrency tanpa batas atau memalsukan timestamp.
- Security scan, retries, redirects, API manual checks dan agent events adalah beban tambahan; tidak dihitung gratis sebagai bagian dari arrival di atas.

Normal profile mengukur steady-state dengan phase offset domain yang tersebar dan warm-up dua siklus; startup catch-up50domain merupakan skenario burst terpisah, bukan disembunyikan dari hasil. Tanpa staggering,50domain due bersamaan dapat melampaui start-lag target walaupun meanservice6s; jangan mengklaim p95startlag5s untuk batch sinkron tersebut.

Mean service pada rumus adalah waktu logical job memegang slot monitoring. Jika implementasi menahan slot hingga commit, ukur waktu tersebut termasuk DB wait; jangan memakai durasi network saja untuk mengklaim kapasitas.

## 3. Batas kerja, deadline dan pooling awal

| Parameter | Kandidat awal | Makna dan invariant |
|---|---:|---|
| Monitor logical concurrency | 8 | Satu slot per domain check, tidak satu slot per subprobe |
| Total live socket probe target | 16 | 12 token untuk scheduled monitoring + 4 shared token untuk monitoring/manual/security; termasuk IPv4/IPv6 attempt aktif yang benar-benar dibuat |
| Security job concurrency | 1 | Low priority; tidak menjalankan semua target batch serentak |
| Security subprobe concurrency | Maksimal 4 | Empat token dari global 16, bukan 4 tambahan di luar cap; mencakup fan-out port/path |
| Monitoring token floor saat beban tambahan aktif | 12 | Manual dan security **gabungan** hanya memakai pool shared4; monitor boleh meminjam shared4 yang idle. Ini bukan janji 8 job selalu punya dua socket seketika |
| SQLx connection pool | Maksimal 10 total | Satu pool; bukan 10 per modul/worker. Waktu menunggu DB ikut deadline operasi |
| Logical network deadline | 20 detik | Satu absolute deadline sejak check mulai; DNS, TLS, redirects, body, retry/fallback berbagi budget |
| Maksimal attempts per probe per claim | 2 | Original + satu retry bila masih ada budget; tidak retry semua failure secara membabi buta |
| Maksimal claims per logical job | 2 | Satu initial claim + satu recovery claim; exhaustion terminal failed dengan audit, bukan infinite retries |
| Redirect limit | 3 hop | Setiap hop ikut deadline dan validasi policy ulang; hop tidak mereset timeout |
| Commit operation deadline | 5 detik | Mencakup pool acquire/transaksi; timeout menghasilkan error/retry yang dapat ditelusuri, bukan sukses palsu |
| Job lease | 45 detik | Lebih panjang dari network20s+commit5s; lease tidak menggantikan fencing token |
| Lease heartbeat | 10 detik | Renew hanya untuk owner/generation yang benar; kehilangan lease menghentikan publish hasil lama |
| Outstanding job rows global | Maksimal100 | Nonterminal standalone/children dan parent dengan child nonterminal; semua producer melalui atomic admission guard |
| Manual top-level outstanding | Maksimal20 global | Satu standalone atau bulkparent = satu submission; children tidak dihitung ulang. Bulk50adalah51rowsglobal dan1manualslot; semua admitted atomik atau429 |
| Manual active logical jobs | Maksimal 2 di dalam total 8 slots | Bukan dua slot tambahan; scheduled monitoring tetap mempunyai admission floor6 slots |
| Scheduled catch-up | Maksimal satu pending logical check per domain | Coalesce jadwal terlewat; simpan missed count, bukan menghapus accepted manual job |

Setiap attempt memilih tepat satu IP tervalidasi dan pinned; tidak ada Happy Eyeballs atau parallel address racing tersembunyi. Pool idle keepalive dinonaktifkan pada client probe agar cap16 merujuk physical live sockets, bukan hanya in-flight requests. Redirect/retry menutup atau melepaskan koneksi sebelumnya sebelum membuka attempt baru; connection lifecycle dan cancellation harus disaksikan pada test. Cap16 tersebut meliputi koneksi menuju target monitoring/scanning (termasuk port probe), bukan koneksi PostgreSQL atau Telegram/mock sender yang punya pool/deadline sendiri; jangan menyebut16 sebagai total seluruh socket proses. Cap ini berlaku pada satu active executor deployment; lease fencing menghindari stale writes tetapi tidak menghapus kemungkinan overlap koneksi owner lama saat partition. Deployment beberapa executor memerlukan koordinasi budget atau pembagian token eksplisit, bukan cap16 per proses lalu diklaim16 global.

Batas global tidak cukup tanpa fairness. Dispatch memprioritaskan due monitoring, membatasi manual, dan menunda security bila oldest due lag melewati threshold warning. Manual dan security berbagi empat socket tambahan secara total, bukan empat masing-masing. Dengan empat socket shared terus terpakai, dua probe parallel per monitor berarti hanya sekitar enam job yang dapat memperoleh seluruh dua socket sekaligus; pada mean6s kapasitas teoretisnya60 check/menit, bukan80. Karena itu profil mixed harus mengukur waktu tunggu dan menggunakan budget aktual; security dipause dahulu saat lag naik. Security yang tertunda tetap punya status; tidak diklaim completed. Tidak diperlukan separate DB pools atau broker pada desain awal. Jika API starvation terlihat pada benchmark, perbaiki admission/short transaction dahulu sebelum membagi pool.

Retry hanya untuk error transient yang diklasifikasi, dengan jitter/backoff dalam deadline. Timeout, cancel atau lease expiry tidak boleh mengembalikan pool connection/permit dalam state bocor. Worker CPU berat—hashing, YARA, PDF dan password hashing—memakai concurrency terpisah yang terbatas, tidak memenuhi async runtime dengan pekerjaan sinkron.

## 4. Budget memori dan CPU

Budget awal untuk host yang **benar-benar menyediakan minimal 4096 MiB**:

| Bagian | Budget awal | Catatan |
|---|---:|---|
| OS, container runtime, proxy host | 768 MiB | Ukur actual host usage; jangan menganggap nol |
| PostgreSQL + TimescaleDB | 1536 MiB | Termasuk backend connection memory; setting shared_buffers/work_mem disesuaikan hasil uji |
| Rust backend dan semua worker Hub | 768 MiB | HTTP body, queue metadata, API, PDF dan auth worker harus masuk budget yang sama |
| Frontend static Nginx | 128 MiB | Build Node tidak dijalankan pada host produksi saat serving |
| Headroom host/free reserve | 896 MiB | Free/cache/spike reserve; bukan kapasitas untuk menaikkan worker diam-diam |
| **Total** | **4096 MiB** | Planning approximation; sesuaikan MemTotal nyata |

Memory limit per container tidak berarti proses selalu menggunakan seluruh budget. Pantau RSS/working set, OOM kill, DB temp spill dan pool wait. Jangan menggunakan swap sebagai alasan menghapus batas memori.

Batas body awal dipilih di TDS/network policy dan harus diuji pada **decompressed bytes**, streaming chunks dan batas header. Contoh sizing: 16 request yang masing-masing menahan body 5 MiB dapat memakai 80 MiB sebelum overhead allocator/parser. Ini aritmetika risiko; untuk monitor cukup mempertahankan ringkasan/prefix yang dibutuhkan, sementara blackbox analysis menggunakan batas tersendiri. Tidak membuat buffer kedua tanpa alasan.

Pada 2 vCPU, tujuan CPU steady-state awal <=70% host selama profil normal, menyisakan burst budget. Nilai ini kandidat acceptance, bukan hasil profiling. Jika percentile CPU sampling tidak tersedia, laporkan metode averaging yang dipakai; jangan mencampur metrik 0–1 core dan 0–2 core. CPU limit DB/backend tidak boleh ditafsirkan sebagai CPU fisik yang dijamin tanpa contention.

Agent ditempatkan pada server target terpisah sesuai arsitektur; tidak diasumsikan gratis jika kelak dipasang pada host Hub yang sama. Jumlah file/churn unknown sehingga angka CPU/RSS agent belum ditetapkan. Fase agent harus mendefinisikan budget dan uji sebelum G9.

## 5. Storage, retensi dan sizing

Budget disk awal memakai decimal GB sebagai alokasi logis, bukan partisi yang sudah dibuat:

| Area | Maksimum budget awal | Aturan |
|---|---:|---|
| OS, container images, executable | 10 GB | Simpan image rollback terpilih; prune hanya sesuai kebijakan |
| Database data/index/CAGG | 30 GB | Ukur bytes per result plus index/bloat pada dataset representatif |
| WAL dan growth/transient DB | 8 GB | Checkpoint/archive policy tidak boleh membuat disk fill tak terlihat |
| Backup terverifikasi | 20 GB | Jumlah backup ditentukan actual size, bukan otomatis 7×full dump |
| Logs dan diagnostics | 4 GB | Rotate; secret-redacted; bounded retained evidence |
| Import/temp/restore workspace | 8 GB | Peak restore dapat melebihi dump terkompresi; rehearsal wajib |
| Free-space reserve | 20 GB | Tujuan minimum 20% disk tersisa |
| **Total** | **100 GB** | Berlaku hanya setelah free-space actual dan existing data diketahui |

Dengan 2.160.000 hasil/30 hari:

- Asumsi **1 KiB row bytes** menghasilkan sekitar 2,21 GB decimal / 2,06 GiB row data.
- Bila total row+index+storage overhead sekitar **2 KiB/check**, 30 hari sekitar 4,42 GB / 4,12 GiB.
- Angka 1–2 KiB adalah asumsi sizing, bukan hasil `pg_total_relation_size`; JSON detail/header besar dapat jauh melampauinya. Agent evidence, security findings dan PDF menambah data terpisah.
- 90 hari pada 2 KiB/check sekitar 13,27 GB / 12,36 GiB sebelum CAGG, bloat, WAL dan backup.

Retensi raw kandidat 30 hari mengikuti baseline config dan harus diputuskan bersama kebutuhan SLA historis. CAGG tidak menggantikan semua detail raw; jangan menghapus raw lalu tetap menjanjikan field/percentile exact yang membutuhkan raw. Hanya satu pemilik retention per data family; app cleanup dan Timescale policy tidak boleh bersaing tanpa desain.

Threshold disk: warning free<20%, critical free<10%. Saat critical, hentikan admission scan/PDF/import baru yang besar dan beri health degraded; jangan menandai backup sukses atau menghapus backup terakhir terverifikasi otomatis. Persistence check yang tidak dapat commit tetap failure/recoverable sesuai job policy. Semakin kecil margin, backup/restore harus ditolak sebelum operasi destruktif yang tidak mempunyai workspace memadai.

## 6. Kandidat service-level objectives dan indikator

Service-level objective (SLO) adalah target hasil operasional. Target berikut hanya berlaku pada profil normal dan environment representatif; bukan janji pada semua target jaringan.

| Area | Kandidat gerbang ukur | Syarat/pengukuran |
|---|---|---|
| Capacity normal | 50 domain/60 detik selama 60 menit | Fixture service mean<=6s dan p95<=10s; environment dan workload dicatat |
| Scheduler start lag | p95<=5s; max<=15s pada profil normal | `job_started_at - scheduled_due_at`; retry/catch-up tidak mereset due timestamp |
| Result freshness | p95<=30s setelah due; tidak melewati 60s pada profil normal | `committed_at - scheduled_due_at`; bukan cache timestamp saat polled |
| API reads | p95<=300ms, p99<=1000ms | Authenticated summary/domain/latest read; 5 concurrent UI clients, 50-domain payload, DB seed30d |
| API mutations | p95<=1000ms untuk enqueue/CRUD ringan | Tidak termasuk password hashing, export, network scan completion atau restore; operasi async ack setelah durable acceptance |
| Commit | p95<=250ms; absolute operation<=5s | Pool acquire+transaction diukur; DB unavailable menghasilkan status failure/degraded |
| Alert queue | Oldest pending age<=30s pada profil normal tanpa Telegram rate-limit/failure | Mock sink sehat; external failure/429 dicatat sebagai dependency-degraded |
| Memory | Tidak OOM; RSS/service dalam budget | Monitor peak, bukan hanya average; jangan menyatakan pass bila swap thrash |
| CPU | Steady-state mean<=70% host pada profil normal | Metode sampling + cores dicatat |
| Long-run | 6 jam mixed workload tanpa growth tak berbatas | RSS/queue/connections plateau; job/alert reconciliation tepat |
| Storage | Free>=20% sesudah full rehearsal dan retained backup | Peak import/restore juga diukur |

Freshness SLO<=60s pada profil normal adalah batas hasil terbaru di pipeline; berbeda dari horizon inferensi SLA120s (dua interval) sebelum known state menjadi unknown pada TDS. Horizon tersebut tidak boleh dipakai untuk menyatakan scheduler yang terlambat120s memenuhi target60s.

Warning scheduler ketika due lag>15s atau freshness>30s; critical/degraded jika due lag>60s atau job accepted tidak punya status terminal/recovery yang sah. Ukur low-volume p95 dengan cukup sample dan simpan histogram/metode; jangan mengklaim p99 dari beberapa request.

Tidak ada SLO saat all-slow yang mewajibkan freshness60s karena kapasitas matematis tidak cukup. Acceptance untuk profil tersebut: concurrency/socket/queue tetap bounded, tidak OOM, API tetap memberi health/status, accepted job dapat ditelusuri, monitoring deadline miss terukur, dan recovery dapat mengejar setelah target kembali cepat.

## 7. Load profile dan urutan pembuktian

| Profile | Input | Hasil yang harus diperiksa |
|---|---|---|
| L0 smoke | 5 target lokal sintetis cepat | Pipeline DB/result/API benar sebelum menambah load |
| L1 normal | 50 domain/60s, mean service<=6s, p95<=10s; lima pembaca UI | Kandidat SLO tabel di atas; ukur overhead HTTP+TLS+commit |
| L2 mixed | 35 cepat, 10 slow, 5 timeout; 1 security job/4 probes; bounded manual jobs | Fairness, correct degradation, error classification, no duplicate incident; SLO hanya jika actual mean service memenuhi profile normal |
| L3 all-slow | 50 target memegang20s deadline | Expected degraded24/min theoretical ceiling; no freshness60 claim; limits/health/catch-up terukur |
| L4 fault/restart | L2 + restart worker/DB fault/network denial | Lease fencing, durable accepted job, atomic result/outbox, no runaway retries |
| L5 storage | Data seed30d + backup/import/restore | Measured storage/peak temp/time; rollback snapshot remains valid |
| L6 agent | Agent jumlah/file/churn ditetapkan pada fase8/9 | Spool bound, bounded memory/CPU, replay/ack; belum bisa lolos hanya dari row count Hub |

Fixture URL `.example.test` tidak boleh di-fetch sebagai target nyata. Load runner memakai controlled resolver dan local test servers; keamanan egress diperiksa sebelum traffic. Benchmark tidak dijalankan terhadap domain publik/produksi tanpa scope target yang jelas. CPU-bound artificial sleeps juga tidak menjadi bukti handshake/network production performance.

## 8. RPO/RTO dan cutover budget

RTO adalah target waktu pemulihan; RPO batas kehilangan data. Pengguna menetapkan planned downtime maksimum24 jam, memiliki backup database, dan menerima reset/penghapusan database untuk migrasi berbasis backup. Konsekuensi kehilangan perubahan sesudah backup sudah dijelaskan; ini mode backup-restore yang diterima, **bukan** target RPO=0. Umur/freshness backup, timestamp titik pemulihan dan batas kehilangan data kuantitatif masih harus dicatat sebelum rehearsal/cutover.

Konsistensi transactional dalam operasi baru tetap wajib: hasil yang diacknowledge committed harus durable pada DB yang dipakai, accepted job tetap dapat ditelusuri sampai terminal, dan importer harus cocok dengan manifest backup yang dipilih. Persetujuan reset bukan alasan menghapus data secara spontan, melewati validasi restore, atau mengklaim tidak ada kehilangan data pascabackup. Tidak ada perintah delete/reset/restore dieksekusi pada Fase1.

Sebelum G10, rehearsal mengukur waktu stop/drain, snapshot, transfer/import, integrity validation, smoke, proxy switch dan rollback. Tim harus menetapkan decision deadline yang menyisakan waktu rollback **di dalam** 24 jam. Tidak menetapkan import boleh berjalan23 jam bila rollback membutuhkan beberapa jam. Rumus guard: `elapsed + remaining_validation + measured_rollback + contingency <=24h`.

Hash migration, job state dan secret/key rotation harus kompatibel dengan rollback window. Sesudah writer Rust dibuka, rollback membutuhkan delta reconciliation atau maintenance/fix-forward; proxy rollback saja bukan data rollback. Backup sukses membuat file tidak sama dengan restore sukses.

## 9. Pengukuran wajib dan keputusan tertunda

Catat per run: commit, lockfile/toolchain, container image digest, OS/architecture, MemTotal/free disk, CPU model, DB seed/count/size, concurrency/deadline, source fixture digest, request counts/error counts, percentile method, RSS/CPU/time series dan raw results. Monitoring label domain/url harus bounded; full detail masuk structured log yang disanitasi.

Yang harus diisi sebelum gerbang terkait: actual MemTotal/disk/IO, baseline data/history size, allowlist CIDR/host target internal yang sudah dikonfirmasi dibutuhkan, agent workload, final SLO setelah benchmark, timestamp/freshness backup dan batas RPO kuantitatif, RTO internal, rollback window dan operational decision owner. Unknown tersebut tidak menghalangi penulisan source lokal fase2, tetapi tidak boleh dilewati untuk production acceptance.

## 10. Bukti yang dihasilkan Fase 1

Dokumen ini berisi aritmetika dan kandidat konfigurasi, bukan hasil benchmark. Test implementasinya tercantum `TEST-044` sampai `TEST-051` dan test operasi/data di [test-matrix.csv](test-matrix.csv); seluruh target test masih `planned`. Bukti existing116pass dan fixture replay Fase0 tetap hanya baseline aplikasi lama.
