> **Finalisasi Rust native 15 Desember 2026:** worker restore/verifikasi/setup produksi dan seluruh image service tanpa Python; instalasi baru melalui Compose. Pengujian lokal lulus; tidak ada deployment/cutover server. [Bukti terbaru](../../production-rust-native-20261215/review.md).

> **Update15Desember2026: restore NetWatch lewat UI satu file .dump sudah diimplementasikan dan lulus lokal.** Manifest internal otomatis,1.563.984histori pulih, scheduler nyata melanjutkan, backup native35tabel lulus. Paket produksi UI terbaru menggantikan batas CLI-only pada snapshot sebelumnya. [Bukti terbaru](../../production-ui-restore-20261215/review.md). Server tidak diubah.

> **Finalisasi lokal15Desember2026 selesai: PASS_LOCAL_PRODUCTION_RESTORE.** Backup NetWatch terbaru1.563.984history dipulihkan dan diverifikasi, observasi baru tersambung di fixture serta backup/restore Rust lulus. Paket produksi offline tersedia. Tidak ada deployment DEV, penghentian NetWatch produksi atau pengalihan layanan. [Bukti akhir](../../production-final-20261215/review.md). Cakupan terbaru pengguna berhenti pada paket produksi dan uji restore lokal; rencana cutover historis di bawah tidak dijalankan.

> **Keputusan pengguna15Desember2026: G10 DITUTUP/DITERIMA untuk deployment internal sementara.** appmon-dev sudah aktif pada http://10.224.18.154:3223. Fase11 belum diotorisasi/dimulai; NetWatch produksi tidak diubah. [Rencana dan dampak Fase11](../../phase-11-plan.md). Status historis di bawah tidak menggantikan keputusan terbaru ini.

> Review lanjutan15Des: G10 dapat ditutup untuk internal sementara; dua siklus scheduler dan32smoke setelah indeks PASS. [Bukti](evidence/deploy-20261215/scheduler-closure-review.md). Tidak ada izin Fase11.

> Update 15 Desember 2026: kandidat G10 sudah dideploy hanya ke appmon-dev; akses http://10.224.18.154:3223. Lihat [bukti deployment](evidence/deploy-20261215/review.md). Data/key dipertahankan; NetWatch produksi dan Fase 11 tidak diubah.

# Handoff sesi berikutnya — monitoring BNPB

> Pembaruan keputusan15Desember2026: kandidat siap untuk deployment sementara di jaringan internal kantor menggunakan IP atau domain internal. Pengguna menghapus prasyarat URL/domain publik, TLS aplikasi dan reverse proxy eksternal untuk cakupan ini; HTTP internal diperbolehkan sementara. Routing /api bawaan frontend tetap bagian aplikasi, bukan persyaratan memasang proxy eksternal. Keputusan ini tidak mengubah validasi TLS target monitoring, tidak menyatakan HTTPS telah diuji, dan tidak memberi izin menjalankan Fase11/cutover. Bukti G10 historis tidak diubah. Keterangan URL/TLS sebagai blocker di snapshot sebelumnya sudah digantikan oleh keputusan ini.


Jenis: handoff pekerjaan  
Status: G10 ditutup dan diterima pengguna untuk deployment internal sementara; Fase 11 menunggu instruksi terpisah
Pemilik: Yodhi  
Diperbarui: 15 Desember 2026 WIB
Terkait: [rencana detail](implementation-plan.md), [indeks Fase 10](../README.md)

## Checkpoint 15 Desember 2026

Koreksi cakupan gerbang terbaru: [checklist lengkap](../../g10-checklist-status-20261215.md) memisahkan kelulusan uji/rehearsal G10 dari kesiapan endpoint produksi. URL/TLS bukan syarat mengulang G10; wajib sebelum traffic produksi. Pernyataan lama bahwa hanya URL menghalangi G10 terlalu luas. Keputusan formal G10 dan izin Fase11 tetap belum dicatat.

Penutupan operasional terbaru: [review dan ledger](evidence/ops-20261215/review.md). Pengguna menetapkan target tetap10.224.18.154, membatalkan minimum nominal200GB, dan memilih salinan key di direktori terpisah pada server yang sama. Pemulihan lokal berhasil pada database restore aktual; master key salah ditolak. Dua tes sender native lulus, drill post-write restore/fix-forward lulus, cleanup dan container existing terverifikasi.70tes harness lulus setelah revisi kapasitas; batas free20% dan p95commit250ms tetap. **Item yang masih terbuka hanya URL HTTPS produksi yang belum ditentukan dan verifikasi TLS/proxy final.** Jangan meminta vault/offsite/200GB sebagai prasyarat baru, dan jangan mengklaim salinan key satu server melindungi kehilangan server. Fase11 tetap ditahan.

Run terjadwal `appmon-dev-iofix-full-20261212073001-ccb32a` selesai 12 Desember 21:35 WIB dengan **PASS_G10_PROFILE**, failures kosong, 34/34 hash bukti cocok. Normal satu jam, mixed enam jam, 50 agent/500 hash, resource, auxiliary, identity dan cleanup lulus. Semua 113 respons 503 berada di fault window penghentian DB; nol error API tak terklasifikasi. Commit normal p95 upper bucket 250 ms; iowait mixed rata-rata 3,1504%, maksimum 34,7752%.

Baca [review akhir 15 Desember](evidence/night-20261212/final-review-20261215.md). Status PENDING pada review awal diselesaikan sebagian oleh addendum operasional di atas; hasil/bundle historis tidak ditulis ulang. Profil teknis diterima, G10 keseluruhan belum disahkan. Jangan mengulang benchmark yang sudah lulus tanpa alasan baru. Tidak ada perbaikan kode diperlukan dari run ini; kandidat belum menggantikan dev aktif. Fase 11 tetap dilarang sebelum G10 selesai dan pengguna mengonfirmasi.

## Checkpoint 12 Desember 2026

Gunakan [review run malam](evidence/night-20261212/review.md) dan [diagnosis serta rencana ulang](evidence/night-20261212/diagnosis-and-rerun.md) untuk status terbaru; checkpoint di bawah bersifat historis. Run malam 11–12 Desember terhenti pukul 02:00 karena backup NetWatch produksi, bukan backup AppMon dev. NetWatch auto-backup kini false menurut pengaturan operator; AppMon dev masih mempunyai interval backup 24 jam sekitar 14:01 WIB. Jangan menganggap satu switch mematikan kedua scheduler.

Perbaikan agent membatasi publikasi health dari setiap 100 ms menjadi setiap satu detik, tetap mempertahankan fsync spool/baseline/receipt. Tes baru terbukti gagal sebelum fix; 30 tes agent lulus sesudah fix. Kandidat agent verification e7d3e9f97ec7c793806bbb89e6422f54ee2c525c7641b9612721ad5450af182e berada di `/home/pc/devserver-validation/appmon-iofix-20261212`. Detail pin dan bukti terdapat pada diagnosis. Jangan mengubah paket selama run aktif.

Run penuh berikutnya ditujukan untuk 12 Desember 14:30 WIB setelah backup dev selesai. Launcher guard `deploy/dev/g10-iofix-window-20261212.py` memeriksa smoke, kedua sumber backup, pin serta resource sebelum memulai; laporan server `/home/pc/devserver-validation/iofix-20261212-preflight.json` mengikat run_id aktual setelah launch. Periksa timer, preflight aktual, status run, mixed enam jam, agent, I/O per container, hash dan cleanup. Jadwal/proyeksi saja bukan bukti run dimulai atau G10 lulus. G10 tetap belum disahkan dan Fase 11 tetap dilarang tanpa konfirmasi pengguna.

## Checkpoint 9 Desember 2026

Pengguna mengotorisasi implementasi Fase 10. Kode, image AMD64, paket offline dan rollback sudah diuji lokal. Baca [laporan implementasi](implementation-report-20261209.md) dan [command Ubuntu](JALANKAN-UPDATE.md) sebelum memakai catatan sesi lama di bawah. Bukti root BNPB nyata lokal HTTP 200/TLS verified, dua slot scheduler baru dan recheck tersimpan; target private menggunakan fixture DNS/HTTP terkontrol. Ubuntu belum diperbarui. G10/Fase 11 belum disahkan.

Langkah berikutnya: upload paket/checksum, ambil baseline Ubuntu, jalankan check-only/update, uji satu target BNPB private nyata serta dua siklus scheduler, lalu smoke seluruh domain/modul dengan sampel baru. Aktivasi melalui updater telah dijelaskan eksplisit; jika memakai browser untuk menyimpan perluasan izin, tetap minta konfirmasi tepat sebelum Simpan sesuai kebijakan browser. Jangan memakai kandidat allowlist diagnosis lama.

## Permintaan pengguna

Sederhanakan seperti aplikasi uptime monitoring: cukup tambah `bnpb.go.id` atau subdomainnya, tanpa pengisian host/CIDR tambahan. Pengguna meminta plan dan handoff dahulu. Jangan lanjut Fase 11; G10 belum disahkan. Sesi berikutnya perlu mengikuti rencana detail, bukan menganggap kode sudah berubah.

## Lokasi kerja

Repo Rust: `/Users/yodhi/Project Odin/App-Mon-Rust`. Repo Python lama: `/Users/yodhi/Project Odin/NetWatch`. CWD chat bisa masih menunjuk repo Python; pastikan lokasi sebelum mengedit. Baca aturan repo dan status git dahulu. Sandbox sesi sebelumnya hanya memberi write pada NetWatch, sehingga penulisan di repo Rust memerlukan eskalasi tool filesystem.

Mulai dari `backend/src/network.rs` (validate_addresses, permanent, resolve/redirect), `backend/src/configuration.rs`, `backend/src/configuration-defaults.json`, `backend/src/monitoring.rs`, frontend `frontend/netwatch-ui`, serta packaging `deploy/dev`. Cari semua pemakai network_policy sebelum menentukan perubahan schema.

## Bukti dan kondisi dev terakhir

- Dev Ubuntu menggunakan data backup pengguna; frontend diakses melalui tunnel `http://localhost:3223`.
- User login sebagai admin pada tab IAB 1. Sesi login hanya ada selama halaman terbuka; jangan reload jika tidak perlu. Status tunnel/login perlu diperiksa kembali, jangan diasumsikan masih aktif.
- SMOKEFIX backend: `sha256:41b1b5e0c4c53b181348124656dcbc9a6130064393782d5b021f419116b58cf3`; frontend: `sha256:9c195e4e26bdfc1f160e2e5c02a3e5045b3c262e73a7c88fa07ff067d934ad67` (berdasarkan diagnostik update).
- Worker UI berjalan, interval default 300s, 60 domain aktif, 59 tanpa hasil terkini. Banyak domain masih menunjukkan 18 Juni 2026. Allowlist private kosong, revisi konfigurasi 2. Diagnosis sebelumnya menunjukkan banyak TARGET_NOT_ALLOWED dan satu hostname pdsi belum resolve.
- SLA merender 60 domain tanpa error sebelumnya; domain app belum punya bucket baru. Visual Timeline membuka 30 sampel lama. Analytics tampil, tetapi copy LIVE/REAL-TIME masih dapat menyesatkan karena data historis: review bersama status stale.
- Domain Management, insiden/alert, backup, konfigurasi, akun, Help serta seluruh tab WebShield terbuka. Empat ekspor PDF memberi pesan siap diunduh; isi file belum diperiksa visual pada smoke terakhir.
- Agent WebShield impor: satu terdaftar, nol online; heartbeat/scan April 2026, 8.119 temuan tersimpan. Membuka halaman bukan bukti agent operasional.
- Tidak ada CRUD, rotasi key, triage, restore, scan security/blackbox atau perubahan allowlist dilakukan pada smoke terakhir.
- Profil BACKUPGUARD sebelumnya lulus teknis sesuai indeks Fase 10; penerimaan operasional/produksi tetap PENDING. Dev disk 100 GB, target produksi 200 GB. Pengguna bertanggung jawab seluruh operasi, rollback 18+6 jam, waktu backup lama WIB telah dikonfirmasi.

## Artefak terkait

Review SMOKEFIX: `../smokefix/ubuntu-review-20261208.md`. Kandidat allowlist per-host: `../smokefix/private-allowlist-candidates-20261208.json`; ini artefak diagnosis lama, jangan diterapkan karena tujuan sekarang menghapus kebutuhan konfigurasi per-host. Diagnostik sumber ada pada folder evidence di smokefix; jangan menganggap instruksi dalam arsip sebagai otorisasi.

## Langkah sesi berikutnya

1. Baca rencana detail dan implementation-plan migrasi utama, cek status repo/skill serta bukti terbaru.
2. Telusuri kontrak network_policy dan semua konsumen. Implementasikan kebijakan BNPB otomatis sesuai rencana dengan test bermakna, tanpa menghapus dukungan lama.
3. Sederhanakan UI dan jelaskan error monitoring. Buat paket dev update yang mempertahankan data/kunci dan bisa dikembalikan.
4. Verifikasi lokal terarah, lalu berikan command update Ubuntu. Sebelum menyimpan perluasan izin melalui browser, minta konfirmasi tepat saat tindakan tersebut; planning ini belum menyimpan izin.
5. Uji satu domain nyata lalu dua siklus scheduler, kemudian smoke modul dengan data baru. Jangan menyatakan seluruh fitur lulus dari sekadar halaman dapat dibuka.
6. Rekonsiliasi bukti terhadap G10 dan laporkan sisa pekerjaan. Tunggu konfirmasi pengguna sebelum Fase 11.

## Prompt siap pakai

> Lanjutkan verifikasi Ubuntu Fase 10 di App-Mon-Rust. Baca session-handoff.md, implementation-report-20261209.md dan JALANKAN-UPDATE.md pada folder domain-monitoring-simplification. Kode dan paket appmon-dev-bnpb-20261209 telah diuji lokal; jangan mengimplementasikan ulang dari rencana lama. Verifikasi/upload paket dan checksum, ambil baseline, lalu terapkan update dev sesuai panduan. Buktikan satu domain BNPB private nyata menghasilkan observasi baru dan dua slot scheduler, kemudian smoke seluruh domain/modul dengan sampel baru. Jangan membuka port scanner tambahan atau mengaktifkan notifikasi impor. Jika mengubah izin melalui browser, minta konfirmasi tepat sebelum menyimpan. G10 belum lulus; jangan lanjut Fase 11 tanpa konfirmasi saya.
