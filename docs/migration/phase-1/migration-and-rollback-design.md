# Desain Migrasi, Backup dan Rollback

> **Document Type:** Migration Design / Release Gate
> **Status:** In Review — rencana operasional, belum dieksekusi
> **Owner:** Pengembang dan operator migrasi; decision owner TBD
> **Last Updated:** 2026-11-26
> **Related Documents:** [TDS](technical-design-specification.md), [Database baseline](../phase-0/database-baseline.md), [Data target](scheduler-and-data-design.md), [Kapasitas](capacity-profile.md), [Keputusan](decisions.md)

## 1. Keputusan pengguna dan batas RPO/RTO

Pengguna memiliki backup DB dan menerima reset/kehilangan database karena data dapat dipulihkan. Desain mengizinkan **restore dari backup yang dipilih ke database baru**. Ini tidak memerintahkan penghapusan database lama pada Fase1, dan tidak membuktikan file backup sudah complete/restorable.

Data yang dimaksud: akun/password hash, daftar domain/metadata, konfigurasi, history, incident, alert state/outbox, WebShield agents/rules/findings dan backup log. Data sesudah backup terpilih dapat tidak ada dalam hasil restore; karena usia backup dan delta yang wajib dibawa belum ditetapkan, tidak menjanjikan RPO=0.

RPO (Recovery Point Objective) adalah titik data yang boleh hilang; untuk mode ini titik pemulihan adalah waktu snapshot backup terpilih, dengan acceptance usia/delta dicatat sebelum cutover. RTO (Recovery Time Objective) adalah waktu pemulihan; downtime pengguna maksimal24jam menjadi batas luar **termasuk kemungkinan rollback**, bukan seluruh waktu boleh dihabiskan mencoba import Rust.

## 2. Mode migrasi dan default aman

| Mode | Desain | Kapan dipakai |
|---|---|---|
| Backup restore | Restore backup terverifikasi ke DB baru; import target tambahan; data after-backup hanya dipindah bila dipilih | Didukung sesuai jawaban pengguna; primary path awal |
| Final snapshot | Freeze writer lama, drain, dump final lalu restore/import | Direkomendasikan bila ingin membawa perubahan terbaru tanpa dual-write |
| Fresh DB + selected metadata | Database baru dari migration, impor akun/domain/config terpilih | Hanya bila pengguna memilih reset history; tidak diasumsikan dari izin reset DB saja |

Semua mode memakai volume/name/credential baru. Tidak ada dua aplikasi menulis DB sama, tidak ada mount volume lama ke image baru, dan tidak ada otomatis menjalankan cleanup retention terhadap data import sebelum acceptance.

## 3. Manifest backup dan prerequisites

Sebelum rehearsal, identifikasi format (custom pg_dump/plain SQL/sql.gz), timestamp, source server/schema/extension version, checksum, size, table counts, compression/encryption, key recovery, dan apakah roles/large objects/sequences/views/policies tercakup. File backup tidak diasumsikan memuat secret file, signing key, agent config di server lain atau trained ML model.

Periksa restore ke PostgreSQL/Timescale image yang compatible dengan baseline16/2.17.2; image lama dipakai untuk compatibility test, bukan rekomendasi keamanan jangka panjang tanpa review. Installer/migration SQL hanya memasang extension yang diketahui. Plain SQL diperlakukan sebagai code dari backup tepercaya dan dieksekusi di DB disposable dengan izin minimum dahulu.

Baseline model/startup/SQL memiliki perbedaan PK, timestamp, default, role dan retention. Live catalog/schema-only dump atau schema hasil restore menjadi sumber reconciliation. Stop bila schema tidak cocok; jangan menganggap `create_all` setara dengan seluruh sejarah DB.

## 4. Transformasi dan validasi

1. Capture source identity/hash dan backup manifest; importer menerima schema/version yang diketahui, dry-run dahulu.
2. Restore source snapshot ke DB temporary; introspect all15 baseline tables + views/extension/constraints dan tabel tambahan yang ditemukan. Tabel tak dikenal dilaporkan, tidak dibuang diam-diam.
3. Buat target schema versioned; import parent→child, preserve legacy ID dan rebuild sequences/foreign keys. UUID baru hanya untuk target bookkeeping; legacy history tetap memiliki mapping jika diperlukan.
4. Normalize timestamp berdasarkan provenance perkolom. Timestamp naive tidak otomatis UTC atau WIB; source startup mengasumsikan WIB pada incident sedangkan helper mengasumsikan UTC. Bila provenance ambigu, keluarkan discrepancy report dan minta keputusan sebelum angka SLA dianggap valid.
5. Roles admin/user valid; viewer/operator ditinjau atau disabled, tidak dipromosikan. Bcrypt retained; key signing dan agent credentials diprovision/rotate secara eksplisit. Secret terenkripsi target bukan raw model copy dari AppConfig.
6. Existing open incident/lifecycle/latest direkonstruksi dari timeline yang tersedia. Tidak menciptakan sample history atau jadwal missed run masa lalu. Latest dengan urutan ambigu ditandai untuk review; target schedule satu catch-up, bukan replay semua periode downtime.
7. Outbox sent tetap sent. Pending lama tidak otomatis dikirim ke chat baru: stop sender lama, tentukan apakah pending diimport atau dibatalkan dengan audit. Status ambiguous-send tidak disebut unsent pasti.
8. Agent enrollment/rules compatibility v2 disiapkan bertahap. Old key tidak diaktifkan lagi bila revoked; agent header/body mismatch harus ditangani sebelum rollout.
9. CAGG/policies dibangun setelah raw import dan diuji raw vs aggregate. Unique constraints hypertable mencakup time partition; global logical dedup di tabel PG biasa. Jangan mengaktifkan conflicting app-delete dan Timescale retention bersamaan.
10. Validasi count per table/domain/periode, ID min/max+sequence next, FK/orphan, canonical domains, UTC ranges, hashes sample, latest result, active incident, config fields dan representative SLA/report.

Output rehearsal: manifest input/output, unresolved discrepancy list, measured restore/import/validate duration, disk peak, counts/checksums, credential provisioning checklist dan rollback drill result. Tidak menyebut migrasi selesai hanya karena process exit0.

## 5. Retensi dan storage

Usulan desain setelah verifikasi: raw check30hari, aggregate/lifecycle/incident minimal400hari untuk laporan13bulan; observasi yang lebih tua dan data import tidak dipangkas otomatis sampai retention dipilih dan preservation/export selesai. Retensi final memperhitungkan ukuran measured, storage100GB, legal/business needs yang belum diberikan, dan archive availability. Tidak menambahkan kebijakan legal yang tidak ada requirement-nya.

Target ordinary job/ledger dapat dipangkas setelah terminal+dedup retention window, tetapi key admission/ack retention dan history retention berbeda; jangan menghapus dedup key saat request masih boleh retry lalu mengeksekusi event lama lagi. Batas minimum desain: full manual job receipt7hari dan agent ack receipt30hari. Ini bukan izin menghapus dedup identity: setelah full record dipangkas, compact tombstone (key+payload digest+terminal reference) tetap dipertahankan sepanjang namespace user/agent masih dapat replay. Purge tombstone hanya sesudah namespace ditutup/revoked dan replay cutoff dibuktikan. Tanpa cutoff yang aman, automatic ledger/tombstone retention tetap off; ukur budget storage sebelum rilis. Jangan mengklaim bisa menolak stale UUID setelah seluruh jejak key dihapus.

Backup lokal20GB pada capacity profile adalah budget awal, bukan bukti cukup. Ukuran backup legacy belum diketahui. Backup di failure domain terpisah diperlukan untuk klaim pemulihan disk-loss; akses/destination external belum diminta dan tidak dibuat pada fase ini.

## 6. Rencana jendela downtime maksimal24jam

Tabel berikut alokasi kandidat, wajib diganti hasil rehearsal; bukan jadwal pelaksanaan atau janji durasi.

| Fase operasi | Budget awal | Gerbang lanjut |
|---|---:|---|
| Freeze admission/writer dan drain/backup manifest | 2jam | Sender/scheduler lama berhenti; restore point dipilih |
| Restore/import dan rebuild/index terbatas | 6jam | Schema/counts/key constraints cocok |
| Validasi data/health/auth/report dan internal smoke | 2jam | Semua mandatory tests lulus |
| Switch traffic dan observasi awal | 2jam | Rust stable, satu writer/sender aktif |
| Cadangan rollback/recovery | 12jam | Harus tetap tersedia bila fase sebelumnya gagal |
| Total | 24jam | Tidak memperpanjang maintenance otomatis |

Decision checkpoint awal pada jam8 setelah freeze; abort bila rehearsal menunjukkan12jam reserve tidak cukup. Operator menentukan titik lebih awal berdasar measured restore time; jangan menunggu jam23 baru mencoba rollback. RTO saat kegagalan tunggal di luar cutover tetap TBD sampai drill, tidak disamakan otomatis24jam.

## 7. Urutan cutover

- Pastikan seluruh mandatory feature/parity gates fase terkait lulus, bukan hanya pilot inti. Backup teruji, operator/credentials/networkallowlist dan decision owner siap.
- Aktifkan maintenance/read-only lama, stop job admission. Drain active jobs/outbox atau simpan ledger statusnya; hentikan scheduler, sender, backup scheduler dan purge lama.
- Pilih verified backup atau ambil final snapshot sesuai mode. Catat delta yang sengaja tidak dipindahkan dan acceptance pengguna; database lama dipertahankan read-only selama jendela rollback.
- Restore/import ke DB baru dan jalankan validasi bagian4. Set maintenance target, provision secrets dan TLS trust/allowlist yang sesuai environment.
- Smoke login, read domain/history, synthetic check terisolasi, job commit dan mock sink; tidak mengirim notifikasi uji ke chat produksi tanpa skenario yang disepakati.
- Pindah proxy, buka mutation baru, aktifkan satu scheduler/sender. Rekam cutover_epoch yang membedakan mutasi target untuk delta export.
- Pantau lag, errors, DB commit, incident, outbox, memory/disk dan agent heartbeat pada window yang meliputi digest/backup relevan. Masa rollback setelah initial24h ditentukan release owner.

## 8. Rollback berdasarkan titik kegagalan

| Kondisi | Tindakan | Data dan constraint |
|---|---|---|
| Sebelum Rust menerima write | Stop Rust; arahkan proxy dan aktifkan satu writer/scheduler lama | Kembali ke restore/freeze point; tidak ada target delta |
| Setelah Rust menerima write | Freeze Rust, snapshot DB+ledger target, stop sender/worker, export delta dan reconcile | Proxy reversal saja tidak memindahkan akun/config/history/incident baru |
| Delta tidak kompatibel/terlalu besar | Pertahankan maintenance; pilih fix-forward atau restore point yang disepakati | Catat data range yang tidak dibawa; izin reset DB tidak berarti silent loss boleh disembunyikan |
| Restore/drill gagal | Jangan membuka writer pada DB parsial; gunakan verified earlier restore point atau keputusan operator | Data integrity diprioritaskan; tidak ada auto destructive retry |

Default awal menunda Argon2id rehash sampai rollback window berakhir karena Python lama hanya bcrypt. Bila fitur user/password create/change selama window memakai Argon2id, wajib verifier Python compatible atau aturan pembatasan password mutation yang disepakati. Tidak ada konversi hash balik tanpa plaintext. Session signing keys berbeda berarti pengguna login ulang pada switch; ini perilaku yang didokumentasikan.

Delta exporter dibuat/dibuktikan sebelum cutover bila perubahan setelah backup harus dipertahankan. Pengguna dapat memilih restore checkpoint dan menerima kehilangan delta tertentu, tetapi keputusan mencantumkan backup timestamp dan jenis/rentang data. Agent events memiliki ack/dedup receipt; restore receipt lama dapat membuat resend, sehingga credentialepoch/event retention reconciliation masuk drill.

## 9. Checklist release dan unknown

Gates wajib: verifiedbackup, snapshot schema reconciliation, import/idempotency/sequence check, full feature parity decision, no unsafe pending outbox send, revoke/role/password compatibility, target allowlist, measureddisk/runtime, reverse delta or acceptedcheckpointloss, maintenance automation tested, named operator dan rollback checkpoint.

Masih belum tersedia: file/timestamp/size backup aktual, schema live, pemilik cutover, OS/arsitektur, internal CIDRs/ports, agent count/file workload, acceptedbackupfreshness dan tanggal cutover. Semua dicatat pada ledger, tidak menahan pembuatan fondasi lokal tetapi menahan operasi produksi yang membutuhkannya.
