# Pemisahan role PostgreSQL AppMon

Profil `compose.database-roles.yaml` menambahkan pemisahan kredensial pada Compose utama untuk PostgreSQL 16 dan TimescaleDB. Gunakan database atau cluster yang dikhususkan untuk AppMon. Bootstrap cluster tetap merupakan pekerjaan DBA. Layanan aplikasi memakai tiga login terpisah. [Hak role PostgreSQL 16](https://www.postgresql.org/docs/16/sql-grant.html) · [Restore TimescaleDB](https://docs.timescale.com/self-hosted/latest/backup-and-restore/logical-backup/)

| Role | Pemakaian | Batas |
| --- | --- | --- |
| `appmon_runtime` | API, scheduler, observasi, backup logis, audit dan pembacaan laporan | Akses tabel sesuai operasi, audit tambah saja, ledger migrasi baca saja, dan pemilik dua continuous aggregate yang memerlukan ownership untuk refresh TimescaleDB. Schema aplikasi tidak memberi hak CREATE yang persisten. |
| `appmon_migrator` | Setup, migrasi SQLx, impor offline dan perubahan kebijakan storage | Pemilik objek aplikasi dengan hak CREATE pada schema aplikasi. Role ini tidak dapat membuat database atau role. Credential dipasang pada container setup. |
| `appmon_recovery` | Restore native offline dan worker restore NetWatch | Membuat dan membersihkan database staging. Operasi Timescale yang perlu hak istimewa didelegasikan melalui fungsi tetap pada template restore. Role ini tidak dapat masuk ke database aktif atau menjatuhkannya. |
| `appmon_database_owner` | Kepemilikan database aktif dan salinan yang diserahkan setelah verifikasi | Role NOLOGIN, tanpa membership yang diberikan ke runtime, migrator, atau recovery. |

Worker `recovery` memakai kredensial runtime untuk audit dan kredensial recovery untuk database staging. Backend HTTP hanya menerima kredensial runtime. Status staging, aktivasi, dan pembatalan tetap digunakan oleh UI. Dump native mengecualikan schema kontrol template sehingga fungsi administratif tidak ikut ke arsip aplikasi.

## Menyiapkan profil Compose

Siapkan direktori privat `APPMON_DB_ROLE_DIR` di host. Buat `postgres-password` untuk bootstrap PostgreSQL serta dua file URL `migration-url` dan `recovery-url`. URL recovery menunjuk ke database kontrol `postgres`; URL migrasi menunjuk ke database AppMon dasar. Siapkan `runtime.env` dengan URL yang memakai `appmon_runtime`, kunci AppMon, dan konfigurasi deployment. File URL harus bisa dibaca UID backend 65532 melalui mount read-only. Nilai yang disalin dari deployment lama termasuk master key dan ring JWT.

Untuk upgrade, cadangkan database dan konfigurasi, hentikan writer, dan gunakan volume konfigurasi **baru** untuk salinan yang berisi URL runtime. Pertahankan project Compose serta volume database dan backup yang sudah ada. Password bootstrap PostgreSQL harus cocok dengan instalasi lama. Jika pointer NetWatch sedang aktif, jalankan provisioning terhadap database terpilih dan database awal yang masih dipakai untuk rollback. Simpan konfigurasi lama secara privat untuk rollback deployment.

Tetapkan `APPMON_DB_ROLE_DIR` serta `APPMON_ROLE_CONFIG_VOLUME` pada lingkungan Compose. Jalankan dari root repo:

```sh
docker compose -f compose.yaml -f compose.database-roles.yaml build config-init db
docker compose -f compose.yaml -f compose.database-roles.yaml run --rm --no-deps \
  -v "$APPMON_DB_ROLE_DIR/runtime.env:/input/runtime.env:ro" \
  config-init import-config /input/runtime.env
docker compose -f compose.yaml -f compose.database-roles.yaml up -d --wait db
docker compose -f compose.yaml -f compose.database-roles.yaml exec -T db \
  psql -X -U appmon -d appmon -f - < deploy/production/database/provision-roles.sql
docker compose -f compose.yaml -f compose.database-roles.yaml exec -T db \
  psql -X -U appmon -d appmon_restore_template -f - < deploy/production/database/provision-restore-template.sql
```

Atur password masing-masing role dari terminal privat dengan `\password appmon_runtime`, `\password appmon_migrator`, dan `\password appmon_recovery`. Samakan nilai dengan file URL terkait. Setelah itu jalankan `docker compose -f compose.yaml -f compose.database-roles.yaml up -d --build --wait`. Gabungkan override HTTPS bila instalasi memakainya. Jalankan setup melalui container `setup` setiap ada migrasi baru agar grant runtime diterapkan setelah migrasi. Jika pointer NetWatch aktif saat cutover dan database dasar dipertahankan untuk rollback, jalankan juga `docker compose -f compose.yaml -f compose.database-roles.yaml run --rm -e APPMON_RESTORE_STAGING=1 setup` untuk menyiapkan grant database dasar. Perbarui `backend/src/runtime-grants.sql` bila operasi runtime memerlukan hak tulis ke tabel baru.

Untuk restore native, pakai layanan `maintenance` dari profil ini dan prosedur restore tepercaya yang sama. Untuk restore NetWatch, jalankan layanan `recovery` bersama backend. Pantau status pekerjaan dari UI. Database staging yang berhasil diaktifkan diserahkan ke role NOLOGIN dan akses login recovery dicabut. Pengelolaan storage offline yang memerlukan ownership memakai lane migrasi.

Profil Compose dasar tetap tersedia untuk instalasi yang menggunakan satu kredensial. Lab dan alat Cargo yang menyediakan `DATABASE_URL` langsung dapat memakai profil role PostgreSQL yang sama.
