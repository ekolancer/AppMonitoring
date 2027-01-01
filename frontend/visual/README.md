# Regresi visual AppMon

Jalankan dari direktori `frontend` dengan Node.js dan npm. Untuk instalasi baru gunakan langkah berikut.

```sh
npm ci --ignore-scripts
npx playwright install chromium --only-shell
npm run test:visual
```

Playwright membangun frontend dan menjalankan Vite Preview di `127.0.0.1:43227`. Port ini harus kosong. Semua API disimulasikan di browser melalui `fixtures.mjs`. Tes tidak memerlukan akun, Docker, atau database. Permintaan API di luar daftar fixture menggagalkan tes. Jangan masukkan data produksi atau kredensial ke fixture.

## Cakupan

- Desktop 1365 × 768, tablet 820 × 1180 dan ponsel 390 × 844. Tablet dan ponsel memakai emulasi sentuh Chromium.
- Login, dashboard, mode layar penuh, pencarian global, grafik, tiga tata letak daftar domain, detail beserta seluruh tab, analitik, inventaris, tambah dan arsip domain.
- Insiden, status alert, antrean, pengiriman, maintenance, notifikasi, SLA, laporan PDF, backup, Security scan, WebShield, bantuan, pengaturan monitoring, TLS dan alert, pengguna, sesi dan riwayat login.
- Gambar merekam area layar saat itu. Bagian penting di bawah lipatan digulir ke tengah. Tes tidak menjalankan scan, restore, atau ekspor.
- Waktu, bahasa, zona waktu, dan font Outfit ditetapkan. Hanya teks waktu respons API di sidebar disembunyikan karena bergantung pada kecepatan mesin.
- Gambar acuan dibuat dengan Chromium bawaan Playwright di macOS. Rendering teks dan kontrol bawaan dapat berbeda pada sistem operasi lain. Jalankan perbandingan pada lingkungan yang sama.

## Meninjau perubahan

```sh
npm run test:visual -- --project=mobile
npm run test:visual -- --project=desktop --grep Dashboard
```

Gambar acuan ada di `visual/baseline/<project>`. Jika pengujian gagal, periksa berkas `expected`, `actual` dan `diff` di `test-results/`. Perubahan yang melebihi 48 piksel per gambar dengan ambang perbedaan warna 0,20 menggagalkan perbandingan. Gambar acuan yang hilang juga menyebabkan kegagalan.

Setelah perubahan desain ditinjau, perbarui hanya bagian yang disengaja, misalnya dashboard ponsel.

```sh
npm run test:visual:update -- --project=mobile --grep Dashboard
npm run test:visual
```

Tanpa filter, `npm run test:visual:update` memperbarui semua gambar. Tinjau gambar yang berubah sebelum menyertakannya dalam commit bersama kode. Jangan commit direktori `test-results/`.

## GitHub Actions

Job **Playwright visual regression** di [ci.yml](../../.github/workflows/ci.yml) berjalan pada setiap push dan pull request, paralel dengan job Rust dan frontend. Runner macOS ARM64 menggunakan Node.js dan Chromium sesuai konfigurasi workflow dan lockfile. Job gagal jika ada tes eksklusif (`test.only`), gambar acuan hilang, atau perbedaan melampaui toleransi. CI tidak memperbarui gambar acuan.

Jika gagal, buka ringkasan run di GitHub Actions dan unduh artefak `playwright-visual-<nomor percobaan>`. Laporan HTML serta berkas pembanding tersedia selama tujuh hari jika Playwright sempat membuatnya. Setelah mengekstrak artefak, jalankan perintah berikut dari direktori frontend dengan lokasi laporan yang sesuai.

```sh
npx playwright show-report /lokasi/hasil-ekstraksi/playwright-report
```

Untuk mengulang perbandingan lokal dengan opsi CI, jalankan `CI=true npm run test:visual -- --forbid-only --update-snapshots=none`. Jika selisih hanya muncul di runner, periksa versi macOS, Chromium dan font sebelum mengganti gambar acuan.
