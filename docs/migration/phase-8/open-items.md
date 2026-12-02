# Penutupan dan batas Fase 8

- [x] Scanner TLS/header/path/port dan policy/limiter bersama.
- [x] Job/progres/hasil persisten, fencing, restart recovery dan guard auth/domain/config.
- [x] Blackbox evidence, corpus clean/signature dan catatan false positive/negative.
- [x] Rules CRUD, compiler nyata, publikasi atomik dan version/checksum/ETag.
- [x] Registry, heartbeat, ingestion/ack/dedup, rotate/revoke dan payload limit.
- [x] Dashboard, PDF, triage enum/reason/audit; quarantine ditolak409.
- [x] Regresi Rust/PostgreSQL/frontend, image smoke dan browser lokal.

Pekerjaan fase berikutnya tetap terbuka sesuai rencana:

- Fase9: binary agent Rust Linux, watcher/spool/reconciliation, YARA-X compatibility dan command/ack filesystem. Backend Fase8 tidak membuktikan file dipindahkan atau dihapus.
- Fase10: snapshot/backup aktual, rekonsiliasi agent/rule/temuan impor, corpus pilot nyata, allowlist internal aktual, ukuran/retensi, benchmark50domain/menit pada2vCPU/4GB/100GB, observasi resource dan operasi backup offsite.
- Fase10–11: hostedCI/AMD64, target deployment/upgrade/rollback dan cutover. Produksi belum diubah.
- Blackbox membaca identity body≤64KiB; compressed content dan truncation ditandai partial. URL HTTPS443 tanpa query/fragment, tanpa redirect; ini batas yang disengaja, bukan hasil clean pada konten yang tidak diperiksa.
- Keyword, header presence, status200 dan TCP connect bukan bukti malware/kerentanan. Corpus sintetis mengungkap false positive/negative; tidak ada estimasi akurasi produksi.

Fase9 tidak dimulai tanpa konfirmasi pengguna setelah laporan G8.
