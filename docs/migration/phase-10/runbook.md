# Runbook operasi, rehearsal dan rollback

Tanggal awal: 2026-11-29; revisi kapasitas oleh pengguna: 2026-12-15. Perintah di bawah merupakan prosedur operator, bukan laporan bahwa produksi sudah diubah. Parameter host, project, environment, proxy, backup dan titik pemulihan dipilih dalam change record. Bukti pelaksanaan rehearsal berada pada laporan Fase10; hasil lokal tidak menggantikan persetujuan cutover Fase11.

Target operasi terbaru pengguna: Ubuntu24.04LTS AMD64/x86_64,4vCPU,8GB RAM,storage sesuai pengukuran aktual (syarat nominal200GB dibatalkan pengguna), minimum50domain dan minimum50agenthost. Agent baseline minimal10file/host dan10perubahan/menit/host. Ini menggantikan envelope awal2vCPU/4GB/100GB pada snapshot Fase1. Root aktual tiap agent, ukuran file, CIDR internal dan profileIO tetap harus dipilih dari data operator; tidak ada klaim kapasitas50agent penuh dari50registrasi saja. Default allowlist internal kosong/deny; permintaan best practice bukan izin menebak CIDR privat lalu mengizinkannya secara blanket.

## Prasyarat dan satu writer

Catat commit/image digest, arsitektur host, kapasitas disk/RAM, backup SHA256/timestamp, mapping timezone dan selisih data yang sengaja tidak dipindahkan. Verifikasi free disk setelah peak import/restore tetap sekurangnya20%. Simpan signing keys, configuration master key dan credential database terpisah dari artifact publik. Database backup saja tidak memulihkan encrypted config tanpa master key yang sesuai.

Pastikan hanya satu scheduler dan satu sender berwenang untuk namespace produksi. Rehearsal memakai salinan DB dan egress deny; Telegram dan target nyata tidak digunakan. Live shadow baru boleh berjalan untuk daftar host/rate yang disetujui. Tidak ada persetujuan shadow nyata yang diasumsikan dari uji fixture.

## Deploy kandidat dan schema

Gunakan `deploy/compose.yaml` dengan file environment operator yang tidak masuk Git. Required settings: `APPMON_DB_PASSWORD`, `JWT_SIGNING_KEYS_JSON`, `JWT_ACTIVE_KID`, `CONFIG_MASTER_KEY_B64`, `CONFIG_MASTER_KEY_ID`. `PASSWORD_HASH_POLICY=bcrypt` dan `ROLLBACK_WINDOW_CLOSED=false` mempertahankan kompatibilitas password legacy selama rollback window. Jangan memakai credential fixture.

```sh
docker compose --env-file /secure/appmon-candidate.env -p appmon-candidate -f deploy/compose.yaml config --quiet
docker compose --env-file /secure/appmon-candidate.env -p appmon-candidate -f deploy/compose.yaml up -d --wait db
docker compose --env-file /secure/appmon-candidate.env -p appmon-candidate -f deploy/compose.yaml run --rm migrate
```

Startup normal tidak menjalankan migration. Migration CLI harus sukses; readiness membandingkan seluruh versi/checksum SQLx dan inisialisasi config, bukan hanya SELECT1. Backup sebelum upgrade schema dan simpan image sebelumnya. Tidak ada down-migration umum yang diverifikasi; rollback schema memakai restore ke database baru dengan image/schema yang cocok, atau maintenance/fix-forward.

Bila belum ada admin aktif, isi bootstrap credential sekali pada environment operator dan jalankan service `bootstrap`; hapus credential bootstrap setelah sukses. Data aktual570.670history memakai format2stream: `import-legacy-stream <manifest.json> --dry-run`, lalu `APPMON_MAINTENANCE=1 app-mon-backend import-legacy-stream <manifest.json> --apply` pada target baru dan kosong. `import-legacy` format1 tetap untuk snapshot kecil. Mapping WIB/Asia-Jakarta telah dikonfirmasi pengguna; count/hash/ID/FK/latest/SLA harus tetap diperiksa untuk setiap backup baru. Jangan membuka writer Rust ketika import atau reconciliation belum lulus.

```sh
docker compose --env-file /secure/appmon-candidate.env -p appmon-candidate -f deploy/compose.yaml up -d backend frontend
```

**Batas maintenance:** `APPMON_MAINTENANCE=1` hanya untuk command offline. Normal server startup dengan flag ini ditolak, bukan menjadi webserver read-only. Setelah import, validasi snapshot melalui helper read-only yang tidak memulai worker; jangan menjalankan backend normal hanya untuk replay backup. Startup normal akan mengaktifkan scheduler pada domain eligible yang diimport. Hapus flag maintenance dan buka backend/traffic hanya pada langkah cutover yang sudah disetujui. Untuk `docker compose run`, pass flag secara eksplisit dengan `-e APPMON_MAINTENANCE=1` dan mount manifest/NDJSON privat read-only.

Backend host-port8223, DB55432 dan frontend3223 pada Compose terikat loopback. Metrics9000 hanya diekspos dalam jaringan container. Keputusan pengguna15Des2026 membolehkan deployment sementara melalui IP/domain internal kantor tanpa prasyarat URL/domain publik, TLS aplikasi atau proxy eksternal. Routing bawaan frontend harus tetap menghapus prefix `/api` tepat satu kali; akses listener database/metrics tetap dibatasi. Untuk akses langsung internal, listener frontend disesuaikan saat deployment; perubahan tersebut belum dijalankan. `/health/live` memeriksa proses; `/health/ready` memeriksa schema/config/DB. Jangan memasukkan JWT/API key dalam URL atau keluaran command umum.

## Incident

1. Catat waktu UTC, request_id/job_id, image/commit dan jenis dampak. Jangan menyalin config/credential mentah ke tiket.
2. Bandingkan live/ready. Jika DB/schema/config tidak siap, hentikan pembukaan traffic/writer baru; jangan memalsukan status dari cache. Kembalikan dependency atau pertahankan maintenance.
3. Periksa job pending/running/lease, scheduler lag, queue age, commit failures dan outbox status melalui API/metrics serta DB read-only. API `/jobs/{id}` bersumber dari registry durable; job failed bukan job hilang.
4. Setelah restart, worker boleh reclaim lease expired dan retry terbatas. Jangan menghapus jobs/receipt/outbox untuk menurunkan angka backlog. Untuk all-slow, freshness60detik bukan janji; perbaiki target, kurangi beban yang disetujui, dan amati recovery.
5. Untuk Telegram, pending/sent/failed mempunyai arti berbeda. Retry setelah upstream menerima namun ack lokal hilang berpotensi duplikasi; ini at-least-once. Sender bersyarat hanya aktif ketika `telegram_alerts_enabled=true` dan credential tersimpan valid.
6. Untuk agent, periksa `health.json`, `initial_complete`, rule_version, degraded dan spool_pending. File unreadable/timeout tidak berarti clean. Pulihkan koneksi atau credential agar ack mengosongkan spool; accepted spool tidak dipurge otomatis. Karantina dan remote command tidak tersedia pada pilot detection-only.

## Rotasi credential

- JWT: tambahkan kid baru ke key ring, pilih `JWT_ACTIVE_KID` baru dan restart service secara terkendali. Pertahankan kid lama hanya selama grace yang disepakati; menghapus kid lama langsung menolak token terkait. Key ring dibatasi1–4key; issuer/audience tetap sesuai consumer.
- User: admin mengubah password/role/active melalui API. `auth_revision` dibaca ulang pada request, sehingga token lama tidak menjadi otoritas yang terus berlaku setelah perubahan. Last eligible admin tidak boleh dihapus/dinonaktifkan.
- Agent: admin memakai rotate pada registry; key baru hanya sekali tampil, key lama ditolak. Ganti file credential melalui atomic rename dengan mode0600/0640 dan restart agent. Revoke tidak menghapus history. Pertahankan spool ketika401; jangan menjadikan TLS insecure untuk memperbaiki autentikasi.
- Telegram/webhook: ubah write-only secret melalui config admin, verifikasi presence/status tanpa membaca nilai asli, dan perbarui secret webhook serta allowlist chat/role yang sesuai. Uji lokal tidak memanggil api.telegram.org.
- Configuration master key: current implementation memakai satu key/id dan tidak menyediakan CLI re-encryption/dual-key rotation. Mengganti variabel master key begitu saja dapat membuat secret lama tidak terbaca. Jika key terpapar, masuk maintenance dan lakukan prosedur re-encryption teruji pada salinan sebelum mengganti produksi; kapabilitas hot rotation belum diklaim tersedia. Backup dan key lama harus tetap dapat dipakai untuk pemulihan yang diizinkan.

## Backup dan restore

Backup job admin menghasilkan artifact dump+manifest. Manual CLI tersedia sebagai `app-mon-backend backup-create`; verifikasi lokal `app-mon-backend backup-verify <filename>`. Checksum valid berarti file sesuai manifest, bukan bukti restore selesai. Simpan backup offsite/failure-domain terpisah sesuai kebijakan operator; lokasi aktual belum dikonfigurasi dalam rehearsal lokal.

Restore HTTP admin mengembalikan409 `MAINTENANCE_REQUIRED`. Prosedur didukung adalah CLI offline ke database **baru**, nama harus memakai namespace `appmon_restore_`; jangan menunjuk database worker aktif.

```sh
APPMON_MAINTENANCE=1 app-mon-backend backup-restore appmon-<timestamp>-<uuid>.dump appmon_restore_rehearsal --trusted-archive
```

Environment `DATABASE_URL` dan `BACKUP_DIR` berasal dari operator. `--trusted-archive` menyatakan operator sudah meninjau asal archive; tidak mengubah checksum yang gagal menjadi valid. Pastikan manifest/schema cocok dan operator DB dapat membuat database baru. Periksa output count/checksum match serta `restore_audited`. Ulangi login/read/history/SLA/PDF pada database hasil restore sebelum memilihnya sebagai candidate.

## Rollback sebelum writer Rust dibuka

Hentikan kandidat, pertahankan DB legacy/freeze snapshot tanpa perubahan, dan pulihkan proxy/scheduler/sender legacy yang ditahan. Bukti rehearsal harus menunjukkan legacy dataset tidak berubah dan hanya satu writer/sender yang dinyalakan. Dataset kandidat dapat disimpan untuk diagnosis; tidak ada perintah penghapusan volume produksi dalam prosedur ini.

## Setelah Rust menerima writes

Freeze writer/sender Rust lebih dahulu. Simpan backup Rust terbaru dan bukti delta/ID/receipt; verifikasi password tetap dalam policy rollback. Proxy switch saja tidak mengembalikan data. `export-legacy` yang ada membaca schema legacy melalui `LEGACY_DATABASE_URL`; perintah tersebut bukan exporter delta Rust→Python.

Cabang yang didukung tanpa exporter balik adalah maintenance/fix-forward: restore snapshot Rust ke DB baru, cocokkan count/checksum dan writes sesudah cutover, jalankan image Rust kompatibel, lalu buka satu writer setelah validasi. Kembali ke Python membutuhkan pemetaan delta dan rehearsal terpisah atau keputusan eksplisit memakai checkpoint lama dengan kehilangan data yang dinyatakan. Tidak ada klaim zero-loss rollback ke Python tanpa bukti tersebut.

## Batas waktu dan gerbang keputusan

Downtime maksimum pengguna24jam. Pengguna menjadi pengambil keputusan dan menyetujui batas mencoba perpindahan18jam dengan cadangan6jam untuk pemulihan. Ini anggaran operasional, bukan hasil ukur waktu pemulihan server native. Catat durasi stop/drain, snapshot, transfer/import, validasi, smoke dan rollback aktual. Lanjut hanya bila `elapsed + remaining_validation + measured_rollback + contingency <=24h`. Import hampir menghabiskan24jam tanpa ruang rollback tidak lulus. Owner operasi menetapkan cutoff dan menerima timestamp/data-loss scope sebelum cutover; default tetap no-go bila informasi tersebut belum ada.

G10 penuh memerlukan60menit profil50domain/60detik dan soak6jam sesuai capacity profile, bukan dipersingkat menjadi smoke. Arsitektur/workload produksi, CIDR internal, backup freshness dan key recovery serta hasil pilot harus berada dalam ledger sebelum Fase11.
