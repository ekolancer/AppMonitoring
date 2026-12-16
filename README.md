# App-Mon-Rust

Aplikasi monitoring domain mandiri dengan backend Rust/Axum/Tokio/SQLx, PostgreSQL/TimescaleDB, frontend React dan agent Rust Linux.

Status 15 Desember 2026: implementasi migrasi codebase selesai dan paket produksi internal lulus pengujian lokal. App-Mon-Rust menjadi acuan pengembangan selanjutnya; perilaku NetWatch lama bukan lagi baseline yang wajib diikuti. Deployment dan cutover produksi tetap pekerjaan operasional terpisah, belum dilakukan oleh finalisasi lokal ini.

- [Status dan kebijakan pengembangan mandiri](docs/PROJECT-STATUS.md)
- [Instalasi produksi internal dan restore melalui UI](deploy/production/README-ID.md)
- [Pengujian restore dan kontinuitas histori](docs/migration/production-rust-native-20261215/review.md)
- [Smoke test HTTP internal dengan backend nyata](docs/migration/http-internal-real-backend-20261215/review.md)
- [Arsip keputusan migrasi](docs/migration/README.md)
- [Catatan pembersihan repository](docs/maintenance/README.md)

Paket lokal terbaru: `artifacts/production/appmon-production-rust-native-20261215.tar.gz` beserta `.sha256`. Paket dan backup privat tidak masuk Git. Ikuti panduan produksi untuk kebutuhan database/key; jangan memakai konfigurasi fixture pengujian untuk deployment.

## Pengembangan dan pengujian

Workspace Cargo berisi backend dan agent. Jalankan `cargo fmt --all -- --check`, `cargo clippy --locked --workspace --all-targets -- -D warnings` dan `cargo test --locked --workspace`. Tes database memerlukan database disposable tersendiri; lihat workflow `.github/workflows/ci.yml`. Jangan arahkan tes ke database produksi.

Frontend: dari `frontend/netwatch-ui`, jalankan `npm ci --ignore-scripts`, `npm test`, `npm run lint:pilot` dan `npm run build`. Build output, log, dan laporan sementara tidak perlu di-commit. Smoke restore dan HTTP nyata tersedia di `deploy/production/tests/` dengan petunjuk fixture lokal.

Migration schema dijalankan eksplisit, bukan otomatis oleh startup normal. Pertahankan database, volume backup dan key runtime pada upgrade. Restore backup NetWatch melalui UI cukup memilih `.dump`; manifest dibuat otomatis. Dukungan impor lama dipertahankan untuk membawa histori, tanpa membutuhkan repository atau runtime Python NetWatch lama. Worker restore, verifikasi histori dan setup produksi kini Rust native; image membundel PostgreSQL tools/YARA tanpa Python. Instalasi baru memakai job setup Compose sebelum backend sehat.
