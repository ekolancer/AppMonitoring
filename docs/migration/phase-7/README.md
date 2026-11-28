# Fase 7: SLA, time-series, PDF dan backup

**Status: G7 lulus verifikasi lokal; Fase8 menunggu konfirmasi pengguna.** Tanggal implementasi 2026-11-28. Tidak ada deployment produksi, akses data/target produksi atau Telegram nyata.

## Perilaku yang diimplementasikan

SLA memisahkan uptime sampel, availability waktu dan coverage. No-data bernilai null; known state berlaku maksimal dua effective interval dan terpotong pause/inactive/generation. Periode bulan memakai Asia/Jakarta dan rentang UTC half-open. MTTR hanya resolved repair overlap, MTBF memakai known-up eligible seconds dibagi incident onsets. Persentase API dibulatkan empat desimal; oracle memakai toleransi ±0.00005. [Definisi dan uji analitik](analytics.md) menjelaskan detail, percentile_cont, missing/late samples dan batas request.

Histori impor tidak dianggap otomatis lengkap. Episode legacy unresolved atau campuran yang overlap ditandai perlu rekonsiliasi; metrik incident exact menjadi null sementara record sumber dipertahankan. Timestamp sampel ganda/conflicting diberi diagnostik dan completeness partial, tanpa menghapus baris yang mungkin merupakan observasi sah. Rekonsiliasi episode legacy pada data sebenarnya tetap bagian rehearsal data sebelum cutover; angka tidak ditebak agar tampak cocok.

Migration0008 mengubah check_history menjadi hypertable dan menambahkan hourly/daily continuous aggregates sum/count/min/max, real-time suffix serta refresh policies. Raw merupakan default; sumber hourly memakai CAGG pada bucket penuh dan raw pada boundary parsial. Late historical data memerlukan refresh. Bucket hourly ditandai partial secara konservatif karena kelengkapan refresh tidak dibuktikan; raw yang melewati batas retention juga partial dengan alasan eksplisit di API/UI. Aggregate observation bukan SLA lifecycle. Compression storage disiapkan; job compression dan retention nonaktif default. Operator dapat memakai `storage-policy --compression-days=7` atau retention eksplisit dengan `--raw-days=30 --summary-days=400 --compression-days=7 --confirm-purge` setelah keputusan preservation; `storage-policy --disable` menonaktifkan retention/compression; refresh aggregate tetap aktif. Contoh itu bukan aktivasi produksi pada fase ini.

PDF monitoring menyebut cakupan N observasi terbaru, SSL mencantumkan timestamp pengamatan, dan SLA memakai DTO/snapshot read-only yang sama dengan API. Batas row/page/output menolak overflow secara eksplisit. Renderer PDF1.4 memakai Helvetica/Courier standar, tidak mengeksekusi HTML atau request jaringan. Non-ASCII ditampilkan sebagai `[U+XXXX]`; canonical domain IDNA tetap ASCII. Letterhead APP-MON menggantikan gambar institusi legacy. WebShield PDF mengembalikan501 sampai data Fase8 tersedia. [Spike renderer dan pemeriksaan visual](evidence/pdf-renderer-notes.md) mencatat pagination, angka dan perbedaan presentasi.

Backup memakai ordinary jobs dengan status canonical kind backup, satu slot global, fence/lease, pg_dump custom dan manifest checksum/schema/version. Exported MVCC snapshot menyamakan proof isi tabel dengan dump; sequence diverifikasi sebagai safety bound karena bukan MVCC. [Runbook backup/restore](backup-operations.md) mencakup jadwal WIB, retensi, permission0700/0600, cap2GiB per dump,50MiB upload/20GiB direktori, timeout/cancellation, upload JSON bounded dan key recovery.

Restore HTTP selalu409. CLI maintenance hanya menerima arsip tepercaya yang tervalidasi menuju database baru bernama appmon_restore_*, menolak target existing/aktif, memakai Timescale pre/postrestore, memeriksa tabel/schema/sequence lalu menahan outbox dan membatalkan pending jobs yang perlu rekonsiliasi. CLI tidak mempromosikan database atau mengubah DATABASE_URL deployment. Backup aktual pengguna belum diberikan; offsite, key recovery nyata dan rehearsal kapasitas tetap sebelum cutover.

## UI dan runtime

Halaman SLA/time-series, laporan PDF dan backup memakai adapter same-origin `/api`; role user dapat membaca SLA/laporan tetapi backup hanya admin. UI menampilkan no-data/partial, status job202 sampai terminal, filter bulan WIB, source bucket, PDF download, jadwal dengan If-Match, upload terverifikasi dan konfirmasi penghapusan. Tidak ada tombol menimpa database aktif. [Review UI antislop](ui-review.md) merekam arah NW existing dan bukti pengujian.

Image backend memakai PostgreSQL16-bookworm yang dipin agar tools16 kompatibel; proses runtime tetap Rust UID65532. Compose menyediakan volume backup terpisah, read-only root dan APPMON_BACKUPS_ENABLED=false secara default. Test fixture mengaktifkan flag hanya pada namespace disposable. Frontend memakai Node20.20.2/Nginx UID101 existing; upload tunggal diberi reverse-proxy bodycap70MiB tanpa menaikkan limit umum1MiB. Vite tetap8.0.0-beta.15; tidak ada dependency Rust/JS baru.

## Hasil G7

57 tes Rust dan19 tes PostgreSQL lulus, bersama fmt/clippy/nativebuild. Frontend10tes (9kontrakAPI+1batasbulanWIB) lulus pada dua runtime, lint38file tanpa error/warning,18alur browser dan19audit axe tanpa violation. Incomplete axe11kelompok tetap memerlukan penilaian manual. Native backup/restore9pemeriksaan lulus dengan31tabel terverifikasi; image runtime juga membuktikan backupjob dan cleanrestore dengan audit. PDF100row5halaman dan contoh endpoint diperiksa angka/tampilannya.

[Hasil agregat](evidence/verification-results.json), [manifest](evidence/artifact-manifest.json) dan [validasi artefak](evidence/artifact-validation.json) mencatat source/bukti final. Source hash analitik/PDF cocok; image yang diuji browser cocok dengan tag final. Namespace/container/volume dan credential sementara uji sudah dibersihkan.

Selama implementasi, tes mengungkap claim backup pertama dengan fenceNULL, burst3request analitik terhadap limit2, dan masalah scroll/fileinput UI. Semua diperbaiki dan diuji ulang. Screenshot/hash bertanda pre-fix/pre-final adalah artefak diagnosis, bukan bukti kelulusan final. Rawretentionboundary, provenancelegacy dan preflightrowbudget juga diperiksa sebelum penutupan.

## Bukti dan reproduksi

- [Checklist penutupan](open-items.md), [OpenAPI implemented](openapi.json), [keputusan/perbedaan kontrak](contract-decisions.md).
- [Tes Rust/PostgreSQL](evidence/rust-results.json), [drill backup nyata](evidence/backup-results.json), [PDF](evidence/pdf-results.json), [browser](evidence/browser-results.json).
- Jalankan `verify-rust.py` dengan toolchain dan container appmon-phase7-verification yang dideskripsikan di script untuk regression DB fresh; jangan memakai database aktif.
- `backup-drill.py` membuat dan membersihkan fixture PostgreSQL16/Timescale2.17.2 sendiri. Fixture memakai tool PG16, bukan pg_dump host versi berbeda.
- Build image backend/frontend bertag phase7, jalankan `compose-check.py --keep`, lalu `browser-check.mjs` dengan PLAYWRIGHT_MODULE/CHROMIUM_EXECUTABLE/AXE_SCRIPT lokal bila default path berbeda. Akhiri `compose-check.py --cleanup`.

## Batas hasil

Ini implementasi dan verifikasi lokal ARM64 dengan container Linux. HostedCI/AMD64, browser lintas engine, uji beban50domain/60detik pada server2vCPU/4GB, ukuran backup aktual dan cutover belum dijalankan. Lint scoped hanya graph pilot aktif, bukan seluruh salinan modul legacy. Warning chunk frontend >500kB tetap tercatat; tidak diklaim sebagai benchmark performa. Axe otomatis bukan sertifikasi aksesibilitas; incomplete memerlukan pemeriksaan manual. Font eksternal dinonaktifkan selama browser offline verification. Telegram provider nyata tidak diuji.

Fase8 hanya dimulai setelah G7 selesai dan konfirmasi pengguna.
