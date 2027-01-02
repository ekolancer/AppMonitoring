# Regresi visual AppMon

Jalankan dari direktori `frontend` dengan Docker yang mendukung BuildKit dan `linux/amd64`. Di Apple Silicon, aktifkan emulasi AMD64. Docker mengunduh image resmi Playwright dan memasang dependensi dari lockfile saat build pertama. Tidak perlu memasang Chromium di host.

```sh
npm run test:visual
```

Perintah tersebut menjalankan `bash visual/run.sh compare`, sama dengan CI. [Dockerfile](Dockerfile) mengunci versi image Ubuntu Noble beserta digest. Saat memperbarui Playwright, cocokkan tag image dengan versi `@playwright/test` di lockfile, perbarui digest, lalu tinjau ulang baseline.

Playwright membangun frontend dan menjalankan Vite Preview di `127.0.0.1:43227` di dalam container tanpa jaringan eksternal. Port host tidak digunakan. Seluruh respons API dan font disediakan oleh `fixtures.mjs`. Tes tidak membutuhkan akun atau database. Permintaan API di luar daftar fixture menggagalkan tes. Jangan masukkan data produksi atau kredensial ke fixture.

## Cakupan

- Desktop 1365 × 768, tablet 820 × 1180 dan ponsel 390 × 844. Tablet dan ponsel memakai emulasi sentuh Chromium.
- Login, dashboard, mode layar penuh, pencarian global, grafik, tiga tata letak daftar domain, detail beserta seluruh tab, analitik, inventaris, tambah dan arsip domain.
- Insiden, status alert, antrean, pengiriman, maintenance, notifikasi, SLA, laporan PDF, backup, Security scan, WebShield, bantuan, pengaturan monitoring, TLS dan alert, pengguna, sesi dan riwayat login.
- Gambar merekam area layar saat itu. Bagian penting di bawah lipatan digulir ke tengah. Tes tidak menjalankan scan, restore, atau ekspor.
- Waktu, bahasa, zona waktu, dan font Outfit ditetapkan. Hanya teks waktu respons API di sidebar disembunyikan karena bergantung pada kecepatan mesin.
- Baseline dibuat di Chromium Linux AMD64. Gunakan skrip npm agar pembaruan lokal dan perbandingan CI memakai lingkungan yang sama.

## Meninjau perubahan

```sh
npm run test:visual -- --project=mobile
npm run test:visual -- --project=desktop --grep Dashboard
```

Gambar acuan ada di `visual/baseline/<project>`. Jika pengujian gagal, periksa berkas `expected`, `actual` dan `diff` di `test-results/`. Perubahan yang melebihi 20 piksel per gambar dengan ambang perbedaan warna 0,15 menggagalkan perbandingan. Gambar acuan yang hilang juga menyebabkan kegagalan.

Setelah perubahan desain ditinjau, perbarui hanya bagian yang disengaja, misalnya dashboard ponsel.

```sh
npm run test:visual:update -- --project=mobile --grep Dashboard
npm run test:visual
```

Tanpa filter, `npm run test:visual:update` memperbarui semua gambar. Tinjau gambar yang berubah sebelum menyertakannya dalam commit bersama kode. Jangan commit direktori `test-results/`.

## GitHub Actions

Job **Playwright visual regression** di [ci.yml](../../.github/workflows/ci.yml) berjalan pada setiap push dan pull request, paralel dengan job Rust dan frontend. Runner Ubuntu 24.04 membangun image pengujian dan memasang direktori baseline dalam mode baca saja. Job gagal jika ada tes eksklusif (`test.only`), gambar acuan hilang, atau perbedaan melampaui toleransi. CI tidak memperbarui gambar acuan.

Jika gagal, buka ringkasan run di GitHub Actions dan unduh artefak `playwright-visual-<nomor percobaan>`. Laporan HTML serta berkas pembanding tersedia selama tujuh hari jika Playwright sempat membuatnya. Setelah mengekstrak artefak, jalankan perintah berikut dari direktori frontend dengan lokasi laporan yang sesuai.

```sh
npx playwright show-report /lokasi/hasil-ekstraksi/playwright-report
```

Jika tampilan berbeda, periksa digest image dan lockfile sebelum mengganti gambar acuan. Laporan lokal juga tersedia di `playwright-report/index.html`.
