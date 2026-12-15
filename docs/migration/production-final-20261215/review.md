> **Update15Desember2026: restore NetWatch lewat UI satu file .dump sudah diimplementasikan dan lulus lokal.** Manifest internal otomatis,1.563.984histori pulih, scheduler nyata melanjutkan, backup native35tabel lulus. Paket produksi UI terbaru menggantikan batas CLI-only pada snapshot sebelumnya. [Bukti terbaru](../production-ui-restore-20261215/review.md). Server tidak diubah.

# Finalisasi produksi lokal dan restore NetWatch — 15 Desember 2026

**PASS_LOCAL_PRODUCTION_RESTORE. Tujuan akhir lokal pengguna selesai.** Paket produksi offline disiapkan dan restore backup NetWatch terbaru yang diberikan pengguna lulus. Tidak ada SSH, deployment server DEV, penghentian NetWatch produksi, atau pengalihan layanan pada pekerjaan ini. G10 tetap ditutup sesuai penerimaan pengguna; hasil lokal ini tidak mengarang bahwa server produksi sudah dialihkan.

## Input dan hasil

Input root proyek: netwatch-backup-20261215-065330.dump, 25.296.904 byte, SHA2568fc92a15df1491a9ba429a79ab3309ff5e2a776e958a4f07d6565c3107ef42f0. Backup asli dipertahankan, tidak dimasukkan ke paket/repo. Timestamp filename06:53:30UTC; kolom naive sumber dipetakan WIB/Asia-Jakarta. Timestamp history yang terlihat dalam backup berkisar15September–15Desember2026. Data yang sudah dibuang retention sumber/tidak ada dalam backup tidak diciptakan kembali.

Restore custom dump penuh ke Timescale2.17.2 fixture network-none lulus tanpa skip-error. Dataset:1.563.984history,66domain,3user,72.387incident,1.318outbox,8.119scan result. Schema ditinjau terhadap kontrak importer; satu key obsolete telegram_alert_cooldown dikecualikan, cap concurrency dinormalisasi dan tercatat. Hash password diimport, tidak dibootstrap/reset. Secret config dienkripsi dengan key target baru untuk fixture; key yang sudah ada tidak ditimpa.

Installer produksi melakukan migrate, dry-run dan atomic streaming apply ke tujuan kosong; kemudian membandingkan setiap field dari seluruh1.563.984history dengan stream sumber, termasuk konversi timezone. Marker installed baru ditulis sesudah pemeriksaan lulus. Pengulangan init ditolak tanpa mengubah key, start sebelum restore ditolak. Pending outbox tetap hold; Telegram/backup-on-startup target dinonaktifkan untuk pembukaan pertama. Tidak ada sender/scheduler sungguhan dimulai.

Pada salinan fixture hasil restore, fungsi history::commit produksi menambahkan satu observasi sintetis ke domain impor:1.563.984→1.563.985. Hash semua histori lama tetap sama. Latest66domain, SLA sampel dan PDF diperiksa melalui router produksi tanpa worker/outbound. Sampel sintetis ini hanya pada DB uji, bukan disisipkan ke backup pengguna atau paket produksi. Backup-create/backup-restore Rust setelah penambahan memulihkan1.563.985history, checksum/count seluruh35tabel, sequence dan audit; restore ke nama DB yang sudah ada ditolak. Data histori/user sumber installer tetap sama, dengan audit backup baru yang memang dibuat oleh CLI.

## Perbaikan yang ditemukan saat pengujian

- Katalog job Timescale memerlukan role netwatch. Fixture membuat NOLOGIN role, tanpa memakai password server; worker background sumber dinonaktifkan.
- Jalur bulk/sorted decompression2.17.2 menghasilkan pfree invalid pointer saat SELECT penuh, baik ARM maupun AMD64. Scalar decompression dapat membaca semua data; adapter dan compose target menonaktifkan dua optimasi tersebut. Tidak mengabaikan baris/error; seluruh history kemudian dibandingkan. Tidak diklaim sebagai perbaikan library upstream atau benchmark kapasitas baru.
- Verifier awal membandingkan nanodetik JSON terhadap timestamp PostgreSQL mikrodetik. Perbandingan latest disesuaikan terhadap pembulatan PostgreSQL maksimal1µs; perbandingan isi histori impor tetap penuh dan tidak diberi toleransi kehilangan data.
- Helper clone awal tertahan koneksi internal Timescale. Uji salinan memakai native backup/restore ke DB baru. Kesalahan URL helper sempat mengganti role bersama path DB; diperbaiki hanya mengganti segmen path terakhir. Percobaan gagal tersebut bukan hasil PASS. Tidak ada perubahan credential atau resource server produksi.

## Paket dan batas bukti

Paket: artifacts/production/appmon-production-20261215.tar.gz, SHA2565cede11a30a33af40d48a803ffa26a8734f31ed96c4be2fb369800755926f713. Berisi image AMD64 backend4a3b8fc45a2d/frontendd5bd26509037/DB8b12100d9633, compose, CLI restore, adapter, pembanding history, indeks baca legacy dan panduan. Manifest mem-pin image serta checksum file. Tidak berisi private/runtime.env, key, dump NetWatch, atau stream NDJSON. Panduan: deploy/production/README-ID.md.

Pengujian dijalankan di Mac dengan LinuxAMD64 emulation; bukan benchmark server. Auth API verifier memakai JWT fixture dari key target; login password/browser produksi dan jaringan monitoring kantor tidak dijalankan pada tahap lokal. SLA impor bisa partial karena lifecycle historis sebelum capture tidak tersedia. G10 sebelumnya sudah mencakup scheduler/target private nyata; tidak diulang sebagai pengujian jaringan produksi di sini.

Installer menolak destination berisi data dan tidak otomatis menyalakan layanan setelah restore. Restore backup NetWatch memakai prepare-netwatch.py→production.py restore; backup-restore Rust hanya untuk format native Rust. Paket dapat dipakai saat operator benar-benar akan deploy, tetapi tindakan server berada di luar tujuan akhir lokal yang diminta.

Cleanup lokal PASS: container dan volume fixture, stream normalisasi serta key uji telah dihapus; backup NetWatch asli tetap tersedia. Tidak ada akses server.
