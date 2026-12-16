# Arsip migrasi NetWatch ke App-Mon-Rust

Status terkini: [App-Mon-Rust mandiri](../PROJECT-STATUS.md). Implementasi migrasi codebase selesai; deployment/cutover produksi belum dijalankan sebagai bagian finalisasi lokal. Dokumen fase di bawah dipertahankan sebagai arsip dan rujukan teknis, bukan persyaratan agar pengembangan berikutnya meniru aplikasi lama.

Bukti penutupan yang dipertahankan:

- [Produksi Rust native, Compose dan seluruh image tanpa Python](production-rust-native-20261215/review.md) (terbaru; menggantikan tooling produksi Python pada snapshot sebelumnya)

- [Restore UI satu file dan kelanjutan histori](production-ui-restore-20261215/review.md)
- [Smoke HTTP internal dengan backend nyata](http-internal-real-backend-20261215/review.md)
- [Finalisasi restore CLI terdahulu](production-final-20261215/review.md)
- [Checklist keputusan G10](g10-checklist-status-20261215.md)
- [Handoff G10 historis](phase-10/domain-monitoring-simplification/session-handoff.md)
- [Rencana implementasi historis](implementation-plan.md)
- [Rencana cutover historis, belum dijalankan](phase-11-plan.md)

Fase 0–10 menyimpan desain, hasil ringkas, fixture dan skrip regresi yang masih berguna. Skrip CI dan tes masih merujuk beberapa path tersebut sehingga tidak dipindahkan atau dihapus secara massal. Output mentah pengujian lama dibersihkan pada 15 Desember 2026; tautan ke log/screenshot/rekaman yang dibuang pada laporan historis tidak lagi menyediakan file tersebut. [Inventaris pembersihan](../maintenance/cleanup-20261215.json) mencatat path dan ukuran yang dihapus; laporan ringkas dan dua kelompok bukti final tetap tersedia. Riwayat Git menyimpan versi terdahulu untuk file yang sebelumnya dilacak.

Panduan operasi yang berlaku: [produksi internal](../../deploy/production/README-ID.md). Dokumentasi Python lama di repository NetWatch tidak menjadi panduan operasi Rust.
