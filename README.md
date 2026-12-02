# App-Mon-Rust

Migrasi NetWatch ke Rust/Axum/Tokio/SQLx, PostgreSQL/TimescaleDB dan frontend React.

**Status 2026-12-01:** Fase0–9 selesai berdasarkan verifikasi lokal ARM64. Scheduler, incident dan alert termasuk sender bersyarat sudah diimplementasikan. SLA/time-series, PDF dan backup/restore lulus G7 lokal; Fase8 security/WebShield lulus G8 lokal; Fase9 agent Rust Linux lulus G9 lokal; Fase10 telah menyelesaikan run terakhir: normal60menit dan regresi fitur lulus, tetapi soak/agent gagal sehingga G10 belum lulus; Fase11 belum dimulai dan produksi belum diubah. Lihat [review G10](docs/migration/phase-10/g10-review.md).

- [Hasil Fase10 dan status G10](docs/migration/phase-10/README.md)
- [Hasil Fase9 dan bukti G9](docs/migration/phase-9/README.md)
- [Hasil Fase8 dan bukti G8](docs/migration/phase-8/README.md)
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

Workspace memiliki crate backend dan agent; startup normal tidak mengubah schema. Migration dijalankan eksplisit. Metrics hanya pada listener terpisah. Compose memakai DB/volume/kredensial baru, backend loopback port 8223 dan DB loopback port 55432. Lihat petunjuk setup key, migration dan bootstrap di laporan Fase 3 sebelum menjalankan.

Snapshot frontend 81 file berasal dari NetWatch commit `8d7cb4a`, [manifest](docs/migration/phase-2/frontend-origin.json); alur pilot telah dihubungkan ke API Rust pada Fase6; modul legacy yang belum dimigrasi tetap tidak aktif. Source aplikasi lama tetap berada di folder sejajar `NetWatch/`. Crate agent dibuat pada Fase 9.

Setiap fase berhenti untuk konfirmasi pengguna sebelum fase berikutnya. Tidak ada deployment, restore/reset database produksi, agent atau pengiriman Telegram pada Fase 2–4. Bukti Fase0–9 berasal dari verifikasi lokal ARM64. Pada Fase10, image backend/frontend dan agent Linux AMD64 diuji melalui emulasi di host ARM64. Workflow GitHub CI disediakan tetapi belum dijalankan hosted; server Ubuntu target belum diverifikasi.
