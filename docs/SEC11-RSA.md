# SEC-11 · CVE-2023-49092 pada Cargo.lock

29 Desember 2026. [RustSec RUSTSEC-2023-0071](https://rustsec.org/advisories/RUSTSEC-2023-0071.html) mencantumkan perbaikan mulai rsa 0.10.0. Pemeriksaan ini mencakup dependensi workspace AppMon dan regresi autentikasi lokal.

## Preserve

Sebelumnya cargo tree untuk backend Linux menunjukkan rsa 0.9.10 melalui fitur rust_crypto dari jsonwebtoken 10.4.0. AppMon memakai HS256 untuk menandatangani dan memverifikasi JWT. Jalur autentikasi tersebut tidak menggunakan dekripsi RSA. Lockfile juga mencatat rsa melalui driver MySQL opsional SQLx yang tidak dipakai oleh PostgreSQL.

Validasi tetap membatasi algoritme ke HS256, memilih kunci melalui kid serta memeriksa penerbit, audiens, masa berlaku dan status sesi. Kegagalan inisialisasi kunci pada jsonwebtoken 12 mengikuti penanganan kegagalan autentikasi yang sudah ada. Tidak ada rotasi kunci atau perubahan format token yang diminta dari operator.

## Optimize

- Perbarui jsonwebtoken ke 12.0.0 dengan penyedia rust_crypto yang sama. Cargo memilih rsa 0.10.0. Tidak ada patch lokal, penghapusan manual entri lockfile atau pengecualian advisory.
- Pertahankan SQLx 0.8.6 dan kueri yang ada. Aktifkan dukungan tipe dan migrasi langsung pada sqlx-postgres. Paket internal appmon-migrations memakai sqlx-core dan sqlx-macros untuk menyematkan berkas SQL asli. Nama dependensi sqlx di paket itu menunjuk ke sqlx-core karena ekspansi makro memakai jalur ::sqlx::migrate.
- Build script untuk perubahan SQL kini berada bersama makro migrasi. Docker memperbarui waktu berkas sumber paket ini untuk menghindari penggunaan ulang migrasi lama dari cache. Helper Trivy menyalin manifest baru.

## Extend

Jalankan dari root repository dengan toolchain proyek. Bandingkan laporan sebelum dan sesudah dengan basis advisory yang sama.

```bash
cargo tree --locked -i rsa
cargo fmt --all -- --check
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
bash deploy/ci/scan-dependencies.sh rust artifacts/tests/sec11-rsa
```

## Hasil

- [x] Trivy 0.77.0 dengan basis advisory 28 Desember 2026 pukul 19.13 UTC untuk kedua lockfile. Sebelum perubahan, 498 paket menghasilkan satu P2 CVE-2023-49092. Sesudah perubahan, 503 paket menghasilkan P0/P1/P2/P3 masing-masing nol. Pemeriksaan inventaris mengonfirmasi rsa 0.10.0 tetap terdeteksi. Pemindaian runtime backend terpisah menghasilkan nol temuan pada 45 paket.
- [x] cargo tree menunjukkan satu rsa 0.10.0 melalui jsonwebtoken 12.0.0. Tidak ada rsa 0.9.10 atau sqlx-mysql di Cargo.lock.
- [x] Format dan Clippy seluruh workspace lulus. Sebanyak 166 tes aktif lulus. Dari 110 tes yang ditandai ignored, tiga tes auth_phase3 dijalankan terpisah dengan PostgreSQL lokal dan lulus. Cakupannya meliputi hak akses, MFA, pemulihan, pencabutan sesi, kedaluwarsa dan verifikasi ulang tindakan sensitif.
- [x] Compose Linux AMD64 lulus instalasi baru, build ulang, pembuatan ulang container, pemeriksaan migrasi dan login. Pemeriksaan runtime backend termasuk validator YARA-X lulus.
- [x] Upgrade dari image dengan jsonwebtoken 10.4.0 menerima token HS256 lama yang masih valid dan menolak token dengan tanda tangan berubah (HTTP 401). Hasil sama setelah restart. Skema tetap pada migrasi 66 dan kunci tidak berubah.
- [x] Rollback ke snapshot sebelum upgrade lulus pada fixture terisolasi.

Bukti lokal berada di `artifacts/tests/sec11-rsa-20261229/`. Verifikasi lokal ini tidak mencakup 107 tes ignored lainnya, workflow hosted atau deployment produksi.
