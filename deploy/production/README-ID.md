# Produksi internal: Rust native dan Docker Compose

Backend, worker restore NetWatch, verifikasi histori dan inisialisasi produksi memakai Rust. Image produksi tidak memuat Python. PostgreSQL16 tools dan YARA tetap dibundel; frontend React dilayani nginx. Paket offline berisi image Linux AMD64, tanpa dump pelanggan atau key. Mac Apple Silicon dapat menjalankan image melalui emulasi untuk validasi lokal.

## Build langsung dari repository

Dari root repository App-Mon-Rust, jalankan `docker compose up -d --build` (tambahkan `--wait` untuk menunggu readiness). Jalur ini membangun image dari source dan menggunakan project `appmon-repo`. Paket offline di direktori ini tetap memakai image immutable dan project `appmon-prod`; jangan menukar nama project/volume untuk mencoba berpindah instalasi. Data instalasi lama dapat dibawa melalui alur backup/restore yang terverifikasi.

Untuk pembaruan source, ulangi perintah yang sama pada project dan direktori yang sama. Database, backup dan key berada di named volume, bukan layer image. Jangan gunakan `down -v`. Default URL http://127.0.0.1:3223; bila port sudah dipakai, gunakan `APPMON_HTTP_PORT=3224 docker compose up -d --build`. Build dari repository memerlukan akses registry/dependensi; deployment offline tidak memerlukan build.

## Instalasi baru (paket offline)

Ekstrak paket ke direktori operator baru, terpisah dari NetWatch atau instalasi lama. Periksa checksum arsip, lalu masuk ke direktori hasil ekstrak:

```sh
docker load -i images.tar
docker compose up -d
docker compose ps -a
```

Tidak diperlukan Python, init script atau manifest restore manual. Untuk menunggu readiness secara sinkron, gunakan `docker compose up -d --wait`. Docker dan Compose v2 yang mendukung kondisi dependency diperlukan.

Compose mengurutkan config-init → database sehat → setup/migration selesai → backend sehat → frontend. config-init/setup yang Exited(0) adalah normal. Konfigurasi/key dibuat sekali secara atomik di volume configuration; startup berikutnya memvalidasi dan mempertahankannya. Migration schema dan bootstrap hanya dijalankan oleh job setup, bukan worker utama. Setup tidak mengganti akun atau settings database yang sudah terisi.

Buka http://127.0.0.1:3223. Username awal `admin`; baca password awal dengan perintah eksplisit berikut (jangan tempel hasilnya ke chat/log):

```sh
docker compose run --rm --no-deps config-init initial-admin-password
```

Masuk lalu ganti password admin melalui pengelolaan pengguna. Password awal tidak berlaku lagi setelah Anda menggantinya atau mengaktifkan database hasil restore. Perintah tersebut hanya membaca password bootstrap yang disimpan, bukan mereset akun.

Default akses hanya loopback. Untuk kantor, salin `.env.example` menjadi `.env`, isi APPMON_BIND_IP dengan IP internal host serta APPMON_HTTP_PORT bila diperlukan, lalu `docker compose up -d`. Bind 0.0.0.0 membuka seluruh interface host, jadi gunakan hanya bila memang dimaksudkan. DB dan metrics tidak dipublish. IP/domain internal HTTP diperbolehkan; tidak membutuhkan domain publik/TLS aplikasi/proxy eksternal. Verifikasi TLS target monitoring tetap aktif. Ini bukan konfigurasi akses internet publik yang sudah diverifikasi.

## Restore backup NetWatch lewat UI

1. Tinjau izin jaringan target di Konfigurasi. Izin private tidak diberikan otomatis oleh isi backup. Untuk BNPB, checkbox domain bnpb.go.id/subdomain tersedia sesuai keputusan operator.
2. Buka Backup & pemulihan → Pulihkan backup NetWatch. Pilih satu `.dump` maksimal50MiB, konfirmasikan sumber backup tepercaya, lalu Periksa dan pulihkan. Arsip database tepercaya diperlukan karena dump SQL dapat menjalankan perintah di database staging.
3. Worker Rust membuat database terpisah, memulihkan arsip, menonaktifkan job Timescale salinan, menghitung history mentah dan compressed, membuat manifest internal dan menjalankan importer Rust. Seluruh isi histori dibandingkan setelah pemetaan timezone. Arsip/stream sementara dibuang setelah selesai. DB aktif tidak diganti bila pemeriksaan gagal.
4. Setelah jumlah histori/domain/pengguna dan rentang tanggal tampil terverifikasi, pilih Gunakan data hasil restore dan konfirmasikan. Backend melakukan drain terkontrol lalu restart ke database terverifikasi. Restart policy unless-stopped harus dipertahankan. Database sebelumnya tetap disimpan.
5. Masuk dengan akun/password dari backup NetWatch, bukan bootstrap admin instalasi baru. Monitoring menambahkan observasi baru ke database yang sama dengan histori impor. Izin jaringan Rust yang sebelumnya disetujui operator dipertahankan. Telegram tetap nonaktif dan outbox impor ditahan; tinjau pengiriman/jadwal backup melalui UI.

File standar NetWatch memakai timestamp filename UTC; timestamp naive pada format backup yang diuji dipetakan sebagai Asia/Jakarta. Schema/config yang belum dikenal ditolak. History yang telah dibuang retention sumber dan tidak ada dalam backup tidak dapat dibuat kembali. SLA historis dapat partial bila lifecycle lama tidak tersedia. Data setelah checkpoint backup tidak digabungkan otomatis.

## Operasi dan backup

```sh
docker compose up -d
docker compose logs --tail 100 backend
docker compose stop frontend backend
```

Simpan bersama volume database, backups dan configuration. Volume configuration memuat signing key, configuration master key, password DB dan password bootstrap. Jangan menghapus/mengganti key saat upgrade dan jangan memakai `down --volumes` pada instalasi berisi data.

Ekspor konfigurasi ke direktori privat sebagai bagian backup operator:

```sh
mkdir -p private
chmod 700 private
docker compose cp config-init:/run/appmon/credentials private/
```

Jangan menambahkan ekspor ini ke Git atau paket distribusi. Cadangan volume dan konfigurasi harus bisa dipulihkan bersama.

Backup native offline melalui CLI Rust (menghentikan writer secara eksplisit):

```sh
docker compose stop frontend backend
docker compose run --rm --no-deps maintenance configured backup-create
docker compose up -d
```

Service maintenance hanya aktif saat dipanggil, bukan ketika up normal. Untuk memverifikasi backup gunakan `docker compose run --rm --no-deps maintenance configured backup-verify NAMA.dump`. Restore native ke database baru menggunakan `configured backup-restore NAMA.dump appmon_restore_recovery_20261215 --trusted-archive`, dengan writer tetap berhenti dan target baru; pengalihan ke hasil restore native tetap tindakan maintenance eksplisit. Backup native menghasilkan pasangan `.dump` dan `.dump.json` otomatis. Form unggah backup native berbeda dari form NetWatch satu file.

## Upgrade dari paket lama yang memakai private/runtime.env

Jangan langsung menjalankan Compose baru pada volume database lama tanpa mengimpor key lama. Buat backup dengan paket lama dan hentikan worker lama terlebih dahulu; pertahankan nama project dan volume database/backups. Load image baru, lalu impor file runtime.env lama menggunakan job Rust:

```sh
docker compose run --rm --no-deps   -v /PATH/ABSOLUT/private/runtime.env:/input/runtime.env:ro   config-init import-config /input/runtime.env
docker compose up -d --wait
```

Impor memvalidasi konfigurasi, menyalin nilai key/password asli dan menolak volume configuration yang sudah diinisialisasi. Tidak mereset akun. Perintah password bootstrap bukan password akun lama. Jangan menghapus database/key lama untuk mengatasi kegagalan startup; periksa logs config-init/setup/backend. Cadangkan sebelum setiap migration/upgrade. Paket ini tidak menjalankan cutover atau menghentikan NetWatch secara otomatis.
