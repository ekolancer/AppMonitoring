# App-Mon-Rust

Migrasi NetWatch ke Rust/Axum/Tokio/SQLx, PostgreSQL/TimescaleDB dan frontend React.

**Status 2026-11-28:** Fase0–7 selesai berdasarkan verifikasi lokal ARM64. Scheduler, incident dan alert termasuk sender bersyarat sudah diimplementasikan. SLA/time-series, PDF dan backup/restore lulus G7 lokal; Fase8 menunggu konfirmasi pengguna; deployment produksi belum dilakukan.

- [Hasil Fase7 dan bukti G7](docs/migration/phase-7/README.md)
- [Hasil Fase6 dan bukti G6](docs/migration/phase-6/README.md)
- [Hasil Fase5 dan bukti G5](docs/migration/phase-5/README.md)
- [Hasil Fase 4 dan bukti G4](docs/migration/phase-4/README.md)
- [Hasil Fase 3, cara menjalankan dan bukti G3](docs/migration/phase-3/README.md)
- [Hasil Fase 2, cara menjalankan dan bukti G2](docs/migration/phase-2/README.md)
- [Rencana implementasi dan checkpoint](docs/migration/implementation-plan.md)
- [TDS dan desain Fase 1](docs/migration/phase-1/README.md)
- [Baseline aplikasi lama Fase 0](docs/migration/phase-0/README.md)
- [Indeks dokumentasi migrasi](docs/migration/README.md)

Workspace memiliki satu crate backend; startup normal tidak mengubah schema. Migration dijalankan eksplisit. Metrics hanya pada listener terpisah. Compose memakai DB/volume/kredensial baru, backend loopback port 8223 dan DB loopback port 55432. Lihat petunjuk setup key, migration dan bootstrap di laporan Fase 3 sebelum menjalankan.

Snapshot frontend 81 file berasal dari NetWatch commit `8d7cb4a`, [manifest](docs/migration/phase-2/frontend-origin.json); alur pilot telah dihubungkan ke API Rust pada Fase6; modul legacy yang belum dimigrasi tetap tidak aktif. Source aplikasi lama tetap berada di folder sejajar `NetWatch/`. Crate agent dibuat pada Fase 9.

Setiap fase berhenti untuk konfirmasi pengguna sebelum fase berikutnya. Tidak ada deployment, restore/reset database produksi, agent atau pengiriman Telegram pada Fase 2–4. Build/runtime lokal ARM64 lulus; workflow GitHub CI disediakan tetapi belum dijalankan hosted/AMD64.
