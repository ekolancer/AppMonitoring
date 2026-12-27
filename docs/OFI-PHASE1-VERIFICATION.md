# Verifikasi akhir Fase 1

**Hasil utama** Pada 1.000 domain normal, cakupan 30 detik naik dari 208 ke 1.000 domain. CPU rata-rata backend naik dari 7,5% ke 43,4% dan database dari 21,3% ke 72,2%. Pada respons lambat, cakupan naik dari 216 ke 273 tetapi P95 tunggu juga naik dari 27,94 ke 28,58 detik. Saat semua target timeout, kapasitas tetap 16 hasil dalam 30 detik. Jangan memakai angka 1.000 domain normal untuk menjanjikan kapasitas ketika mayoritas target lambat.

**Pemulihan antrean** Pada versi akhir, setelah target kembali cepat, sampel detik ke-20 menunjukkan nol job menunggu dan 23 jadwal jatuh tempo. Detik ke-40 menunjukkan nol pada keduanya. Jadwal baru tetap masuk. Detik ke-60 menunjukkan 1.000 domain segar dibandingkan 490 sebelumnya. Versi awal masih memiliki 768 jadwal jatuh tempo walau antrean terlihat kosong.

**Integritas** Semua 12 audit per versi lulus. Sebelum perubahan, 1.914 job selesai dan 117 dibatalkan eksplisit karena slot digabung. Sesudah perubahan, 5.131 job selesai dan tidak ada pembatalan. Setiap job selesai cocok dengan tepat satu hasil dan satu entri ledger. Setelah penerimaan dihentikan, kedua versi tidak menyisakan job aktif atau ID job aktif di state domain. Pemeriksaan ini berlaku untuk job yang sudah diterima, bukan seluruh slot yang belum dijadwalkan.

## Preserve — kondisi uji

Perbandingan memakai acuan roadmap `5b6f76f` dan HEAD saat pengujian `471b5ac` (termasuk Fase 2–6). Selisih mengukur dampak kumulatif kedua versi. Angka lama dari [BE-01](OFI-BE-01-BASELINE.md) tidak dicampur dengan hasil ini.

- Apple M5 ARM64, RAM 16 GiB. Docker menyediakan 10 CPU dan sekitar 7,8 GiB. Kedua versi berjalan bersamaan pada host yang sama, masing-masing di jaringan internal dengan database sendiri. Batas per backend Linux ARM64 2 CPU dan 1 GiB, per database Linux AMD64 2 CPU dan 1,5 GiB. PostgreSQL 16.6, TimescaleDB 2.17.2, Rust 1.100.0 profil test tanpa simbol debug.
- Setiap skenario memakai skema kosong, identitas domain deterministik, pool 10 koneksi, interval 60 detik, timeout job 20 detik, delapan slot total dan dua slot manual. Seluruh domain jatuh tempo serentak. HTTPS loopback menjawab setelah 10 ms (normal), 750 ms (slow) atau menahan header 30 detik (timeout). Jendela 30 detik per skenario. Tidak ada latensi DNS publik, pengguna produksi atau histori pelanggan.
- Jendela mulai dicatat dengan jam PostgreSQL. Kedua versi tidak dikunci pada detik kalender yang sama. Fase slot berulang dapat mengubah jumlah hasil. Satu pengukuran berpasangan per profil cukup untuk melihat perilaku saat lonjakan, belum untuk menjanjikan kapasitas berkelanjutan atau menyimpulkan perbedaan kecil. Antrean disampel tiap detik, tiap 100 ms untuk 12 domain.

## Optimize — interpretasi waktu pemulihan

Untuk 12 domain, waktu kosong dihitung sejak worker mulai hingga sampel pertama tanpa job menunggu, berjalan atau jadwal jatuh tempo. Untuk 100–1.000 domain, setelah jendela ukur, fixture mempercepat respons baru menjadi 10 ms. Khusus 1.000 timeout, pengamatan dilanjutkan 60 detik dengan jadwal asli. Pada akhir pengamatan, fixture menggeser jadwal yang jatuh tempo satu jam ke depan untuk menghentikan kedatangan baru. Waktu kosong pada profil ini mengukur sisa waktu penyelesaian job yang sudah diterima, disampel tiap 250 ms. Pemulihan dengan jadwal tetap aktif dilaporkan terpisah.

## Extend — pemeriksaan gangguan

- **Manual** Dua belas permintaan terpisah untuk 12 domain diputar ulang dengan kunci idempotensi sama sebelum worker mulai. Kedua versi menghasilkan 12 job manual dan 12 terjadwal dalam 15 detik. Maksimum dua slot manual terpakai.
- **Digest SSL** Beban manual sama dengan kegagalan pada langkah pertama digest selama lima detik. Versi awal mencatat lima upaya gagal dan nol hasil selama gangguan. Versi akhir mencatat satu upaya gagal dan 18 hasil selama gangguan. Keduanya selesai 24/24 dalam 15 detik.
- **Restart** Worker berjalan dalam proses anak. Saat sampel pertama menemukan job aktif, proses dihentikan paksa dan worker pengganti mulai sebelum lease 45 detik habis. Kedua versi selesai 12/12 dalam jendela 55 detik. Empat lease dipulihkan pada versi awal dan satu pada versi akhir. Jumlah klaim yang sudah berjalan saat sinyal dikirim berbeda, sehingga P95 restart tidak membuktikan percepatan pemulihan lease.
- **Restart layanan** [Drill BE-21](../deploy/production/tests/worker-restart-fixture.py) pada versi akhir lulus untuk SIGTERM dan SIGKILL. Setiap job memiliki dua klaim, satu pemulihan, satu hasil histori, satu entri ledger serta ID sama saat diputar ulang. Dua hasil bertahan pada restart berikutnya.

### Koreksi selama pengukuran

Simulasi awal yang hanya membatalkan task di dalam proses menyisakan dua job aktif pada versi awal dan 12 pada versi akhir setelah 55 detik. Hasil itu tidak membuktikan pemulihan pada pembatalan task tanpa penghentian proses. Pengukuran akhir benar-benar mematikan proses worker. Percobaan awal juga menghitung 26 pembatalan `COALESCED` sebagai hasil hilang pada profil 100 timeout versi lama. Pemeriksaan akhir membedakan pembatalan tersebut dari job selesai. Setiap job selesai wajib memiliki tepat satu pasangan histori dan ledger dengan ID dan waktu sama. Seluruh skenario diulang pada kedua versi setelah koreksi.

## Pengukuran berpasangan

Setiap sel menunjukkan nilai sebelum → sesudah. Jumlah hasil dapat melebihi jumlah domain karena slot berikutnya jatuh tempo di dalam jendela. P95 tunggu diukur dari awal lonjakan sampai waktu mulai yang tersimpan untuk job yang sudah mulai. Job yang belum mulai tidak masuk P95. P95 probe dihitung dari durasi dalam histori. Keduanya dalam milidetik. Ini berbeda dari P95 lag terhadap jadwal dan P95 API.

| Domain | Profil | Hasil | Domain teramati | P95 tunggu | P95 probe | Puncak menunggu / berjalan |
|---:|---|---:|---:|---:|---:|---:|
| 12 | manual | 24 → 24 | 12 → 12 | 6369.4 → 5670.7 | 760.2 → 765.8 | 12 / 4 → 12 / 4 |
| 12 | digest | 24 → 24 | 12 → 12 | 11616.8 → 5661.0 | 760.6 → 760.6 | 12 / 4 → 12 / 4 |
| 12 | restart | 12 → 12 | 12 → 12 | 45949.5 → 21955.7 | 760.2 → 763.3 | 5 / 8 → 8 / 8 |
| 100 | normal | 147 → 155 | 100 → 100 | 26472.8 → 25628.1 | 19.4 → 19.3 | 8 / 4 → 6 / 3 |
| 100 | slow | 126 → 131 | 100 → 100 | 22858.6 → 26888.5 | 761.1 → 760.8 | 7 / 8 → 56 / 8 |
| 100 | timeout | 16 → 16 | 16 → 16 | 21275.9 → 21189.3 | 10205.3 → 10204.1 | 84 / 8 → 84 / 8 |
| 500 | normal | 208 → 703 | 208 → 500 | 28322.8 → 26968.1 | 18.8 → 18.2 | 4 / 5 → 8 / 5 |
| 500 | slow | 216 → 280 | 216 → 280 | 28688.0 → 28372.9 | 759.2 → 759.1 | 8 / 8 → 90 / 8 |
| 500 | timeout | 16 → 16 | 16 → 16 | 21360.8 → 21383.9 | 10204.6 → 10197.6 | 92 / 8 → 88 / 8 |
| 1000 | normal | 208 → 1253 | 208 → 1000 | 28796.5 → 24906.3 | 20.5 → 19.6 | 7 / 4 → 6 / 3 |
| 1000 | slow | 216 → 273 | 216 → 273 | 27939.2 → 28580.0 | 760.2 → 760.3 | 0 / 8 → 94 / 8 |
| 1000 | timeout | 16 → 16 | 16 → 16 | 21785.6 → 21290.4 | 10200.6 → 10201.4 | 92 / 8 → 88 / 8 |

## Sumber daya dan pemeriksaan akhir

CPU rata-rata sampel (%) / RAM puncak sampel (MiB) dari aliran `docker stats` selama jendela ukur, termasuk fixture TLS pada backend. Satu core penuh setara 100%. Pengambilan sampel dapat melewatkan lonjakan singkat. Angka RAM database mencakup cache yang bertahan antar skenario. Kolom selesai menghitung seluruh job selesai sampai pemeriksaan akhir, termasuk masa pemulihan. Kolom gabungan menghitung pembatalan eksplisit dengan kode `COALESCED`.

| Domain | Profil | Backend CPU / RAM | DB CPU / RAM | Selesai | Gabungan | Waktu kosong (ms) |
|---:|---|---:|---:|---:|---:|---:|
| 12 | manual | 9.9 / 5.9 → 9.4 / 8.5 | 11.0 / 140.2 → 20.0 / 225.8 | 24 → 24 | 0 → 0 | 7346 → 6683 |
| 12 | digest | 9.3 / 6.6 → 10.6 / 9.2 | 11.2 / 158.5 → 17.5 / 231.6 | 24 → 24 | 0 → 0 | 12628 → 6575 |
| 12 | restart | 2.0 / 17.7 → 2.3 / 18.9 | 7.9 / 175.2 → 9.5 / 221.4 | 12 → 12 | 0 → 0 | 46777 → 46967 |
| 100 | normal | 6.1 / 18.4 → 6.7 / 20.9 | 17.5 / 200.1 → 20.0 / 230.9 | 147 → 155 | 0 → 0 | 2 → 2 |
| 100 | slow | 4.9 / 13.5 → 5.5 / 17.3 | 16.0 / 196.9 → 19.4 / 250.8 | 126 → 132 | 0 → 0 | 3 → 775 |
| 100 | timeout | 2.4 / 15.9 → 2.3 / 19.9 | 11.2 / 185.1 → 12.6 / 224.8 | 100 → 104 | 45 → 0 | 2567 → 3054 |
| 500 | normal | 7.2 / 15.3 → 21.6 / 12.2 | 20.6 / 230.1 → 42.0 / 290.1 | 208 → 703 | 0 → 0 | 5 → 2 |
| 500 | slow | 6.8 / 15.1 → 9.5 / 20.4 | 17.4 / 198.5 → 25.0 / 249.5 | 224 → 376 | 0 → 0 | 775 → 1270 |
| 500 | timeout | 2.5 / 16.1 → 2.5 / 20.8 | 12.6 / 179.2 → 14.5 / 241.1 | 111 → 112 | 38 → 0 | 3060 → 2791 |
| 1000 | normal | 7.5 / 8.3 → 43.4 / 12.7 | 21.3 / 200.8 → 72.2 / 267.7 | 208 → 1253 | 0 → 0 | 8 → 4 |
| 1000 | slow | 6.7 / 14.9 → 9.3 / 20.9 | 18.5 / 185.2 → 29.6 / 255.2 | 216 → 369 | 0 → 0 | 11 → 1283 |
| 1000 | timeout | 2.4 / 15.4 → 2.4 / 20.8 | 13.5 / 194.4 → 16.0 / 225.1 | 514 → 1867 | 34 → 0 | 8 → 259 |

## Setelah target kembali merespons dalam 10 ms

Selama 60 detik setelah timeout serentak pada 1.000 domain, scheduler tetap berjalan tanpa mengubah jadwal. Domain segar di tabel ini memiliki minimal satu hasil HTTP online dalam 60 detik terakhir. Domain jatuh tempo dapat mencakup job yang sudah masuk antrean.

| Detik | Jatuh tempo | Menunggu | Berjalan | Domain segar |
|---:|---:|---:|---:|---:|
| 0 | 985 → 986 | 92 → 88 | 8 → 8 | 0 → 0 |
| 10 | 853 → 482 | 0 → 1 | 0 → 2 | 138 → 547 |
| 20 | 818 → 23 | 0 → 0 | 0 → 0 | 210 → 988 |
| 30 | 788 → 14 | 0 → 0 | 0 → 0 | 282 → 994 |
| 40 | 785 → 0 | 0 → 0 | 0 → 0 | 354 → 997 |
| 50 | 771 → 17 | 0 → 0 | 0 → 0 | 426 → 998 |
| 60 | 768 → 1 | 0 → 0 | 0 → 1 | 490 → 1000 |

## Restore sintetis BE-20

[Drill restore](../deploy/production/tests/restore-roundtrip-fixture.py) memakai container dan database baru per percobaan. Dua eksekusi terakhir sesudah benchmark selesai lulus berurutan pada image backend `appmon-f6release:local`. Tidak ada akses ke instalasi aktif atau dump privat.

| Jalur | Hasil enam percobaan | Bukti |
|---|---|---|
| Native | 6/6 melewati tahap native | Interupsi, satu observasi awal, aktivasi salinan, satu observasi baru dan kembali ke sumber sebelum tahap NetWatch |
| NetWatch | 4/6 selesai termasuk 2/2 setelah benchmark | Pada eksekusi sukses, staging terinterupsi dibersihkan, dua observasi termasuk satu dari chunk terkompresi diverifikasi, aktivasi berhasil, observasi baru tersimpan dan rollback lulus |

**Risiko terbuka** Pada empat percobaan awal yang beririsan dengan pekerjaan uji lain di host, percobaan pertama berhenti saat staging dengan `RESTORE_HISTORY_MISMATCH`. Percobaan ketiga melewati batas tunggu staging 50 detik. Keduanya terjadi sebelum aktivasi NetWatch. Percobaan kedua dan keempat lulus. Penyebab belum terisolasi. Jangan menyimpulkan bahwa beban host adalah penyebab atau bahwa restore selalu berhasil. Tindak lanjut BE-20 perlu membandingkan jumlah baris fisik, ekspor, impor dan hasil baca ulang serta durasi tiap tahap pada kegagalan berikutnya. Pemeriksaan audit dan kebijakan jaringan opsional tidak diaktifkan.

## Menjalankan ulang

[Penyiapan fixture](../deploy/production/tests/phase1/prepare.py) mengekspor dua revisi ke direktori baru di luar checkout. [Modul tes](../deploy/production/tests/phase1/comparison.rs) dipasang hanya pada salinan. Versi lama memakai helper TLS dari `a04ddfd` dan tipe principal sebelum penambahan sesi. Perubahan pada helper jaringan hanya aktif saat tes. Kode scheduler asli setiap versi tetap dipakai.

1. Dari root repository jalankan `python3 deploy/production/tests/phase1/prepare.py /tmp/phase1-pair` dengan nama direktori baru. Sediakan satu database TimescaleDB disposable berawalan `phase3_` pada jaringan terisolasi untuk setiap salinan. Jangan gunakan database atau volume instalasi aktif.
2. Gunakan Rust 1.100.0. Ikuti [setup TLS BE-01](OFI-BE-01-BASELINE.md#menjalankan-ulang) dengan satu sertifikat DER wildcard dan kunci PKCS#8 DER sekali pakai untuk kedua versi. Atur `TEST_DATABASE_URL`, `APPMON_BASELINE_CERT` dan `APPMON_BASELINE_KEY` di container masing-masing, tanpa menyimpan nilainya di Git. Biarkan `P1_FILTER` dan `APPMON_BASELINE_SECONDS` kosong dari lingkungan.
3. Dari setiap salinan, kompilasi dengan `CARGO_PROFILE_TEST_DEBUG=0 cargo +1.100.0 test --locked -p app-mon-backend --lib --no-run`. Setelah keduanya siap, jalankan masing-masing biner tes library dengan `--ignored --nocapture phase_one_comparison` dalam batas sumber daya di atas. Gunakan filter nama ini agar tes proses anak hanya dijalankan oleh induknya.
4. Simpan waktu penerimaan setiap baris `BASELINE_START`, `BASELINE_RESULT`, `RECOVERY` dan `AUDIT`. Ambil aliran `docker stats` backend dan DB dengan cap waktu host yang sama. Hitung rerata CPU serta maksimum RAM antar penanda awal dan hasil tiap skenario. Pastikan kedua biner keluar dengan status nol dan masing-masing menghasilkan 12 audit.
5. Jalankan drill BE-20 dan BE-21 sesuai [panduan pengujian](TESTING.md) dengan image dari revisi akhir. Gunakan hanya fixture sintetis dan bersihkan resource khusus pengujian setelah pemeriksaan.
