# Smoke test Fase 10 — 9 Desember 2026

Kandidat: paket `appmon-dev-bnpb-20261209`, backend `sha256:02c1f72fe2c47c7cbfb44133cb37d8a25936ffec9affe1e25464a4dd89ac2ee1`, frontend `sha256:d5bd26509037d28ce2cacaa859ea0c3248d00f0a96d088cc37c9a65b6d8205fe`.

## Hasil lokal

| Pemeriksaan | Hasil | Bukti/catatan |
|---|---|---|
| Backend unit dan regresi non-database | Lulus, 81 passed; 0 failed | Test runner container kandidat: 64 unit pada library ditambah integration test tanpa database. Mencakup suffix/prefix BNPB, IP private/special, rotasi/pinning DNS, redirect, HTTP fallback, TLS diagnostic, timeout, dan batas scanner. |
| Tes frontend | Lulus, 15/15 | `npm test` pada `frontend/netwatch-ui`. |
| Build frontend | Lulus | Build Vite berhasil; ada peringatan bundle 880.87 kB yang sudah dicatat. |
| Pilot ESLint | Lulus, 45 file, 0 error/warning/import hilang | `npm run lint:pilot`. |
| ESLint seluruh repo | Gagal dengan 15 error pada file yang tidak berubah untuk Fase 10 | Temuan pada `HealthMatrix.jsx`, `TimeseriesPanel.jsx`, `badge.jsx`, `DarkContext.jsx`, `ReportPage.jsx`, `SLAPage.jsx`, tiga tab WebShield, dan `tailwind.config.js`. Jalur pilot aktif tetap bersih. |
| Paket update | Lulus | SHA-256 cocok dengan manifest: `2a167e25c2bcf4c16c0a0b4f44914fa0b694e7da2a91caa353acf96387b4f322`. |
| Sintaks updater/evidence dan diff | Lulus | Kedua skrip Python berhasil dikompilasi di memori; `git diff --check` bersih. |
| API, browser, PDF, migrasi/restore/rollback lokal | Lulus pada rehearsal terdahulu | Rincian tetap di [laporan implementasi](../implementation-report-20261209.md); itu fixture lokal, bukan bukti Ubuntu. |

Tes backend yang diabaikan secara eksplisit membutuhkan PostgreSQL `phase3_`, test import disposable, atau runner pilot terisolasi. Uji database terarah terdahulu mencatat 33 lulus. Smoke ini tidak menjalankan ulang profil beban G10.

## Bukti Ubuntu dari operator

Operator mengirim output terminal dan query read-only di chat pada 9 Desember 2026:

- Paket/checksum diterima, `--check-only` lulus, backup dibuat, update sukses pada revisi 2→3, tanpa reimport database. Backup berukuran 18.870.537 byte; layanan siap setelah image diganti.
- Resolver container backend mengembalikan `10.224.18.145` untuk `app.bnpb.go.id`. Query `check_history` menunjukkan empat observasi baru HTTP 200/online dengan `approved_ip=10.224.18.145`, tanpa `http_error`.
- Baseline 09:31:50 WIB; pembanding menunjukkan 4 sampel baru, 4 slot scheduler selesai yang berbeda, dan 4 sampel online. `two_scheduler_slots_with_online_samples=true`.
- Tiga pemeriksaan terbaru pukul 09:37, 09:42, 09:47 WIB memakai HTTP fallback yang diizinkan, dengan `ssl_verified=false`, `TLS_VERIFICATION_FAILED`, dan catatan bahwa konten TLS yang tidak terverifikasi tidak diambil.

Kesimpulan target: akses domain private, penyimpanan sampel baru, dan dua siklus scheduler terbukti di Ubuntu. Verifikasi HTTPS tidak lulus. Bukti query ini berasal dari teks terminal yang diberikan operator, bukan akses langsung sesi ini ke server.

## Kriteria perubahan yang masih terbuka

| Kriteria | Status saat smoke ini |
|---|---|
| Tambah/recheck domain BNPB melalui UI tanpa host/CIDR manual | Belum ada bukti UI Ubuntu yang dikirim. |
| Domain private dan sekurangnya dua siklus scheduler | Lulus untuk `app.bnpb.go.id` menurut output operator. |
| Recheck/scheduler memakai izin konsisten | Sampel scheduler terbukti; bukti recheck manual pada Ubuntu belum dikirim. |
| Pergantian IP private lewat DNS | Belum dibuktikan pada target Ubuntu. |
| Domain pengecoh/alamat khusus/redirect keluar/port selain 80/443 tetap dibatasi | Tes fixture lokal lulus; pemeriksaan target operasional Ubuntu belum ada. |
| TLS/HTTPS target | Gagal verifikasi sertifikat; catat sebagai masalah target yang belum diselesaikan. |
| Histori, timeline, SLA raw/hourly dan PDF memakai sampel baru Ubuntu | Menunggu bukti UI/ekspor Ubuntu. |
| Histori/kunci/outbox tidak hilang atau terkirim ulang | Update dan backup terverifikasi operator; rekonsiliasi counts/checksum pasca-update dan pemeriksaan outbox belum dikirim. |
| Profil G10 penuh: 50 domain/60 detik, mixed monitor/security, restart/backup/restore, agent nyata dan rollback Ubuntu | Belum lulus. |

G10 tetap terbuka dan Fase 11 tetap ditahan. `g10_approved` tidak berubah menjadi true.

## Pemeriksaan lanjutan

Review gate mengonfirmasi bahwa kelulusan membutuhkan run mixed kontinu dan penerimaan agent/operasi pada kandidat baru. Bukti HTTP fallback tidak membuktikan HTTPS sehat; sertifikat tidak boleh dilewati.

Komponen legacy `TimeseriesPanel.jsx` diperbaiki agar respons request lama diabaikan setelah domain/window berubah, kegagalan tidak menampilkan data sebelumnya, dan latency nol dipertahankan. ESLint komponen, 15 tes kontrak frontend, build, dan diff check lulus. Komponen ini tidak diimpor jalur UI aktif; perbaikannya tidak meluluskan time-series Ubuntu dan tidak mengubah bundle aktif. Belum ada tes interaksi khusus untuk race komponen tersebut. Paket Ubuntu existing belum dibangun ulang atau diganti.

Akses langsung server Ubuntu/UI belum tersedia pada sesi ini. Run mixed, 50 agent/500 hash, drill operasional, serta pemeriksaan UI/ekspor target belum dijalankan ulang. G10 tetap belum lulus; perlu koneksi UI/tunnel dan akses terminal server untuk melaksanakan serta mengumpulkan bukti tersebut.
