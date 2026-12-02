# Rehearsal import dan pemulihan data aktual

Tanggal: 2026-11-29. Sumber yang dipilih pengguna adalah `NetWatch/backups/netwatch-backup-20260618-040849.sql.gz`, bukan database produksi aktif atau backup yang baru diambil. Binary dan database rehearsal berada dalam container milik pengujian; namespace PostgreSQL tidak mempunyai jaringan keluar. Scheduler, sender Telegram, agent worker dan scanner target tidak dijalankan pada data import.

## Bentuk backup dan pemulihan logical

Backup berukuran8.094.321bytes gzip, sekitar50,5MB SQL. Header menyebut PostgreSQL16.6 dan pg_dump16.14. Lima belas tabel public sesuai kelompok baseline, tetapi `monitored_domains` berasal dari schema lebih lama. Backup memuat chunk biasa dan28tabel chunk terkompresi Timescale, tanpa katalog `_timescaledb_catalog` atau deklarasi extension yang diperlukan untuk memasang kembali hubungan hypertable/compression.

Restore SQL mentah ke salinan menghasilkan124.512row yang terlihat melalui `public.check_history`, sementara katalog hypertable kosong. Menganggap hitungan tersebut sebagai history lengkap akan kehilangan446.158row terkompresi dalam backup. Restore ini tidak dinyatakan sebagai restore Timescale lengkap.

Rehearsal membuat **derived staging logical table**, tanpa mengubah file backup. Fungsi dekompresi pengujian resmi Timescale2.17.2 dipasang hanya pada schema rehearsal di container sementara. Setiap kolom batch terkompresi yang tidak NULL harus menghasilkan panjang sesuai `_ts_meta_count`; `ROWS FROM ... WITH ORDINALITY` mempertahankan posisi dan NULL. Row biasa dan hasil dekompresi kemudian digabung, diperiksa jumlah serta unique `(id,checked_at)`, dan diekspor sebagai NDJSON berurutan.

Sumber fungsi: [Timescale2.17.2 compression test utilities](https://github.com/timescale/timescaledb/blob/2.17.2/tsl/test/sql/include/compression_utils.sql). Fungsi tersebut tidak dipasang pada aplikasi atau database produksi; katalog Timescale source tidak direkayasa untuk memberi kesan pulih lengkap.

Total logical yang direkonstruksi adalah570.670row: Mei283.259 dan Juni287.411. Ini membuktikan seluruh logical row yang diwakili backup terpilih berhasil direkonstruksi, bukan membuktikan bahwa backup berisi seluruh data produksi sampai tanggal sekarang.

## Keputusan mapping eksplisit

- Sebelas kolom `monitored_domains` belum ada pada backup. Backfill `is_public/is_active/in_use=TRUE` mengikuti migrasi startup Python pada `backend/models.py:217–219`; delapan kolom nullable lain menjadiNULL. Jumlah59domain dipertahankan. State/lifecycle sebelum waktu capture tidak ditebak dari nilai default ini.
- Satu key lama `telegram_alert_cooldown` tidak mempunyai consumer di source Python baseline/current yang diperiksa maupun kontrak Rust. Key tidak dipetakan ke `flap_cooldown_mins`, karena maknanya berbeda. Row aslinya tetap ada di backup dan diekspor ke file privat sementara yang tidak diimport; config source45row menjadi44row projected sebelum default Rust digabung. Unknown key lain tetap ditolak importer.
- Mapping naive timestamp memakai skenario **Asia/Jakarta per kolom** pada rehearsal ini. Komentar migrasi incident Python menjelaskan wall-clock WIB lama dan waktu backup konsisten dengan skenario itu, tetapi provenance seluruh kolom pada deployment Juni tidak dibuktikan hanya dari filename/source sekarang. Pengguna kemudian mengonfirmasi WIB/Asia-Jakarta pada2026-11-29; keputusan ini mengesahkan mapping yang diuji. Flag belum-terkonfirmasi pada artifact awal dipertahankan sebagai snapshot saat run, bukan status keputusan saat ini.
- `captured_at=2026-06-18T04:08:49Z` adalah checkpoint rehearsal yang diasosiasikan dengan nama backup terpilih. File backup tidak memuat exported snapshot ID atau bukti waktu transaksi capture; ini merupakan asumsi manifest yang harus direview, bukan klaim identitas deployment.
- Secret config dienkripsi oleh service AES-GCM tujuan. Default/cap konfigurasi dinormalisasi dan tercatat pada report importer. Outbox non-sent diberi `import_hold=true`; tidak ada replay pengiriman otomatis.

## Importer streaming

Format1 tetap mendukung snapshot kecil maksimum50MiB dan destination kosong. Backup aktual menghasilkan metadata sekitar6,4MB dan NDJSON history sekitar429,6MB, sehingga menaikkan batas file lalu membaca seluruh JSON ke RAM bukan jalur yang dipakai.

CLI baru:

```text
app-mon-backend import-legacy-stream /private/path/manifest.json --dry-run
APPMON_MAINTENANCE=1 app-mon-backend import-legacy-stream /private/path/manifest.json --apply
```

Manifest format2 menyebut `metadata_file`, `history_file`, `history_rows`, `history_bytes` dan `history_sha256`. Metadata adalah format1 lengkap15tabel dengan `check_history=[]`; history berada pada NDJSON terpisah. Kedua filename harus basename terbatas, file regular dan tidak symlink. Manifest≤64KiB, metadata≤50MiB, history≤2GiB/10juta row, line≤1MiB, insert batch≤128row/sekitar1MiB. File/dir secret harus0600/0700 pada prosedur operator.

Dry-run memeriksa seluruh row dan digest/count. Apply membaca ulang stream, memakai validator tipe/domain/timestamp yang sama, memeriksa digest/count lagi, dan memasukkan seluruh metadata+history dalam **satu transaksi** dengan empty-target guard. CompositePK/FK database memeriksa identitas global; dry-run tidak menggantikan pemeriksaan tersebut. Sequence di-reset transactional setelah seluruh stream berhasil, kemudian hold outbox, lifecycle capture dan audit committed bersama. Error di tengah batch, file berubah setelah validasi, hash/count salah atau commit gagal tidak memberi import parsial sukses. Apply ulang ke target berisi data ditolak.

[Regresi PostgreSQL](evidence/import-stream-tests.json) menguji tampering setelah dry-run, kegagalan pada row200 setelah batch pertama, rollback seluruh row/audit/sequence, sukses300row, next sequence301 dan penolakan apply ulang. Tes sequence restore terpisah membuktikan sequence `RESTART max+1` yang belum pernah dipanggil aman, sedangkan next value yang dapat menduplikasi row ditolak. Bug awal `pg_sequence_last_value=NULL` telah diperbaiki dengan membaca `last_value/is_called` dan menghitung next value, bukan menganggapNULL pasti tertinggal.

## Rekonsiliasi dan API baca

[Rekonsiliasi](evidence/import-reconciliation.json) membandingkan count dan numeric hash seluruh row untuk14tabel baseline non-config, memakai projection schema/timezone yang disebut di atas. Config mempunyai delta yang dijelaskan, bukan dipaksa memiliki hash sama setelah encryption/default normalization. Pemeriksaan tambahan mencakup jumlah history per bulan, composite identity, sequence, empat relasi FK, sembilan incident unresolved dan hold outbox.

[Read-only API check](evidence/import-read-results.json) menjalankan router Rust langsung tanpa startup worker:59latest result cocok dengan timestamp SQL, sample SLA Juni membaca4.872rawcheck, serta PDF valid. SLA tetap `partial` dengan `lifecycle_history_incomplete`; import tidak mengarang history activation/pause sebelum capture. Nama domain, username, credential dan isi PDF aktual tidak dipublikasikan pada evidence.

## Drill rollback yang didukung

Sebelum writer Rust aktif, source backup/legacy copy tetap dapat dipertahankan; target rehearsal dapat dibuang. Setelah write Rust baru, jalur yang diuji adalah **fix-forward**: backup penuh Rust, restore ke database Rust baru, periksa seluruh table proof/schema/sequence dan audit, lalu pertahankan write baru. Source legacy tidak diubah. CAGG hourly/daily juga diperiksa terhadap570.671row setelah satu write fixture.

Tidak ada Rust→Python delta exporter yang menjamin seluruh write baru dapat diputar balik ke schema lama. Mengganti proxy ke Python sesudah Rust menulis tidak disebut zero-loss rollback. Return-to-legacy sesudah write memerlukan ekspor/reconciliation delta tambahan atau keputusan kehilangan delta yang eksplisit; runbook utama menjelaskan batas ini.

## Menjalankan ulang

[Helper](evidence/import-rehearsal.py) dibatasi checksum backup yang sudah direview. Jalankan dari root proyek setelah image backend dan read-check dibangun:

```text
python3 docs/migration/phase-10/evidence/import-rehearsal.py --backup '/absolute/path/netwatch-backup-20260618-040849.sql.gz' --backend-image app-mon-rust-backend:phase10-release-amd64 --read-image app-mon-rust-import-read:phase10-release-amd64
```

Helper membuat namespace network-none baru, memvalidasi logical salvage per kolom, menjalankan full import/reconciliation/read/drill, dan menghapus database container serta file metadata/history/backup/key sementara pada finally. Input backup tetap tidak diubah. Backup lain memerlukan review schema, kompresi, waktu dan mapping baru.

Rehearsal final LinuxAMD64 lulus dengan image`63320f6f85e807c24120a0c82ef16da7caadf407086c45a7a9020705155eca6f`: apply18,278detik dan keseluruhan66,167detik pada fixture lokal; ini bukan angka kapasitas server asli. Backup/restore setelah write baru lulus35tabel public/schema11, CAGG570.671row dan audit. Seluruh namespace import, stream privat, dump dan key sementara sudah dibersihkan.

Status hasil AMD64 final berada di [import-results.json](evidence/import-results.json) dan [drill](evidence/import-rollback-drill.json); local emulation bukan benchmark native server Ubuntu. Mapping timestamp WIB sudah dikonfirmasi pengguna. Checkpoint capture berbasis nama file, backup freshness serta kesiapan operasional produksi tetap perlu diperiksa release owner sebelum Fase11.

## Konfirmasi setelah rehearsal

Pengguna pada2026-11-29 mengonfirmasi bahwa waktu database lama adalah WIB/Asia-Jakarta. [Operator decisions](evidence/operator-decisions.json) mengikat konfirmasi ini pada backup terpilih dan skenario yang telah diuji; field awal `timestamp_mapping_confirmed_for_production=false` dipertahankan dalam arsip [run9a480](evidence/import-9a480-prior/import-results.json). Run release final membaca keputusan operator eksplisit dan mencatat field tersebut `true`. Backup terpilih tetap snapshot Juni2026; tidak ada klaim membawa delta setelah backup atau RPO nol.
