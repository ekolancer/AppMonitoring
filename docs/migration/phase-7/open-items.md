# Fase 7 — Checklist implementasi dan bukti

Status: G7 lulus lokal pada2026-11-28; Fase8 belum dimulai.

- [x] SLA sampel dan waktu, coverage, unknown/paused, MTTR/MTBF sesuai TDS; pembulatan 4 desimal.
- [x] Oracle sintetis bulan/WIB/leap, incident lintas bulan/open, missing/late observations dan lifecycle.
- [x] Hypertable/CAGG; raw vs aggregate termasuk bucket parsial dan data historis; refresh/compression/retention aman.
- [x] Spike renderer PDF, nilai cocok DTO, font/pagination dan render visual.
- [x] Backup custom pg_dump, manifest checksum/schema/version, bounded resource/timeout, retention/schedule WIB.
- [x] Restore maintenance ke DB baru; checksum/format/path/size rejection; data, sequence dan integritas setelah restore.
- [x] UI SLA/time-series/report/backup terhubung, loading/error/no-data, role dan job202.
- [x] Regression G5/G6, fmt/clippy/build/image/Compose dan uji browser.
- [x] Laporan G7, kontrak API, manifest bukti dan checkpoint; bersihkan namespace uji.

Tidak ada target/data produksi atau pengiriman Telegram nyata selama verifikasi.

## Tetap sebelum produksi/G10

Backup aktual, batas preservation/retention final, kapasitas50domain/60detik pada2vCPU/4GB, offsite/keyrecovery, hostedCI/AMD64 dan rekonsiliasi histori impor sebenarnya belum dibuktikan. Data ambigu ditandai partial/null, bukan dianggap telah direkonsiliasi. Ini batas verifikasi lokal, bukan kriteria G7 yang diam-diam dinyatakan selesai.
