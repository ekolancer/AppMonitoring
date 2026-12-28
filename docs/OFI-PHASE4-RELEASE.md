# Rilis umum Fase 4 · Insiden dan notifikasi

Acuan awal `7e0b2c6` memakai skema 40. Fase 4 berakhir pada `52dcd5a` dengan skema 61. Pengujian lokal memakai aplikasi kumulatif skema 66 pada `c8b6856` dengan tambahan tes pengiriman dan histori selama mute. Semua data sintetis. Tidak ada instalasi aktif, penerima Telegram nyata atau dump pelanggan yang digunakan.

## Preserve, Optimize, Extend

Tabel menghubungkan [implementasi per ID](OFI-ROADMAP.md#fase-4) dengan [pengujian ulang](TESTING.md#verifikasi-penutup-fase-4). Skenario lintas fase berada di [alerts_phase5](../backend/tests/alerts_phase5.rs). Tes [pengiriman](../backend/src/alert_delivery.rs) memakai penerima simulasi.

| ID dan commit | Preserve | Optimize atau Extend · kondisi awal dan tujuan | Bukti regresi |
|---|---|---|---|
| APP-24 `ca6265b` | Observasi rutin | Kegagalan sesaat dapat memicu insiden semu. Buka satu insiden setelah konfirmasi | Enam observasi, satu insiden dan dua waktu berbeda |
| APP-25 `85ac04b` | Riwayat insiden | Status alert tertinggal bisa menahan pemulihan. Gunakan hasil sukses yang sudah tersimpan | Pemulihan tanpa pengakuan operator |
| APP-26 `631b476` | Pemulihan otomatis | Dua operator bisa mengakui bersamaan. Pertahankan satu identitas dan waktu | Pengakuan serentak dan audit |
| APP-27 `5be484d` | Waktu setiap kejadian | Jejak terpisah menyulitkan penelusuran. Gabungkan urutan dengan paginasi stabil | Tes timeline episode |
| APP-28 `75b97c0` | Batas antarinsiden | Atribusikan catatan investigasi ke pengguna sesi | Penulis dari server dan isolasi catatan |
| APP-29 `2a14470` | RCA opsional | Dugaan bisa terbaca sebagai kepastian. Pisahkan draf dan hasil terverifikasi | Revisi RCA dan rekap bulanan |
| APP-30 `eb62a1b` | Alur tanpa persetujuan | Tindakan perlu hasil yang dapat ditelusuri. Simpan hasil dan penulis | Tes tindakan korektif |
| APP-31 `c372ffe` | Identitas episode | Dampak berbeda perlu prioritas berbeda. Catat perubahan severity saja | Kritikalitas dan perubahan tanpa duplikasi |
| APP-32 `0f6edcd` | Paginasi | Filter sesudah paginasi menghilangkan kecocokan. Gabungkan filter lebih dahulu | Tes filter histori dan durasi insiden terbuka |
| APP-33 `5ec012c` | Episode lama tetap terpisah | Tautkan kejadian berulang sesuai domain, jenis dan jendela waktu | Batas periode dan kecocokan episode |
| APP-36 `ca6265b` | Semua hasil pemeriksaan | Kegagalan tidak beruntun dapat salah dikonfirmasi. Reset penghitung saat sukses | Urutan gagal dan pulih serta ambang per domain |
| APP-37 `986f8fb` | Ambang sukses bawaan | Satu sukses belum tentu stabil. Ulangi hitungan saat gagal kembali | Tes reset konfirmasi pemulihan |
| APP-38 `a695f61` | Hasil rutin per generasi | Status berubah cepat. Tampilkan Unstable sampai hasil stabil | Transisi dalam jendela bergulir |
| APP-39 `882a08a` | ID kejadian dan tanda terima | Retry setelah kiriman tak pasti berisiko ganda. Hentikan pengiriman ulang ambigu | Replay, restart dan migrasi antrean lama |
| APP-40 `709fa9a` | Pemulihan berpasangan | Alert berulang memenuhi kanal. Pisahkan cooldown per domain dan jenis | Tes cooldown rutin dan recovery |
| APP-41 `8ecf82c` | Notifikasi awal | Gangguan panjang dapat terlewat. Hentikan pengingat saat pulih | Pengingat berkala dan pembatalan antrean |
| APP-42 `cc3abfd` | Privasi bukti | Jelaskan hubungan antarinsiden tanpa membuka data terbatas | Korelasi lintas domain |
| APP-43 `c569bd0` | Tautan tiap insiden | Gangguan serentak menghasilkan banyak pesan. Gabungkan hanya anggota yang cocok | Dua anggota, dua pengecualian dan isi pesan tetap saat retry |
| APP-44 `784510c` | Isolasi pengguna | Status baca perlu terpisah per akun. Filter dan kelompokkan notifikasi | Tes pusat notifikasi lintas pengguna |
| APP-45 `7389cf1` | Galat sensitif disamarkan | Status akhir saja tidak menjelaskan pengiriman. Tampilkan kanal, waktu dan percobaan | Riwayat kanal dan kompatibilitas pesan lama |
| APP-46 `2dcf6b4` | Antrean persisten | Rekap harian perlu periode yang pasti. Jadwalkan per hari WIB | Tes jadwal ringkasan dan penerima simulasi |
| APP-47 `88b470d` | Jadwal harian | Minggu dan bulan berbeda batas. Jadwalkan per periode WIB | Batas kalender dan deduplikasi ringkasan |
| APP-48 `e58e66b` | Observasi saat mute | Mute dan pengecualian SLA berbeda. Pisahkan kebijakan dan lanjutkan pengiriman sesudahnya | Lima observasi, satu ringkasan dan satu tanda terima |
| APP-69 `52dcd5a` | Waktu pencatatan server | Waktu perubahan dapat mendahului laporan. Urutkan penanda menurut waktu kejadian | Atribusi, paginasi dan pencatatan setelah pulih |
| APP-99 `ca6265b` | Pembatasan akses | Hasil terbaru menutupi kegagalan awal. Pertahankan bukti pertama sampai kedaluwarsa | HTTP 503 setelah pulih, otorisasi dan kedaluwarsa |

## Metrik sebelum dan sesudah transisi

Hasil berikut berasal dari [replay penutup Fase 4](OFI-ROADMAP.md#verifikasi-fase-4) pada sumber tes yang sama. Angka membandingkan keadaan sebelum dan setelah transisi dalam fixture, bukan tolok ukur throughput produksi.

| Skenario | Sebelum | Sesudah |
|---|---|---|
| Konfirmasi dan pemulihan | Kegagalan tunggal diikuti sukses, 0 insiden | Enam observasi, satu insiden pulih. Bukti HTTP 503 dari observasi ketiga masih tersedia |
| Pengelompokan | Empat kegagalan sintetis | Dua HTTP 503 berjarak 10 detik menjadi satu pesan dengan dua tautan. HTTP 404 dan kejadian pada detik ke-91 terpisah |
| Retry | Penyedia simulasi membatasi percobaan awal | ID dan isi pesan tetap sama, satu penerimaan berhasil |
| Maintenance | Tidak ada klaim pengiriman saat mute | Satu insiden masih terbuka. Dua proses menghasilkan satu ringkasan, satu tanda terima tersimpan dan tidak ada klaim ulang |
| SLA selama maintenance | Jendela lima menit, lima observasi | Lima observasi tetap tersimpan. Pengecualian gabungan 180 detik, durasi yang dihitung 120 detik |

## Restore dan instalasi baru

Pengulangan [drill restore](../deploy/production/tests/restore-roundtrip-fixture.py) dengan audit dan pemeriksaan kebijakan jaringan aktif lulus. Native memulihkan satu observasi dan NetWatch dua, termasuk satu terkompresi. Keduanya menerima satu observasi baru. Masing-masing tujuan menahan satu pesan lama dengan `import_hold`. Interupsi, pembersihan staging NetWatch, aktivasi dan rollback lulus. Fixture privat tidak tersedia.

[Bukti instalasi baru](OFI-PHASE1-RELEASE.md) digunakan kembali karena kode produksi, frontend dan Compose sama dengan image yang diuji. Build ulang serta force recreate mempertahankan kredensial, histori, login dan volume backup. Perubahan backend sesudah `154b444` sampai pemeriksaan ini berada di kode tes.

## Kompatibilitas, penonaktifan dan pemulihan

Migrasi 0041–0061 menambahkan bukti, konfirmasi, histori insiden, pelacakan pengiriman, grup, status baca, jadwal dan penanda perubahan. Migrasi 0050 mengubah perlakuan terhadap pengiriman lama yang belum pasti. Periksa antrean sebelum upgrade. Simpan ID kejadian beserta jumlah percobaan untuk rekonsiliasi tanpa menyalin isi pesan.

Langkah uji menggunakan adaptasi lokal sementara runner Compose pada loopback. Volume dan proyek snapshot khusus tes dipisahkan dari instalasi lain.

1. Pada skema 40, buat satu insiden terbuka dan satu pesan offline terkait berstatus `pending` dengan dua percobaan dan waktu kirim berikutnya di masa depan. Periksa login MFA, identitas dan status admin, ID serta tag domain, interval 300 detik, satu baris histori penanda, sidik jari kredensial, penanda backup dan API WebShield.
2. Hentikan penulisan dan seluruh layanan. Simpan revisi Compose dan image lama. Salin volume database, konfigurasi dan backup secara konsisten. Jalankan versi baru dengan volume asal, periksa kontrol yang sama dan ulangi setelah restart backend.
3. Untuk menghentikan notifikasi, nonaktifkan pengiriman Telegram dan jadwal ringkasan terkait. Untuk gangguan terencana gunakan mute sesuai cakupan, dengan pengecualian SLA hanya jika diperlukan. Jangan menghapus histori atau memaksa retry pada `DELIVERY_UNCONFIRMED`.
4. Bila perlu membatalkan aktivasi, ikuti [rollback pemilihan database](DEPLOYMENT.md#rollback-pemilihan-database). Untuk pemulihan seluruh versi, isolasi trafik, hentikan layanan dan gunakan image skema 40 dengan ketiga salinan volume lama. Blokir pengiriman eksternal selama pemulihan. Periksa ulang akun, histori, konfigurasi, domain, WebShield, insiden dan antrean. Rekonsiliasi pesan yang mungkin sudah diterima dan penulisan setelah snapshot sebelum mengaktifkan kembali pengiriman. Versi lama dapat menganggap pesan ambigu masih menunggu. Jangan menurunkan ledger migrasi secara manual atau mengaktifkan retensi destruktif selama pemulihan.

**Hasil uji 40 → 66 → 40.** Pada 66, ID insiden dan status terbuka bertahan. Kolom bukti pertama dan waktu pengakuan tetap kosong untuk insiden lama. Pesan terhubung ke ID insiden yang benar dan menjadi `failed` dengan alasan `DELIVERY_UNCONFIRMED`. Jumlah percobaan tetap dua setelah restart. Pada salinan yang dipulihkan ke 40, ID dan status insiden sama, kedua kolom baru tidak ada dan pesan kembali `pending` dengan dua percobaan. Login MFA, histori, konfigurasi, kredensial, akun, tag, penanda backup dan API rules, agents serta statistik dashboard WebShield lulus pada kedua versi.

## Pemeriksaan rilis lokal

- Rust 1.100.0 lulus format, Clippy workspace seluruh target dengan `-D warnings` dan 167 tes workspace. Dari 110 tes bertanda ignored, pengulangan rilis ini menjalankan 50 tes pada PostgreSQL 16 dan TimescaleDB 2.17.2. Sebanyak 49 tes `alerts_phase5` lulus di `phase3_ci` dan satu tes importer lulus di database kosong `phase3_importer`. Keduanya terisolasi dari jaringan eksternal selama tes database.
- Gunakan `TEST_DATABASE_URL` dan `TEST_IMPORT_DATABASE_URL` seperti pada [CI](../.github/workflows/ci.yml). Jalankan `cargo +1.100.0 test --locked -p app-mon-backend --test alerts_phase5 --test importer -- --ignored --test-threads=1`. Dua belas tes pustaka dengan penerima simulasi tercakup dalam pengujian penutup sebelumnya. Jumlah dari kedua putaran saling tumpang tindih.
- Lint pilot 97 berkas, 117 tes frontend dan build produksi lulus. Peringatan chunk di atas 500 kB masih ada. CI hosted serta pengiriman ke penerima produksi tidak dijalankan. Verifikasi lokal ini tidak mengukur latensi atau kapasitas penyedia eksternal.
