# Deployment produksi internal

## Sebelum mengganti backend WebShield

Uji [kompatibilitas aturan aktif dengan YARA-X](SEC11-YARA-MITIGATION.md#extend) pada salinan database. Image baru memuat validator terpisah. Instalasi tanpa Docker juga memerlukan biner `appmon-rule-check`.

## Sebelum mengganti image database

Build [SEC-11](SEC11-BUILD-SCAN.md) hanya menyertakan pustaka TimescaleDB 2.17.2 untuk PostgreSQL 16. Sebelum memakai volume lama, buat snapshot yang dapat dipulihkan dan jalankan kueri berikut di **setiap database** pada server lama, termasuk `template1`.

```sql
SELECT current_database(), extversion FROM pg_extension WHERE extname = 'timescaledb';
```

Jika ada versi lain, pertahankan image lama dan selesaikan upgrade ekstensi sesuai jalur resmi terlebih dahulu. Database tanpa ekstensi tidak memerlukan upgrade ekstensi. Jika aktivasi gagal, pulihkan snapshot dengan image sebelumnya. Build dari sumber memerlukan BuildKit dan akses jaringan ke repositori paket serta GitHub.

## Instalasi dari repository

Gunakan Docker dan Compose v2 yang mendukung dependency conditions dan `--wait`. Build mengambil base image dan dependensi dari internet. Jalankan dari root checkout App-Mon-Rust:

```sh
cp .env.example .env
# Edit APPMON_BIND_IP dan APPMON_HTTP_PORT sesuai host.
docker compose up -d --build --wait
docker compose ps -a
```

`.env` opsional bila memakai default loopback127.0.0.1:3223. Untuk akses kantor, gunakan IP internal host pada APPMON_BIND_IP. DB dan metrics tidak dipublish. Project default `appmon-repo`; jika mengganti COMPOSE_PROJECT_NAME, tetapkan sejak instalasi pertama dan pertahankan pada setiap operasi. Config-init/setup Exited(0) normal: Compose menjalankan initializer → database sehat → schema/setup → backend sehat → frontend sehat.

Username awal `admin`. Baca password secara privat:

```sh
docker compose run --rm --no-deps config-init initial-admin-password
```

Masuk dengan kata sandi awal, lalu ganti melalui pengelolaan pengguna. Akun baru tidak memerlukan pendaftaran MFA untuk login pertama. Untuk mengaktifkannya, buka **Sesi saya → Aktifkan MFA**. Perintah ini membaca password bootstrap, bukan mereset akun. Instalasi pertama kosong. Key dan credential dibuat sekali pada volume configuration; startup berikutnya memvalidasi dan mempertahankannya. Data project/instalasi lama tidak otomatis dipakai oleh project baru.

HTTP internal diizinkan. Izin target monitoring private harus disetujui secara eksplisit di Konfigurasi; pesan “Target is not allowed by network policy” berarti izin target belum sesuai. TLS target monitoring tetap diverifikasi. Panduan ini untuk jaringan internal; akses internet publik memerlukan konfigurasi dan pengujian tersendiri.

## Isolasi container Compose

Root filesystem semua layanan di Compose produksi bersifat read-only. Backend, frontend, setup, maintenance, dan worker recovery memakai pengguna non-root tanpa capability Linux. PostgreSQL memakai capability bootstrap yang diperlukan untuk membaca file password, menyiapkan direktori, dan berpindah ke pengguna `postgres`. Postmaster berjalan tanpa capability efektif. `config-init` memakai `CHOWN` dan `DAC_OVERRIDE` untuk provisioning volume. Semua layanan memakai `no-new-privileges`. [Spesifikasi layanan Compose](https://docs.docker.com/reference/compose-file/services/)

Setup membaca konfigurasi dan volume backup untuk memilih database aktif. Backend, maintenance, dan worker recovery dapat menulis ke volume backup. Layanan Rust menutup mount data PostgreSQL yang diwarisi dari image induk dengan tmpfs read-only. PostgreSQL memakai volume data bernama serta tmpfs untuk socket dan file sementara.

| Layanan | CPU | Memori | Batas PID |
| --- | ---: | ---: | ---: |
| PostgreSQL | 1,5 | 3 GiB | 256 |
| Backend | 2 | 1.536 MiB | 128 |
| Frontend | 0,25 | 128 MiB | 64 |
| Config-init | 0,5 | 128 MiB | 32 |
| Setup | 2 | 1.536 MiB | 64 |
| Maintenance | 2 | 1.536 MiB | 128 |
| Recovery pada profil role | 1 | 1.536 MiB | 128 |

Untuk update pertama dari Compose sebelum SEC-12, gunakan project dan file override instalasi yang sama. Pastikan data aplikasi berada pada volume bernama yang didefinisikan repository, lalu jalankan:

```sh
docker compose up -d --build --force-recreate --renew-anon-volumes --wait
```

Opsi `--renew-anon-volumes` mencegah Compose membawa kembali volume data PostgreSQL anonim dari container Rust lama. Volume database, konfigurasi dan backup bernama tetap dipakai pada project yang sama. [Dokumentasi Docker Compose up](https://docs.docker.com/reference/cli/docker/compose/up/)

Shared memory PostgreSQL dibatasi 128 MiB. Jika konfigurasi lokal menaikkan jumlah koneksi atau worker database, tinjau batas PID dan memori saat menguji startup dan pemulihan. Pada update, pakai nama project dan volume yang sama lalu periksa readiness, akses backup, dan histori. [Batas sumber daya Docker](https://docs.docker.com/engine/containers/resource_constraints/)

## HTTPS internal

Deployment HTTPS memakai `compose.https.yaml` bersama Compose dasar. Siapkan nama DNS internal yang mengarah ke alamat bind AppMon dan tercantum di SAN sertifikat. Siapkan `fullchain.pem` dengan sertifikat server diikuti intermediate, serta `privkey.pem` yang dapat dibaca UID/GID 101 dari container frontend. Simpan direktori sertifikat di luar repository, pasang read-only, dan distribusikan CA internal ke trust store perangkat pengguna sebelum cutover. [Konfigurasi HTTPS Nginx](https://nginx.org/en/docs/http/configuring_https_servers.html)

Tambahkan pengaturan berikut pada lingkungan Compose instalasi. Gunakan Docker Compose yang mendukung `!override`. [Merge Compose files](https://docs.docker.com/reference/compose-file/merge/)

```dotenv
APPMON_BIND_IP=127.0.0.1
APPMON_TLS_HOST=appmon.internal.example
APPMON_TLS_CERT_DIR=/jalur/privat/appmon-tls
APPMON_HTTPS_PORT=443
APPMON_HTTP_PORT=3223
APPMON_HSTS_MODE=off
```

Contoh bind di atas membatasi akses ke host lokal. Untuk akses dari perangkat tim, gunakan IP privat host yang sesuai DNS internal. Jalankan di project Compose instalasi yang sedang dipakai:

```sh
docker compose -f compose.yaml -f compose.https.yaml config --quiet
docker compose -f compose.yaml -f compose.https.yaml up -d --build --no-deps --wait frontend
```

Nginx menerima TLS 1.2 dan 1.3 di port HTTPS. Akses GET dan HEAD ke port HTTP diarahkan ke nama HTTPS yang dikonfigurasi. Request tulis pada port HTTP ditolak. Ubah base URL klien API ke HTTPS sebelum cutover dan masuk kembali dari origin HTTPS. Readiness proxy untuk Docker memakai listener loopback di dalam container.

Verifikasi dari perangkat yang sudah mempercayai CA internal. Buka URL HTTPS, login, periksa API, unggah fixture restore yang sah, dan konfirmasi update realtime muncul. Sesudah rotasi file sertifikat, restart frontend dengan kedua file Compose dan verifikasi chain baru dari klien.

### Pemeriksaan dari perangkat pengguna

Sebelum mengaktifkan HSTS, gunakan nama DNS yang benar-benar dibuka pengguna. Nama internal cukup jika perangkat dapat me-resolve nama tersebut dan mempercayai CA penerbit. Port HTTP dan HTTPS harus sesuai dengan alamat yang dijangkau pengguna. Jalankan [pemeriksaan klien](../deploy/production/tests/https-device.py) pada jaringan pengguna dengan Python 3 dan curl. Ganti nama contoh dan port sesuai instalasi.

```sh
python3 -B deploy/production/tests/https-device.py appmon.internal.example --https-port 443 --http-port 3223 --expect-hsts off
```

Perintah ini memakai DNS perangkat dan kepercayaan bawaan curl tanpa proxy, CA tambahan, pengabaian galat TLS, atau kredensial. Pada macOS, perintah memakai `/usr/bin/curl`. Periksa juga sertifikat di browser pengguna tanpa pengecualian, termasuk SAN, masa berlaku, rantai intermediate dan penerbit. Selesaikan login MFA dan pemeriksaan UI sebelum menyetujui aktivasi. Jika akses wajib melalui proxy, uji juga jalur browser yang sebenarnya.

Parameter `--expect-hsts` hanya memeriksa respons. Setelah perubahan mode yang disetujui, jalankan kembali dengan `on` atau `clear` sesuai konfigurasi. Jangan memakai hasil fixture atau CA eksplisit sebagai bukti bahwa perangkat sudah mempercayai CA instalasi.

### Header keamanan dan HSTS

Nginx mengirim CSP, Permissions-Policy, X-Content-Type-Options, X-Frame-Options, dan Referrer-Policy di HTTP dan HTTPS. CSP membatasi script, API, dan SSE ke origin AppMon. Stylesheet Google Fonts, font dari domain Google Fonts, dan style inline yang dipakai UI tetap diizinkan. Aset bernama hash mempertahankan cache immutable.

Pertahankan `APPMON_HSTS_MODE=off` sampai tim memverifikasi DNS, SAN, rantai sertifikat, dan alur UI dari perangkat pengguna. Pastikan nama DNS itu khusus untuk akses HTTPS. HSTS berlaku untuk seluruh hostname, termasuk ketika pengguna membuka alamat HTTP lama pada port nonstandar. Arahkan bookmark dan klien API ke URL HTTPS kanonis sebelum mengaktifkannya. [Perilaku HSTS di browser](https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Headers/Strict-Transport-Security)

Set `APPMON_HSTS_MODE=on` lalu jalankan ulang `docker compose -f compose.yaml -f compose.https.yaml up -d --no-deps --wait frontend` dengan nilai tersebut di lingkungan Compose. Pastikan respons HTTPS memuat `Strict-Transport-Security: max-age=300` dan respons HTTP 308 tetap bebas header HSTS. Gunakan trust store perangkat atau `curl --cacert /jalur/ke/ca.pem` untuk memverifikasi HTTPS. Kebijakan berlaku lima menit untuk hostname yang diperiksa. Subdomain dan preload di luar cakupan kebijakan ini.

Untuk mundur ke HTTP, sajikan dulu HTTPS tepercaya dengan `APPMON_HSTS_MODE=clear` sehingga browser menerima `max-age=0`. Pertahankan HTTPS hingga setidaknya lima menit sejak respons HSTS positif terakhir, agar masa cache klien yang belum menerima respons penghapusan berakhir. Setelah itu, jalankan `docker compose -f compose.yaml up -d --no-deps --force-recreate --wait frontend` pada project yang sama.

## Network policy untuk target monitoring

Administrator dapat mengisi `private_target_allowlist` pada konfigurasi global. Setiap izin mengikat host kanonis ke CIDR, skema, dan port tertentu. Port tambahan untuk pemeriksaan sertifikat atau diagnostik memakai tuple izin masing-masing. Contoh berikut mengizinkan HTTP dan HTTPS untuk satu target internal. Aktifkan fallback HTTP pada domain terkait bila diperlukan.

```json
{
  "private_target_allowlist": [
    {
      "host": "app.internal.example",
      "cidrs": ["10.20.4.8/32"],
      "ports": [443, 8443],
      "schemes": ["https"]
    },
    {
      "host": "app.internal.example",
      "cidrs": ["10.20.4.8/32"],
      "ports": [80],
      "schemes": ["http"]
    }
  ]
}
```

- Jika host punya entri spesifik, semua jawaban DNS harus cocok dengan salah satu entri host itu. Entri domain suffix digunakan untuk host tanpa entri spesifik. Host publik tanpa entri memakai port HTTP dan HTTPS standar.
- Nama DNS bertitik di-resolve sebagai nama absolut. Nama satu label tetap mendukung DNS layanan lokal dan tunduk pada pemeriksaan alamat. Satu jawaban yang ditolak menghentikan koneksi untuk tujuan itu. Socket menggunakan alamat yang telah lolos validasi dan tidak me-resolve nama kembali.
- Setiap hop redirect monitoring menjalani pemeriksaan sendiri. Opsi fallback HTTP pada domain asal berlaku untuk host itu. Jika opsi tersebut aktif, redirect lintas host ke HTTP juga memerlukan entri HTTP eksplisit pada tujuan. Tujuan yang tercakup izin suffix dapat menerima downgrade sesuai aturan suffix. Seluruh tujuan tetap harus lolos aturan alamat. Diagnostik keamanan yang hanya membaca header atau konten tetap berhenti pada respons redirect.
- Loopback, link-local, multicast, alamat metadata tertentu, dan prefiks transisi IPv6 yang diblokir tetap ditolak. Probe sertifikat dengan trust yang gagal hanya membaca metadata TLS pada alamat yang sudah divalidasi. [Registri IPv6 IANA](https://www.iana.org/assignments/iana-ipv6-special-registry/) · [Panduan OWASP tentang permintaan keluar](https://cheatsheetseries.owasp.org/cheatsheets/Server_Side_Request_Forgery_Prevention_Cheat_Sheet.html)

## Rate limit operasi

Login dan autentikasi ulang berbagi batas backend sebanyak lima kegagalan atau permintaan yang masih diproses per akun dalam 60 detik. Backend yang diakses langsung membatasi satu alamat koneksi ke 10 percobaan per 60 detik. Pada Compose, Nginx membatasi alamat koneksi klien ke 10 permintaan per menit dengan burst awal 10. Backend Compose memakai batas agregat 120 per menit untuk koneksi dari proxy dan tetap menjalankan batas per akun. Nginx memakai alamat koneksi yang diterimanya sehingga header alamat yang dikirim klien tidak mengubah kuota. [Dokumentasi rate limit Nginx](https://nginx.org/en/docs/http/ngx_http_limit_req_module.html)

| Operasi | Unit per akun per 60 detik | Unit per proses per 60 detik | Permintaan serentak per proses |
| --- | --- | --- | --- |
| Pemeriksaan manual dan trigger | 100 | 300 | 4 |
| Pengajuan diagnostik keamanan | 4 | 12 | 3 |
| Laporan PDF dan WebShield | 8 | 24 | 3 |
| Pembuatan backup manual, unggahan arsip, aktivasi dan pembatalan restore NetWatch | 8 | 16 | 2 |
| Refresh agregasi manual | 3 | 6 | 1 |
| Uji notifikasi dan pengiriman digest manual | 6 | 20 | 3 |
| Publikasi aturan WebShield | 6 | 16 | 2 |

Pemeriksaan manual memakai satu unit per domain dengan biaya minimum lima unit per permintaan. Pengulangan pemeriksaan manual atau diagnostik dengan idempotency key dan payload yang sama mengambil status job yang sudah ada. Operasi lainnya memakai satu unit per permintaan. Bukaan jendela dan penghitung disimpan per proses. Batas antrean, worker, dan batas diagnostik global yang sudah ada tetap berlaku.

Kode HTTP `429` menyertakan `Retry-After`. Polling job, status dan hasil monitoring, SSE, readiness, serta scheduler reguler berjalan di luar kuota pengajuan manual. Refresh agregasi manual mempunyai batas serentak sendiri, terpisah dari pembacaan analitik.

## MFA per akun

MFA bersifat opsional dan awalnya nonaktif untuk akun baru, termasuk admin. Setiap pengguna mengelola faktor miliknya sendiri. Upgrade mempertahankan MFA aktif. Akun yang sudah dilindungi tetap memerlukan kode saat login dan verifikasi ulang. Gunakan koneksi HTTPS tepercaya sebelum memasukkan kata sandi atau menampilkan kunci pribadi.

1. Klik ikon perisai **Sesi saya** pada bilah atas. Pilih **Aktifkan MFA**, masukkan kata sandi saat ini, lalu pilih **Tampilkan kode QR**.
2. Pindai QR dengan aplikasi autentikator atau masukkan kunci pribadi secara manual. QR dibuat di browser. Konfirmasikan kode enam digit dalam lima menit pada sesi yang sama. Membatalkan sebelum konfirmasi tidak mengubah login.
3. Setelah berhasil, semua sesi berakhir. Simpan delapan kode pemulihan yang ditampilkan satu kali di tempat privat, terpisah dari autentikator. Masuk kembali dengan kata sandi dan kode baru. Setiap kode pemulihan dapat menggantikan satu kode autentikator dan hanya bisa digunakan sekali.
4. Untuk berhenti, pilih **Sesi saya → Nonaktifkan MFA**. Konfirmasi dengan kata sandi dan kode autentikator baru atau kode pemulihan. Tindakan ini menghapus faktor dan sisa kode, lalu mencabut semua sesi akun.

### Pemulihan oleh operator

Jika autentikator hilang dan tidak ada kode pemulihan, operator dapat menyiapkan pendaftaran ulang dari terminal privat di host deployment. Gunakan project dan file Compose instalasi yang sama. Ganti `admin` dengan nama akun terkait.

```sh
docker compose run --rm --no-deps -T -e APPMON_MAINTENANCE=1 maintenance configured mfa-enroll admin --reset
```

Reset mencabut sesi dan mengganti faktor lama. Lindungi keluaran terminal. Masukkan `setup_key` ke autentikator lalu login dalam 30 menit dengan kata sandi dan kode enam digit. Pendaftaran melalui CLI mengharuskan penyelesaian langkah ini. Jika kedaluwarsa, operator perlu menerbitkan kunci baru. Jangan gunakan reset untuk instalasi baru atau upgrade rutin.

Restore native mencabut sesi dan membuang kode pemulihan lama. Akun yang memiliki faktor pada snapshot tetap memerlukan pendaftaran ulang melalui operator karena snapshot bisa berisi kredensial yang sudah dicabut. Akun tanpa faktor tetap dapat memakai kata sandi. Setelah impor NetWatch, periksa status MFA setiap akun pada database tujuan.

## Sesi dan riwayat login

Buka **Sesi saya** dari bilah atas. Panel menampilkan sesi aktif akun dan hingga 50 login berhasil dalam 30 hari terakhir, mulai dari login setelah update. Klien dengan token sebelum update dapat masuk kembali untuk memperoleh sesi yang tercatat.

**Keluar** mencabut sesi yang dipakai di perangkat tersebut. **Keluar dari semua perangkat** mencabut semua sesi akun, termasuk sesi yang meminta pencabutan. Server meminta autentikasi ulang untuk pencabutan semua sesi, pembuatan, perubahan dan penghapusan akun, serta aktivasi hasil restore NetWatch. Masukkan kata sandi akun. Pengguna dengan MFA aktif juga memasukkan kode autentikator yang baru atau kode pemulihan yang belum dipakai. Tunggu kode berikutnya jika kode autentikator baru saja dipakai untuk login.

Autentikasi ulang berlaku selama lima menit pada sesi yang memintanya. Masa berlaku token dihitung sejak login. Restore native mencabut sesi pada salinan database sebelum aktivasi.

## Hak akses Administrator dan Operator

| Fitur | Administrator (`admin`) | Operator (`user`) |
| --- | --- | --- |
| Dashboard, domain, histori, laporan, insiden, dan status keamanan | Lihat | Lihat |
| Acknowledge insiden terbuka, catatan investigasi, RCA, tindakan korektif, dan penanda perubahan | Jalankan | Jalankan |
| Status notifikasi dan antrean alert | Lihat dan kelola | Lihat |
| MFA akun sendiri | Aktifkan dan nonaktifkan | Aktifkan dan nonaktifkan |
| Sesi dan riwayat login akun sendiri | Lihat dan cabut | Lihat dan cabut |
| Perubahan domain, pemeriksaan manual, dan pemindaian keamanan | Jalankan | Ditolak |
| Konfigurasi sistem, pengguna, aturan dan kredensial agent WebShield | Kelola | Ditolak |
| Backup dan restore | Kelola | Ditolak |

Nilai role di API dan database tetap `admin` dan `user`. Operator sudah mencakup akses baca yang diperlukan sehingga tersedia dua pilihan role. Otorisasi tetap diperiksa oleh API meskipun tombol disembunyikan di UI. [Panduan otorisasi OWASP](https://cheatsheetseries.owasp.org/cheatsheets/Authorization_Cheat_Sheet.html)

Impor NetWatch mempertahankan role dan status aktif dari akun yang dikenali. Pemetaan eksplisit hanya boleh mempertahankan atau mengurangi hak. Role sumber yang tidak dikenali, termasuk nilai mentah `operator` dan `viewer`, diimpor sebagai `user` nonaktif. Pemetaan yang meminta promosi ke `admin` dari role lain atau akses aktif dari role tak dikenal ditolak dengan `ROLE_MAPPING_PRIVILEGE_EXPANSION`. Administrator yang diimpor tetap mengikuti pendaftaran MFA sebelum login.

## Audit tindakan administratif

Audit disimpan dalam tabel `audit_events`. Setiap catatan memiliki aktor, waktu database, aksi, objek, dan detail hasil. Kolom `details` mencatat perubahan dalam bentuk metadata yang dipilih. Alur ini memakai prinsip seleksi data audit OWASP. [Panduan logging OWASP](https://cheatsheetseries.owasp.org/cheatsheets/Logging_Cheat_Sheet.html)

- Pengelolaan akun mencatat role, status aktif, revisi, dan indikator perubahan kata sandi. Penolakan sebelum perubahan memakai objek koleksi `users` agar input target yang belum divalidasi tidak disalin ke audit.
- Perubahan network policy mencatat peralihan revisi, jumlah domain terdampak, serta jumlah aturan sebelum, sesudah, ditambah, dan dihapus. Identitas host, suffix, CIDR, dan nilai kredensial tidak disimpan di catatan perubahan.
- Restore native memakai `attempt_id` untuk menghubungkan percobaan pada database sumber dengan verifikasi pada salinan. Jika proses dihentikan paksa, percobaan yang hanya memiliki hasil `started` menunjukkan operasi belum mencatat hasil akhir.
- Restore NetWatch memakai ID pekerjaan yang sama untuk unggahan, staging, pembatalan, dan persiapan aktivasi di database asal. Hasil `backup.netwatch.complete` tercatat di database yang dipilih pada startup setelah cutover. Aktor maintenance CLI dicatat sebagai identitas layanan `maintenance-cli`.

Perubahan akun dan kebijakan yang diminta lewat API dibatalkan jika catatan keberhasilan gagal ditulis. Untuk penolakan dan tahap restore yang sudah terlanjur selesai, kegagalan menyimpan audit dilaporkan ke log backend dengan metadata yang sudah diseleksi. Log audit menyimpan status tindakan, bukan isi request atau arsip. Pengambilan audit dapat memakai query berikut pada database terkait.

```sql
SELECT created_at, actor, action, object_id, details
FROM audit_events
WHERE action LIKE 'auth.user_%'
   OR action IN ('auth.bootstrap', 'auth.mfa.provision', 'auth.mfa.setup', 'auth.mfa.enable', 'auth.mfa.disable', 'auth.revoke_all_sessions', 'config.network_policy', 'config.key.rotate')
   OR action LIKE 'backup.restore%'
   OR action LIKE 'backup.netwatch.%'
ORDER BY id DESC
LIMIT 100;
```

### Penyamaran data pada keluaran operasional

Log backend mempertahankan ID korelasi, template route, status, dan kategori galat. Nginx mencatat kelas route, status, serta durasi tanpa URI mentah atau alamat klien. Galat Nginx yang terikat request tidak ditulis karena format bawaannya dapat menyertakan request mentah. Compose PostgreSQL memakai galat ringkas dan membatasi pencatatan statement serta parameter. Gunakan status proxy dan log backend untuk menyelidiki kegagalan request. [Panduan logging OWASP](https://cheatsheetseries.owasp.org/cheatsheets/Logging_Cheat_Sheet.html#data-to-exclude)

Audit mempertahankan aktor, aksi, objek, dan hasil. Pada triage WebShield, audit mencatat bahwa alasan telah diberikan tanpa menyalin teksnya. Notifikasi menyamarkan kredensial provider dan pola rahasia yang dikenali pada isi pesan serta mempertahankan ID event. PDF WebShield memakai ID temuan sebagai pengganti lokasi file. Bukti temuan dan histori menampilkan origin URL tanpa path, query, fragmen atau userinfo. Bukti Blackbox menyimpan jenis dan offset temuan tanpa cuplikan HTML.

Penyamaran saat membaca melindungi tampilan bukti lama. Arsip dan database lama masih perlu disimpan sesuai klasifikasi aslinya. Snapshot backup dan ekspor migrasi `export-legacy` membawa data pemulihan yang diperlukan dan harus diperlakukan sebagai artefak privat.

## Update

Cadangkan terlebih dahulu, gunakan source yang sudah ditinjau dan diuji, lalu jalankan dari direktori/project yang sama:

```sh
docker compose up -d --build --wait
docker compose ps -a
docker compose logs --tail 100 backend frontend
```

Build memasukkan perubahan source ke image baru. Volume database, backups dan configuration tetap dipakai; setup tidak mengganti akun/settings yang sudah ada. Migration schema dapat berjalan pada update, jadi rollback binary harus mempertimbangkan kompatibilitas schema. Jangan memakai `down -v`, mengganti key atau nama project untuk mengatasi kegagalan startup.

## Role database

Lihat [profil pemisahan role PostgreSQL](DATABASE-ROLES.md) untuk setup, upgrade, dan pemulihan dengan kredensial layanan terpisah.

## Backup

Lihat [inventaris secret, rotasi dan pemulihan kunci arsip](SECRET-OPERATIONS.md).

Volume database, backups dan configuration merupakan satu kesatuan pemulihan. Ekspor credential secara privat sebelum maintenance:

```sh
mkdir -p private
chmod 700 private
docker compose cp config-init:/run/appmon/credentials private/
```

Jangan menambahkan folder private ke Git. Simpan salinan kredensial di penyimpanan privat terpisah dari arsip database. Pasangkan ID kunci dengan checkpoint backup dalam inventaris pemulihan. CLI Rust membuat backup native dengan writer dihentikan:

```sh
docker compose stop frontend backend
docker compose run --rm --no-deps maintenance configured backup-create
docker compose up -d --wait
```

Deployment yang mengaktifkan enkripsi menghasilkan pasangan `.dump.age` dan `.dump.age.json`. Arsip lama tetap memakai `.dump` dan `.dump.json`. Verifikasi arsip sebelum pemulihan. Jika backup gagal, periksa penyebab dan jalankan kembali layanan secara eksplisit.

### Enkripsi backup native

Buat pasangan kunci di workstation operator dengan `age-keygen -o identity.txt`. Simpan identitas privat dengan izin `0600` di secret manager atau penyimpanan yang aksesnya terpisah dari backup utama dan salinan. Ambil recipient publik dengan `age-keygen -y identity.txt`. Gunakan keypair X25519 native yang didukung oleh age di image AppMon. Untuk age 1.4 atau lebih baru, buat identitas kompatibel dengan `age-keygen -pq=false -o identity.txt`. [Dokumentasi age](https://github.com/FiloSottile/age#usage)

Set nilai berikut di lingkungan Compose, lalu buat ulang container backend. Container backup rutin hanya menerima recipient publik. Mode wajib menghentikan pekerjaan bila recipient belum tersedia.

```dotenv
APPMON_BACKUP_AGE_RECIPIENT=age1...
APPMON_BACKUP_ENCRYPTION_REQUIRED=true
```

Backup terjadwal, manual dan unggahan native lama menyimpan ciphertext apabila enkripsi aktif. AppMon memeriksa dump sebelum mengenkripsinya. Selama pembuatan dan pemulihan, dump sementara memakai file privat tanpa nama pada filesystem volume backup. Sediakan ruang untuk dua salinan selama pembuatan dan gunakan volume terenkripsi di tingkat filesystem bila perlindungan media fisik saat proses berjalan diperlukan. Pasangan ciphertext dan manifest diperlukan untuk pemulihan. Manifest berisi metadata, jumlah baris dan checksum tabel dalam JSON yang dapat dibaca. Gunakan arsip dari sumber tepercaya karena recipient publik juga memungkinkan pihak lain membuat ciphertext baru.

Pasang file identitas dari penyimpanan terpisah hanya pada container maintenance sekali jalan, dengan akses baca untuk UID `65532`. Simpan kunci aplikasi dari SEC-06 secara terpisah karena kunci itu juga diperlukan untuk konfigurasi dan secret yang dipulihkan dari database.

```sh
docker compose run --rm --no-deps \
  -v /jalur/privat/identity.txt:/run/appmon-age/identity:ro \
  -e APPMON_BACKUP_IDENTITY_FILE=/run/appmon-age/identity \
  maintenance configured backup-verify NAMA.dump.age

docker compose run --rm --no-deps \
  -v /jalur/privat/identity.txt:/run/appmon-age/identity:ro \
  -e APPMON_BACKUP_IDENTITY_FILE=/run/appmon-age/identity \
  maintenance configured backup-restore NAMA.dump.age appmon_restore_recovery --trusted-archive
```

Hentikan writer sebelum restore dan pengalihan database aktif. CLI memverifikasi ukuran, SHA-256, autentikasi ciphertext age, serta pembacaan penuh dump sebelum membuat database target. Setelah restore, bandingkan bukti tabel dan sequence sebelum memakai salinan tersebut. Arsip native lama tetap dapat dipulihkan dengan perintah maintenance semula. NetWatch tetap memakai alur unggah dan verifikasi staging yang terpisah.

### Jadwal, salinan terpisah, dan kesehatan backup

Aktifkan backup native dengan `APPMON_BACKUPS_ENABLED=true` sesuai konfigurasi deployment. Atur jadwal harian atau interval dan retensi lokal di **Backup & pemulihan**. Retensi 0 menonaktifkan pembersihan otomatis. Retensi menjaga checkpoint lokal terakhir dan memeriksa ulang checksum sebelum menghapus arsip lokal lama. Bila salinan terpisah diaktifkan, checkpoint salinan tersebut juga harus tersedia dengan checksum yang cocok.

Untuk mengaktifkan salinan kedua, sediakan direktori yang sudah terpasang pada filesystem terpisah dan dapat ditulis oleh UID/GID backend `65532:65532`. Pasang direktori yang sama ke layanan `backend` dan `maintenance` melalui override Compose, misalnya:

```yaml
services:
  backend:
    environment:
      APPMON_BACKUP_COPY_DIR: /backup-copy
    volumes:
      - /mnt/disk-backup/appmon:/backup-copy
  maintenance:
    environment:
      APPMON_BACKUP_COPY_DIR: /backup-copy
    volumes:
      - /mnt/disk-backup/appmon:/backup-copy
```

Arsip dan manifest disalin setelah arsip utama lulus pemeriksaan ukuran, SHA-256, dan pembacaan penuh oleh `pg_restore` tanpa eksekusi SQL. Salinan divalidasi terhadap checksum yang sama. Jika mount salinan tidak tersedia atau berada pada filesystem utama, pekerjaan backup gagal sebelum dianggap selesai. Retensi AppMon berlaku pada lokasi utama. Siklus hidup salinan dikelola oleh operator penyimpanan terpisah. [Dokumentasi pg_restore PostgreSQL 16](https://www.postgresql.org/docs/16/app-pgrestore.html)

Panel backup menampilkan umur arsip lokal terbaru yang lulus validasi dan pasangan file-nya masih tersedia. Pemeriksaan status memakai metadata file. Gunakan `backup-verify` untuk pemeriksaan integritas ulang sebelum pemulihan. Kegagalan job backup masuk ke outbox persisten dan dapat dikirim melalui konfigurasi Telegram yang sudah ada. Tanpa pengiriman Telegram yang aktif, periksa pesan **Backup terakhir gagal** di panel dan status outbox.

## Restore NetWatch melalui UI

1. Tinjau izin jaringan target di Konfigurasi; isi backup tidak otomatis mengizinkan target private.
2. Buka Backup & pemulihan → Pulihkan backup NetWatch. Pilih satu `.dump` tepercaya, maksimal50MiB. Manifest manual tidak dibutuhkan.
3. Pilih Periksa dan pulihkan. Worker Rust memulihkan database staging terpisah, memverifikasi isi history termasuk compressed chunk dan membuat manifest internal. Database aktif belum diganti saat tahap ini.
4. Tinjau jumlah domain/pengguna/history dan rentang tanggal. Jika terverifikasi, pilih Gunakan data hasil restore dan konfirmasikan. Backend melakukan drain lalu restart ke database hasil restore; database sebelumnya tetap disimpan.
5. Login memakai akun/password dari backup NetWatch. Monitoring menambah history pada database hasil restore. Periksa History, Timeline dan SLA serta observasi scheduler baru. Telegram/outbox impor tetap ditahan sampai ditinjau operator.

Gunakan hanya arsip tepercaya karena pemulihan dump mengeksekusi perintah SQL di staging. Schema yang tidak dikenal ditolak. Data setelah checkpoint backup dan history yang sudah dihapus retention sumber tidak dapat dibuat kembali. Format timestamp naive NetWatch yang didukung dipetakan sebagai Asia/Jakarta; SLA lama dapat parsial bila lifecycle tidak tersedia.

Restore native memakai form/pasangan file yang berbeda dari form NetWatch. CLI pemulihan native ke database baru: `docker compose run --rm --no-deps maintenance configured backup-restore NAMA.dump appmon_restore_recovery --trusted-archive`, dengan writer dihentikan. Verifikasi hasil sebelum mengalihkan database aktif; jangan menimpa database aktif secara langsung.

### Rollback pemilihan database

Sebelum aktivasi, simpan konfigurasi pemilihan database saat ini. Untuk native, catat `DATABASE_URL` yang sedang dipakai. Untuk aktivasi NetWatch, simpan salinan privat `ui-active-database.json` jika pointer sudah ada, atau catat bahwa backend masih memakai database dari `DATABASE_URL`. Hentikan writer sebelum mengembalikan pilihan tersebut.

Pada rollback native, arahkan `DATABASE_URL` kembali ke database awal. Pada rollback NetWatch, pulihkan pointer sebelumnya. Jika aktivasi pertama berangkat dari konfigurasi tanpa pointer, pindahkan pointer aktivasi ke lokasi arsip privat agar backend kembali memakai `DATABASE_URL`. Jalankan layanan dan verifikasi readiness, akun yang dapat login, serta histori dari database yang dipilih. Observasi setelah cutover tersimpan pada database hasil restore. Untuk melihat kembali observasi tersebut, pertahankan database hasil restore selama periode verifikasi.

## Heartbeat di pemeriksa independen

Buat check periodik di Healthchecks atau pemeriksa sejenis pada host lain. Konfigurasikan penerima peringatan di pemeriksa tersebut, dengan jalur pengiriman yang tetap tersedia ketika host AppMon berhenti. Gunakan periode **60 detik** dan grace **30 detik** sebagai konfigurasi awal. Untuk Healthchecks, pilih jadwal dengan periode dan grace yang sama, lalu verifikasi check sudah menerima ping pertama dan berstatus **Up**. [API ping Healthchecks](https://healthchecks.io/docs/http_api/) · [Konfigurasi check](https://healthchecks.io/docs/configuring_checks/)

Simpan URL ping HTTPS di file privat. URL memuat kredensial capability check. Pasang file ke backend sebagai volume read-only yang dapat dibaca akun runtime. Contoh override Compose:

```yaml
services:
  backend:
    environment:
      APPMON_HEARTBEAT_URL_FILE: /run/appmon-heartbeat-url
      APPMON_HEARTBEAT_INTERVAL_SECONDS: "60"
    volumes:
      - ./private/appmon-heartbeat-url:/run/appmon-heartbeat-url:ro
```

Backend mengirim POST kosong hanya ketika readiness sehat. Pengiriman diberi batas 5 detik dan kegagalan akan dicoba kembali pada interval berikutnya. HTTPS memverifikasi identitas pemeriksa. Jika pemeriksa memakai CA privat, pasang sertifikat CA dalam format DER dan arahkan `APPMON_HEARTBEAT_CA_DER_FILE` ke path dalam container. Konfigurasi opsional ini aktif setelah restart backend. Peringatan outage dan pemulihan dikelola oleh pemeriksa independen.

## Instalasi yang sudah berjalan

Gunakan direktori, project, volume dan konfigurasi instalasi tersebut sampai pemindahan data/key direncanakan dan diverifikasi. Compose root tidak otomatis mengambil alih instalasi lain. Jangan menghentikan layanan lama sebelum hasil restore terverifikasi. Perubahan repository tidak menjalankan cutover server.
