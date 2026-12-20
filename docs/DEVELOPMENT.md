# Pengembangan lokal

Untuk menjalankan seluruh stack, gunakan Compose root yang sama dengan deployment internal:

```sh
docker compose up -d --build --wait
```

Setelah mengedit source, ulangi perintah tersebut. Agar dev terpisah dari data produksi, gunakan checkout dan project tersendiri; misalnya tetapkan `COMPOSE_PROJECT_NAME=appmon-dev` serta port berbeda di `.env` dev. Jangan mengganti project sebuah instalasi yang berisi data dengan harapan data ikut berpindah.

## Frontend dengan hot reload

Jalankan backend melalui stack Compose pada port3224 (`APPMON_HTTP_PORT=3224` di `.env`), lalu:

```sh
cd frontend/netwatch-ui
npm ci --ignore-scripts
APPMON_DEV_PROXY_TARGET=http://127.0.0.1:3224/api npm run dev
```

Buka http://127.0.0.1:3223. Proxy Vite meneruskan API melalui nginx stack lokal; tidak perlu membuka port database/backend ke jaringan kantor. Mode hot reload ini hanya untuk pengembangan. Compose menyajikan bundle produksi yang dibangun dari source.

## Rust

Workspace Cargo berisi backend dan agent. Gunakan toolchain pada `rust-toolchain.toml`, lalu jalankan format, clippy dan tes sesuai [panduan pengujian](TESTING.md). Pengembangan langsung dengan Cargo memerlukan database disposable dan environment sendiri; contoh field tersedia di `.env.example`. Secret Compose dibuat oleh initializer dan tidak dibaca dari placeholder Cargo pada file contoh tersebut.

Hasil tes/log/build masuk `artifacts/` atau direktori temporary, bukan dokumentasi historis di repository. Runtime produksi tidak memakai Python; beberapa harness pengujian developer masih memakai Python/Node.

## Sinkronisasi hasil monitoring

Ambil snapshot dari `GET /monitor/results/summary`, lalu kirim nilai `revision` yang terakhir berhasil diterapkan melalui parameter `since`. Perlakukan token revisi sebagai string opak.

- Respons `mode: "delta"` membawa `base_revision`, hasil domain yang berubah di `results`, dan nama yang harus dihapus dari cache di `removed_domains`. Terapkan delta hanya bila revisi lokal cocok dengan `base_revision`.
- Respons `mode: "full"` mengganti seluruh cache. Server mengembalikannya saat cursor tidak ada, berasal dari proses lain, melampaui jendela 4.096 revisi, atau data hasil telah direset. `total` selalu menunjukkan jumlah domain yang terlihat pada snapshot tersebut.
- Migrasi `0013` mencatat perubahan hasil dan lifecycle domain pada akhir transaksi penulis. Pembacaan cursor dan hasil memakai snapshot database yang sama agar respons tidak melewatkan transaksi yang baru commit.

### SSE dan fallback polling

Dashboard membuka `GET /monitor/results/events` (melalui `/api` pada frontend) memakai header `Authorization: Bearer …`. Saat reconnect, `Last-Event-ID` memakai revisi ringkasan yang terakhir berhasil diterapkan. Frame `revision` dan `resync` hanya membawa ID revisi. Dashboard mengambil hasil dari endpoint ringkasan sehingga perubahan yang terlewat tetap dipulihkan sebagai delta atau snapshot penuh.

Backend menggabungkan pembaruan bagi seluruh koneksi melalui satu pembacaan revisi per detik saat ada pelanggan. Koneksi dibatasi 32 per proses, tanpa menahan koneksi database sepanjang stream. Sesi diverifikasi sebelum mengirim pembaruan dan pada heartbeat setiap 12 detik. Stream ditutup saat backend berhenti atau otorisasi gagal.

Frontend kembali ke polling hasil setiap 5 detik saat stream gagal atau belum tersambung. Koneksi dianggap macet jika tidak ada data selama 25 detik. Percobaan reconnect memakai jeda bertahap hingga 30 detik. Selama stream sehat, polling 5 detik tetap mengambil status scheduler dan hanya mengambil hasil jika revisi terbaru belum berhasil diterapkan. Polling metadata 30 detik tetap berlaku.

## Validasi ulang metadata dashboard

`GET /config`, `GET /config/intervals`, `GET /monitor/domains`, dan `GET /monitor/domains/{domain}` memakai `ETag`. Jika `If-None-Match` cocok dengan respons yang berhak dilihat sesi aktif, endpoint mengembalikan `304` dengan body kosong. Validator terikat pada isi respons, resource, sesi, dan instance backend. `If-Match` dengan nomor revisi tetap dipakai untuk edit konfigurasi. [RFC 9110 §13.1.2](https://www.rfc-editor.org/rfc/rfc9110.html#section-13.1.2)

Respons tetap memakai `Cache-Control: no-store`. Frontend menyimpan salinan metadata dalam memori selama sesi aktif dan memvalidasinya setiap kali meminta ulang data. Edit membatalkan pembacaan yang dimulai sebelumnya. Aktivasi restore dan pergantian sesi membuang salinan lokal. Backend hasil restore memakai identitas instance baru, sehingga validator lama tidak cocok walaupun nomor revisi yang dipulihkan sama atau lebih kecil. [RFC 9111 §6](https://www.rfc-editor.org/rfc/rfc9111.html#section-6)

## Agregasi history jangka panjang

Endpoint `GET /api/timeseries/{domain}/aggregated` mendukung `source=daily` untuk rentang hingga 400 hari dengan bucket 1.440 menit. Gunakan parameter `start` dan `end` untuk menetapkan periode laporan. `source=raw&bucket_minutes=1440` mendukung rentang yang sama untuk membandingkan hasil terhadap observasi mentah. Pengaturan bawaan endpoint tetap memakai sumber raw dengan bucket 60 menit.

Interval [start, end) menyertakan observasi tepat pada awal periode dan mengecualikan observasi tepat pada akhir periode. Bucket harian sejajar dengan tengah malam UTC. Jika laporan dimulai atau berakhir di tengah bucket, misalnya pada tengah malam WIB, server menghitung bagian hari tersebut langsung dari observasi mentah. Bucket harian yang utuh memakai continuous aggregate TimescaleDB.

Hari tanpa observasi tidak menghasilkan bucket. Observasi tanpa status tetap dihitung dalam total, dengan persentase uptime dihitung dari status yang diketahui. Persentase ini mengukur proporsi observasi up. SLA bulanan tetap menggunakan history mentah dan lifecycle untuk menghitung durasi downtime, cakupan observasi, metrik insiden dan persentil latensi. Respons agregat memberi tanda `aggregate_refresh_dependency` karena ketersediaan historis bergantung pada refresh, dan `raw_retention_boundary` jika periode menyentuh batas retensi.

## Kesehatan mesin monitoring

Buka **Kesehatan mesin monitoring** pada Dashboard. Panel memakai respons `GET /monitor/status` yang sudah diperbarui bersama status scheduler. Objek `engine` memuat status scheduler/pemeriksaan dan digest SSL secara terpisah, termasuk waktu siklus terakhir, waktu siklus sukses terakhir, serta jumlah dan rincian kegagalan. Scheduler dianggap responsif jika siklus terakhir tercatat dalam 10 detik. Digest SSL memakai ambang 45 detik karena siklus normalnya berjalan setiap 30 detik.

Observasi dihitung setelah transaksi penyimpanan berhasil. Hasil domain offline tetap masuk sebagai observasi tersimpan dan menambah penghitung offline. Waktu observasi online terakhir hanya diperbarui oleh hasil dengan status online. Penghitung kegagalan job mencatat kegagalan eksekusi mesin, termasuk kegagalan penyimpanan. Jika sebuah hasil belum tersedia, panel menampilkannya sebagai nilai kosong.

Pool API dan worker memakai snapshot SQLx yang sama dengan metrik Prometheus untuk koneksi terbuka, idle, sedang digunakan, dan batas maksimum. Diagnostik worker dan observasi berlaku untuk proses backend yang menjawab dan dimulai kembali dari nol saat proses restart. Data history tetap tersimpan di database. Kontrak status lama, termasuk `worker` dan `queue`, tetap tersedia bagi klien yang sudah ada.

## Kesegaran hasil monitoring

Dashboard dan Detail menilai usia `checked_at` terhadap interval efektif domain ditambah toleransi 30 detik. Override interval domain didahulukan, kemudian interval scheduler. Toleransi mencakup batas pemeriksaan jaringan 20 detik, hingga 5 detik untuk penyelesaian job, dan satu siklus pembaruan UI 5 detik. Hasil masih berlaku tepat pada batas usia dan menjadi lama setelah melewatinya. Penanda backend untuk hasil terdahulu atau impor tetap berlaku.

UI memperbarui penilaian usia setiap 5 detik pada tab aktif dengan acuan `observed_at` dari status server dan waktu berjalan di browser. Usia tetap bertambah ketika SSE diam atau request gagal. Domain tanpa `checked_at` tampil sebagai **Belum ada observasi**. Observasi dengan status HTTP yang belum diketahui tidak dihitung sebagai offline. Jika refresh gagal, UI menampilkan pesan tersendiri dan mempertahankan data terakhir yang berhasil dimuat. Ringkasan status saat ini mengecualikan hasil lama, domain tanpa observasi, dan data dari refresh yang gagal sampai pembaruan berikutnya berhasil.

## Penelusuran hasil monitoring

Mulai dari `x-request-id` yang dikembalikan HTTP. Log JSON `http_request_completed` mencatat ID, metode, template route, status, dan durasi. `monitoring_job_submitted` menghubungkannya dengan ID job. Migrasi `0014` menyimpan `submission_request_id` pada job manual dan job anak. Job terjadwal dan job lama dapat memiliki nilai kosong. Event `monitoring_job_replayed` mencatat request baru, request pengajuan awal jika tersedia, dan ID job yang sama.

Ikuti `monitoring_job_claimed` dan `monitoring_lease_expired` untuk melihat pergantian lease. Event `monitoring_observation_committed` membawa `job_id`, pasangan `history_id` dan `checked_at`, serta urutan observasi. Event `monitoring_incident_transition` memakai identitas observasi yang sama dan menambahkan `incident_id` serta transisi `opened` atau `resolved`. Kedua event dicatat setelah transaksi berhasil commit. PostgreSQL tetap menjadi sumber bukti durabel melalui `jobs`, `check_commit_ledger`, dan `monitor_incidents`.

Endpoint Prometheus internal menyediakan penghitung `app_mon_monitor_job_events_total`, `app_mon_monitor_observations_total`, dan `app_mon_monitor_incident_transitions_total`. Labelnya memakai kategori tetap agar jumlah seri terbatas. Untuk investigasi kejadian individual, gunakan ID pada log. Penghitung berlaku per proses dan mulai ulang bersama backend.

## Proyeksi kapasitas penyimpanan

Buka **Penyimpanan** di sidebar. Respons `GET /health` memuat hasil sampling terbaru pada `storage_forecast`. Backend mengambil sampel saat proses mulai dan setiap enam jam. Migrasi `0015` menyimpan paling banyak satu sampel per seri per tanggal UTC, memakai riwayat 30 hari untuk proyeksi, dan membersihkan sampel yang lebih lama dari 60 hari.

Ukuran database berasal dari `pg_database_size` untuk database aktif. Ukuran backup native menjumlahkan file `.dump` dan manifest pendamping di `BACKUP_DIR`. Ruang tersisa diukur terpisah pada filesystem backend dan filesystem backup yang dapat diakses backend. Jika keduanya menunjuk ke penyimpanan yang sama, angkanya tidak dijumlahkan. Ruang bebas filesystem server PostgreSQL yang berada di host lain memerlukan metrik dari host tersebut.

Proyeksi 30 hari muncul setelah tersedia tiga sampel dengan rentang minimal 48 jam. Laju tengah dihitung dari perubahan sampel pertama ke terakhir. Rentang memakai laju minimum dan maksimum antar sampel sebagai gambaran variasi teramati. Nilai ruang kosong dibatasi antara nol dan kapasitas filesystem. Perkiraan hari sampai penuh muncul jika tren ruang kosong menurun dan mencapai nol dalam horizon 30 hari. Panel membedakan sampel kurang dari sumber yang belum tersedia serta menampilkan waktu pengukuran terakhir.
