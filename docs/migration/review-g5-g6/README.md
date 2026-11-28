# Review ulang G5 dan G6

Tanggal: 2026-11-27. **Kesimpulan: kedua gerbang lulus dalam lingkup verifikasi lokal/pilot.** Review tidak menemukan blocker yang membatalkan kelulusan tersebut. Ini belum persetujuan cutover produksi.

## Dasar penilaian

Kriteria di implementation-plan dibandingkan dengan source, assertion harness dan log asli; bukan hanya membaca status PASS pada ringkasan. Source inti scheduler, transaksi hasil, sender, auth/API client dan pelacakan job ditinjau secara terarah. Ini bukan audit menyeluruh seluruh codebase.

| Gerbang | Kriteria dan bukti yang ditinjau | Hasil |
|---|---|---|
| G5: restart sebelum/sesudah commit | process-recovery-results dan log: accepted job bertahan SIGKILL, rollback parsial, lease recovery, hasil committed tetap satu | Lulus lokal |
| G5: DB down, duplicate trigger, dua worker, expired lease | Tes API/DB: fail closed, idempotency/admission, claim concurrency, fencing/generation/order dan rollback | Lulus lokal |
| G5: retry Telegram dan backlog independen | Sender sink lokal: 429/retry-after, 5xx/backoff, terminal 4xx, exhaustion, lease/stale ack, feature gate dan import hold | Lulus lokal; provider nyata belum diuji |
| G5: shutdown dan keutuhan incident | SIGTERM pada commit serta socket TLS fixture aktif; transaksi history/ledger/incident/outbox, race lifecycle dan dedup | Lulus lokal |
| G6: domain sampai incident/alert | 17 alur Chromium terhadap Rust/Nginx/DB: login, add/edit/delete, check202 sampai commit, history, incident/outbox, konflik config/secret, refresh, RBAC,503/revocation | Lulus pilot otomatis |
| G6: consumer API dan backend lama | API client same-origin, kontrak202/If-Match/write-only; 158 request API terekam pada origin3223; endpoint fase berikutnya tidak aktif | Lulus lokal |

Bukti G5 asli: 41 tes workspace, 15 tes PostgreSQL, 8 pemeriksaan crash/restart dan 6 pemeriksaan socket, fmt/clippy/build/Compose. Bukti G6 asli: 42 tes workspace, 16 tes PostgreSQL, 8 tes API, lint33file, 17 alur browser dan 12 audit axe. Angka dua fase saling tumpang tindih; jangan dijumlah sebagai tes unik.

## Tes yang diulang dalam review ini

Pada source saat ini: **42 tes Rust, 16 tes PostgreSQL pada DB baru, 8 tes kontrak API dan lint33file semuanya lulus**. Log berada pada folder ini. Tes PostgreSQL mencakup kembali sender/alert jobs, incident, pipeline, auth/config, history, importer dan durable admission.

Percobaan awal tes socket gagal karena sandbox tidak mengizinkan bind lokal; diulang dengan akses lokal yang sesuai dan lulus. Percobaan awal DB gagal pada negosiasi koneksi saat startup fixture; setelah menunggu readiness TCP penuh dan memakai port disposable, seluruh16tes lulus. Kegagalan setup tersebut tidak disembunyikan sebagai kelulusan percobaan pertama. Tidak ada perubahan source aplikasi untuk memperoleh hasil ini. Container/volume uji review telah dibersihkan.

Crash/restart proses, browser E2E, build image dan Compose tidak dijalankan ulang dalam review ini; log dan harness sebelumnya diperiksa. Browser memiliki nol pageerror JavaScript. Dua belas console error HTTP merupakan skenario401/409/503 yang disengaja, sehingga tidak diklaim bebas seluruh console error.

## Integritas bukti

Manifest G6: seluruh191artefak masih cocok dengan SHA-256, termasuk source, deployment dan bukti. Manifest G5 merupakan snapshot historis77file. Enam file saat ini berbeda: lib.rs, app.rs, api_boundary_phase3.rs serta tiga dokumen root/migrasi; file tersebut berkembang pada integrasi G6. Source inti scheduler/sender dan artefak pengujian G5 tetap cocok. Manifest lama tidak ditulis ulang agar seolah-olah merepresentasikan source terbaru.

## Catatan yang tetap terbuka

- Pengiriman ke Telegram nyata, target internal sebenarnya, hostedCI/AMD64, uji beban50domain/60detik dan budget2vCPU/4GB belum terverifikasi. Tetap diperlukan sebelum kesiapan produksi dinyatakan.
- Telegram dapat menerima pesan sebelum ack lokal lalu proses crash; pengiriman ulang bisa menghasilkan duplikasi. EventID membantu penelusuran, bukan jaminan exactly-once.
- Axe:12audit tanpa violation otomatis, tetapi11kelompok incomplete masih membutuhkan penilaian manual, termasuk kontras dan aria-hidden-focus. Bukan sertifikasi WCAG atau UAT manusia.
- Lint lulus hanya graph pilot33file; modul legacy tidak aktif masih memiliki baseline kegagalan. Build memiliki warning chunkJS sekitar820kB. Vite beta dipin; nol advisory adalah snapshot audit sebelumnya, bukan pemeriksaan registry baru hari ini.
- Fitur SLA/time-series/report/backup dan security/agent belum menjadi hasil G6; mengikuti fase berikutnya. Cutover tetap gerbang Fase10–11.
- Dokumen G5 menyebut Fase6 menunggu konfirmasi karena merupakan checkpoint historis. Status terkini ada pada rencana utama dan laporan G6; kalimat historis itu tidak berarti G6 belum dikerjakan.

**Keputusan review:** tidak perlu mengulang implementasi Fase5/6 sebelum Fase7. Verifikasi produksi dan catatan di atas tetap harus ditutup pada gerbang terkait. Review ini tidak memulai Fase7.

Referensi: [rencana](../implementation-plan.md), [G5](../phase-5/README.md), [G6](../phase-6/README.md), [hasil review](results.json).
