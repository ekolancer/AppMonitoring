# Rilis umum Fase 3 · Akurasi monitoring domain

Acuan sebelum fase ini adalah `0567afa` dengan skema 17. Implementasi Fase 3 berakhir pada `7e0b2c6` dengan skema 40. Pengujian lokal memakai aplikasi kumulatif skema 66 dari `154b444` dan tambahan asersi regresi Fase 3. Perubahan setelah revisi aplikasi itu hanya menyentuh tes dan dokumentasi pada saat verifikasi. Semua domain dan data bersifat sintetis. Tidak ada dump privat atau instalasi aktif yang digunakan.

## Preserve, Optimize, Extend

Tabel memetakan kondisi awal dan hasil yang dituju ke [tes penutup](TESTING.md#verifikasi-penutup-fase-3). Kolom bukti menyebut cakupan regresi. Tes API dan logika frontend tidak memverifikasi tampilan setiap kontrol secara visual.

| ID dan commit | Preserve | Optimize atau Extend · alasan dan hasil yang dituju | Bukti regresi |
|---|---|---|---|
| APP-01 `83a6286` | Kebijakan lama saat daftar kosong | Status di bawah 500 belum tentu diterima. Cocokkan daftar eksplisit dan simpan kode aktual | Tes HTTP dan konfigurasi domain |
| APP-02 `855fad3` | Batas pembacaan | HTTP 200 dapat berisi halaman salah. Bedakan kata hilang dan respons terpotong | Keyword wajib, UTF-8 dan body parsial |
| APP-03 `13fe33a` | Privasi isi halaman | Tandai teks terlarang tanpa menyalin body | Tes keyword terlarang |
| APP-04 `989cee7` | Validasi lain tetap aktif | Perbedaan encoding dan spasi dapat memicu alarm. Normalisasi judul | Tes html_title dan HTTP |
| APP-05 `778c9c1` | Kebijakan tujuan | Redirect dapat berakhir di URL salah. Batasi rantai dan sanitasi URL | Loop, alamat privat dan URL akhir |
| APP-06 `45b0c29` | Batas body | Ukuran parsial tidak mewakili ukuran aktual. Bedakan hasil lengkap dan parsial | Tes batas ukuran respons |
| APP-07 `58de41e` | HTTP aktual | Status 200 tidak menjamin JSON benar. Bedakan MIME, sintaks, field dan nilai | Tes endpoint JSON dan histori setelah reload |
| APP-08 `125cdb5` | Nilai global | Kebutuhan per domain berbeda. Terapkan interval, timeout dan ambang efektif | Konfigurasi dan scheduler |
| APP-09 `9c50abe` | Standard untuk domain lama | Hindari pengaturan berulang. Terapkan profil dan prioritas override | Profil massal, migrasi dan restart |
| APP-10 `8a6eb2a` | SSL dan keamanan terpisah | Status bersamaan bisa menggandakan hitungan. Pilih satu kesehatan utama | Matriks kesehatan dan hitungan filter |
| APP-11 `14e818b` | Durasi total | Waktu total tidak menunjukkan tahap lambat. Bedakan tahap terukur dan dilewati | Timing jaringan, TTFB dan histori |
| APP-12 `8c39b71` | Hasil rutin dan SLA | Diagnosis manual berpotensi mengubah statistik. Pisahkan hasil dan batasi tujuan | Tes pipeline dan kebijakan alamat |
| APP-13 `4f0d06e` | Tag lama | Pencarian tag tidak konsisten. Normalisasi dan filter | Tes tag frontend dan tag setelah upgrade |
| APP-14 `15bb1c2` | Keanggotaan dan urutan domain | Kelompokkan menurut layanan atau lingkungan tanpa menghilangkan domain | Tes dua pengelompokan frontend |
| APP-15 `1fa6842` | Batas severity | Prioritas seragam mengabaikan dampak. Pertimbangkan kritikalitas | Tes incident_severity dan scheduler |
| APP-16 `a931bd5` | Metadata di luar pilihan | Edit massal dapat menimpa revisi baru. Validasi pratinjau sebelum penerapan | Tes bulk_metadata_preview |
| APP-17 `9fc390f` | Override yang dipilih | Perubahan profil dapat mengubah nilai efektif. Pratinjau pilihan simpan atau reset | Tes bulk_profiles |
| APP-18 `fd015f3` | Identitas, secret dan histori tujuan | Salin hanya pengaturan yang telah ditinjau | Tes copy_domain_configuration |
| APP-19 `a093279` | Atribusi edit terakhir | Catatan perlu penulis dan waktu tanpa bocor ke audit | Tes operational_note |
| APP-20 `c2b6739` | Kerahasiaan nilai | Telusuri perubahan global dan domain dengan revisi serta aktor | Tes revision_history dan cursor |
| APP-21 `60efca7` | Histori terdahulu | Pengaktifan ulang dapat mencampur periode. Pisahkan generasi | Tes siklus arsip dalam pipeline |
| APP-49 `436d91d` | Alamat yang disetujui kebijakan | Rotasi wajar dapat memicu alarm. Abaikan urutan dan konfirmasi himpunan baru | Tes dns_comparison |
| APP-50 `0d3757f` | Generasi domain | Alamat sekarang tidak menjelaskan perubahan. Simpan himpunan sebelum dan sesudah | Bukti APP-50 dan pipeline DNS |
| APP-51 `c8efaa3` | Acuan sertifikat terverifikasi | Masa berlaku saja tidak mengungkap perubahan penerbit. Bandingkan identitas dan tanggal | Bukti APP-51 dan TLS gagal |
| APP-52 `cdb8d60` | Deduplikasi per generasi | Pengingat lama bisa terkirim setelah renewal. Perbarui atau batalkan digest | Tes queued_ssl_digest dan siklus digest |
| APP-53 `e181865` | Kerahasiaan URL | Encoding setara dapat terlihat berbeda. Normalisasi tujuan dan abaikan query | Tes redirect_destination |
| APP-54 `3ca4a8c` | Aturan judul eksak | Bagian dinamis memicu perubahan semu. Kecualikan bagian tersebut dari acuan | Tes html_title dan tracking |
| APP-55 `38afe56` | Sampel lengkap | Ukuran terpotong menggeser acuan. Abaikan sampel parsial dan pisahkan generasi | Tes response_size |
| APP-56 `561cd02` | Privasi halaman | Judul belum mewakili elemen penting. Simpan sidik jari teks pilihan | Tes html_elements dan respons parsial |
| APP-57 `b3d70da` | Header privat dikecualikan | Header berubah tanpa jejak. Batasi pelacakan pada daftar aman | Tes http_header_changes dan HTTP akhir |
| APP-58 `71b03e7` | Urutan waktu dan nilai aman | Riwayat tersebar. Gabungkan perubahan dan tingkat kepentingan dengan paginasi | Bukti timeline APP-58 |
| APP-95 `2b6a406` | Probe utama dan tenggat | Halaman utama sehat bisa menutupi kegagalan layanan. Bedakan endpoint wajib dan opsional | Tes endpoint, histori dan kapasitas |

Rincian per ID mengacu pada [verifikasi Fase 3](OFI-ROADMAP.md#verifikasi-fase-3). Bukti APP-50, APP-51 dan APP-58 mencakup catatan implementasi sebelumnya. Rilis ini tidak mengulang seluruh skenario visual tersebut.

## Hasil rilis lokal

- Sumber tes sesuai `c8b6856`. Rust 1.100.0 lulus format, Clippy workspace seluruh target dengan `-D warnings` dan 167 tes workspace. Dari 110 tes bertanda ignored, pengulangan rilis memilih 18 tes dan semuanya lulus pada TimescaleDB 2.17.2 dengan PostgreSQL 16. Database `phase3_ci` menangani 11 tes konfigurasi, 5 histori dan 1 monitoring. Database kosong terpisah `phase3_importer` menangani 1 tes impor. Gunakan variabel database sesuai [CI](../.github/workflows/ci.yml) dan jalankan dari root.

```sh
cargo +1.100.0 test --locked -p app-mon-backend --test config_domains --test history --test monitoring --test importer -- --ignored --test-threads=1
```

- Lint pilot 97 berkas, 117 tes frontend dan build produksi lulus. Peringatan chunk di atas 500 kB masih ada. [Tes penutup](OFI-ROADMAP.md#verifikasi-fase-3) juga mencakup pipeline, kegagalan digest dan pengukuran kapasitas. Angka tes dari beberapa putaran tumpang tindih.
- [Drill restore](TESTING.md) menggunakan image backend dengan perbaikan BE-20, audit dan pemeriksaan kebijakan jaringan aktif. Native mempertahankan satu observasi dan menerima satu lagi. NetWatch memulihkan dua termasuk satu terkompresi, lalu menerima satu lagi. Interupsi, pembersihan staging, aktivasi dan rollback lulus. Fixture privat tidak tersedia.
- Bukti [instalasi baru](OFI-PHASE1-RELEASE.md) digunakan kembali karena backend produksi, skema, Compose dan frontend tidak berubah. Build ulang dan force recreate mempertahankan histori, login, kredensial dan volume backup.

## Upgrade dan pemulihan

Pengujian menggunakan adaptasi lokal sementara runner Compose pada loopback, volume khusus dan proyek snapshot terpisah. Migrasi Fase 3 mencakup 0018–0040. Skema 66 turut memuat fase sesudahnya.

1. Sebelum upgrade, periksa login MFA dan API versi `0567afa`. Rekam ID, role dan status admin, ID domain, tag, interval scheduler 300 detik, jumlah baris histori penanda, sidik jari kredensial serta penanda backup. Hentikan layanan dan penulisan. Simpan image serta Compose lama dan salin volume database, konfigurasi dan backup pada titik yang sama.
2. Jalankan versi baru di volume lama. Skema 17 → 66 lulus. Profil awal menjadi Standard, kebijakan tetap `legacy_lt500`, daftar status eksplisit tetap NULL dan endpoint kosong. Setelah profil API dan endpoint wajib `/health` ditulis lewat SQL pada fixture, keduanya bertahan saat backend di-restart. Login MFA, readiness, data kontrol, API histori serta endpoint rules, agents dan statistik dashboard WebShield lulus sebelum dan sesudah restart.
3. Untuk menonaktifkan aturan tambahan, kembalikan profil dan override ke nilai yang tercatat sebelum perubahan, kosongkan endpoint baru dan pulihkan kebijakan HTTP sebelumnya. Periksa observasi berikutnya sebelum melanjutkan. Untuk pembatalan aktivasi restore, ikuti [rollback database](DEPLOYMENT.md#rollback-pemilihan-database).
4. Untuk pemulihan versi penuh, hentikan trafik dan penulisan. Jalankan image lama dengan salinan ketiga volume pra-upgrade. Uji 66 → 17 lulus. Kolom profil dan endpoint tidak ada pada snapshot lama. Seluruh data kontrol, login MFA, histori dan API WebShield kembali terverifikasi. Hindari menurunkan ledger migrasi secara manual. Rekonsiliasi penulisan setelah snapshot sebelum membuka trafik. Tidak ada retensi destruktif yang diaktifkan di instalasi pengguna.

## Kapasitas dan batas keputusan

Perbandingan memakai pengukuran awal dan pengulangan [profil lokal yang sama](OFI-ROADMAP.md#verifikasi-fase-3), masing-masing 30 detik dengan delapan slot, 100 domain berisi tiga endpoint dan satu domain lama. Kedua kontainer dibatasi masing-masing dua vCPU.

| Jeda | Domain unik awal → ulang | Observasi | Endpoint lulus | Timeout | P95 probe |
|---|---|---|---|---|---|
| 10 ms | 101 → 101 | 141 → 142 | 417 → 423 | 0 → 0 | 90,9 → 89,5 ms |
| 150 ms | 101 → 101 | 142 → 140 | 423 → 414 | 0 → 0 | 1.020,2 → 1.070,8 ms |

Jumlah observasi mencakup pemeriksaan ulang. Seluruh hasil endpoint pada kedua profil valid. P95 profil 150 ms naik 50,6 ms. Ulangi beberapa kali di lingkungan representatif sebelum menyimpulkan tren atau menaikkan batas tiga endpoint. CI hosted tidak dijalankan.
