# Backup dan restore Fase 7

## Aktivasi dan kontrak

Worker backup hanya aktif jika deployment menetapkan `APPMON_BACKUPS_ENABLED=true`. `auto_backup_enabled` pada config tetap menentukan jadwal setelah deployment opt-in. Default deployment false menjaga environment/import baru tidak langsung membuat backup. `auto_backup_on_startup` tetap false secara default. Config mendukung interval jam atau jam harian pada timezone tersimpan; batas tepat Asia/Jakarta dan dedup hari sudah diuji.

`POST /backup` admin menerima body kosong atau `{}`, mengembalikan202 setelah ordinary `jobs` committed dan mendukung Idempotency-Key. Status canonical ada pada `GET /jobs/{id}` dengan kind backup. Tidak ada tabel status job kedua. `GET /backup` admin mengambil maksimal100artefak available terbaru; `GET /backup/status` menampilkan deployment flag, config jadwal, last_scheduled_at, budget dan mode restore. `DELETE /backup/{filename}` menghapus artefak terdaftar dan merekam audit. Satu global advisory slot menserialisasi worker/CLI create/delete; koneksi slot dan exported snapshot ditutup saat cancelled agar lock tidak tertinggal pada pool.

Direktori default image `/var/lib/appmon/backups`, melalui `BACKUP_DIR`, harus absolute dan writable oleh UID65532. Direktori mode0700, dump/manifest mode0600, nama hanya `appmon-*.dump` dengan karakter ASCII aman, tanpa path traversal atau symlink. Batas dump server2GiB, upload50MiB dan totaldirektori20GiB bersifat pengaman awal; ukuran backup produksi sebenarnya belum tersedia. Artefak lebih besar memerlukan jalur operator yang diverifikasi, bukan upload tanpa batas. Retensi memakai backup_keep_days; nol berarti tidak menghapus. Pruning hanya artefak terdaftar dan berjalan setelah backup sukses.

## Isi dan integritas

Dump penuh memakai PG16 `pg_dump --format=custom --no-owner --no-privileges`, tanpa filter schema public sehingga chunk Timescale ikut. Tool production berasal dari fixed `/usr/lib/postgresql/16/bin`; `APPMON_PG_BIN_DIR` hanya override deployment tepercaya untuk fixture lokal, bukan input API. Tidak ada shell. Password koneksi hanya melalui environment PGPASSWORD, tidak pada argv/log. Stdout dialirkan ke file dengan cap, stderrcap64KiB dan timeout600detik. Cancellation worker membunuh child pada pemeriksaan berikutnya, bukan menunggu600detik.

Manifest JSON berisi format, filename, size, SHA-256, timestampUTC, schema migration, PostgreSQL/Timescale version, serta proof seluruh tabel public: jumlahrow dan jumlahnumeric hashtextextended(to_jsonb(row),0). Exported REPEATABLE READ snapshot dibagikan ke pg_dump supaya data proof dan dump konsisten di tengah writer aktif. Sequence bukan MVCC: manifest mencatat nilai awal, restore memerlukan nilai minimal itu dan memeriksa setiap serial sequence tidak tertinggal dari maxkolomdatanya. Tidak mengklaim snapshot sequence persis pada satu timestamp.

SHA-256 membuktikan perubahan file terhadap manifest yang disimpan; ini bukan tanda tangan/authenticity jika penyerang dapat mengganti keduanya. File dump mengandung password hash dan secret terenkripsi DB; master key/signing key deployment tidak dicadangkan ke DB. Key recovery, salinan offsite dan pembuktian pemulihan disk hilang tetap pekerjaan operasional sebelum cutover.

## Upload dan verifikasi tanpa restore

`POST /backup/upload` admin menerima JSON `{manifest, content_base64}`. Maksimal body70MiB untuk decoded dump50MiB, hanya satu upload bersamaan dan requestbudget30detik. Server memeriksa nama, size, magicPGDMP, hash, schema/version yang dikenal dan `pg_restore --list`. Upload tidak menjalankan SQL dump dan tidak menyentuh DB aktif. Manifest file pendamping wajib; plain SQL dan sql.gz legacy tidak diterima pada API ini.

Operator dapat menjalankan `app-mon-backend backup-verify <filename>`. Ini hanya verifikasi artefak dan daftararchive, tidak memulihkan data. Backup legacy masih mengikuti jalur restoreisolatedlegacy+export/import Fase3; jangan menganggap SQL/upload arbitrary aman dieksekusi pada DB live.

## Restore maintenance ke database baru

HTTP `POST /backup/restore/{filename}` selalu409 MAINTENANCE_REQUIRED bagi admin. Tidak ada tombol/API yang menimpa database worker aktif.

1. Verifikasi sumber archive tepercaya dan manifest; siapkan key recovery terpisah. Hentikan deployment writer/sender yang akan dipromosikan saat cutover sesuai runbook Fase10–11.
2. Jalankan CLI secara eksplisit dengan `APPMON_MAINTENANCE=1`, `DATABASE_URL` kredensial operator dan `BACKUP_DIR` artefak. Contoh argv: `app-mon-backend backup-restore appmon-<timestamp>-<uuid>.dump appmon_restore_rehearsal --trusted-archive`.
3. CLI mensyaratkan nama destination `appmon_restore_*`, nama baru yang belum ada, dan bukan database aktif pada DATABASE_URL. Nama diquote dan berkarakter terbatas. Dump dianggap code tepercaya; tidak mengeksekusi archive tidak dikenal dengan superuser pada host produksi.
4. Buat database bersih; pasang Timescale dengan version sama; panggil timescaledb_pre_restore, pg_restore --exit-on-error, lalu timescaledb_post_restore.
5. Bandingkan seluruh proof tabel/schema dan keselamatansequence. Setelah cocok, pending outbox diberi import_hold dan job pending/running dicancel RESTORE_RECONCILIATION_REQUIRED. Tidak ada replay otomatis pesan/pekerjaan lama.
6. CLI tidak mengganti DATABASE_URL deployment, tidak mempromosikan database baru dan tidak menghapus database sumber. Destination gagal tetap terpisah untuk investigasi; tidak boleh direuse diam-diam. Promosi tetap keputusan/jendela maintenance pada fase cutover.

## Bukti lokal

[Drill reproducible](evidence/backup-drill.py) menjalankan binary Rust terbaru dengan tool PG16 pada fixture Timescale2.17.2/PG16 disposable; tidak mengakses produksi. [Hasil](evidence/backup-results.json):9pemeriksaan lulus,31tabel public cocok count/checksum, schema9, sequencesaman,100rowhypertable serta total100pada CAGGhourly/daily dipulihkan. Target existing/aktif, maintenanceflag salah dan file ditamper ditolak. Semua namespace/volume/temporaryfile milik drill dibersihkan.

Empat unit test meliputi path/connectionoptions, timezoneWIB, checksum/symlink, serta timeout/cancel child. Uji API/browser terintegrasi dan build image akhir dicatat pada laporan Fase7 utama. Ini belum benchmark backup produksi50domain/60detik atau uji kapasitas100GB.

Uji browser terintegrasi menemukan fence backup pertama bernilaiNULL dari default ordinaryjobs. Perbaikan memakai COALESCE(lease_token,0)+1 pada helper claim produksi dan ack berbatas status/lease/fence. [Regresi PostgreSQL](evidence/backup-claim-regression.log) menggunakan helper worker yang sama untuk NULL→1, penolakan claim sebelumexpiry, expiry/reclaim→2, penolakan ackownerlama, ackvalid dan penolakan ackduplikat. Registrasi artefak berada pada transaksi yang rollback jika ack kehilangan lease.

Restore terverifikasi mencatat audit backup.restore_verified bersama hold outbox dan cancellation job dalam satu transaksi, setelah proof snapshot cocok. Upload tetap50MiB; arsip server hingga2GiB dapat diverifikasi/restore melalui jalur operator. Batas ini bukan hasil uji ukuran backup produksi aktual.
