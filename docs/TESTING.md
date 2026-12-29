# Pengujian

## Pemeriksaan source

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cd frontend/netwatch-ui
npm ci --ignore-scripts
npm run lint:pilot
npm test
npm run build
```

Tes database ignored membutuhkan PostgreSQL/TimescaleDB disposable, TEST_DATABASE_URL dan TEST_IMPORT_DATABASE_URL terpisah; lihat `.github/workflows/ci.yml`. Jangan memakai database produksi. Fixture SLA yang dikompilasi berada di `backend/tests/fixtures`. Laporan lint ditulis ke `artifacts/tests` yang diabaikan Git.

## Lifecycle Compose

Dari root: `node deploy/production/tests/repository-compose-smoke.cjs`. Runner membangun source, menguji login/history, build ulang dan force-recreate container, lalu membandingkan history, file backup, credential/key fingerprint dan volume. Project memakai prefix `appmon-compose-check-`, default port39224; APPMON_TEST_PORT dapat diganti. Nama project produksi ditolak. Hasil JSON default `/tmp/appmon-repository-compose-result.json`; fixture dibiarkan untuk inspeksi dan runner mencetak cleanup khusus project tersebut. Jangan mengganti cleanup dengan project instalasi aktif.

Runner juga memeriksa kesesuaian seluruh versi migrasi SQLx dengan sumber setelah instalasi, build ulang dan pembuatan ulang container. Untuk menguji cache lintas revisi, gunakan dua salinan sumber bertanggal commit dan tag image berbeda dengan cache Cargo yang sama. Terapkan langkah build backend dari Dockerfile yang diuji pada kedua salinan. Uji skema asal pada volume kosong sebelum upgrade. Jika daftar migrasi berbeda, hentikan pengujian sebelum memakai volume lama, periksa revisi dan log kompilasi backend, lalu bangun ulang image dari sumber yang benar. Jangan mengedit tabel migrasi untuk meloloskan pemeriksaan.

## Restore NetWatch melalui UI

Siapkan Docker lokal, Node, Python untuk harness, playwright-core dan Chromium headless. Set `APPMON_UI_TEST_ROOT` ke direktori temporary baru, `APPMON_TEST_BACKUP` ke dump NetWatch tepercaya, dan `PLAYWRIGHT_MODULE`/`PLAYWRIGHT_BROWSERS_PATH` bila diperlukan.

```sh
node deploy/production/tests/setup-compose-fixture.cjs
python3 deploy/production/tests/ui-restore-guards.py
node deploy/production/tests/ui-netwatch-restore.cjs
python3 deploy/production/tests/native-backup-after-ui.py
node deploy/production/tests/native-config-check.cjs
```

Setup membangun source dari Compose root dalam project khusus `appmon-restore-test`, loopback39223, dan menolak existing container/volume. Jangan menjalankan pada instalasi aktif. Semua helper restore memakai namespace fixture ini. Test UI terikat fixture backup15Desember2026, SHA256 `8fc92a15df1491a9ba429a79ab3309ff5e2a776e958a4f07d6565c3107ef42f0`, expected1563984history; dump privat tidak disertakan repository. Sesuaikan ekspektasi secara terverifikasi untuk dataset lain, bukan sekadar mengganti angka agar lulus.

Tes memeriksa arsip buruk tanpa mengganti DB aktif, unggah file asli, verifikasi staging sebelum aktivasi, history sesudah aktivasi, lalu monitoring baru dan backup native. Setelah aktivasi, runner menggunakan sesi fixture bertanda tangan karena password asli backup tidak diketahui; ini bukan pengujian password NetWatch asli. API restore/aktivasi dan data tetap nyata. Drill interruption tersedia melalui `APPMON_LOCAL_FIXTURE_ACK=1 node deploy/production/tests/interrupted-restore-check.cjs` pada fixture yang sama.

HTTP action smoke menggunakan `http-internal-smoke.cjs`, fixture dua host HTTP/TLS pada network `appmon-restore-test_default` dan credential fixture setup. Target `http-smoke-target.py` dijalankan dari image Python khusus tes dengan cert.pem/key.pem self-signed pada mount `/fixture`, network aliases smoke-http.internal dan smoke-two.internal, nama container appmon-http-smoke-target. Set APPMON_HTTP_TEST_ROOT sama dengan APPMON_UI_TEST_ROOT. TLS yang tidak tepercaya harus menghasilkan hasil partial. `http-clipboard-smoke.cjs` menguji fallback clipboard HTTP secara terpisah.

### Drill restore sintetis BE-20

Siapkan image lokal `appmon-repo-backend:local`, `appmon-repo-db:local`, dan `appmon-repo-frontend:local` dari build repository. Untuk menguji image backend lain dari source yang sama, isi `APPMON_RESTORE_FIXTURE_IMAGE`.

```sh
python3 deploy/production/tests/restore-roundtrip-fixture.py
```

Runner membuat nama container acak, jaringan Docker internal, dan direktori sementara. API uji hanya diakses dari dalam container. Arsip NetWatch dibentuk dari skema importer, dua observasi sintetis, dan satu chunk terkompresi. Drill menghentikan proses di tahap pemulihan arsip, memeriksa isolasi target native dan pembersihan staging NetWatch, lalu menguji aktivasi, histori, observasi HTTP baru, dan rollback. Runner membersihkan resource yang dibuatnya.

Credential/screenshot/laporan disimpan lokal; jangan commit secret. Setelah inspeksi, bersihkan hanya container target, project appmon-restore-test dan direktori temporary milik tes. Jangan memakai cleanup terhadap project lain.

### Drill shutdown dan pemulihan lease BE-21

Gunakan image lokal yang sama dengan drill restore sintetis. Runner membuat PostgreSQL/TimescaleDB, backend, dan target HTTP pada jaringan Docker internal yang dibuat khusus untuk pengujian.

```sh
python3 -B deploy/production/tests/worker-restart-fixture.py
```

Target HTTP menahan respons sampai runner memastikan pemeriksaan masih aktif dan job memegang lease. Runner menguji `SIGTERM` dan `SIGKILL` secara terpisah, memulai ulang backend sebelum lease habis, lalu menunggu lease 45 detik kedaluwarsa melalui waktu PostgreSQL. Tes memeriksa dua klaim dengan token lease berbeda, satu pemulihan, satu baris history, dan satu baris ledger per job. Pengiriman ulang dengan idempotency key yang sama tetap menunjuk ke job semula. Restart tambahan memeriksa bahwa kedua hasil tetap tersimpan.

### Drill log dan metrik BE-22

```sh
python3 -B deploy/production/tests/monitoring-trace-fixture.py
```

Drill memakai image lokal dan isolasi yang sama dengan BE-20. Target fixture beralih dari HTTP 503 ke 200 agar pembukaan dan pemulihan incident dapat dicocokkan dengan request, job, serta history yang benar-benar tersimpan. Runner juga menguji batch, replay idempoten, pemeriksaan terjadwal, penghitung Prometheus, dan ketiadaan nilai header atau query sensitif dalam log.

### Drill heartbeat BE-23

Gunakan image lokal untuk fixture BE-20 dan `python:3.12-slim-bookworm`. Runner memerlukan OpenSSL untuk membuat CA dan sertifikat TLS fixture sementara.

```sh
python3 -B deploy/production/tests/heartbeat-outage-fixture.py
```

Drill menolak sertifikat yang belum dipercaya, menerima heartbeat HTTPS dengan CA fixture, lalu menghentikan seluruh grup layanan AppMon fixture. Pemeriksa di container terpisah tetap hidup dan mengirim satu webhook outage ke penerima uji. Setelah AppMon kembali siap, pemeriksa mengirim satu webhook pemulihan. Ini mensimulasikan kehilangan seluruh sumber heartbeat pada satu host Docker untuk pengujian, dengan interval kirim 5 detik dan ambang outage 12 detik.

### Drill proyeksi penyimpanan BE-24

```sh
python3 -B deploy/production/tests/storage-forecast-fixture.py
```

Runner membuat database dan arsip backup sintetis di lingkungan terisolasi. Setelah menguji status satu sampel, runner menambahkan riwayat sintetis lalu memulai ulang backend. Verifikasi mencakup pemakaian ulang sampel persisten, pembaruan slot UTC yang sama, sumber yang diisolasi menurut identitas, pembersihan sampel lama, serta respons berbeda untuk seri yang cukup dan kurang sampel.

### Drill HTTPS internal SEC-01

Siapkan image frontend dari Dockerfile repository, image fixture backend dan database untuk BE-20, serta `python:3.12-slim-bookworm` dan OpenSSL lokal. Jalankan:

```sh
python3 -B deploy/production/tests/https-fixture.py
```

Runner memakai CA dan arsip NetWatch sintetis di jaringan Docker internal. Tes mencakup verifikasi chain dan nama DNS, redirect HTTP ke nama tetap, penolakan POST melalui HTTP, login dan otorisasi API melalui HTTPS, unggahan NetWatch sampai histori staging terverifikasi, serta frame SSE dan delta aktual melalui Nginx. Runner juga memeriksa mode HTTP dasar. Gunakan `APPMON_HTTPS_FIXTURE_IMAGE` untuk menguji tag frontend lain dari source yang sama.

### MFA per akun SEC-02

Gunakan PostgreSQL atau TimescaleDB khusus pengujian untuk `TEST_DATABASE_URL`. Tes integrasi membuat schema sementara.

```sh
cargo test --locked -p app-mon-backend --test auth_phase3 -- --ignored --test-threads=1
```

Uji akun admin dan pengguna biasa tanpa MFA, penolakan konfirmasi dari sesi lain, kode salah, aktivasi TOTP, penonaktifan, pencabutan sesi, penolakan replay, konsumsi paralel kode pemulihan dan reset operator. Periksa juga bahwa restore native menghapus kode lama dan menuntut pendaftaran ulang untuk akun yang memiliki faktor sebelum pemulihan.

Untuk uji browser, gunakan image kandidat pada `APPMON_COMPOSE_FIXTURE_BACKEND`, `APPMON_COMPOSE_FIXTURE_FRONTEND` dan `APPMON_COMPOSE_FIXTURE_DATABASE`, serta Playwright dan Chromium lokal. Untuk uji upgrade gunakan tag backend lama yang berbeda dalam `APPMON_MFA_PREVIOUS_BACKEND`. Fixture membuat project dan volume sementara.

```sh
python3 -B deploy/production/tests/mfa-browser-fixture.py
python3 -B deploy/production/tests/mfa-upgrade-fixture.py
python3 -B deploy/production/tests/phase2-browser-fixture.py
```

### Sesi dan autentikasi ulang SEC-03

Jalankan matriks autentikasi `auth_phase3` dengan database `phase3_` disposable seperti pada bagian SEC-02. Tes sesi membuat beberapa login, memeriksa pemisahan riwayat antar akun, dan memajukan waktu kedaluwarsa sesi serta verifikasi ulang dengan timestamp fixture. Tes juga memeriksa bahwa persetujuan satu sesi tidak berlaku pada sesi lain, keluar biasa hanya mencabut satu sesi, dan pencabutan seluruh sesi tetap mengizinkan login baru.

Ulangi drill restore dengan backend SEC-03. Periksa aktivasi NetWatch ditolak sebelum autentikasi ulang, lalu berhasil sesudahnya. Drill juga memeriksa sesi pada salinan native sudah dicabut. Di browser, buka **Sesi saya**, jalankan **Keluar dari semua perangkat**, uji kredensial salah, lalu verifikasi kredensial benar mengembalikan pengguna ke halaman login.

### Matriks hak akses dan impor SEC-04

Gunakan `TEST_DATABASE_URL` dan `TEST_IMPORT_DATABASE_URL` pada dua database `phase3_` disposable yang terpisah.

```sh
cargo test --locked -p app-mon-backend --test api_boundary_phase3
cargo test --locked -p app-mon-backend --test auth_phase3 -- --ignored --test-threads=1
cargo test --locked -p app-mon-backend --test importer -- --include-ignored --test-threads=1
```

Matriks API memeriksa bahwa kedua role lama dapat membaca monitoring dan insiden, sementara Operator ditolak saat mengubah domain, menjalankan pemeriksaan, mengelola alert, mengakses backup, atau mengubah konfigurasi dan akun. Tes impor memeriksa penolakan pemetaan yang memperluas hak, status nonaktif setelah impor, dan perilaku transaksi saat impor gagal.

Ulangi drill restore native dan NetWatch dengan backend SEC-04. Arsip sintetis berisi Administrator, Operator, akun nonaktif, dan akun dengan role tak dikenal. Setelah aktivasi, Operator dapat membaca histori dan ditolak di endpoint administratif. Akun nonaktif atau tak dikenal gagal login. Di browser, bandingkan bilah atas, navigasi, pencarian perintah, manajemen domain, dan kontrol pemindaian keamanan antara kedua role.

### Audit administratif SEC-05

Jalankan suite `auth_phase3` dan `config_domains` pada database TimescaleDB disposable. Uji memeriksa aktor, objek, timestamp, perubahan dan hasil. Trigger fixture menolak penulisan catatan sukses untuk memastikan perubahan akun dan network policy ikut di-rollback. Uji juga memeriksa penolakan tanpa nilai kata sandi, hash, token, nama host, atau CIDR pada audit yang baru.

```sh
cargo test --locked -p app-mon-backend --test auth_phase3 --test config_domains -- --ignored --test-threads=1
APPMON_RESTORE_FIXTURE_REQUIRE_AUDIT=1 python3 -B deploy/production/tests/restore-roundtrip-fixture.py
```

Gunakan image backend SEC-05 untuk drill. Runner memeriksa percobaan native yang terinterupsi, arsip yang tidak tersedia, hasil restore native yang terverifikasi, serta NetWatch yang terinterupsi, dibatalkan atau diaktifkan. Pemeriksaan mencocokkan ID operasi dan memindai seluruh baris audit fixture untuk nilai sintetis seperti password, token sesi, nama file unggahan, isi request, dan CIDR.

### Rotasi secret dan backup lama SEC-06

Gunakan image backend SEC-06 dan image fixture PostgreSQL serta frontend yang dipakai drill BE-20. Runner membuat jaringan internal Docker, database disposable, volume konfigurasi, dan file privat sementara. Jalankan:

```sh
APPMON_RESTORE_FIXTURE_IMAGE=appmon-sec06:local python3 -B deploy/production/tests/secret-rotation-fixture.py
```

Runner memeriksa penolakan file kandidat yang terbuka, rollback saat envelope MFA gagal, retry rotasi, tanda tangan JWT dalam masa transisi dan setelah pencabutan, login MFA yang tetap berfungsi, serta pemulihan arsip sebelum rotasi dengan kunci asal. Pemulihan diverifikasi melalui histori dan status secret pada database salinan. Runner memeriksa keluaran perintah dan log terhadap nilai sintetis.

### Network policy SEC-07

```sh
cargo test --locked -p app-mon-backend --lib network::tests
APPMON_RESTORE_FIXTURE_IMAGE=appmon-sec07:local APPMON_RESTORE_FIXTURE_REQUIRE_NETWORK_POLICY=1 python3 -B deploy/production/tests/restore-roundtrip-fixture.py
```

Tes Rust memakai resolver sintetis dan listener lokal untuk memeriksa seluruh jawaban DNS, izin host yang lebih spesifik daripada suffix, redirect yang mengubah host atau port, endpoint HTTPS tambahan, serta probe diagnostik yang hanya membaca sertifikat. Tes memeriksa bahwa tujuan yang ditolak tidak mencapai tahap dial. Drill Docker memakai DNS jaringan internal untuk memverifikasi penolakan tanpa izin, CIDR yang tidak cocok walau ada izin suffix, dan port tambahan yang tidak diizinkan. Setelah aturan yang tepat dipasang, observasi monitoring baru harus tersimpan.

### Rate limit SEC-08

Bangun image backend dan frontend dari source SEC-08. Untuk drill, pakai image Docker TimescaleDB dan klien Python sintetis seperti drill HTTPS.

```sh
APPMON_RESTORE_FIXTURE_IMAGE=appmon-sec08:local APPMON_RATE_FRONTEND_IMAGE=appmon-sec08-frontend:local python3 -B deploy/production/tests/rate-limit-fixture.py
```

Runner menghabiskan kuota pemeriksaan manual, menguji replay idempotent, lalu mengamati satu hasil scheduler baru dan membaca status job serta dashboard. Pengujian juga menghabiskan kuota diagnostik dengan domain yang tidak terdaftar, menguji pembatas laporan dan unggahan, serta memverifikasi respons 429 dengan `Retry-After`. Dua klien di jaringan internal Docker memeriksa isolasi batas login di Nginx dan polling setelah penolakan. Tes Rust memeriksa jendela, kuota berbobot, batas agregat, serta bahwa penolakan `OPERATION_BUSY` terjadi sebelum kuota dikurangi.

### Pemisahan role database SEC-09

```sh
docker compose build backend db frontend
python3 -B deploy/production/tests/database-role-fixture.py
```

Drill memulai PostgreSQL disposable, memindahkan objek dari pemilik lama, lalu mencoba operasi dengan login runtime, migrator dan recovery. Pengujian memeriksa DDL terlarang, pembacaan ledger migrasi, pembatasan audit, monitoring, refresh, backup, dan pemulihan native serta NetWatch. Drill NetWatch mencakup penghentian worker saat `pg_restore` berjalan, pembersihan staging setelah restart, pembatalan hasil staging, aktivasi histori terkompresi, dan observasi baru setelah aktivasi.

### Header keamanan HTTP dan HSTS SEC-10

Gunakan prasyarat yang sama dengan [drill HTTPS SEC-01](#drill-https-internal-sec-01). Uji browser juga memerlukan Node, Playwright Core, Chromium, curl dan Python dengan dukungan TLS 1.3 pada host. Pada ketiga mode HSTS, [klien host](../deploy/production/tests/https-device.py) memakai port loopback sementara untuk memeriksa penolakan CA asing, validasi CA sintetis, SAN, TLS 1.2 dan 1.3, serta redirect GET dan HEAD. [Verifikasi instalasi nyata](DEPLOYMENT.md#pemeriksaan-dari-perangkat-pengguna) memakai DNS dan kepercayaan bawaan tanpa pemetaan loopback.

```sh
docker compose build frontend backend db
python3 -B deploy/production/tests/https-fixture.py
APPMON_HTTPS_BROWSER=1 PLAYWRIGHT_MODULE=/jalur/ke/playwright-core \
  CHROME_EXECUTABLE=/jalur/ke/chromium python3 -B deploy/production/tests/https-fixture.py
```

Fixture memeriksa TLS dengan CA sintetis dan menolak sertifikat yang tidak dipercaya atau nama DNS yang salah. Respons halaman, aset immutable, SSE, API, redirect, 401, 404, 421, 426, dan 429 diperiksa. Fixture menyelesaikan login dan unggahan NetWatch sebelum menyalakan HSTS, lalu memeriksa mode aktif dan penghapusan serta memastikan semua respons HTTP tetap tanpa HSTS. Uji Chromium opsional memakai pin sertifikat fixture dan menguji login MFA, SSE dashboard, serta unduhan PDF dengan CSP aktif. Permintaan stylesheet Google Fonts memakai respons sintetis agar pengujian dapat berjalan tanpa akses internet.

### Enkripsi dan pemulihan backup SEC-13

```sh
docker compose build backend db frontend
python3 -B deploy/production/tests/encrypted-backup-fixture.py
```

Fixture memakai identitas age sintetis yang dimount read-only pada maintenance. Drill memeriksa ciphertext dan salinan di volume lain, penolakan kunci hilang, salah dan tersimpan bersama arsip, serta perubahan ciphertext dengan checksum manifest yang sudah dihitung ulang. Penolakan diverifikasi sebelum database target dibuat. Drill juga memulihkan backup lama, mengenkripsi ulang unggahan native lama saat diterima, dan membuka salinan yang telah lolos verifikasi tabel serta sequence dengan kunci benar.

### Penyamaran keluaran SEC-14

```sh
docker compose build frontend backend db
python3 -B deploy/production/tests/redaction-fixture.py
cargo test --locked -p app-mon-backend --lib
```

Gunakan nilai sintetis pada path, query, header, autentikasi agent, alasan triage, bukti baru dan historis, serta statement PostgreSQL yang gagal. Drill memeriksa log, row audit, API incident/histori, dan PDF. Tes backend memeriksa masker struktural, redaksi pesan notifikasi sebelum pengiriman, serta sink HTTP lokal tanpa menghubungi Telegram.

### Pemantauan dependensi SEC-11

Jalankan perintah dari root repository. Siapkan Docker dan Python. Gunakan direktori laporan lokal di luar repository.

```sh
actionlint .github/workflows/dependency-monitor.yml
python3 -B -m unittest discover -s deploy/ci -p 'test_*.py'
bash deploy/ci/scan-dependencies.sh rust /tmp/appmon-dependencies
bash deploy/ci/scan-dependencies.sh npm /tmp/appmon-dependencies
docker build --platform linux/amd64 -t appmon-scan:backend .
bash deploy/ci/check-runtime-image.sh backend appmon-scan:backend
bash deploy/ci/scan-dependencies.sh image /tmp/appmon-dependencies/backend appmon-scan:backend
```

Workflow menggunakan helper yang sama untuk backend, frontend, database, dan agent. Lihat [prioritas dan hasil regresi baseline](DEPENDENCY-MONITORING.md).

### Isolasi container dan lifecycle Compose SEC-12

```sh
docker compose build backend db frontend
python3 -B deploy/production/tests/compose-isolation-fixture.py
python3 -B deploy/production/tests/compose-isolation-fixture.py --roles
```

Fixture membuat project dan volume khusus tes dengan nama acak serta port frontend yang hanya di-bind ke loopback. Runner menghapus sumber daya fixture setelah selesai. Pemeriksaan mencakup UID dan capability proses, no-new-privileges, batas cgroup, mount efektif, percobaan tulis ke root filesystem, dan recreate sambil mempertahankan credential serta histori. Runner memverifikasi arsip native sebelum restore, mengaktifkan hasil impor NetWatch dengan histori terkompresi, lalu menjalankan setup kembali saat database hasil restore dipilih. Untuk uji update, opsi `--previous-compose /jalur/ke/compose-lama.yaml` memulai instalasi dasar dengan Compose lama lalu mengganti container dengan opsi `--renew-anon-volumes` pada project yang sama.

### Verifikasi penutup Fase 2

Jalankan tes `auth_phase3`, `config_domains`, dan `importer` pada database TimescaleDB terisolasi seperti pada SEC-02, SEC-04, dan SEC-05. Atur `TEST_DATABASE_URL` dan `TEST_IMPORT_DATABASE_URL` ke dua database uji berbeda dengan awalan `phase3_`. Database impor harus kosong. Gunakan checkout bersih atau `git archive` ketika menyalin sumber ke container agar metadata macOS `._*` tidak terbaca sebagai migrasi SQL.

```sh
cargo +1.100.0 test --locked -p app-mon-backend --test auth_phase3 --test config_domains --test importer -- --include-ignored --test-threads=1
(cd frontend/netwatch-ui && npm test)
```

Gunakan image runtime dari source yang sama untuk drill berikut:

```sh
docker compose build backend db frontend
PLAYWRIGHT_MODULE=/jalur/ke/playwright-core CHROME_EXECUTABLE=/jalur/ke/chromium \
  python3 -B deploy/production/tests/phase2-browser-fixture.py
APPMON_RESTORE_FIXTURE_REQUIRE_AUDIT=1 APPMON_RESTORE_FIXTURE_REQUIRE_NETWORK_POLICY=1 \
  python3 -B deploy/production/tests/restore-roundtrip-fixture.py
python3 -B deploy/production/tests/secret-rotation-fixture.py
python3 -B deploy/production/tests/encrypted-backup-fixture.py
python3 -B deploy/production/tests/redaction-fixture.py
```

Browser memakai frontend dan backend Compose yang nyata dengan akun sintetis. Uji membandingkan menu Administrator dan Operator, menguji izin API di balik kontrol UI, mencoba autentikasi ulang dengan kata sandi salah, mencabut dua sesi admin, dan menolak penggunaan ulang kode pemulihan MFA. Runner juga memeriksa audit pencabutan sesi. Drill NetWatch memverifikasi login Operator impor, penolakan endpoint administratif, serta akun nonaktif dan role tak dikenal. Drill rotasi memulihkan backup native yang dibuat dengan kunci lama. Drill redaksi memeriksa audit, log, dan PDF dengan penanda sintetis.

### Verifikasi penutup Fase 3

Gunakan TimescaleDB disposable berawalan `phase3_` melalui `TEST_DATABASE_URL`. Siapkan sertifikat dan kunci TLS sekali pakai sesuai [Baseline BE-01](OFI-BE-01-BASELINE.md#menjalankan-ulang). Batasi worker dan database masing-masing 2 vCPU. Biarkan `APPMON_BASELINE_SECONDS` kosong agar setiap skenario berjalan 30 detik. Jalankan tes berurutan tanpa beban uji lain selama pengukuran.

```sh
cargo +1.100.0 test --locked -p app-mon-backend --lib scheduler_phase3_endpoint_capacity_and_legacy_upgrade -- --ignored --nocapture --test-threads=1
cargo +1.100.0 test --locked -p app-mon-backend --lib --test monitoring --test config_domains --test history --test api_boundary_phase3 -- --test-threads=1
cargo +1.100.0 test --locked -p app-mon-backend --test monitoring --test config_domains --test history --test api_boundary_phase3 -- --ignored --test-threads=1
cargo +1.100.0 test --locked -p app-mon-backend --lib monitoring::pipeline:: -- --ignored --test-threads=1
cargo +1.100.0 test --locked -p app-mon-backend --lib -- --ignored alerts::digest_tests:: queued_ssl_digest_uses_renewed_expiry_or_is_cancelled history::tests:: --test-threads=1
(cd frontend/netwatch-ui && npm test && npm run build)
```

Cocokkan `BASELINE_RESULT` dan `PHASE3_ENDPOINT_CAPACITY` per profil. Hitung domain unik dari `domains_observed`. Nilai `completed` mencakup pemeriksaan ulang serta domain lama tanpa endpoint. Hanya observasi domain yang dikonfigurasi dengan tiga endpoint masuk penghitungan `endpoint_passed`. Pastikan `all_valid` benar dan tes lulus hingga pemeriksaan histori serta profil domain lama selesai.

### Verifikasi penutup Fase 4

Gunakan TimescaleDB disposable dengan nama database berawalan `phase3_` melalui `TEST_DATABASE_URL`. Tes kompatibilitas alert lama mewajibkan host `127.0.0.1` atau `localhost`. Di Docker, jalankan biner tes yang sudah dikompilasi dalam namespace jaringan database uji dengan `--network container:<nama-container-db-uji>` dan gunakan URL loopback. Siapkan dependensi sebelum memutus akses jaringan eksternal. Seluruh pengiriman menggunakan penerima simulasi tanpa token atau tujuan Telegram aktif. Tes insiden lintas fase berada di target `alerts_phase5`.

```sh
cargo +1.100.0 fmt --all -- --check
cargo +1.100.0 test --locked -p app-mon-backend --lib --test alerts_phase5 -- --test-threads=1
cargo +1.100.0 test --locked -p app-mon-backend --lib -- --ignored alert_delivery:: alert_jobs:: alerts:: incidents:: --test-threads=1
cargo +1.100.0 test --locked -p app-mon-backend --test alerts_phase5 -- --ignored --test-threads=1
(cd frontend/netwatch-ui && npm test)
```

- Cocokkan urutan observasi dengan jumlah insiden, waktu kegagalan pertama dan konfirmasi. Periksa bukti setelah pemulihan, flapping sampai stabil dan reset konfirmasi pemulihan ketika pemeriksaan gagal lagi.
- Untuk gangguan berkorelasi, periksa tautan setiap anggota serta pemisahan domain dengan status berbeda atau di luar jendela. Bandingkan pesan sebelum dan sesudah retry. Simulasikan restart sebelum pengiriman dan sesudah penerimaan yang belum terkonfirmasi.
- Periksa histori selama mute secara terpisah dari perhitungan SLA. Saat maintenance berakhir dengan insiden terbuka, pastikan dua proses peringkasan hanya menghasilkan satu ringkasan. Verifikasi pengiriman pesan tertunda, tanda terima tersimpan dan tidak ada klaim ulang ketika antrean siap.

### Verifikasi penutup Fase 5

Gunakan Rust 1.100.0 dan TimescaleDB disposable dengan `TEST_DATABASE_URL` pada loopback, nama database berawalan `phase3_`, dan izin membuat database sumber serta tujuan sintetis untuk `migration_shadow`. Isolasi jaringan setelah dependensi siap. Gunakan penerima notifikasi simulasi. Buat direktori baru yang dapat ditulis tes backend dan dibaca runner Chromium. Jika pengujian berjalan di dua container atau mesin berbeda, salin hanya artefak sintetis dari eksekusi yang sama.

```sh
export APP_MON_PHASE5_FIXTURE_OUTPUT="$(mktemp -d)"
cargo +1.100.0 test --locked -p app-mon-backend --lib -- --test-threads=1
cargo +1.100.0 test --locked -p app-mon-backend --lib -- --ignored analytics:: reports:: alert_delivery:: alerts::digest_tests:: --test-threads=1
cargo +1.100.0 test --locked -p app-mon-backend --test alerts_phase5 --test migration_shadow -- --ignored --test-threads=1
(cd frontend/netwatch-ui && npm run lint:pilot && npm test && npm run build)
PLAYWRIGHT_MODULE=/jalur/ke/playwright-core CHROME_EXECUTABLE=/jalur/ke/chromium \
  node deploy/production/tests/phase5-sla-browser.cjs "$APP_MON_PHASE5_FIXTURE_OUTPUT"
```

Jalankan seluruh target `alerts_phase5` agar `phase5_sla_reconciles_netwatch_and_runtime_history_with_pdf` menghasilkan daftar, detail, `sla.pdf` dan `sla-domain.pdf`, serta `application_performance_pdf_reuses_percentiles_and_marks_important_changes` menghasilkan `performance.pdf`. Runner menghitung ulang metrik dari jadwal fixture November WIB, menyajikan respons API tersebut ke halaman React dan membandingkan byte unduhan sesuai cakupan. PDF ringkas `include=sla` diperiksa terpisah di Rust.

Periksa juga periode tanpa sampel acknowledge di `monthly_repair_and_acknowledgement_metrics_use_explicit_period_boundaries`. Nilai MTTA harus null dengan jumlah sampel nol. Jangan menyamakan persentase cakupan 0% dengan availability 0%.

### Verifikasi penutup Fase 6

Dari `frontend/netwatch-ui`, gunakan Chrome lokal, dependensi frontend dan riwayat Git yang memuat `5b6f76f` serta `2d8e066`. Runner memakai HTTP sintetis pada loopback dan profil Chrome sementara. Jika Playwright tidak tersedia di proyek, arahkan `PLAYWRIGHT_MODULE` ke berkas modul ESM seperti `playwright-core/index.mjs`.

```sh
npm run lint:pilot
npm test
npm run build
node scripts/phase6-dashboard.mjs
```

- Opsi `--ui` menjalankan matriks kosong, 16 dan 1.000 domain. Cocokkan delapan kartu dengan seluruh halaman tabel dan label teks. Saat HTTP 503, periksa kode HTTP terakhir pada baris yang terlihat dan pesan filter dijeda. Pastikan filter kembali aktif setelah pemulihan. Selama 61 detik tersembunyi, hanya pemeriksaan sesi boleh membuat request baru. Frame SSE tetap dihitung sebagai byte. Pastikan ringkasan diminta kembali saat tab aktif.
- Opsi `--measure` menjalankan tiga versi tampilan List secara bersamaan, masing-masing satu tab berisi 1.000 domain. Tanpa opsi, kedua bagian dijalankan berurutan. Pisahkan tiga detik awal dari 60 detik aktif dan kirim revisi massal pada detik ke-28. Hitung penurunan dengan rumus `100 × (1 − aktif_sekarang / aktif_5b6f76f)`. Ambang 60% berlaku untuk jumlah request aktif. Catat juga byte respons, umur observasi dan jeda penerimaan revisi. Jangan menjumlahkan trafik tiga tab.
- Gunakan keluaran JSON tiap versi. Bandingkan daftar rute dalam `active.counts` untuk menjelaskan selisih. Byte mencakup header respons, 304 dan frame SSE tanpa kompresi. Nilai `frameBytes` sudah termasuk dalam `bytes`. Jangan menjumlahkannya lagi. Waktu dicatat saat penulisan, sedangkan selisih `socket.bytesWritten` dibaca pada `process.nextTick` setelah Node mengeluarkan buffer. Pada koneksi stabil dengan enam heartbeat dan satu revisi, hitungan pembanding untuk frame setelah pembukaan stream adalah 6 × 18 + 75 = 183 byte termasuk pembingkaian HTTP. Aset statis tidak dihitung. Respons versi terbaru memuat 16 sampel latensi dan grade keamanan per domain. Pengukuran ini tidak mewakili latensi backend produksi.

## Agent

`agent/tests/packaging-check.py`, `resource-check.py`, `linux-package-check.py` dan `integration-check.py` adalah runner aktif, bukan dokumen arsip. Image verifikasi memasang Python/systemd untuk tes; image produksi agent tetap terpisah. CI membangun agent dan menjalankan pemeriksaan Linux/Hub nyata. Compose pada `deploy/tests/compose.integration.yaml` hanya fixture tes, bukan entry point deployment.

### Ukuran JavaScript frontend

Dari `frontend/netwatch-ui`, jalankan `npm run build -- --manifest && node scripts/check-bundle.mjs`. Pemeriksaan gagal jika satu berkas JavaScript melebihi 500.000 byte setelah minifikasi. Perhitungan login dan dashboard mengikuti impor statis manifest dan menghitung dependensi bersama satu kali. Gzip memakai Node zlib per berkas.

- [x] Build produksi sebelum dan sesudah pemisahan 11 halaman dan 3 dialog diuji dengan Vite yang sama. Berkas terbesar turun dari 1.244.610 menjadi 316.918 byte. Login memuat 344.801 byte dan login sampai dashboard 822.954 byte. Total semua fitur naik menjadi 1.264.763 byte.
- [x] Chrome dengan API simulasi memuat login dan dashboard kosong, memeriksa ekspor 14 modul dinamis, lalu menguji navigasi kembali ke dashboard saat unduhan modul Bantuan gagal. Uji ini tidak mencakup semua interaksi tiap halaman atau waktu muat jaringan produksi.

### Waktu muat dengan Docker lokal

- [x] Ukur kedua build dengan backend Rust dan database Docker yang sama tanpa simulasi API. Periksa respons login, status, ringkasan hasil dan daftar domain serta tampilan baris domain dari database.
- [x] Formulir login tampil lebih cepat pada 10 dari 10 pasangan.
- [x] Percepatan dashboard setelah submit terverifikasi pada uji ulang terhadap build asli di bagian verifikasi regresi. Uji awal di bawah hanya mencatat 1 dari 10 pasangan lebih cepat.

Gunakan dua direktori dist produksi dengan dependensi yang sama. Dari root repo, jalankan `python3 deploy/production/tests/bundle-timing.py /path/before/dist /path/after/dist` dengan Docker Compose, Python 3.10+, Node, PLAYWRIGHT_MODULE dan CHROME_EXECUTABLE. Fixture menyajikan dua HTML dan aset ber-hash melalui satu Nginx. Compose menggunakan proyek dan volume sementara. Pengujian memakai APPMON_COMPOSE_FIXTURE_BACKEND=appmon-mfatest:backend, APPMON_COMPOSE_FIXTURE_DATABASE=appmon-rsafix-db:local dan frontend appmon-repo-frontend:local. Database berisi 50 domain uji tanpa pemantauan aktif dengan satu observasi per domain.

Chrome 159 headless, 1440 × 900, konteks baru per percobaan, font eksternal diblokir. Satu pasangan pemanasan dikeluarkan. Urutan bergantian, jeda 6,1 detik, batas login tetap aktif. Percobaan awal yang terkena 429 tidak dihitung. Sebelum memakai index-DgW0LkQO.js dan sesudah memakai index-CdvRxceh.js. Build akhir memuat kode dashboard paralel dengan autentikasi. Login memerlukan 344.928 byte JS dan kumulatif sampai dashboard 823.081 byte, total semua fitur 1.264.890 byte. Terdapat 25 permintaan skrip hingga dashboard dibanding satu sebelumnya.

| Pengukuran dalam ms | Median awal | Median akhir | P90 awal | P90 akhir |
|---|---:|---:|---:|---:|
| Navigasi sampai kolom kata sandi terlihat | 77,1 | 52,5 | 80,6 | 57,8 |
| Submit sampai tombol favorit domain pertama tampil | 298,8 | 321,3 | 321,8 | 336,0 |
| Jumlah per percobaan tanpa waktu mengisi formulir | 377,2 | 376,3 | 397,0 | 399,0 |

Waktu tampil menggunakan frame berikutnya setelah elemen memiliki ukuran. Median respons autentikasi sejak submit berubah dari 233,2 menjadi 247,2 ms dan ringkasan hasil dari 261,2 menjadi 284,3 ms. Pengukuran lokal ini tidak mengisolasi penyebab selisih atau menunjukkan percepatan total yang meyakinkan. Data mentah lokal tersimpan di `artifacts/tests/frontend-bundle/docker.jsonl`.

### Verifikasi regresi dashboard setelah login

Skrip `deploy/production/tests/bundle-timing.py` kini memeriksa nama berkas JS utama dari kedua HTML sehingga dua build dengan pemisahan modul dapat dibandingkan. Gunakan prosedur Docker di atas dengan 50 domain, 10 pasangan setelah pemanasan dan Chrome 159. Setiap pasangan memakai backend, Nginx, database dan batas login yang sama. Waktu dihitung dari event submit hingga frame setelah tombol favorit pertama terlihat.

- [x] Terhadap build terpisah `index-CdvRxceh.js` dari `ea44bae`, median dashboard build `index-De82WW1p.js` turun 5,1% pada uji lokal. Sebanyak 7 dari 10 pasangan lebih cepat. P90 hampir sama.
- [x] Fixture memeriksa respons login, daftar domain, status dan hasil monitoring. Tidak ada permintaan monitoring yang tercatat sebelum respons autentikasi selesai. Jumlah skrip tetap 25 dan ukuran terbesar 316.918 byte.

| Interval dalam ms | Median sebelum | Median sesudah | P90 sebelum | P90 sesudah |
|---|---:|---:|---:|---:|
| Navigasi sampai formulir login | 53,9 | 53,1 | 59,9 | 65,4 |
| Submit sampai permintaan login mulai dikirim | 4,8 | 0,5 | 5,6 | 0,5 |
| Respons login sampai baris domain | 70,8 | 67,2 | 88,0 | 74,2 |
| Submit sampai baris domain | 324,4 | 308,0 | 333,7 | 332,9 |
| Navigasi sampai baris domain termasuk pengisian otomatis | 436,5 | 426,9 | 467,5 | 460,6 |

Saat fokus masuk ke kata sandi, browser mulai mengunduh kode statis dashboard meski pengguna mungkin membatalkan login. Unduhan JS terakhir pada median bergeser dari 5,9 ms setelah submit menjadi 30,3 ms sebelumnya. Untuk pengisian otomatis tanpa fokus, aplikasi mengirim login dahulu. React memakai komponen yang sudah siap dan memulai permintaan awal monitoring sebelum efek pasif. Hasil ini mengukur perubahan gabungan. Data lokal ada di `artifacts/tests/dashboard-regression/docker.jsonl`.

**Pembanding sebelum pemisahan modul** memakai rangkaian Docker terpisah dengan prosedur sama. Terhadap `index-DgW0LkQO.js`, median submit hingga baris domain turun dari 314,6 menjadi 300,9 ms (4,4%, 8 dari 10 pasangan lebih cepat). P90 turun dari 331,6 menjadi 305,6 ms. Median formulir login turun dari 75,8 menjadi 47,5 ms dan navigasi sampai baris domain termasuk pengisian otomatis dari 458,5 menjadi 417,0 ms. Data tersimpan di `artifacts/tests/dashboard-regression/original.jsonl`. Bandingkan hanya dalam tiap rangkaian karena waktu autentikasi dan beban mesin bervariasi. Hasil ini berlaku untuk Docker lokal.

### Jumlah permintaan JavaScript dashboard

- [x] Chrome meminta 7 skrip saat login dan 25 sampai dashboard pada build `index-De82WW1p.js`. Pada build `index-BYPNw9fU.js` jumlahnya 2 dan 7. Semua daftar berkas cocok dengan manifest tanpa duplikasi pada 10 pasangan dan satu pasangan pemanasan.
- [x] Jalankan `npm run build -- --manifest && node scripts/check-bundle.mjs` dari `frontend/netwatch-ui`. Pemeriksaan menolak build lama dengan 25 skrip dan menerima build baru. Anggaran lokal adalah 7 skrip kumulatif, pemuatan dashboard terpisah dari login dan maksimum 500.000 byte per berkas JS. Berkas terbesar saat ini 343.117 byte.

Pengukuran mengikuti prosedur Docker di atas dengan backend Rust, database berisi 50 domain, Chrome 159 dan cache baru. Fixture membaca nama skrip utama dari salinan HTML yang disajikan Nginx. `loginScripts` menghitung respons JS sebelum mengisi formulir. `scripts` dan `files` mencakup login sampai baris pertama dashboard. Hasil lokal ada di `artifacts/tests/dashboard-requests/docker.jsonl`. Angka gzip dihitung per berkas dengan Node zlib, bukan pengukuran transfer jaringan.

| Metrik | Sebelum | Sesudah |
|---|---:|---:|
| JS login + dashboard setelah minifikasi | 823.186 B | 823.316 B |
| JS login + dashboard gzip | 263.037 B | 259.077 B |
| Median formulir login | 51,9 ms | 53,5 ms |
| Median submit sampai baris domain | 315,2 ms | 299,7 ms |
| P90 submit sampai baris domain | 327,7 ms | 310,5 ms |
| Median respons login sampai baris domain | 66,4 ms | 66,7 ms |
| Median navigasi sampai baris domain termasuk pengisian otomatis | 434,8 ms | 422,8 ms |

Pada 8 dari 10 pasangan, dashboard tampil lebih cepat sejak submit. Interval ini mencakup autentikasi. Interval setelah respons login hampir sama sehingga pengujian tidak membuktikan percepatan render. Manifest tetap memiliki 14 modul dinamis. Untuk tautan langsung insiden, perhitungan manifest berubah dari 14 menjadi 5 skrip dengan ukuran 413.337 menjadi 417.110 byte. Waktu muat insiden tidak diuji.
