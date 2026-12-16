# Repository Compose — 16 Desember 2026

Status: PASS, pengujian lokal saja. Tidak ada koneksi/perubahan server.

## Perubahan

Root `compose.yaml` membangun backend langsung melalui Dockerfile root, frontend melalui Dockerfile React/nginx dan Timescale melalui Dockerfile.db. Tidak bergantung pada image lokal lama `appmon-production:20261215`. Jalankan `docker compose up -d --build`; `--wait` menunggu job config-init/setup selesai serta DB, backend dan frontend sehat. Healthcheck frontend memeriksa jalur proxy `/api/health/ready`, bukan hanya proses nginx.

Default project `appmon-repo` memisahkan volume database/backups/configuration dari instalasi paket offline `appmon-prod`. Ini instalasi kosong baru bila volume belum ada; data instalasi lain tidak otomatis disambungkan. Upgrade pada project yang sama mempertahankan ketiga volume. Key dibuat sekali oleh initializer Rust dan tidak dibundel dalam image. Dockerignore mengecualikan dump, private directories dan file key. Paket offline dan Compose immutable-nya tetap dipertahankan.

## Bukti

- Stack disposable `appmon-compose-check-20261216` pada loopback port39224: source build dan startup pertama lulus.
- `repository-compose-smoke.cjs`: build/up berulang, HTTP sebelum/sesudah build, kemudian force-recreate seluruh container, lulus. History marker persis satu baris, file marker backup tetap sama, fingerprint seluruh file credential tidak berubah, named volume sama. Login admin awal serta API history tetap berhasil.
- Tidak ada executable python/python3 di backend, database maupun frontend.
- `npm test`: 21 lulus, 0 gagal; termasuk kontrak unggah restore NetWatch satu file dan aksi manual pada HTTP internal. Build frontend Vite lulus (masih ada advisory ukuran chunk >500kB).
- `docker compose config --quiet`, `node --check` dan `git diff --check` lulus.
- Container ID ketiga service instalasi aktif appmon-prod dan fingerprint credential sebelum/sesudah tetap sama. Volume instalasi aktif tidak dimodifikasi oleh tes.
- SHA256 paket offline terbaru tetap `9cccb9cf4eebb36425c8855fe1a03fe1a694304b6ee7ad19981cb97d9aa40619`; dump NetWatch tetap `8fc92a15df1491a9ba429a79ab3309ff5e2a776e958a4f07d6565c3107ef42f0`. Nilai key/password tidak dicatat dalam laporan.
- Cleanup hanya namespace disposable; container, tiga named volume dan network fixture telah dihapus. appmon-prod tetap running(3).

Hasil machine-readable: [repository-compose-20261216.json](repository-compose-20261216.json). Ulangi regresi dengan `node deploy/production/tests/repository-compose-smoke.cjs`; fixture tes dibiarkan untuk inspeksi sampai operator menjalankan cleanup khusus project tes yang dicetak helper.

## Batas pengujian

Tidak mengulang full restore dump NetWatch karena importer, API restore dan format paket tidak diubah; hasil restore menyeluruh sebelumnya tetap di dokumen produksi Rust native. Perubahan frontend yang sudah ada di working tree ikut dibangun, tetapi tidak diedit oleh pekerjaan Compose ini. Paket offline yang disimpan tetap versi sebelumnya, tidak diganti dengan image hasil build lokal.
