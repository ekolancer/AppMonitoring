> **G10 CLOSED_ACCEPTED_G10_INTERNAL_TEMPORARY — persetujuan pengguna15Desember2026 tercatat.** Fase11 NOT_STARTED dan belum diotorisasi. [Rencana Fase11](phase-11-plan.md).

> Review terbaru: [G10 dapat ditutup dalam scope internal sementara](phase-10/domain-monitoring-simplification/evidence/deploy-20261215/scheduler-closure-review.md). Dua siklus scheduler terbukti; indeks legacy dan32smoke lulus. Fase11 tetap belum diotorisasi.

# Checklist migrasi dan G10 — status 15 Desember 2026

Inventaris ini menggabungkan rencana, matriks60skenario, ledger parity, dan bukti terbaru. Bukan izin deployment atau perubahan hasil run historis. Graphify query dicoba pada repo ini, tetapi graphify-out/graph.json tidak tersedia; penelusuran dilanjutkan terhadap dokumen sumber. Tidak ada graph yang diklaim sudah dibuat.

## Apakah URL produksi wajib untuk G10?

Pembaruan keputusan15Desember2026: kandidat siap untuk deployment sementara di jaringan internal kantor menggunakan IP atau domain internal. Pengguna menghapus prasyarat URL/domain publik, TLS aplikasi dan reverse proxy eksternal untuk cakupan ini; HTTP internal diperbolehkan sementara. Routing /api bawaan frontend tetap bagian aplikasi, bukan persyaratan memasang proxy eksternal. Keputusan ini tidak mengubah validasi TLS target monitoring, tidak menyatakan HTTPS telah diuji, dan tidak memberi izin menjalankan Fase11/cutover. Bukti G10 historis tidak diubah.

**URL/domain produksi bukan syarat untuk menyelesaikan profil teknis dan rehearsal G10.** [Gerbang G10 utama](implementation-plan.md) mensyaratkan tes wajib, penjelasan selisih data/perilaku, resource sesuai budget, tidak ada P0/P1 terbuka dalam scope rilis, dan rollback drill. Domain publik tidak diwajibkan.

Untuk deployment sementara di kantor, pengguna menghapus prasyarat URL/TLS/reverse proxy eksternal. IP atau domain internal dapat dipakai; HTTP internal diperbolehkan sementara. HTTPS belum diverifikasi dan tidak diklaim telah lulus. Routing API bawaan frontend tetap dipertahankan. Interpretasi pada laporan operasional sebelumnya yang menjadikannya satu-satunya blocker G10 terlalu luas dan dikoreksi di sini. Review teknis terbaru menyatakan G10 dapat ditutup untuk scope internal sementara; pengguna telah menyetujui penutupan G10 untuk scope ini; izin Fase11 tetap belum diberikan.

Keputusan pengguna mengikat: minimum nominal200GB dibatalkan, salinan key dipilih di direktori lain pada server yang sama, target tetap10.224.18.154. Batas commit250ms, durasi normal/mixed, integritas data dan ruang bebas20% tidak dibatalkan.

## Seluruh rangkaian fase

| Fase/gate | Pekerjaan | Status dan cakupan bukti |
|---|---|---|
| 0/G0 | Inventory source/API/fitur/data/agent dan baseline | Selesai untuk baseline terisolasi; bukan penerimaan produksi |
| 1/G1 | TDS, kontrak, desain data/network/queue/kapasitas,60skenario | Selesai sebagai desain; bukan60hasil tes runtime |
| 2/G2 | Workspace Rust, migration, config, health/metrics, shutdown, container/CI definition | Implementasi dan pengujian lokal selesai; eksekusi CI hosted belum dibuktikan |
| 3/G3 | Importer, auth/RBAC/bcrypt, config encrypted/CAS, domain lifecycle | Lulus lokal; import aktual dan pemulihan lokal ditambah pada Fase10 |
| 4/G4 | HTTP/TLS, DNS pinning/redirect, histori dan durable manual jobs | Lulus fixture; target BNPB private nyata diuji pada Fase10 |
| 5/G5 | Scheduler/lease/fencing, incident, outbox, sender/webhook | Lulus lokal; beban/fault native dan sender drill ditambah pada Fase10 |
| 6/G6 | UI pilot, login/role/domain/history/incident/config | Lulus pada graph UI pilot aktif; bukan seluruh kode UI legacy |
| 7/G7 | SLA/time-series/Timescale/PDF/backup/restore | Lulus lokal; History/Timeline/SLA/PDF sampel baru Ubuntu dan restore35tabel ditambah pada Fase10 |
| 8/G8 | Security scanning/WebShield/registry/rules/protocol | Lulus dalam scope detection/triage; quarantine fisik dan ML tidak diklaim tersedia |
| 9/G9 | Agent Linux, watcher/YARA/PHP AST, spool/ack/recovery, paket systemd | Lulus lokal;50proses AMD64 native/500hash lulus pada Fase10. Bukan50mesin fisik |
| 10/G10 | Rehearsal data/parity, normal/mixed, agent, fault dan operasi | DITUTUP/DITERIMA pengguna15Des untuk internal sementara; profil, drill, deploy, scheduler dan mitigasi503 lulus; izin Fase11 belum diberikan |
| 11/G11 | Final freeze/snapshot/import/proxy switch/satu writer-sender/observasi produksi | Belum dimulai; wajib G10 dan konfirmasi pengguna terpisah |

Referensi fase: [indeks migrasi](README.md), [rencana](implementation-plan.md), README masing-masing phase-0 sampai phase-10. Status lokal/historis tidak berarti setiap tes telah diulang pada setiap image kandidat.

## Checklist G10 teknis dan fitur

| ID | Syarat | Status/bukti terbaru |
|---|---|---|
| DATA-01 | Full import salinan backup terpilih; jumlah/ID/FK/sequence/timestamp | Lulus rehearsal570.670histori dan rekonsiliasi; scope backup18Juni2026/WIB dicatat |
| DATA-02 | Latest/incident/SLA/report cocok terhadap data impor | Lulus rehearsal; sampel baru Ubuntu diperiksa9Des |
| DATA-03 | Histori tidak hilang dan hasil committed punya ledger | Lulus pada profil penuh, pemeriksaan orphan/duplicate dan drill restore |
| DATA-04 | Sent outbox tidak dikirim ulang; pending ditahan/direkonsiliasi | Lulus pada fixture native dan pemeriksaan dev; sender nyata sengaja tidak diaktifkan |
| API-01 | Disposisi69operasi serta role/kontrak/error/intentional differences | Bukti lokal baseline lulus; ledger versi dan perbedaan dipertahankan |
| API-02 | Auth expiry/revocation/role/last-admin/bcrypt dan secret write-only | Bukti unit/integrasi per fase tersedia; bcrypt dipertahankan selama rollback window |
| NET-01 | DNS/IP tervalidasi, pinning, redirect, alamat khusus, batas body/deadline | Lulus fixture/regresi. Izin BNPB bukan blanket seluruh jaringan private |
| NET-02 | Target BNPB private nyata dan dua siklus scheduler baru | Lulus app.bnpb.go.id;15slot baru teramati pada bukti Ubuntu |
| NET-03 | Sertifikat target monitoring buruk dilaporkan jujur | Lulus perilaku checker: target tersebut TLS_VERIFICATION_FAILED, HTTP fallback admin terotorisasi. Bukan TLS target sehat |
| UI-01 | Login/role/domain/history/incident/config dan failure states | Lulus scope pilot/browser; bukan sertifikasi semua halaman legacy/lintas browser |
| UI-02 | History/Timeline/SLA raw-hourly/PDF dengan data Ubuntu baru | Lulus alur yang diperiksa9Des; PDF dirender dan ditinjau |
| UI-03 | Help/theme/palette/accessibility dalam scope rilis | Bukti lokal tersedia; audit otomatis bukan sertifikasi aksesibilitas menyeluruh |
| LOAD-01 |50domain/60detik, seed30hari2.160.000row,5reader | Lulus run12Des |
| LOAD-02 | Normal60menit kontinu | Lulus:2.999completed,0failed,9.000APIread,0non200 |
| LOAD-03 | Start lag p95≤5s/max≤15s | Lulus:1,048s/1,740s |
| LOAD-04 | Freshness normal p95≤30s/max≤60s | Lulus:1,148s/2,117s |
| LOAD-05 | API normal p95≤300ms/p99≤1.000ms | Lulus:153,311ms/218,759ms |
| LOAD-06 | Commit normal p95≤250ms, absolute≤5s,0commit failure | Lulus:upper histogram bucket250ms; bukan quantile eksak |
| LOAD-07 | Mixed6jam kontinu, slow/timeout/TLS/body/DNS/security/manual | Lulus21.600detik;17.616completed,0failed,67COALESCED yang diizinkan |
| LOAD-08 | Backend kill, DB45s down, all-slow dan recovery | Lulus;113respons503 seluruhnya pada fault DB,0error tak terklasifikasi |
| LOAD-09 | CPU/memori/pool/queue/socket bounded | Lulus profil resource; CPU normal7,07% dari4core; pemeriksaan limit terpisah tersedia |
| LOAD-10 | Agent50proses,10file/agent,10perubahan/menit selama6jam | Lulus21.614detik,3.602round; simulasi host di satu container |
| LOAD-11 |500hash sesuai, spool drained, health/memory/churn/identity | Lulus500/500, pending final0, semua pemeriksaan agent true |
| LOAD-12 | I/O diukur dan tidak menyembunyikan lonjakan | Mixed mean3,15%, peak34,78%; dilaporkan apa adanya. Tidak ada ambang iowait baru dibuat |
| LOAD-13 | Jendela bebas bentrok backup | Run12Des selesai tanpa deteksi bentrok; NetWatch02:00 dan AppMon14:01 dibedakan. Bukan janji jadwal bebas backup selamanya |
| HOST-01 | NativeUbuntu24.04/x86_64/4CPU/~8GBRAM | Lulus pada target10.224.18.154 |
| HOST-02 | Kapasitas/mount/free-space/IO aktual | Lulus kriteria baru:filesystem105,36GB, minimum free34,83%, mount/fsync terverifikasi |
| HOST-03 | Minimum nominal200GB | Dihapus pengguna15Des; tidak boleh muncul lagi sebagai blocker |
| OPS-01 | Backup checksum dan restore ke database baru | Lulus35tabel/checksum/sequence/audit; tidak menimpa DB aktif |
| OPS-02 | Key pemulihan sesuai backup | Lulus pemulihan lokal dari file terpisah pada server; master key salah ditolak; tidak melindungi kehilangan seluruh server |
| OPS-03 | Sender lease/retry/fencing/ambiguous receipt/shutdown | Dua tes PostgreSQL native lulus; sink fixture, tanpa Telegram nyata |
| OPS-04 | Freeze sumber, satu writer resume, histori/queue/receipt aman | Lulus drill15Des;184→186row target, sumber tetap, sent tidak bertambah |
| OPS-05 | Rollback setelah Rust menerima writes | Lulus cabang Rust restore/fix-forward; recovery fixture5,20s. Tidak ada klaim zero-loss kembali ke Python |
| OPS-06 | Owner dan anggaran operasi | Pengguna pemilik keputusan;18jam percobaan+6jam pemulihan disetujui; bukan janji RTO produksi5,20s |
| OPS-07 | Cleanup dan identitas/hash bukti | Profil penuh34/34hash cocok; cleanup profil/drill lulus, resource existing tidak berubah |
| REL-01 | Tidak ada P0/P1 terbuka dalam scope rilis; selisih dijelaskan | Blocker load/agent/restore yang ditelusuri sudah diselesaikan. Review source dibatasi; tidak mengklaim audit keamanan menyeluruh |
| REL-02 | Keputusan penerimaan G10 formal | DITERIMA pengguna15Des2026 khusus internal sementara. Tidak memberi izin Fase11 |

Bukti utama: [profil penuh12Des](phase-10/domain-monitoring-simplification/evidence/night-20261212/final-review-20261215.md), [operasional15Des](phase-10/domain-monitoring-simplification/evidence/ops-20261215/review.md), [ledger parity](phase-10/parity-release-ledger.md), [regresi](phase-10/final-regression.md).

## Catatan terbuka, pilihan scope dan hal yang bukan syarat baru

| Item | Status/cakupan |
|---|---|
| URL/TLS/proxy eksternal | Dihapus pengguna sebagai prasyarat deployment internal sementara; HTTPS belum diuji, bukan dianggap lulus |
| CI hosted | Belum ada bukti eksekusi hosted. Build/tes lokal dan native tersedia; jangan menulis hostedCI PASS |
| Lint seluruh UI legacy | Snapshot9Des masih15error; lint pilot aktif lulus. Tidak direrun dalam inventaris ini |
| Fmt seluruh kandidat terbaru | Bukti fmt/clippy baseline ada; percobaan toolchain dasar terbaru tidak punya cargo-fmt. Jangan menyamakan diff-check dengan rustfmt |
| Dependency/advisory | Review terfokus29Nov tersedia; bukan audit menyeluruh atau status advisory terkini. Perbarui terhadap artefak rilis sebelum cutover |
| Backup delete metadata | P2 yang dicatat: unlink sebelum commit metadata dapat meninggalkan metadata available yang stale. Bukan P0/P1 yang dibuktikan; jangan memakai artifact tanpa verify/restore |
|50agent fisik/reboot fisik server | Tidak dibuktikan oleh50proses atau kill/start; batas bukti tetap dicatat |
| Quarantine fisik/remote command/ML | Di luar scope rilis detection-only; aksi yang belum didukung ditolak, bukan dilabeli sukses |
| Export delta Rust→Python | Tidak tersedia; cabang maintenance/restore Rust/fix-forward yang diuji dipakai |
| Vault/offsite/rotasi master key otomatis | Bukan syarat tambahan yang diminta. Pemulihan key lokal dipilih pengguna; risiko satu server tetap dijelaskan |
| Mengulang profil penuh yang sudah lulus | Tidak diperlukan tanpa perubahan relevan atau kegagalan baru |

Catatan di atas tidak diam-diam diubah menjadi blocker baru. Bila proses rilis mensyaratkan salah satunya (misalnya CI hosted menurut Definition of Done), disposition-nya harus dinyatakan dalam review rilis; tidak boleh disebut sudah lulus tanpa bukti.

## Checklist pelaksanaan Fase11 — semuanya belum dijalankan

| Langkah | Status |
|---|---|
| Keputusan G10 final dan konfirmasi pengguna untuk Fase11 | Belum ada izin Fase11 |
| Konfigurasi akses frontend IP/domain internal dan cek routing API | Dilakukan saat deployment; domain publik/TLS/proxy eksternal bukan prasyarat deployment internal sementara |
| Pilih tanggal/window, cutoff, backup final dan batas kehilangan data sesudah checkpoint | Belum diputuskan untuk cutover nyata; anggaran18+6sudah ada |
| Freeze mutasi UI/job lama, drain dan simpan ledger in-flight | Belum dilakukan pada produksi; rehearsal lulus |
| Stop scheduler/sender/backup scheduler lama untuk namespace yang dipindah | Belum dilakukan sebagai cutover; penyesuaian jadwal backup untuk benchmark bukan cutover |
| Final snapshot/checksum, import DB Rust dan rekonsiliasi aktual | Belum dilakukan untuk cutover; rehearsal lulus |
| Read smoke, internal synthetic check terotorisasi, History/SLA/PDF | Belum dilakukan pada endpoint produksi final |
| Switch proxy/traffic dan buka tepat satu writer/scheduler/sender | Belum dilakukan |
| Re-enroll/rotasi agent sesuai keputusan rilis | Belum dilakukan pada50host produksi |
| Observasi produksi melintasi digest/backup dan penerimaan G11 | Belum dilakukan; durasi window final belum ditetapkan |
| Pertahankan versi/checkpoint lama selama rollback | Prosedur tersedia; pelaksanaan mengikuti cutover nanti |
| Penghapusan data lama setelah retention | Pekerjaan terpisah; belum diotorisasi |

## Lampiran: seluruh60skenario pada matriks desain

Kolom status pada CSV fase1 masih snapshot planned. Tabel berikut membedakan bukti historis/lokal dari tambahan native; bukan klaim60skenario seluruhnya direrun pada15Des. Nama skenario asli dipertahankan agar dapat dicari. [Matriks asli beserta acceptance/method/limitations](phase-1/test-matrix.csv).

| Test | Area/skenario asli | Gate | Status bukti |
|---|---|---|---|
| TEST-001 | Foundation repeatability | G2 | Build/migrate/start/stop lokal tersedia; CI hosted belum dibuktikan |
| TEST-002 | Legacy bcrypt import/login | G3 | Bukti lokal/fixture tersedia pada fase terkait; lihat cakupan README fase |
| TEST-003 | Authorization role matrix | G3;G8;G10 | Kontrak/role69operasi lulus pada baseline; bukan rerun seluruh image terbaru |
| TEST-004 | Token expiry/revocation | G3 | Bukti lokal/fixture tersedia pada fase terkait; lihat cakupan README fase |
| TEST-005 | Last administrator guard | G3 | Bukti lokal/fixture tersedia pada fase terkait; lihat cakupan README fase |
| TEST-006 | Hash migration rollback | G3;G10 | Bukti kompatibilitas bcrypt/rollback lokal; rehash ditahan selama window |
| TEST-007 | Secret DTO and logs | G3;G6 | Bukti lokal/fixture tersedia pada fase terkait; lihat cakupan README fase |
| TEST-008 | Commit before publish | G3 | Bukti lokal/fixture tersedia pada fase terkait; lihat cakupan README fase |
| TEST-009 | All-operation contract coverage | G10 | Disposisi69operasi dan nested contract lulus lokal |
| TEST-010 | Proxy path and action method | G6;G8 | Proxy/prefix/method fixture lulus; URL produksi final belum diuji |
| TEST-011 | Pagination/null/absent semantics | G3;G4 | Bukti lokal/fixture tersedia pada fase terkait; lihat cakupan README fase |
| TEST-012 | Failure/health status honesty | G2;G10 | Readiness/degraded dan DB fault native lulus |
| TEST-013 | Mixed DNS and forbidden addresses | G4 | Bukti lokal/fixture tersedia pada fase terkait; lihat cakupan README fase |
| TEST-014 | Redirect/fallback policy | G4 | Bukti lokal/fixture tersedia pada fase terkait; lihat cakupan README fase |
| TEST-015 | DNS rebinding connection binding | G4 | Bukti lokal/fixture tersedia pada fase terkait; lihat cakupan README fase |
| TEST-016 | Canonicalization and explicit proxies | G4 | Bukti lokal/fixture tersedia pada fase terkait; lihat cakupan README fase |
| TEST-017 | Deadline/retry budget | G4;G5 | Bukti lokal/fixture tersedia pada fase terkait; lihat cakupan README fase |
| TEST-018 | Body/header/decompression limits | G4;G8 | Bukti lokal/fixture tersedia pada fase terkait; lihat cakupan README fase |
| TEST-019 | TLS trust and diagnostic separation | G4 | TLS valid/invalid fixture lulus; TLS buruk pada target nyata dilaporkan sebagai data |
| TEST-020 | HTTP reachability/health compatibility | G4 | Bukti lokal/fixture tersedia pada fase terkait; lihat cakupan README fase |
| TEST-021 | Durable accepted job | G5 | Bukti lokal/fixture tersedia pada fase terkait; lihat cakupan README fase |
| TEST-022 | Catch-up/queue bound | G5 | Bukti lokal/fixture tersedia pada fase terkait; lihat cakupan README fase |
| TEST-023 | Lease/fencing duplicate workers | G5 | Bukti lokal/fixture tersedia pada fase terkait; lihat cakupan README fase |
| TEST-024 | Crash before result commit | G5 | Bukti lokal/fixture tersedia pada fase terkait; lihat cakupan README fase |
| TEST-025 | Crash after result commit | G5 | Bukti lokal/fixture tersedia pada fase terkait; lihat cakupan README fase |
| TEST-026 | Out-of-order results | G5 | Bukti lokal/fixture tersedia pada fase terkait; lihat cakupan README fase |
| TEST-027 | Graceful shutdown/drain | G2;G5 | Shutdown/fencing lokal dan SIGTERM native pada drill lulus |
| TEST-028 | Pause/inactive/delete concurrency | G3;G5 | Bukti lokal/fixture tersedia pada fase terkait; lihat cakupan README fase |
| TEST-029 | Alert state machine parity | G5 | Bukti lokal/fixture tersedia pada fase terkait; lihat cakupan README fase |
| TEST-030 | Sender independence/retry/dead letter | G5 | Tes sender DB native15Des lulus |
| TEST-031 | Ambiguous external send | G5 | Ambiguous receipt/fencing native15Des lulus; bukan exactly-once provider |
| TEST-032 | No live Telegram during verification | G10 | Pengujian memakai sink/credential fixture; tidak mengirim Telegram nyata |
| TEST-033 | Overlap/clipped downtime | G7 | Bukti lokal/fixture tersedia pada fase terkait; lihat cakupan README fase |
| TEST-034 | No-data and sample semantics | G7 | Bukti lokal/fixture tersedia pada fase terkait; lihat cakupan README fase |
| TEST-035 | Paused/missing intervals | G7 | Bukti lokal/fixture tersedia pada fase terkait; lihat cakupan README fase |
| TEST-036 | Timezone/boundary/percentile | G7 | Bukti lokal/fixture tersedia pada fase terkait; lihat cakupan README fase |
| TEST-037 | Raw/CAGG/retention parity | G7 | Bukti lokal/fixture tersedia pada fase terkait; lihat cakupan README fase |
| TEST-038 | PDF numeric/visual parity | G7;G8 | PDF lokal dan sampel monitoring/SLA Ubuntu diperiksa; bukan semua browser/renderer |
| TEST-039 | Backup restore integrity | G7;G10 | Restore35tabel native lulus; checksum/sequence/audit/queue hold |
| TEST-040 | Registration/key lifecycle | G8;G9 | Bukti lokal/fixture tersedia pada fase terkait; lihat cakupan README fase |
| TEST-041 | Heartbeat/version/config | G8;G9 | Bukti lokal/fixture tersedia pada fase terkait; lihat cakupan README fase |
| TEST-042 | Rules delivery/compile/version | G8;G9 | Bukti lokal/fixture tersedia pada fase terkait; lihat cakupan README fase |
| TEST-043 | Finding payload/evidence semantics | G8;G9 | Bukti lokal/fixture tersedia pada fase terkait; lihat cakupan README fase |
| TEST-044 | L0 limits smoke | G4;G5 | Bukti lokal/fixture tersedia pada fase terkait; lihat cakupan README fase |
| TEST-045 | L1 normal capacity | G10 | Lulus normal1jam native12Des;2.999job/9.000APIread |
| TEST-046 | L2 mixed fairness | G10 | Lulus mixed native12Des; auxiliary fairness/terminal lulus |
| TEST-047 | L3 all-slow overload | G10 | All-slow/deadline/recovery dalam profil mixed lulus |
| TEST-048 | L4 fault capacity | G10 | SIGKILL/DBstop/fencing/pool/commit fault mempunyai bukti; error tak terklasifikasi0 |
| TEST-049 | L5 storage peak | G7;G10 | Dataset/IO/mount/free aktual terukur;34,83% minimum free; batas200GB dibatalkan |
| TEST-050 | L6 agent resource profile | G9 | Bukti resource agent lokal;50proses native lulus, bukan50mesin fisik |
| TEST-051 | Six-hour soak and leak recovery | G10 | Lulus6jam mixed native12Des |
| TEST-052 | Offline spool/ack/dedup | G9 | Spool/ack/dedup/restart proses persisten lulus; reboot fisik belum dibuktikan |
| TEST-053 | Watcher reconciliation/safe roots | G9 | Watcher/symlink/reconciliation bukti lokal;500hash native cocok |
| TEST-054 | Quarantine command safety | G8;G9 | Cabang aman detection-only: quarantine ditolak; aksi filesystem tidak diaktifkan |
| TEST-055 | Full data import reconciliation | G3;G10 | Full import570.670histori dan count/ID/FK/sequence/SLA/report lulus rehearsal |
| TEST-056 | Shadow replay isolation | G10 | Replay/snapshot dengan sender off dan sumber tidak berubah lulus lokal |
| TEST-057 | Rollback before writer open | G10;G11 | Rollback sebelum writer: Python/PG/proxy fixture lulus; bukan switch proxy produksi |
| TEST-058 | Rollback after new writer | G10;G11 | Cabang Rust restore/fix-forward native15Des lulus; exporter delta balikPython tidak tersedia |
| TEST-059 | Maintenance budget/decision gate | G10;G11 | Owner18+6jam disetujui, durasi drill terukur; final freeze/checkpoint/loss scope produksi ditetapkan saat cutover |
| TEST-060 | End-to-end UI phase parity | G6;G7;G8;G10 | Bukti UI pilot aktif dan sampel Ubuntu lulus; lint seluruh legacy belum bersih |
