# Rilis umum Fase 2 · SEC-01 sampai SEC-14

Versi pra-Fase 2 adalah `a4c6846`. Rentang implementasi berakhir pada `0567afa`. Uji lokal memakai kode aplikasi kumulatif `154b444` termasuk perbaikan BE-20 dan skrip Chromium yang disesuaikan dengan pencarian global. Semua data sintetis. Tidak ada akses ke instalasi aktif atau dump privat. [Bukti awal per ID](OFI-ROADMAP.md#verifikasi-fase-2) melengkapi hasil pengujian ulang di bawah.

## Preserve, Optimize, Extend

| ID dan commit | Preserve | Optimize atau Extend · kondisi awal dan perilaku yang dituju | Bukti regresi |
|---|---|---|---|
| SEC-01 `05c6303` | Akses internal, API dan SSE | HTTP tidak melindungi kredensial. Sediakan HTTPS terverifikasi dan tolak POST HTTP saat transisi | CA uji, nama salah, redirect, login, unggahan dan delta realtime |
| SEC-02 `3c6c882` | Identitas administrator | Kata sandi saja tidak cukup. Wajibkan MFA dan sediakan pemulihan sekali pakai | Pendaftaran, replay, reset dan dua login paralel di auth_phase3 |
| SEC-03 `f3d839e` | Isolasi antar akun | Sesi perlu dapat dicabut. Tambahkan histori dan verifikasi ulang tindakan sensitif | Kedaluwarsa, penolakan sandi salah dan pencabutan dua sesi di Chromium |
| SEC-04 `a610296` | Pemetaan admin dan user lama | Role tak dikenal berisiko mendapat akses. Nonaktifkan akun itu dan batasi Operator | UI, API 403 dan login akun impor 401 |
| SEC-05 `39c7b49` | Tabel audit | Lengkapi jejak perubahan dan penolakan tanpa nilai privat | Audit pencabutan sesi, restore dan kebijakan jaringan |
| SEC-06 `55d7aa3` | Akses arsip lama | Rotasi dapat memutus dekripsi. Verifikasi kunci, retry dan pemulihan | Rotasi, MFA tetap aktif dan restore arsip pra-rotasi |
| SEC-07 `eebc1a3` | Tujuan yang diizinkan eksplisit | Samakan pemeriksaan alamat untuk DNS, redirect dan diagnostik agar izin tidak terlewati | Tes kebijakan tujuan dan drill restore dengan network policy |
| SEC-08 `ef3cf69` | Polling dan scheduler | Operasi mahal dapat menghabiskan kapasitas. Batasi permintaan dan beri waktu tunggu | Drill kuota, Retry-After dan replay idempoten |
| SEC-09 `8061f50` | Operasi aplikasi dan maintenance | Batasi hak runtime dengan login terpisah untuk migrasi dan pemulihan | Drill role database, triage WebShield dan restore |
| SEC-10 `6d4acc0` | UI, SSE dan PDF | Tambahkan header keamanan tanpa mengunci klien sebelum HTTPS siap | Chromium, CSP dan tiga kondisi HSTS |
| SEC-11 `a42627c` | Lockfile dan image terpin | Perubahan risiko dependensi perlu terpantau. Inventarisasi dan prioritaskan temuan | [Baseline pemindaian dan smoke test](DEPENDENCY-MONITORING.md), hasil historis |
| SEC-12 `f84a358` | Volume bernama | Batasi capability, PID dan lokasi tulis tanpa kehilangan data saat recreate | Compose biasa dan role terpisah, restart serta rollback |
| SEC-13 `e498688` | Arsip lama tetap dapat dibaca | Lindungi salinan dengan age dan verifikasi sebelum aktivasi | Kunci benar, hilang, salah, salah lokasi serta ciphertext yang diubah |
| SEC-14 `4a3f567` | ID operasional | Keluaran dapat memuat rahasia. Samarkan nilai sambil mempertahankan korelasi | Penanda sintetis di log, audit, PDF, histori, insiden dan bukti WebShield |

## Hasil lokal dan batas bukti

- [Pemeriksaan rilis sebelumnya](OFI-PHASE1-RELEASE.md) dipakai kembali untuk kode Rust dan frontend yang sama. Perubahan sesudah `154b444` pada saat pemeriksaan hanya menyentuh runner Chromium dan dokumentasi. Format, Clippy dengan peringatan sebagai galat, 167 tes workspace dan gabungan 109 tes tambahan pilihan CI lulus. Database aplikasi dan importer terpisah. Lint pilot 97 berkas dan build produksi lulus dengan peringatan chunk melebihi 500 kB. Instalasi Compose baru, build ulang dan force recreate mempertahankan kredensial, histori serta volume backup. Profil biasa dan role terpisah lulus recreate dan kedua restore.
- [Verifikasi penutup](TESTING.md#verifikasi-penutup-fase-2) pada kode yang sama meluluskan 26 tes autentikasi, konfigurasi dan impor serta 117 tes frontend. Angka ini mencakup sebagian tes di atas. Setelah selektor Chromium diperbarui, kelima drill lulus. Dua sesi admin aktif menjadi nol, sesi Operator tetap aktif. Kode pemulihan hanya diterima sekali. Operator impor dapat membaca dua observasi dan ditolak pada empat endpoint terbatas. Akun nonaktif dan akun dengan role tidak dikenal gagal login.
- Restore native mempertahankan satu observasi dan menerima satu lagi. NetWatch memulihkan dua termasuk satu terkompresi lalu menerima satu lagi. Interupsi, aktivasi, audit, kebijakan jaringan dan rollback lulus. Arsip pra-rotasi terbaca kembali, MFA bertahan dan manipulasi ciphertext ditolak meski checksum dihitung ulang. Pemeriksaan redaksi terbatas pada penanda sintetis dan keluaran yang diuji.
- Pengulangan HTTPS dengan Chromium memverifikasi HSTS dari nonaktif ke `max-age=300` lalu `max-age=0`, selalu absen pada HTTP. Login MFA, SSE, unggahan dua baris NetWatch dan unduhan PDF lulus. Tidak ada pelanggaran CSP. Drill kuota memverifikasi HTTP 429 dengan Retry-After, isolasi antar klien, polling dan observasi baru saat kuota manual habis.
- Drill role database lulus untuk runtime terbatas, migrasi dan pemulihan tanpa superuser, refresh, backup, restore native serta pembersihan setelah interupsi, discard dan aktivasi NetWatch. Untuk mengulang ketiga drill tambahan, ikuti [HTTPS](TESTING.md#header-keamanan-http-dan-hsts-sec-10), [kuota](TESTING.md#rate-limit-sec-08) dan perintah `python3 -B deploy/production/tests/database-role-fixture.py` pada image revisi yang sama.

## Kompatibilitas, upgrade dan pemulihan

Uji lokal memakai adaptasi sementara runner Compose dengan port loopback, dua revisi dan proyek snapshot terpisah. Migrasi 0016 menambahkan MFA admin dan kode pemulihan. Migrasi 0017 menambahkan sesi. Versi tujuan juga memuat migrasi Fase 3–6.

1. Sebelum upgrade, periksa login admin pada skema 15. Simpan identitas pengguna, role dan statusnya, ID domain, interval scheduler 300 detik, satu baris histori penanda, sidik jari berkas kredensial dan penanda volume backup. Hentikan penulisan dan layanan. Salin ketiga volume database, konfigurasi dan backup secara konsisten. Simpan juga image, Compose serta kunci yang cocok di tempat aman.
2. Jalankan Compose baru pada volume lama. Sesudah migrasi ke 66, token admin lama ditolak dengan 401. Login dengan kata sandi saja menghasilkan 403 dan `MFA_ENROLLMENT_REQUIRED`. Pendaftaran lewat maintenance dan login TOTP menghasilkan delapan kode pemulihan. Periksa kembali data kontrol, readiness, login, API histori, rules, agents dan statistik dashboard WebShield setelah restart.
3. Jika verifikasi gagal, hentikan aktivasi dan simpan sumber asli. Untuk membatalkan pemilihan database ikuti [rollback](DEPLOYMENT.md#rollback-pemilihan-database). Untuk menarik seluruh versi, isolasi trafik, hentikan penulisan dan jalankan image lama dengan salinan ketiga volume pra-upgrade. Jangan menjalankan image lama pada skema baru. Bandingkan kembali data kontrol dan rekonsiliasi penulisan sesudah snapshot sebelum membuka layanan. Hindari mengekspos versi tanpa MFA dan jangan mengaktifkan retensi destruktif selama pemulihan.
4. Untuk menghentikan HSTS, sajikan `APPMON_HSTS_MODE=clear` melalui HTTPS tepercaya dan tunggu cache sesuai [panduan deployment](DEPLOYMENT.md#header-keamanan-dan-hsts). Untuk masalah kunci, hentikan rotasi dan pertahankan kunci lama terpisah hingga arsip lama berhasil dibuka. Gunakan [pemulihan admin](DEPLOYMENT.md#mfa-administrator) untuk kehilangan faktor MFA.

**Hasil rollback** Skema 15 → 66 → 15 terverifikasi. Setelah restart pada 66, favorit dan filter baru masih ada. Setelah pemulihan snapshot pada 15, kedua tabel baru tidak ada. Login versi lama, histori, interval, akun admin, ID domain, sidik jari kredensial, penanda backup dan ketiga API WebShield lulus pada salinan lama.

## Pekerjaan tersisa

CI hosted dan pemindaian dependensi baru tidak dijalankan dalam verifikasi lokal ini. [Baseline SEC-11](DEPENDENCY-MONITORING.md) mencatat P0 pada image database, backend dan agent. Tindak lanjut [pemindaian dan remediasi pra-produksi](DEPENDENCY-MONITORING.md#sec11-runtime) telah memverifikasi nol P0 pada ketiga image runtime yang diuji. Verifikasi CA dan HSTS dari perangkat pengguna tetap diperlukan sebelum aktivasi produksi.

## Verifikasi pra-produksi SEC-01 dan SEC-10

28 Desember 2026, pada Mac penguji. Instalasi aktif hanya memublikasikan HTTP pada 127.0.0.1 port 3223. HEAD halaman utama dan GET readiness menghasilkan 200 tanpa redirect HTTPS. Tidak ada perubahan konfigurasi instalasi, trust store atau HSTS produksi.

- [x] Fixture lokal. curl bawaan menolak CA sintetis sebelum CA diberikan secara eksplisit. OpenSSL memverifikasi SAN dan rantai uji pada TLS 1.2 dan 1.3. Klien Docker menolak nama yang salah. GET dan HEAD HTTP menghasilkan 308, POST HTTP ditolak dengan 426.
- [x] Fixture lokal. Header HSTS tidak ada saat off, bernilai `max-age=300` saat on dan `max-age=0` saat clear. HTTP tidak mengirim HSTS. Login MFA, API, dua observasi NetWatch, SSE dan PDF lulus tanpa pelanggaran CSP pada uji Chrome. Chrome memakai pin sintetis.
**Ditunda sampai deployment atas keputusan pengguna.** Kedua pemeriksaan berikut tetap terbuka.

- [ ] Perangkat pengguna. Verifikasi DNS instalasi, SAN, masa berlaku, rantai CA dan UI tanpa pin di browser pengguna. Nama DNS instalasi dan sertifikat yang dilayani belum tersedia untuk pengujian.
- [ ] Setelah aktivasi yang disetujui, periksa HSTS pada URL aktual dan perilaku browser. Biarkan mode off sampai prasyarat dipenuhi.

[Pemeriksaan klien](DEPLOYMENT.md#pemeriksaan-dari-perangkat-pengguna) memisahkan kepercayaan bawaan perangkat dari CA eksplisit fixture. Pada uji awal, curl macOS mengembalikan kode 4 saat versi TLS dipaksa. Pengujian ulang memisahkan negosiasi versi dengan OpenSSL dari pemeriksaan HTTP dengan curl dan lulus pada ketiga mode.
