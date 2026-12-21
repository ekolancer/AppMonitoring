# Pengelolaan secret AppMon

Simpan kredensial deployment dalam volume konfigurasi atau penyimpanan privat operator. `.env.example` berisi template. Git serta konteks build backend dan frontend mengabaikan direktori `private/` dan berkas kredensial umum. Simpan salinan master key lama dalam penyimpanan yang aksesnya terpisah dari arsip database. Catat ID master key dan checkpoint arsip yang memakainya. Pertahankan kunci selama ada arsip yang masih memerlukannya. [Panduan OWASP Secrets Management](https://cheatsheetseries.owasp.org/cheatsheets/Secrets_Management_Cheat_Sheet.html)

| Secret | Lokasi runtime | Rotasi dan kaitannya dengan backup |
| --- | --- | --- |
| Password PostgreSQL | File `db-password` dan kredensial URL di `runtime.env` dalam volume configuration | Ubah password role dengan prompt interaktif `psql \password` saat writer berhenti, lalu samakan kedua file secara privat sebelum restart. `POSTGRES_PASSWORD_FILE` menginisialisasi volume baru. Pemulihan dump memakai password server tujuan. [Dokumentasi psql](https://www.postgresql.org/docs/16/app-psql.html) |
| Kunci tanda tangan JWT | `JWT_SIGNING_KEYS_JSON` dan `JWT_ACTIVE_KID` di `runtime.env` | Tambah kunci aktif, lalu keluarkan kunci lama setelah masa transisi. Sesi dari salinan native dicabut saat restore. |
| Master key konfigurasi | `CONFIG_MASTER_KEY_B64` dan `CONFIG_MASTER_KEY_ID` di `runtime.env` | Bungkus ulang nilai konfigurasi dan seed MFA dalam transaksi. Arsip lama tetap memerlukan master key yang sesuai. |
| Token bot, chat ID, dan secret webhook Telegram | Envelope terenkripsi di `app_config` | Ganti nilai lewat konfigurasi admin lalu sesuaikan webhook di Telegram jika digunakan. Rekey master key mempertahankan nilai yang tersimpan. Setelah restore, tinjau nilai dan status integrasi sebelum mengaktifkan pengiriman. |
| Password akun dan bootstrap admin | Hash password di database serta file privat `initial-admin-password` untuk bootstrap instalasi kosong | Ubah password melalui pengelolaan akun. Perubahan mencabut sesi lama. Setelah password bootstrap diganti, file awal hanya diperlukan bila masih akan dipakai untuk bootstrap database kosong. |
| Seed MFA dan kode pemulihan | Seed terenkripsi dan hash kode pemulihan di database | Reset dengan `mfa-enroll <admin> --reset` bila perangkat hilang atau faktor dicurigai bocor. Restore native menghapus faktor dan kode pada salinan sehingga admin mendaftar ulang. |
| Token ping pemeriksa independen | File capability URL pada `APPMON_HEARTBEAT_URL_FILE` | Ganti file dari pemeriksa, restart backend, pastikan ping baru diterima, lalu cabut URL lama. Kelola file di luar arsip database. |
| Private key TLS | `privkey.pem` pada direktori sertifikat host, dipasang read-only | Ganti pasangan sertifikat dan private key, restart frontend HTTPS, lalu verifikasi chain dan nama DNS. Kelola file di luar arsip database. |
| Kredensial WebShield agent jika dipasang | File API key privat pada agent dan hash di database | Rotasi dari halaman Agent, pasang nilai baru, lalu verifikasi heartbeat. Tinjau dan rotasi kembali jika backup membawa status kredensial agent lama. |

## Identitas enkripsi backup native

Catat recipient publik dan daftar checkpoint yang memakainya. Simpan identitas age dengan akses terbatas di luar volume konfigurasi, backup utama dan salinan. Untuk rotasi, buat keypair baru, ubah recipient deployment, buat dan verifikasi backup baru melalui maintenance. Pertahankan identitas sebelumnya sampai seluruh arsip terkait kedaluwarsa. Lakukan uji pemulihan berkala dari salinan arsip dan salinan kunci yang disimpan terpisah. [Runbook enkripsi dan restore native](DEPLOYMENT.md#enkripsi-backup-native)

## Menyiapkan perubahan

Gunakan project dan file Compose dari deployment yang sedang dipelihara. Siapkan file kandidat dalam direktori privat dengan mode `0600`. Gunakan editor privat atau secret manager untuk memasukkan nilai. Perintah berikut hanya membawa path kandidat, bukan nilai kunci.

```sh
umask 077
mkdir -p private/key-rotation
chmod 700 private/key-rotation
docker compose cp config-init:/run/appmon/credentials/runtime.env private/key-rotation/current.env
chmod 600 private/key-rotation/current.env
cp private/key-rotation/current.env private/key-rotation/next.env
```

`publish-runtime-config` memvalidasi kandidat dan mengganti `runtime.env` secara atomik dengan mode `0600`. Perintah ini mensyaratkan `DATABASE_URL` tetap sama. Kelola perubahan password atau target database sebagai maintenance terpisah. Simpan kandidat sampai startup dan pemeriksaan pascarotasi selesai.

## Rotasi tanda tangan JWT

1. Pada `next.env`, tambahkan kunci acak baru dengan ID baru pada `JWT_SIGNING_KEYS_JSON`, lalu arahkan `JWT_ACTIVE_KID` ke ID tersebut. Pertahankan kunci lama dalam ring untuk memverifikasi sesi yang masih berlaku. Ring mendukung maksimal empat kunci.
2. Publikasikan kandidat dan restart backend. Token yang baru diterbitkan memakai ID baru. AppMon memakai TTL JWT satu jam.
3. Setelah seluruh token yang diterbitkan dengan kunci lama kedaluwarsa, hapus kunci lama dari ring, publikasikan ulang, dan restart backend. Jika kunci diduga bocor, keluarkan langsung dan minta pengguna login ulang.

```sh
docker compose run --rm --no-deps -T -e APPMON_MAINTENANCE=1 \
  -v "$PWD/private/key-rotation:/rotation:ro" \
  config-init publish-runtime-config /rotation/next.env
docker compose restart backend
```

## Rotasi master key konfigurasi

1. Buat backup native dan simpan kunci lama di penyimpanan privat. Pada `next.env`, isi master key baru yang independen dan ID baru. Pertahankan konfigurasi lain dari `current.env`.
2. Hentikan frontend dan backend serta writer tambahan sebelum menjalankan rotasi. `config-key` bekerja pada target eksplisit di `DATABASE_URL` dari file masukan, tanpa mengikuti pointer restore UI. Jika NetWatch sudah mengaktifkan database lain, gunakan salinan `current.env` dan `next.env` untuk perintah database dengan nama database aktif tersebut. Simpan kandidat yang akan dipublikasikan dengan URL dasar deployment tetap sama.
3. Verifikasi kunci lama, jalankan rotasi, lalu verifikasi kunci baru. Cocokkan nama database dan jumlah envelope dari hasil perintah. Jika jumlahnya nol, belum ada envelope yang dapat membuktikan kecocokan kunci. Rotasi memeriksa setiap envelope dan membatalkan seluruh perubahan jika satu envelope gagal dibuka.
4. Publikasikan kandidat yang sudah cocok dengan database dan nyalakan layanan. Periksa readiness, status konfigurasi, dan login MFA.

Rangkaian perintah berikut berlaku ketika URL dasar menunjuk ke database aktif.

```sh
docker compose stop frontend backend
docker compose run --rm --no-deps -T -e APPMON_MAINTENANCE=1 \
  -v "$PWD/private/key-rotation:/rotation:ro" \
  config-init config-key verify /rotation/current.env
docker compose run --rm --no-deps -T -e APPMON_MAINTENANCE=1 \
  -v "$PWD/private/key-rotation:/rotation:ro" \
  config-init config-key rotate /rotation/current.env /rotation/next.env
docker compose run --rm --no-deps -T -e APPMON_MAINTENANCE=1 \
  -v "$PWD/private/key-rotation:/rotation:ro" \
  config-init config-key verify /rotation/next.env
docker compose run --rm --no-deps -T -e APPMON_MAINTENANCE=1 \
  -v "$PWD/private/key-rotation:/rotation:ro" \
  config-init publish-runtime-config /rotation/next.env
docker compose up -d --wait
```

Jika proses terputus antara rotasi database dan publikasi file, pertahankan layanan berhenti. Jalankan kembali `config-key rotate` dengan pasangan file yang sama. Envelope yang sudah memakai kunci baru diperiksa dan dipertahankan. Lanjutkan verifikasi dan publikasi setelahnya. Jika perubahan harus dibalik, jalankan rotasi dari kandidat baru ke file lama sebelum mengembalikan runtime. Gunakan kunci baru lagi bila kunci lama sudah dicabut karena kompromi.

## Memulihkan akses ke backup lama

1. Pilih arsip tepercaya dan pasangan manifest. Gunakan proses [restore native](DEPLOYMENT.md#restore-netwatch-melalui-ui) ke database baru yang terisolasi. Pertahankan database aktif.
2. Buat `archive.env` dan `recovery.env` dengan `DATABASE_URL` yang sama untuk database baru tersebut. Gunakan password server tujuan pada keduanya. Isi master key dan ID periode arsip pada `archive.env`. Isi master key dan ID deployment tujuan pada `recovery.env`.
3. Jalankan `config-key verify /rotation/archive.env` dari container maintenance. Jika master key deployment tujuan berbeda, jalankan `config-key rotate /rotation/archive.env /rotation/recovery.env`, lalu `config-key verify /rotation/recovery.env`. Pakai pola mount privat pada contoh sebelumnya. Kunci arsip dipakai pada database salinan.
4. Jalankan backend pada salinan yang sudah diverifikasi. Ikuti pendaftaran ulang MFA native, periksa histori dan status konfigurasi, lalu tinjau integrasi sebelum cutover.

Arsip dan manifest lama tetap memakai format aslinya. Master key AppMon melindungi envelope konfigurasi dan seed MFA di dalam database; format dump juga memerlukan kontrol penyimpanan karena data database lainnya dapat dibaca dari arsip tepercaya tersebut.
