# Diagnosis kegagalan dan batas bukti kandidat

Perbaikan diagnostik serta acceptance sudah lolos regresi lokal singkat. Hasil lama tetap `FAIL_LOCAL_PILOT`; 134 error API di luar fault terjadwal belum dapat dikecualikan. Run panjang baru tidak dijalankan di laptop.

## API503 dan CHECK_CANCELLED

Beberapa respons503 lama membutuhkan sekitar2,02detik. Pool memakai acquire timeout2detik, sehingga backpressure merupakan penjelasan yang masuk akal, tetapi bukan akar masalah yang terbukti: reader lama tidak menyimpan kode error atau requestID. Jeda host juga tidak membuktikan penyebab seluruh error.

Dua job CHECK_CANCELLED selesai di dalam interval clockgap. Watchdog sebelumnya menggabungkan kegagalan renewal, lease hilang, perubahan konfigurasi/lifecycle, kesalahan query validitas dan pembatalan parent. Perilaku tetap fail-closed. Kandidat menambahkan tracing jobUUID serta lima cause statis; tidak mencatat SQLerror, credential atau token lease. Satu regresi terarah membedakan storage/lifecycle tanpa mengubah semantik cancellation. Bukti: `watchdog-diagnostics-test.log`.

## Acceptance dan pengumpulan bukti

- COALESCED hanya menjadi terminal yang diizinkan ketika claim_count0 dan belum started; cancellation lain gagal.
- Hostgap tidak mengecualikan error API/task. Timeline berasal dari event/sampel aktual, bukan durasi yang diminta.
- Parser mendukung pecahan ISO1–6digit pada Python3.9.
- Collector selalu mengambil expected/actual500hash, minimum eventcount dan finalhealth secara independen sebelum cleanup, termasuk ketika health gagal.
- Bukti500file harus mencakup50node unik, masing-masing10file. Boolean klaim kecocokan tidak dipercaya tanpa data mentah.
- CPU/RSS/DB memerlukan sedikitnya95% observasi; data hilang tidak dianggap nol yang sehat.
- Smoke selalu berlabel SMOKE_NOT_G10. Kekurangan durasi/count panjang menjadi pending; kegagalan aktual tetap tercatat.

Sepuluh regresi audit/collector lulus (`audit-unit-tests.log`). Integrasi smoke kandidat diperiksa terpisah dan tidak menggantikan acceptance panjang.

## Yang masih menunggu DEVSERVER

Profil native Ubuntu24.04 AMD64: normal60menit, mixed enam jam kontinu,50domain/50agent serta500hash final, health pulih, semua error terklasifikasi dan cleanup teruji. Paket membedakan kegagalan software dari bukti yang belum tersedia. G10 belum dapat disetujui hanya berdasarkan smoke atau hasil lama. Fase11 dan produksi tidak dijalankan.
