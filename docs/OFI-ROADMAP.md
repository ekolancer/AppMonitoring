# Roadmap dan checklist OFI AppMon

> AppMon sebagai platform Monitoring & Incident Management yang mandiri, ringan, aman, dan mudah dioperasikan.

Dokumen perencanaan untuk tim aplikasi • 19 Desember 2026 • Acuan awal kode `5b6f76f`

> Rujukan bertanda **arsip** tersedia di commit `f510f2e` sebelum pembersihan. Jalur dihitung dari folder `docs/`. Contoh dari root proyek, gunakan `git show f510f2e:docs/TESTING.md` untuk membaca dokumen pengujian. Bagian setelah `#` menunjukkan judul bagian di dokumen.

## Prinsip seluruh fase — Preserve, Optimize, Extend

Untuk setiap OFI di fase 1–6, mulai dari implementasi yang berjalan dan pilih perubahan terkecil yang memenuhi kriteria keberhasilan.

1. **Preserve — Pertahankan yang sudah baik.** Periksa perilaku saat ini dan tes regresinya. Jaga data historis, akurasi SLA, konfigurasi, kontrak API yang masih digunakan dan kompatibilitas restore NetWatch. Jika kriteria sudah terpenuhi, cukup catat bukti verifikasinya.
2. **Optimize — Optimalkan berdasarkan bukti.** Identifikasi hambatan atau kegagalan yang dapat direproduksi. Perbaiki bagian yang terdampak dan bandingkan hasil sebelum dan sesudah pada skenario yang sama.
3. **Extend — Tambahkan kemampuan secara modular.** Gunakan kembali komponen yang tersedia. Tambahkan fungsi atau modul untuk kebutuhan yang belum terpenuhi. Utamakan migrasi skema yang menambah struktur tanpa menghapus data lama dan pertahankan konfigurasi bawaan yang kompatibel.

Jika suatu komponen perlu ditulis ulang atau kompatibilitas harus berubah, dokumentasikan alasan teknis, batas perubahan, dampak pada pengguna dan data, serta cara migrasi dan pemulihannya. Hindari perombakan di luar lingkup OFI.

## Cara menggunakan roadmap

Setiap ID mewakili satu *Opportunity for Improvement* (OFI) dan muncul sekali dalam checklist fase penanggung jawab. **P1** adalah prioritas utama dalam fase tersebut. **P2** adalah penyempurnaan lanjutan. Nomor ID tetap mengikuti daftar kesepakatan, termasuk lima tambahan APP-95–APP-99. Urutan kerja dalam fase mengikuti dependensi teknis. Prioritas kelima tambahan merupakan usulan pelaksanaan.

Kotak kosong berarti pekerjaan belum diverifikasi terhadap kriteria roadmap. Beberapa kemampuan sudah ada sebagian atau seluruhnya. Periksa perilaku yang berjalan dan tes regresinya dahulu. Jika sudah memenuhi kriteria, lampirkan bukti tanpa membangun ulang. Centang setelah perubahan atau verifikasi selesai, tes relevan lulus dan bukti tersedia. Tandai P2 yang ditunda secara eksplisit dalam catatan rilis.

## Batas produk

- Domain adalah objek utama. Endpoint tambahan berupa path yang dipilih pengguna pada domain terdaftar. Profil bawaan tetap dapat dipakai tanpa input IP, port atau agent.
- Seluruh hasil menggambarkan observasi dari AppMon. Kegagalan validasi konten, latensi tinggi dan korelasi IP tidak membuktikan penyebab internal. Halaman yang memerlukan eksekusi JavaScript tidak dapat dinilai sepenuhnya lewat respons HTTP saja.
- Pertahankan Rust, PostgreSQL/TimescaleDB, React, Docker Compose, kompatibilitas restore NetWatch, history, SLA serta fungsi Security, WebShield dan agent saat ini. Evaluasi dependensi baru berdasarkan pengukuran.
- Kesehatan sistem di sini mencakup AppMon sendiri. Pengembangan agent, metrik server target, pemeriksaan service internal dan monitoring multi-lokasi berada di luar fase ini.
- Tidak mencakup Service Dependency Map, pemetaan infrastruktur, penemuan service, penugasan PIC, manajemen lintas tim, approval atau sistem tiket.

## Peta pelaksanaan

| Fase | Hasil utama | P1 | P2 | Total |
|---|---|---:|---:|---:|
| [1](#fase-1) | Keandalan dan kinerja backend | 19 | 5 | 24 |
| [2](#fase-2) | Keamanan akses dan data | 12 | 2 | 14 |
| [3](#fase-3) | Akurasi monitoring domain | 23 | 9 | 32 |
| [4](#fase-4) | Incident dan notifikasi | 20 | 5 | 25 |
| [5](#fase-5) | Analitik, SLA dan laporan | 11 | 17 | 28 |
| [6](#fase-6) | Dashboard dan kemudahan operasional | 9 | 5 | 14 |
| **Total** | **24 backend, 14 keamanan, 99 aplikasi** | 94 | 43 | 137 |

Fase 1 dan pekerjaan keamanan mendesak dapat berjalan bersamaan. Fase berikutnya dapat dimulai setelah dependensi terkait teruji. Catat kapasitas tim dan hasil baseline sebelum menetapkan tanggal rilis.

## Sasaran awal untuk divalidasi

Angka berikut adalah usulan pengukuran dari pembahasan awal. Tim perlu menilai kelayakannya pada mesin dan beban yang mewakili penggunaan nyata sebelum menjadikannya syarat rilis.

| Indikator | Sasaran awal | Cara menilai |
|---|---|---|
| Kapasitas | 1.000 domain aktif | Catat interval, jumlah endpoint, distribusi waktu respons, timeout dan durasi uji. Periksa pertumbuhan antrean. |
| Latensi API dashboard | P95 di bawah 500 ms | Bandingkan per endpoint dengan jumlah pengguna aktif dan dataset yang sama. |
| Keterlambatan scheduler | P95 di bawah 10% interval | Hitung rasio keterlambatan per pemeriksaan. Laporkan slot terlewat terpisah. |
| Trafik dashboard | Turun minimal 60% | Bandingkan request per menit per tab aktif terhadap baseline. Ukur byte transfer dan umur data juga. |
| Kesegaran data | Minimal 99% | Hitung proporsi domain aktif dengan observasi dalam batas waktu yang ditetapkan per profil. |
| Pemulihan worker | Nol hasil ganda saat retry | Cocokkan identitas job dan hasil tersimpan setelah masa lease berakhir. |
| Ketersediaan AppMon | 99,9% per bulan | Gunakan pengamatan independen dari luar proses AppMon. |
| Backup dan pemulihan | Verifikasi 100% backup, simulasi bulanan | Ukur kehilangan data maksimum (RPO) 24 jam dan waktu pulih (RTO) 60 menit sebagai target awal. |
| Akses administratif | MFA sesuai pilihan akun, operasi sensitif diverifikasi ulang dan tercatat | Cocokkan akun aktif dan daftar tindakan administratif dengan bukti audit. |

<a id="fase-1"></a>

## Fase 1 — Keandalan dan kinerja backend

Mulai dengan BE-01. Catat hasil awal sebelum mengubah query atau concurrency. Lanjutkan dengan instrumentasi, isolasi worker, optimasi scheduler dan API, lalu pemulihan data.

Mulai dari [Worker dan scheduler](../backend/src/monitoring.rs), [status](../backend/src/monitor_status.rs), [polling UI](../frontend/src/App.jsx), [backup](../backend/src/backup.rs).

### Fase 1 · P1

- [x] **BE-01** Ukur baseline dengan 100, 500 dan 1.000 domain pada respons normal, lambat dan timeout serentak. Simpan profil mesin, interval, latensi dan konsumsi sumber daya.
- [x] **BE-02** Optimalkan scheduler. Sebarkan waktu jatuh tempo, prioritaskan domain kritis tanpa membuat domain lain tertunda terus dan rekonsiliasi saat konfigurasi berubah dengan pemeriksaan berkala.
- [x] **BE-03** Jadikan concurrency terkonfigurasi dengan batas aman. Sisakan kapasitas untuk pemeriksaan terjadwal saat banyak permintaan manual.
- [x] **BE-04** Bandingkan rencana query dan waktu tunggu lock pada scheduler, history dan dashboard. Verifikasi indeks dengan data representatif.
- [x] **BE-05** Hitung kapasitas antrean per batch dan masukkan job secara atomik. Uji persaingan transaksi, batas antrean dan duplikasi.
- [x] **BE-06** Sesuaikan ukuran pool, batas waktu akuisisi dan cadangan koneksi untuk API serta worker berdasarkan pengukuran.
- [x] **BE-07** Pisahkan interval polling per jenis data. Pertahankan jeda saat tab tersembunyi dan cegah request tumpang tindih.
- [x] **BE-08** Ambil perubahan hasil sejak revisi terakhir, termasuk penghapusan domain. Muat ulang penuh jika revisi terlewat.
- [x] **BE-09** Gunakan revision atau ETag untuk konfigurasi, domain dan interval. Uji invalidasi setelah edit, restore dan perubahan sesi.
- [x] **BE-13** Pisahkan kegagalan digest SSL dan tugas pendukung dari pengambilan job. Pertahankan pemeriksaan konsistensi wajib sebelum eksekusi.
- [x] **BE-14** Tampilkan kesehatan mesin monitoring per worker, siklus terakhir, observasi sukses terakhir, kegagalan dan pemakaian pool.
- [x] **BE-15** Ukur selisih waktu mulai pemeriksaan terhadap jadwal, termasuk P95, jadwal terlewat dan slot yang digabung.
- [x] **BE-16** Pantau kedalaman antrean, umur job tertua, utilisasi worker dan jumlah penolakan saat penuh.
- [x] **BE-17** Hitung umur observasi terhadap interval dan toleransi. Pisahkan hasil lama, belum ada data dan kegagalan refresh UI.
- [x] **BE-18** Verifikasi outbox persisten, deduplikasi, retry dengan backoff, batas percobaan dan visibilitas pengiriman gagal setelah restart.
- [x] **BE-19** Jadwalkan backup, atur retensi dan salinan terpisah. Verifikasi setiap arsip, tampilkan umur backup valid terakhir dan beri tahu jika gagal.
- [x] **BE-20** Uji pemulihan native dan NetWatch di database terisolasi, termasuk interupsi, aktivasi, history, pengamatan baru dan pemulihan ke kondisi semula.
- [x] **BE-21** Uji shutdown terkontrol dan restart mendadak saat job aktif. Pastikan lease kedaluwarsa dipulihkan tanpa hasil ganda.
- [x] **BE-22** Gunakan log terstruktur dan metrik yang menghubungkan request, job, observasi dan incident dengan ID penelusuran.

### Fase 1 · P2

- [x] **BE-10** Evaluasi kompresi dan retensi TimescaleDB. Simulasikan dampaknya sebelum mengaktifkan penghapusan dan lindungi history lama.
- [x] **BE-11** Bangun agregasi historis untuk laporan jangka panjang. Cocokkan hasil dengan data mentah pada batas periode, downtime dan celah data.
- [x] **BE-12** Tambahkan SSE untuk pembaruan hasil. Uji otorisasi, reconnect, sinkronisasi ulang dan fallback polling.
- [x] **BE-23** Kirim heartbeat ke pemeriksa independen dan uji peringatan saat seluruh host AppMon berhenti.
- [x] **BE-24** Proyeksikan pertumbuhan database, backup dan sisa ruang disk berdasarkan tren. Tampilkan ketidakpastian jika sampel kurang.

### Verifikasi fase 1

- **BE-24** Dialog Penyimpanan menampilkan proyeksi 30 hari dan rentang laju teramati untuk ukuran PostgreSQL, arsip backup native, dan ruang bebas filesystem yang terlihat oleh backend. Seri dengan kurang dari tiga sampel atau rentang kurang dari 48 jam menunjukkan status sampel belum cukup. Fixture PostgreSQL memverifikasi sampel aktual, slot harian tunggal, hasil setelah restart, pemisahan identitas seri, dan pembersihan sampel lama. Sebanyak 73 tes Rust, 40 tes frontend, regresi restore BE-20, serta tampilan Chrome lulus. Lihat aturan proyeksi (arsip `DEVELOPMENT.md#proyeksi-kapasitas-penyimpanan`) dan drill verifikasi (arsip `TESTING.md#drill-proyeksi-penyimpanan-be-24`).

- **BE-23** Backend mengirim heartbeat HTTPS ke pemeriksa independen saat readiness sehat. Drill Docker menghentikan seluruh layanan AppMon fixture, sementara pemeriksa di container terpisah tetap hidup dan mengirim tepat satu webhook outage setelah 12,07 detik sejak ping terakhir. Setelah layanan kembali siap, pemeriksa mengirim satu webhook pemulihan. Sertifikat tanpa CA tepercaya ditolak. Sebanyak 70 tes library Rust dan regresi BE-22 lulus. Lihat pengaturan heartbeat (arsip `DEPLOYMENT.md#heartbeat-di-pemeriksa-independen`) dan drill outage (arsip `TESTING.md#drill-heartbeat-be-23`).

- **BE-22** Log JSON menghubungkan request HTTP, job dan batch, observasi yang sudah commit, serta transisi incident lewat ID operasional. Metrik Prometheus menghitung kejadian pada label berkategori tetap. Drill terisolasi memverifikasi lima observasi, pembukaan dan penutupan satu incident, dua job anak, replay idempoten, job terjadwal tanpa request HTTP, dan pengecualian nilai sensitif dari log. Sebanyak 69 tes library Rust serta regresi restore BE-20 dan pemulihan lease BE-21 lulus. Lihat kontrak penelusuran (arsip `DEVELOPMENT.md#penelusuran-hasil-monitoring`) dan runner verifikasi (arsip `TESTING.md#drill-log-dan-metrik-be-22`).

- **BE-21** Drill Docker terisolasi menghentikan backend saat job manual memegang lease dan respons HTTP masih berlangsung. `SIGTERM` selesai dengan exit 0 dan `SIGKILL` dengan exit 137. Setelah restart, worker menunggu lease 45 detik kedaluwarsa secara alami. Untuk setiap skenario, job yang sama diklaim dua kali dengan token berbeda, dipulihkan sekali dan menghasilkan tepat satu baris history serta satu baris ledger. Pengiriman ulang idempoten dan restart tambahan mempertahankan kedua hasil. Regresi runner restore BE-20 juga lulus. Lihat drill pemulihan lease (arsip `TESTING.md#drill-shutdown-dan-pemulihan-lease-be-21`).

- **BE-20** Drill PostgreSQL/TimescaleDB terisolasi memverifikasi restore native dengan pemeriksaan isi tabel dan sequence serta pemulihan NetWatch dengan dua baris histori sintetis, termasuk satu baris dari chunk terkompresi. Interupsi native menyisakan target terpisah, dan restart backend membersihkan staging NetWatch yang terinterupsi. Kedua jalur menyimpan observasi HTTP 200 baru setelah aktivasi. Rollback mengembalikan histori database asal, sementara observasi pascaaktivasi tetap dapat diperiksa di masing-masing database hasil restore. Lihat runner drill restore sintetis (arsip `TESTING.md#drill-restore-sintetis-be-20`).

- **BE-19** Jadwal interval yang dipicu serentak menghasilkan satu job. Tes PostgreSQL 16 dengan dua filesystem sementara memverifikasi arsip dan manifest, penolakan arsip terpotong yang masih lolos pembacaan daftar isi, retensi yang menjaga checkpoint bila salinan rusak, umur backup valid saat arsip terbaru hilang, serta event gagal yang persisten dan terdeduplikasi. Sebanyak 69 tes library Rust, 6 tes integrasi, serta 40 tes frontend lulus. Tampilan umur, konfigurasi salinan, dan pesan gagal juga lulus pemeriksaan Chrome. Lihat operasi dan konfigurasi backup (arsip `DEPLOYMENT.md#jadwal-salinan-terpisah-dan-kesehatan-backup`).

- **BE-17** Dashboard dan Detail membedakan hasil lama, domain tanpa observasi, dan gagal refresh. Batas usia adalah interval efektif domain ditambah toleransi 30 detik. Tes memverifikasi batas tepat dan terlampaui, override interval, status HTTP tak diketahui, penuaan ketika refresh gagal, serta pemulihan setelah refresh berhasil. Sebanyak 40 tes frontend, lint, build, dan pemeriksaan Dashboard serta Detail di Chrome dengan API fixture lulus. Lihat aturan kesegaran hasil (arsip `DEVELOPMENT.md#kesegaran-hasil-monitoring`).

- **BE-14** Dashboard menampilkan kesehatan scheduler/pemeriksaan dan digest SSL, siklus terakhir, observasi tersimpan dan online terakhir, kegagalan, serta penggunaan pool API dan worker. Tes TimescaleDB memverifikasi diagnostik saat startup, koneksi worker sedang dipakai, digest SSL gagal sementara pemeriksaan tetap berjalan, dan hasil DNS offline tetap tersimpan. Sebanyak 69 tes library Rust, 10 tes integrasi TimescaleDB, dan 37 tes frontend lulus. Panel juga tampil di Chrome pada lebar 390 dan 1.440 px dengan fixture tanpa domain. Lihat kontrak kesehatan mesin monitoring (arsip `DEVELOPMENT.md#kesehatan-mesin-monitoring`).

- **BE-12** Dashboard menerima sinyal revisi melalui SSE yang memakai Bearer token. Reconnect melanjutkan dari revisi ringkasan terakhir yang berhasil diterapkan. Delta memulihkan perubahan yang terlewat dan snapshot penuh memulihkan cursor yang tidak berlaku. Polling hasil setiap 5 detik kembali aktif ketika stream gagal. Tes mencakup penolakan akses, pencabutan sesi saat tersambung, reconnect, reset dan pergantian instance, serta fallback saat stream gagal atau macet. Sebanyak 68 tes library Rust, 7 tes integrasi TimescaleDB, serta 37 tes frontend lulus. Lihat kontrak SSE dan polling (arsip `DEVELOPMENT.md#sse-dan-fallback-polling`).

- **BE-11** Endpoint agregasi mendukung bucket harian hingga 400 hari. Hasil agregat dan raw identik pada fixture 89 hari dengan batas periode WIB, observasi tepat di batas UTC, downtime, status tak diketahui, hari kosong, serta pengisian data historis yang diikuti refresh. Sebanyak 68 tes library Rust dan 6 tes integrasi TimescaleDB untuk analytics, laporan, dan history lulus. Lihat kontrak agregasi harian (arsip `DEVELOPMENT.md#agregasi-history-jangka-panjang`).

- **BE-10** Pada 518.400 observasi untuk 1.000 domain, kompresi 15 chunk mengurangi ukuran history dari 255,14 ke 104,95 MiB. Retensi berbasis umur menghapus seluruh 14.400 baris NetWatch pada skenario uji, sementara batas sebelum chunk NetWatch pertama mempertahankan seluruh baris dan mengurangi ukuran ke 96,11 MiB. Simulasi memakai database sementara dan retensi otomatis belum diaktifkan. Lihat hasil simulasi dan pengukuran query (arsip `OFI-BE-10-TIMESCALE-STORAGE.md`).

- **BE-09** Konfigurasi, interval, serta daftar dan detail domain memakai ETag per sesi dan instance. Backend mengembalikan `304` tanpa body saat metadata masih cocok. Tes mencakup edit yang mengubah validator, penghapusan domain, akses dengan sesi berbeda atau dicabut, dan simulasi perpindahan ke database hasil restore dengan revisi konfigurasi lebih lama. Sebanyak 68 tes library Rust, 14 tes integrasi TimescaleDB dan impor, serta 34 tes frontend lulus. Lihat kontrak validasi ulang metadata (arsip `DEVELOPMENT.md#validasi-ulang-metadata-dashboard`).

- **BE-08** Dashboard meminta perubahan hasil dari cursor terakhir yang berhasil diterapkan. API mengirim domain yang berubah dan daftar penghapusan, serta mengembalikan snapshot penuh ketika cursor tidak bisa dilanjutkan. Tes memverifikasi urutan commit, rollback, penghapusan dan penambahan ulang, reset hasil, restart, serta cursor di luar jendela 4.096 revisi. Sebanyak 67 tes library Rust, 10 tes integrasi TimescaleDB dan impor, satu regresi beban scheduler dan API, serta 29 tes frontend lulus. Lihat kontrak sinkronisasi hasil (arsip `DEVELOPMENT.md#sinkronisasi-hasil-monitoring`).

- **BE-06** Runtime memakai dua pool terpisah, masing-masing 6 koneksi untuk API dan worker, dengan batas akuisisi 1.200 ms dan 800 ms. Pada beban ulang dengan kuota database Compose, hasil scheduler naik dari 77 menjadi 120 dan respons API sukses berubah dari 4.987 menjadi 4.676. Tidak ada timeout akuisisi pada sampel kedua run. Uji kejenuhan memverifikasi timeout serta cadangan koneksi di kedua arah. Lihat profil pool BE-06 (arsip `OFI-BE-06-DB-POOL.md`).

- **BE-05** Scheduler membaca kapasitas sekali di bawah pengunci antrean dan menyisipkan job beserta pembaruan slot dalam satu statement SQL. Pada fixture 1.000 domain dengan 91 job terjadwal pending, `EXPLAIN ANALYZE` mencatat satu scan kapasitas, lima penyisipan, dan lima pembaruan slot. Tanpa kandidat, scan kapasitas dilewati. Tes integrasi memverifikasi dua scheduler yang bersaing dengan pengajuan manual, batas 100 job total dan 96 job terjadwal, retry tanpa duplikasi, serta rollback saat pembaruan jadwal gagal. Sebanyak 67 tes library, tujuh tes integrasi, dan enam skenario regresi beban BE-03 lulus.

- **BE-04** Pada fixture 1.000 domain dan 496.000 observasi, median query kapasitas scheduler turun dari 25,03 ke 3,70 ms, halaman history dengan generic plan dari 20,20 ke 5,25 ms, dan dashboard hasil terbaru dari 142,56 ke 8,01 ms. Replay mengukur penurunan P95 perolehan guard scheduler dari 406,90 ke 132,77 ms. Uji lock terkontrol dan regresi lulus. Lihat profil query dan lock (arsip `OFI-BE-04-QUERY-PROFILE.md`).

- **BE-03** Batas slot berlaku dari konfigurasi tersimpan dan ditegakkan bersama di database. Enam skenario dengan batas 4, 6, dan 8 slot lulus. Pada timeout serentak, tiga pemeriksaan manual menyimpan hasil di setiap profil dan masing-masing 2, 4, dan 6 probe terjadwal tetap berjalan saat dua probe manual aktif. Regresi memverifikasi cadangan antrean untuk job terjadwal saat beban manual mencapai batas kelas. Lihat laporan concurrency BE-03 (arsip `OFI-BE-03-CONCURRENCY.md`).

- **BE-02** Regresi memverifikasi penyebaran jadwal awal, fase berulang, prioritas terbatas lewat tag `monitor-critical`, serta sinyal rekonsiliasi setelah perubahan konfigurasi. Kesembilan skenario pembanding lulus. Pada 1.000 domain, cakupan 30 detik berubah dari 224 menjadi 1.000 untuk respons normal, 216 menjadi 288 untuk respons lambat, dan tetap 16 saat timeout. Lihat perbandingan scheduler (arsip `OFI-BE-02-SCHEDULER.md`).
- **BE-15 dan BE-16** Histogram lag terisi di semua skenario. Tes integrasi memverifikasi slot terlewat, penggabungan slot, kapasitas, umur job, utilisasi, dan pertambahan counter ketika antrean penuh. Sebanyak 66 tes library backend dan empat tes integrasi TimescaleDB lulus. Panduan membaca metrik tersedia di catatan scheduler (arsip `OFI-BE-02-SCHEDULER.md`).

- **BE-01** Kesembilan skenario baseline lulus pada TimescaleDB terisolasi. Pada 1.000 domain, 224 domain mendapat hasil normal, 216 mendapat hasil lambat, dan 16 mendapat hasil timeout dalam 30 detik. Prioritaskan cadence scheduler (BE-02) beserta pengukuran BE-15 dan BE-16 sebelum mengubah batas concurrency. Rincian metode, latensi, antrean dan sumber daya tersedia di laporan baseline BE-01 (arsip `OFI-BE-01-BASELINE.md`).

- **BE-07** Hasil dan status dimuat tiap 5 detik. Metadata domain, konfigurasi, dan interval dimuat setelah setidaknya 30 detik sejak refresh metadata terakhir atau saat diperlukan oleh aksi pengguna. Lint, 24 tes frontend, dan build lulus. Pemeriksaan dengan API simulasi mencakup pemuatan awal, interval metadata, jeda tab tersembunyi, dan pencegahan request bertumpuk.
- **BE-13** Tes integrasi di TimescaleDB sementara menginjeksi kegagalan pada langkah awal SSL digest dan membuktikan bahwa probe terjadwal serta manual tetap menyimpan hasil. Pemeriksaan format file Rust dan 66 tes library lulus melalui cache BuildKit AppMon dalam mode offline.
- **BE-18** Empat tes integrasi outbox yang sudah ada lulus pada fixture yang sama. Cakupannya mencakup deduplikasi, lease dan pemulihan pengiriman, backoff, batas retry, serta visibilitas dead letter tanpa mengekspos pesan error mentah. Jalur pengiriman yang sudah ada digunakan kembali.

**Verifikasi akhir** Perbandingan 12 skenario per versi (arsip `OFI-PHASE1-VERIFICATION.md`) memakai `5b6f76f` dan `471b5ac`. Dalam 30 detik pada 1.000 domain, cakupan normal naik 208 → 1.000, lambat 216 → 273 dan timeout tetap 16. Setelah target pulih selama 60 detik, cakupan online mencapai 490 → 1.000. Semua 5.131 job selesai pada versi akhir memiliki satu hasil dan satu entri ledger. Laporan menyertakan P95, CPU, RAM, antrean, batas uji dan hasil restore.

- [x] Ulangi profil beban yang sama sebelum dan sesudah perubahan. Sertakan lonjakan manual check, timeout serentak, kegagalan digest SSL dan restart saat job aktif.

**Restore BE-20** Sebelum perbaikan, native lulus 6/6 dan NetWatch 4/6. Setelah pool staging diperbarui, worker NetWatch lulus 12/12 dan kedua jalur lulus empat drill lengkap. Penyebab timeout 50 detik pada pengukuran awal belum diketahui. Laporan rilis (arsip `OFI-PHASE1-RELEASE.md`) memisahkan temuan tersebut dari selisih histori yang berhasil direproduksi.

- [x] Antrean kembali normal setelah beban turun. Tidak ada hasil ganda atau job tertahan tanpa pemulihan. Laporkan P95, pemakaian sumber daya, kapasitas teruji dan hasil kedua jalur restore.

### Checklist rilis umum · Fase 1

Bukti rilis BE-01–BE-24 (arsip `OFI-PHASE1-RELEASE.md`) mencakup versi kumulatif sampai Fase 6 dan perbaikan BE-20 di workspace. Hasil ini berlaku untuk pengujian lokal terisolasi.

- [x] Petakan Preserve, Optimize, Extend, alasan, kompatibilitas dan bukti per ID.
- [x] Catat kondisi awal, perubahan, hasil yang diharapkan dan regresi pada fixture sintetis.
- [x] Periksa Rust, lint, tes dan build frontend serta tes database aplikasi dan importer terpisah. Seluruh 109 tes tambahan pilihan CI lulus dalam gabungan eksekusi lokal.
- [x] Uji instalasi baru dan upgrade Compose memakai volume lama. Verifikasi histori, konfigurasi, pengguna dan WebShield.
- [x] Uji restore native dan NetWatch, interupsi, aktivasi, observasi baru dan rollback. Fixture privat tidak tersedia.
- [x] Dokumentasikan penonaktifan dan uji pemulihan snapshot tiga volume pada versi lama.
- [x] Lampirkan hasil, metrik sebelum dan sesudah, batasan serta tindak lanjut tanpa data sensitif.

<a id="fase-2"></a>

## Fase 2 — Keamanan akses dan data

HTTPS, MFA, proteksi secret dan pencadangan dapat dimulai paralel dengan fase 1. Petakan hak pengguna lama sebelum migrasi role. Selesaikan batas akses dan kebijakan jaringan sebelum endpoint baru diaktifkan.

Mulai dari [Autentikasi](../backend/src/auth.rs), [network policy](../backend/src/network.rs), [audit](../backend/src/audit.rs), deployment (arsip `DEPLOYMENT.md`).

### Fase 2 · P1

- [x] **SEC-01** Siapkan HTTPS untuk deployment internal, sertifikat tepercaya dan transisi dari HTTP. Verifikasi login, API, unggahan restore dan pembaruan realtime.
- [x] **SEC-02** Sediakan MFA opsional per akun melalui Sesi saya untuk semua peran. Akun baru dimulai tanpa MFA. Pertahankan faktor aktif saat upgrade dan sediakan kode pemulihan sekali pakai.
- [x] **SEC-03** Tampilkan sesi aktif dan riwayat login. Uji kedaluwarsa, pencabutan sesi, serta autentikasi ulang dengan kata sandi dan faktor kedua bila aktif. Cabut seluruh sesi ketika MFA berubah.
- [x] **SEC-04** Petakan hak admin dan operator ke role lama. Tambahkan viewer bila diperlukan. Uji izin di API dan UI tanpa memperluas hak akun impor.
- [x] **SEC-05** Catat aktor, waktu, objek, perubahan dan hasil operasi administratif, termasuk restore, pengelolaan akun dan network policy.
- [x] **SEC-06** Inventarisasi secret, pisahkan dari source dan dokumentasikan rotasi beserta pemulihan akses ke backup lama.
- [x] **SEC-07** Terapkan kebijakan tujuan yang konsisten pada resolusi DNS, redirect, endpoint tambahan dan diagnostik. Uji izin jaringan privat eksplisit.
- [x] **SEC-08** Batasi laju login, pemeriksaan manual, diagnostik dan operasi mahal. Pastikan polling rutin tetap berjalan.
- [x] **SEC-09** Pisahkan hak database untuk runtime, migrasi dan pemulihan. Uji fungsi minimum setiap peran.
- [x] **SEC-10** Terapkan header keamanan HTTP yang kompatibel dengan UI. Aktifkan HSTS setelah kesiapan HTTPS diverifikasi.
- [x] **SEC-13** Enkripsi backup dan periksa integritas sebelum aktivasi. Simpan kunci terpisah dan uji pemulihan dengan kunci yang sesuai.
- [x] **SEC-14** Samarkan credential, token dan data sensitif pada log, audit, notifikasi, ekspor serta bukti incident. Uji dengan nilai sintetis.

### Fase 2 · P2

- [x] **SEC-11** Pantau dependensi Rust, npm dan image dalam CI. Catat komponen, prioritas pembaruan dan hasil uji regresi.
- [x] **SEC-12** Batasi hak proses, volume tulis dan sumber daya container. Verifikasi startup, update dan restore dengan Compose.

### Verifikasi fase 2

- **SEC-01** Override Compose HTTPS memakai sertifikat internal, mengarahkan GET/HEAD HTTP ke origin HTTPS tetap, dan menolak POST melalui HTTP. Drill Nginx terisolasi memverifikasi sertifikat CA fixture dan nama DNS, login dan autentikasi API, unggahan NetWatch sampai dua baris histori staging terverifikasi, serta pengiriman SSE revision dan delta hasil. Mode HTTP dasar, konfigurasi Compose, 40 tes frontend, lint, dan build juga lulus. Lihat panduan HTTPS internal (arsip `DEPLOYMENT.md#https-internal`) dan drill verifikasi (arsip `TESTING.md#drill-https-internal-sec-01`).

- **SEC-02** Revisi 29 Desember 2026. Empat tes integrasi autentikasi lulus. Chrome memverifikasi login awal tanpa MFA, QR, konfirmasi TOTP, pemulihan, penonaktifan dan login ulang pada admin desktop dan pengguna biasa di layar sempit. Upgrade terisolasi mempertahankan faktor dan sesi admin lama serta menolak login tanpa kode dan penggunaan ulang kode pemulihan. Lihat panduan MFA (arsip `DEPLOYMENT.md#mfa-per-akun`) dan uji SEC-02 (arsip `TESTING.md#mfa-per-akun-sec-02`).

- **SEC-03** Verifikasi ulang berlaku lima menit pada sesi yang sama. Perubahan faktor memerlukan verifikasi khusus dan mencabut semua sesi akun. Tes API dan browser memeriksa isolasi sesi, kedaluwarsa, penolakan kode salah, pencabutan dan riwayat. Drill restore native dan NetWatch lulus termasuk aktivasi dan rollback. Lihat operasi sesi (arsip `DEPLOYMENT.md#sesi-dan-riwayat-login`) dan uji SEC-03 (arsip `TESTING.md#sesi-dan-autentikasi-ulang-sec-03`). Bukti lokal tersimpan di `artifacts/tests/mfa-20261229/`.

- **SEC-04** Administrator memakai role lama `admin` dan Operator memakai `user`. Dua role tersebut memenuhi akses administratif dan baca yang digunakan. Matriks API dan Chrome memverifikasi akses baca Operator dan pembatasan kontrol administratif. Tes impor menolak promosi yang memperluas hak serta menjaga status nonaktif. Drill restore membuktikan Operator impor dapat membaca histori, ditolak pada endpoint administratif, dan akun nonaktif atau role yang tidak dikenal tidak bisa login. Tes backend, frontend, lint pilot, dan build lulus. Lihat matriks hak akses (arsip `DEPLOYMENT.md#hak-akses-administrator-dan-operator`) dan drill verifikasi (arsip `TESTING.md#matriks-hak-akses-dan-impor-sec-04`).

- **SEC-05** Audit akun, network policy, dan restore mencatat aktor, waktu, objek, perubahan dan hasil dalam tabel yang sudah ada. Tes TimescaleDB memverifikasi penolakan dan rollback perubahan saat audit keberhasilan gagal ditulis. Drill native dan NetWatch memverifikasi percobaan sukses dan gagal, interupsi, pembatalan, aktivasi, serta pengulangan pemulihan tanpa duplikasi. Pemindaian audit fixture memastikan nilai sintetis seperti kata sandi, hash, token, nama arsip, isi unggahan dan CIDR tidak tersalin ke audit. Sebanyak 75 tes backend dan 7 tes integrasi lulus. Lihat pengambilan audit (arsip `DEPLOYMENT.md#audit-tindakan-administratif`) dan drill verifikasi (arsip `TESTING.md#audit-administratif-sec-05`).

- **SEC-06** Inventaris menyebut lokasi runtime, rotasi, serta hubungan tiap secret dengan backup. Aturan Git dan kedua konteks Docker mengecualikan file privat. Drill terisolasi memverifikasi mode 0600, publikasi konfigurasi, rollback dan retry rotasi master key, kelangsungan login MFA, masa transisi dan pencabutan kunci JWT lama, serta restore backup sebelum rotasi. Kunci arsip membuka salinan dan secret dapat dibungkus ulang dengan master key aktif. Arsip asli lulus verifikasi ulang dengan checksum yang sama. Pemeriksaan keluaran sintetis, 75 tes backend, 7 tes integrasi, serta regresi restore native dan NetWatch lulus. Lihat inventaris dan runbook (arsip `SECRET-OPERATIONS.md`) dan drill verifikasi (arsip `TESTING.md#rotasi-secret-dan-backup-lama-sec-06`).

- **SEC-07** Resolusi DNS, redirect, endpoint tambahan, dan diagnostik memvalidasi identitas tujuan, skema, port dan seluruh jawaban DNS sebelum memakai alamat yang disetujui. Entri host spesifik mendahului suffix dan redirect ke HTTP memerlukan izin yang sesuai pada tujuan. Tes lokal memverifikasi pemblokiran sebelum dial dan diagnostik sertifikat tanpa HTTP. Drill DNS Docker menolak target privat tanpa izin, CIDR di luar aturan meski suffix diizinkan, serta port tambahan yang belum diizinkan. Izin yang tepat menghasilkan observasi baru. Sebanyak 80 tes backend, 7 tes integrasi, dan regresi restore native, NetWatch, serta audit lulus. Lihat aturan target (arsip `DEPLOYMENT.md#network-policy-untuk-target-monitoring`) dan drill verifikasi (arsip `TESTING.md#network-policy-sec-07`).

- **SEC-08** Login dan autentikasi ulang dibatasi oleh akun dan alamat koneksi. Nginx HTTP/HTTPS menerapkan kuota per klien dengan alamat peer. Pembatas backend per akun dan per proses diterapkan pada monitoring manual berbobot, pengajuan diagnostik, laporan, arsip, refresh agregasi manual, pengiriman alert manual dan publikasi aturan. Drill mengonfirmasi 429 dan Retry-After, isolasi dua IP proxy, replay idempotent, polling dashboard dan job tetap berhasil, serta observasi scheduler baru saat kuota manual habis. Sebanyak 82 tes backend, 11 tes integrasi, dan drill HTTPS/SSE serta restore native dan NetWatch lulus. Lihat batas operasi (arsip `DEPLOYMENT.md#rate-limit-operasi`) dan drill verifikasi (arsip `TESTING.md#rate-limit-sec-08`).

- **SEC-09** Profil Compose opsional memisahkan tiga login PostgreSQL non-superuser. Uji database terisolasi memverifikasi monitoring, laporan, refresh agregat, backup dan hak kolom untuk triage WebShield. Runtime ditolak saat mencoba DDL, mengubah ledger migrasi atau menghapus audit. Migrator lulus setup berulang dan pengaturan storage. Recovery ditolak saat mengakses database aktif. Restore native lulus verifikasi tabel dan sequence. Restore NetWatch lulus uji interupsi worker, pembatalan staging, verifikasi histori terkompresi dan observasi baru setelah aktivasi. Regresi deployment satu kredensial, 82 tes unit backend dan 18 tes autentikasi, konfigurasi, serta impor lulus. Lihat runbook role database (arsip `DATABASE-ROLES.md`) dan drill verifikasi (arsip `TESTING.md#pemisahan-role-database-sec-09`).

- **SEC-10** Nginx menerapkan CSP, Permissions-Policy, nosniff, kebijakan referrer, dan proteksi framing pada HTTP dan HTTPS. Drill memeriksa halaman, cache aset, API, SSE, unggahan NetWatch, redirect, dan respons galat termasuk 429. Chromium lulus login MFA, SSE dashboard, dan unduhan PDF tanpa pelanggaran CSP. Sebanyak 40 tes frontend lulus. Fixture dengan CA tepercaya memverifikasi HSTS mati secara bawaan, aktif dengan `max-age=300` khusus HTTPS setelah verifikasi, dan dapat dihapus dengan `max-age=0`. HSTS produksi mengikuti verifikasi dari perangkat pengguna. Lihat runbook deployment (arsip `DEPLOYMENT.md#header-keamanan-dan-hsts`) dan drill verifikasi (arsip `TESTING.md#header-keamanan-http-dan-hsts-sec-10`).

- **SEC-13** Backup native mendukung ciphertext age dengan recipient publik pada runtime dan identitas privat pada maintenance. Drill PostgreSQL terisolasi memverifikasi job manual, unggahan native lama yang menjadi terenkripsi, salinan ciphertext di volume terpisah, dan restore dengan kunci benar. Kunci hilang, salah, atau ditempatkan bersama arsip ditolak sebelum database tujuan dibuat. Perubahan ciphertext tetap ditolak setelah SHA-256 pada manifest dihitung ulang. Bukti tabel yang diubah mencegah verifikasi setelah restore. Regresi backup lama, NetWatch, dan profil role database lulus, bersama 82 tes backend dan 40 tes frontend. Lihat runbook enkripsi (arsip `DEPLOYMENT.md#enkripsi-backup-native`) dan drill verifikasi (arsip `TESTING.md#enkripsi-dan-pemulihan-backup-sec-13`).

- **SEC-14** Drill dengan nilai sintetis memverifikasi log Nginx, backend dan PostgreSQL, row audit, histori dan incident, bukti WebShield baru dan lama, serta ekspor PDF. ID korelasi, aktor, status, origin dan ID temuan tetap tersedia untuk penelusuran. Tes notifikasi memverifikasi penyamaran isi pesan sebelum pengiriman. Sebanyak 85 tes backend dan drill HTTPS, SSE serta unggahan NetWatch lulus. Arsip backup dan ekspor migrasi tetap diperlakukan sebagai artefak pemulihan privat. Lihat aturan keluaran operasional (arsip `DEPLOYMENT.md#penyamaran-data-pada-keluaran-operasional`) dan drill verifikasi (arsip `TESTING.md#penyamaran-keluaran-sec-14`).

- **SEC-11** Dependabot dan workflow Dependency monitoring menambahkan pemantauan Cargo, npm serta image backend, frontend, database, dan agent. Workflow menyimpan JSON dan ringkasan prioritas per komponen. Sintaks workflow, dua pemindaian lockfile, empat pemindaian image, dan empat smoke test diverifikasi lokal dengan helper CI yang sama. Baseline menempatkan image database pada P0 karena Alpine 3.21 sudah melampaui dukungan reguler. Sebanyak 85 tes backend, 40 tes frontend, dan drill HTTPS, SSE serta unggahan NetWatch lulus. Run hosted tersedia setelah workflow dipublikasikan. Lihat prioritas pembaruan dan hasil regresi (arsip `DEPENDENCY-MONITORING.md`). Verifikasi pra-produksi SEC-11 (arsip `DEPENDENCY-MONITORING.md#sec11-runtime`) mencatat hasil ulang 48 → 0 entri kritis pada tiga image runtime dan uji pemulihan. Verifikasi P1 (arsip `SEC11-P1-SCAN.md`) mencatat 124 → 0 entri HIGH pada ketiga runtime, uji backup dan rollback, serta batas cakupan pemindaian. Tindak lanjut YARA dan tahap build (arsip `SEC11-BUILD-SCAN.md`) memisahkan temuan vendor yang masih terbuka dari hasil scan image. Mitigasi tiga CVE YARA (arsip `SEC11-YARA-MITIGATION.md`) mengganti validator WebShield dengan YARA-X yang juga dipakai agent. Remediasi P2 Cargo.lock (arsip `SEC11-RSA.md`) memperbarui rsa ke 0.10.0 dan memverifikasi jalur JWT.

- **SEC-12** Compose membatasi capability, mount tulis, dan PID per layanan. PostgreSQL memakai root filesystem read-only serta menjalankan postmaster non-root tanpa capability efektif. Setup membaca volume backup dan mount data anonim warisan image Rust diganti tmpfs read-only. Drill Compose dasar dan profil role memverifikasi startup, cgroup, restore native, aktivasi history NetWatch terkompresi, dan recreate setelah aktivasi. Upgrade dari Compose lama lulus dengan pembaruan volume anonim, sementara data, credential dan backup pada volume bernama tetap tersedia. Readiness HTTPS lulus dengan CA fixture. Tes dasar dan profil role ditambahkan ke CI dan diverifikasi lokal. Lihat isolasi dan update Compose (arsip `DEPLOYMENT.md#isolasi-container-compose`) dan drill verifikasi (arsip `TESTING.md#isolasi-container-dan-lifecycle-compose-sec-12`).

- **Verifikasi penutup Fase 2** Chromium dengan Compose nyata memverifikasi kontrol Administrator dan Operator, akses API baca dan penolakan administratif, autentikasi ulang yang gagal sebelum pencabutan, pencabutan dua sesi admin, serta penolakan replay kode pemulihan. Sesi Operator tetap aktif. Audit menyimpan penolakan dan hasil pencabutan dua sesi. Sebanyak 18 tes autentikasi, konfigurasi, dan impor serta 40 tes frontend lulus. Drill memverifikasi akun impor tanpa promosi hak, restore native dan NetWatch termasuk interupsi dan rollback, pemulihan backup native pra-rotasi, penolakan kunci age yang salah, HTTPS dan SSE, serta pemeriksaan nilai sintetis pada audit, log dan PDF. Lihat drill penutup Fase 2 (arsip `TESTING.md#verifikasi-penutup-fase-2`).

**Verifikasi ulang Fase 2 pada `154b444`** Kedua butir di bawah lulus pada Compose lokal dengan data sintetis. Sebanyak 26 tes Rust (3 autentikasi, 11 konfigurasi domain, 12 importer), 117 tes frontend dan 5 drill penutup Fase 2 (arsip `TESTING.md#verifikasi-penutup-fase-2`) lulus. Database aplikasi dan importer terpisah. Salinan awal memuat metadata macOS yang ditolak SQLx. Pengulangan memakai arsip Git bersih.

- **Preserve** Pertahankan aturan akses dan seluruh pemeriksaan izin. Operator dapat membaca histori, tetapi API menolak operasi administratif dengan 403. Akun impor nonaktif dan role tidak dikenal gagal login dengan 401. Restore native dan NetWatch lulus termasuk aktivasi, audit, kebijakan jaringan dan rollback.
- **Optimize** Tes Chromium (arsip `../deploy/production/tests/phase2-browser.cjs`) semula timeout karena memakai label sebelum APP-86. Setelah memakai nama aksesibel tombol dan dialog pencarian global saat ini, kedua peran lulus. Autentikasi ulang yang salah ditolak. Dua sesi admin dicabut, sesi Operator tetap aktif dan kode pemulihan MFA tidak dapat dipakai ulang.
- **Extend** Panduan kini menyertakan perintah tes lengkap. Drill rotasi memulihkan backup pra-rotasi. Drill enkripsi menolak kunci salah dan arsip yang diubah. Penanda rahasia sintetis tidak muncul pada keluaran audit, log Nginx, backend dan PostgreSQL, histori, insiden, bukti WebShield maupun PDF yang diperiksa. ID operasional tetap tersedia.

- [x] Uji admin dan pengguna biasa lewat UI serta API. Cakup sesi dicabut, pemulihan MFA, akses ditolak, akun impor dan restore backup lama.
- [x] Hak lama tidak meluas, jalur pemulihan admin teruji dan tindakan sensitif tercatat tanpa nilai rahasia. Periksa juga artefak log dan ekspor.

### Checklist rilis umum · Fase 2

Laporan rilis SEC-01–SEC-14 (arsip `OFI-PHASE2-RELEASE.md`) membedakan tes ulang, bukti sebelumnya untuk kode yang sama dan baseline dependensi historis. Verifikasi lokal ini tidak mencakup CI hosted atau pemindaian baru.

- [x] Petakan Preserve, Optimize, Extend, kompatibilitas, migrasi dan pemulihan per ID.
- [x] Catat kondisi awal, perubahan, hasil yang dituju dan tes regresi dengan data sintetis.
- [x] Verifikasi pemeriksaan Rust, lint, tes dan build frontend serta database aplikasi dan importer terpisah.
- [x] Verifikasi instalasi baru dan upgrade Compose dari skema 15 ke 66 dengan volume lama, termasuk histori, konfigurasi, pengguna dan API WebShield.
- [x] Uji restore native, NetWatch dan arsip pra-rotasi, termasuk penolakan kunci salah dan arsip yang diubah. Fixture privat tidak tersedia.
- [x] Dokumentasikan penonaktifan dan uji rollback tiga volume ke versi pra-Fase 2 pada skema 15.
- [x] Catat metrik sebelum dan sesudah, batas bukti dan tindak lanjut SEC-11 tanpa menyertakan rahasia.

<a id="fase-3"></a>

## Fase 3 — Akurasi monitoring domain

Gunakan metrik fase 1 dan kebijakan fase 2. Kerjakan profil dan override sebelum validasi. Definisikan format observasi dan simpan revisi profil sebelum menambah endpoint, diagnostik dan riwayat perubahan.

Mulai dari [Domain](../backend/src/domains.rs), [pemeriksaan jaringan](../backend/src/network.rs), [konfigurasi](../backend/src/configuration.rs).

### Fase 3 · P1

- [x] **APP-01** Tentukan daftar status HTTP yang diterima per domain atau endpoint dan tampilkan nilai aktual saat tidak cocok.
- [x] **APP-02** Validasi keyword wajib pada respons dengan batas ukuran dan penanganan konten terpotong.
- [x] **APP-03** Deteksi keyword terlarang tanpa menyimpan isi halaman dalam log.
- [x] **APP-04** Cocokkan judul halaman HTML setelah normalisasi spasi dan encoding.
- [x] **APP-05** Validasi tujuan akhir redirect, catat rantai yang disanitasi dan batasi jumlah pengalihan.
- [x] **APP-08** Atur interval, timeout, ambang latency, masa berlaku SSL serta jumlah konfirmasi per domain.
- [x] **APP-09** Sediakan profil Standard, Critical, API, Slow Response, Low Priority dan Custom. Tampilkan nilai efektif setelah override.
- [x] **APP-10** Bedakan Healthy, Degraded, Unstable, Down, Application Error, Maintenance, Unknown dan Stale. Pisahkan indikator SSL dan keamanan.
- [x] **APP-11** Rekam durasi DNS, TCP, TLS, waktu tunggu respons awal, unduh dan total. Tandai tahap yang tidak diukur tanpa mengisinya dengan nol.
- [x] **APP-12** Sediakan Quick Diagnostics untuk domain terdaftar dengan kebijakan, batas waktu dan validasi yang sama. Pisahkan hasil manual dari SLA rutin.
- [x] **APP-13** Tambahkan tag domain yang bisa dicari, diedit dan difilter.
- [x] **APP-14** Kelompokkan domain menurut kategori atau lingkungan seperti production, staging dan internal.
- [x] **APP-15** Tetapkan tingkat kritikalitas untuk prioritas pemeriksaan dan severity bawaan.
- [x] **APP-16** Edit konfigurasi massal dengan pratinjau perubahan, validasi dan hasil per domain.
- [x] **APP-17** Terapkan profil massal dengan pilihan mempertahankan override dan ringkasan dampak.
- [x] **APP-20** Catat revisi konfigurasi, aktor dan perbedaan nilai yang aman untuk ditampilkan.
- [x] **APP-49** Bandingkan kumpulan DNS record yang relevan tanpa terpengaruh urutan jawaban atau rotasi wajar.
- [x] **APP-50** Simpan riwayat kumpulan resolved IP beserta waktu teramati dan nilai sebelumnya.
- [x] **APP-51** Deteksi perubahan identitas sertifikat, penerbit dan masa berlaku. Tampilkan dalam inventaris SSL.
- [x] **APP-52** Catat riwayat renewal SSL dan perbarui pengingat kedaluwarsa.
- [x] **APP-53** Deteksi perubahan tujuan redirect yang sudah dinormalisasi dan disanitasi.
- [x] **APP-58** Tampilkan timeline perubahan domain dengan nilai sebelum dan sesudah, waktu serta tingkat kepentingan.
- [x] **APP-95** Tambahkan endpoint eksplisit di bawah domain, seperti /login dan /api/health. Batasi jumlah dan beban, laporkan hasil per path dan tentukan kontribusi ke status domain.

### Fase 3 · P2

- [x] **APP-06** Tetapkan ukuran minimum dan maksimum respons. Bedakan ukuran aktual dari hasil yang terpotong.
- [x] **APP-07** Validasi tipe konten dan nilai field JSON. Bedakan JSON rusak, field hilang dan nilai tidak sesuai.
- [x] **APP-18** Salin konfigurasi antar-domain tanpa menyalin identitas, secret atau history.
- [x] **APP-19** Sediakan catatan domain dengan waktu dan pengguna terakhir yang mengubahnya.
- [x] **APP-21** Arsipkan domain tanpa menghapus history. Uji pengaktifan kembali dan pemisahan periode observasi.
- [x] **APP-54** Deteksi perubahan judul halaman dengan aturan pengecualian untuk bagian dinamis.
- [x] **APP-55** Tandai perubahan ukuran respons yang signifikan terhadap baseline dan abaikan sampel tidak lengkap.
- [x] **APP-56** Pantau perubahan elemen konten stabil yang dipilih tanpa mengarsipkan seluruh halaman.
- [x] **APP-57** Catat perubahan header HTTP dari daftar aman, termasuk indikator keamanan yang relevan.

### Verifikasi fase 3

- **APP-01** Administrator dapat mengatur kode HTTP melalui Metadata Domain atau `PUT /monitor/domains/{domain}` dengan `accepted_http_status_codes`. Daftar memakai kode 100–599, diurutkan dan dideduplikasi. Nilai `null` atau kolom UI kosong memakai kebijakan domain semula. Pemeriksaan menilai kode respons akhir setelah redirect yang diizinkan dan mempertahankan kode aktual. Kartu menandai ketidakcocokan dan detail menampilkan daftar yang diterapkan pada observasi tersebut. Fixture TLS memverifikasi HTTP 404 dengan kebijakan bawaan, daftar yang menerima 404, dan daftar yang menolaknya. Empat tes integrasi TimescaleDB lulus, termasuk penerapan migrasi, validasi input, perubahan generasi, dan reset konfigurasi. Sebanyak 86 tes backend dan 40 tes frontend lulus. Build frontend juga lulus.

- **APP-02** Administrator dapat mengatur satu keyword literal UTF-8 per domain melalui Metadata Domain atau `required_http_keyword` pada API. Pencocokan peka huruf besar dan kecil, dengan batas 256 byte untuk keyword. Nilai `null` atau kolom kosong menonaktifkan validasi. Pemeriksaan memakai respons akhir dan mempertahankan batas 1 MiB untuk data sebelum dan sesudah dekompresi. Pencarian dilakukan per blok, dengan menyimpan hanya bagian akhir blok yang dapat melanjutkan kecocokan pada blok berikutnya. Detail mencatat hasil `matched`, `missing`, atau `incomplete` tanpa menyimpan isi respons. Respons tak lengkap menghasilkan `incomplete` meskipun keyword sudah terbaca. Domain dengan keyword wajib dinilai sehat jika status HTTP diterima dan keyword ditemukan pada respons lengkap. Fixture mencakup HTTP 200 dengan isi salah, keyword yang melintasi batas baca, respons terputus, dan payload gzip yang melewati batas dekompresi. Sebanyak 87 tes backend, 4 tes integrasi TimescaleDB, dan 40 tes frontend lulus, serta build frontend berhasil. Tes integrasi cache restore sempat mengalami deadlock saat pembersihan skema dan lulus pada pengulangan di database baru.

- **APP-03** Administrator dapat mengatur satu keyword terlarang literal UTF-8 per domain dari Metadata Domain atau melalui `forbidden_http_keyword` pada API. Pencocokan peka huruf besar dan kecil, dengan batas 256 byte untuk keyword. Nilai `null` atau kolom kosong menonaktifkannya. Validasi berbagi pembacaan respons dan batas 1 MiB dengan APP-02. Hasilnya `detected` jika keyword sudah ditemukan, `clear` jika respons lengkap tanpa kecocokan, atau `incomplete` jika pembacaan berhenti sebelum ketiadaan keyword dapat dipastikan. Domain dengan aturan ini hanya dapat dinilai sehat jika hasilnya `clear` dan pemeriksaan lain lulus. Log monitoring tidak menerima isi halaman, dan observasi hanya mencatat hasil validasi. Fixture memverifikasi kecocokan lintas blok, kombinasi dengan keyword wajib, respons terpotong, batas dekompresi, dan ketiadaan teks fixture pada observasi terserialisasi. Sebanyak 88 tes backend, 4 tes integrasi TimescaleDB, dan 40 tes frontend lulus, serta build frontend berhasil. Tes API mencakup validasi input, penyimpanan, perubahan generasi, dan penonaktifan aturan.

- **APP-04** Administrator dapat mengatur judul HTML yang diharapkan dari Metadata Domain atau melalui `expected_http_title` pada API. Batas input 512 byte. Nilai `null` atau kolom kosong menonaktifkan validasi. Pemeriksaan membaca `<title>` di kepala dokumen pada respons akhir. BOM, charset HTTP, dan deklarasi meta dipertimbangkan dalam urutan tersebut. Tanpa deklarasi yang dikenali, respons dibaca sebagai UTF-8 jika valid, lalu Windows-1252. Parser mengurai entitas HTML. Spasi di awal dan akhir dibuang, rentetan spasi disatukan, dan teks dinormalisasi ke Unicode NFC sebelum perbandingan peka huruf besar dan kecil. Validasi memakai pembacaan respons yang sama dengan APP-02 dan APP-03 serta batas 1 MiB. Respons lengkap hanya ditampung sementara di memori untuk domain yang memakai aturan judul. Respons tidak lengkap menghasilkan `incomplete`. Detail menyimpan hasil pencocokan tanpa menyalin judul aktual atau isi halaman ke observasi. Fixture mencakup UTF-8, UTF-16 dengan BOM, Windows-1252, entitas HTML, judul yang berbeda, tipe non-HTML, dan respons terpotong. Sebanyak 91 tes backend, 4 tes integrasi TimescaleDB, dan 40 tes frontend lulus, serta build frontend berhasil.

- **APP-05** Administrator dapat mengatur URL akhir yang diharapkan melalui Metadata Domain atau `expected_http_final_url` pada API. URL konfigurasi memakai HTTP atau HTTPS, dengan batas 2048 byte dan tanpa kredensial, query, atau fragmen. Nilai `null` atau kolom kosong menonaktifkan validasi. Pemeriksaan membandingkan skema, host kanonis, port efektif, dan path hasil parsing pada respons akhir. Query aktual diabaikan saat pencocokan. Ketidakcocokan menurunkan status kesehatan sambil mempertahankan kode HTTP aktual. Rantai yang dicatat berisi origin dari respons redirect yang diteruskan ke tahap berikutnya, sedangkan origin respons terakhir ditampilkan terpisah. Observasi tidak menyimpan path, query, fragmen, atau kredensial dari rantai. Batas tiga pengalihan berlaku per percobaan, dengan kebijakan jaringan tiap tujuan, perlindungan downgrade, dan deteksi loop yang sudah ada. Fixture memverifikasi kecocokan dan ketidakcocokan URL, rantai lintas host yang disanitasi, serta tidak adanya permintaan jaringan untuk pengalihan keempat. Sebanyak 92 tes backend, 4 tes integrasi TimescaleDB, dan 40 tes frontend lulus, serta build frontend berhasil.

- **APP-08** Metadata Domain dan API mendukung `scan_interval_override` (60–86.400 detik), `check_timeout_override` (1–20 detik), `latency_threshold_ms` (1–20.000 ms), `ssl_warn_days_override` dan `ssl_critical_days_override` (0–36.500 hari), serta `failure_confirmations_override` (1–10.000 kegagalan beruntun). Nilai kosong atau `null` mengikuti perilaku bawaan. Timeout domain membatasi anggaran jaringan job terjadwal dan manual, dengan tetap menghormati timeout manual yang lebih pendek. Ambang latency tetap memakai aturan pengiriman alert yang ada dan tidak mengubah status HTTP atau SLA. Ambang SSL berlaku pada digest terjadwal dan manual. Jika ambang SSL diisi sebagian, nilai efektif yang diwarisi disesuaikan agar ambang kritis tidak melewati peringatan. Jumlah konfirmasi mengatur pembukaan insiden. Perilaku pemulihan tetap mengikuti aturan yang ada. Verifikasi TimescaleDB mencakup empat tes konfigurasi domain, empat tes alert, tiga regresi pipeline scheduler, serta masing-masing satu tes digest SSL terjadwal dan manual. Fixture memverifikasi interval 120 detik, anggaran terjadwal 7 detik, permintaan manual lebih pendek 2 detik, alert latency pada ambang 250 ms, pembukaan insiden setelah tiga kegagalan beruntun, dan perubahan kelayakan serta tingkat keparahan digest berdasarkan override SSL. Sebanyak 92 tes backend dan 40 tes frontend lulus. Build produksi frontend berhasil.

- **APP-09** Metadata Domain menyimpan `monitoring_profile` dan menampilkan `effective_monitoring` setelah override tersimpan. Domain lama memakai Standard yang mewarisi kebijakan sebelumnya. Custom juga mewarisi nilai bawaan untuk kolom kosong. Beralih profil mempertahankan override APP-08. Timeout manual yang lebih pendek tetap berlaku. Ambang latency kosong memakai deteksi adaptif dan ambang SSL efektif dijaga agar kritis tidak melewati peringatan.

  | Profil | Interval (detik) | Timeout (detik) | Latency (ms) | SSL peringatan / kritis (hari) | Konfirmasi gagal |
  |---|---:|---:|---:|---:|---:|
  | Standard | Bawaan | 20 | Adaptif | Bawaan | Bawaan |
  | Critical | 60 | 5 | 500 | 45 / 14 | 1 |
  | API | 60 | 5 | 800 | 30 / 7 | 2 |
  | Slow Response | 120 | 20 | 3.000 | 30 / 7 | 3 |
  | Low Priority | 300 | 10 | 2.000 | 14 / 3 | 3 |
  | Custom | Bawaan | 20 | Adaptif | Bawaan | Bawaan |

  Verifikasi mencakup keenam profil, prioritas override, nilai efektif pada API, penerapan profil API pada pipeline monitoring, scheduler, dan digest SSL terjadwal serta manual. Sebanyak 92 tes unit backend, 9 tes integrasi TimescaleDB, 40 tes frontend, dan build produksi frontend lulus.

- **APP-10** Kartu dan detail menampilkan kesehatan domain secara terpisah dari status operasional pemeriksaan dan metrik uptime. **Maintenance** menunjukkan monitoring yang dijeda operator. **Stale** menunjukkan observasi lama, sedangkan **Unknown** menunjukkan observasi belum tersedia, tidak dapat diandalkan, atau penyegaran gagal. Untuk observasi aktif dan segar, **Unstable** memakai status flapping pada generasi domain saat ini. **Application Error** menunjukkan kegagalan respons atau validasi aplikasi, **Down** menunjukkan gangguan yang menghalangi pemeriksaan, dan **Degraded** menunjukkan latency melewati ambang, anomali latency, atau respons yang hanya dapat diverifikasi sebagian. Observasi yang sehat tampil sebagai **Healthy**. Indikator SSL tetap terpisah. Detail menampilkan hasil pemindaian keamanan terakhir melalui API yang sudah ada, termasuk kondisi belum dipindai dan hasil parsial. Klasifikasi tampilan memakai observasi yang sama dengan monitoring dan mempertahankan perhitungan uptime serta SLA. Fixture frontend memverifikasi kedelapan status dan independensi indikator. Sebanyak 93 tes unit backend, tiga regresi pipeline TimescaleDB, 42 tes frontend, dan build produksi frontend lulus.

- **APP-11** Observasi mencatat DNS, TCP, TLS, TTFB, unduh, dan total dalam milidetik pada `evidence.timings_ms`. DNS mengukur pemanggilan resolver, TCP mengukur koneksi, dan TLS mengukur handshake HTTP melalui TLS. TTFB dihitung dari awal pengiriman permintaan hingga byte respons pertama. Unduh mengukur pembacaan body hingga selesai atau sampai pembacaan dihentikan. Tahap HTTP yang terukur dijumlahkan lintas redirect, percobaan ulang, dan fallback. Total mengukur satu pemeriksaan, termasuk waktu tunggu dan diagnostik SSL terpisah jika dijalankan. Tahap yang dilewati atau belum menghasilkan pengukuran bernilai `null`. Detail menampilkan **Tidak diukur** untuk nilai tersebut dan untuk observasi lama tanpa timing per tahap. Latency dan total yang sudah dipakai oleh integrasi lama tetap tersedia. Fixture memverifikasi DNS yang dilewati untuk alamat IP, respons tanpa body, kegagalan TLS, serta penyimpanan timing pada riwayat. Sebanyak 94 tes unit backend, tiga regresi pipeline TimescaleDB, 42 tes frontend, dan build produksi frontend lulus.

- **APP-12** Administrator dapat menjalankan **Quick Diagnostics** dari detail domain terdaftar yang aktif dan sedang dipantau. API `POST /monitor/diagnostics/{domain}` menerima kunci idempotensi dan hasilnya tersedia di `GET /jobs/{id}`. Job memakai antrean, pembatasan konkurensi, lease, kebijakan jaringan, timeout efektif, validasi HTTP dan konten, serta timing yang sama dengan pemeriksaan rutin. Hasil diagnostik disimpan pada job dan tampil di panel tersendiri. Riwayat rutin, hasil terakhir, jadwal, alert, insiden, dan SLA tetap menggunakan observasi monitoring. Tindakan **Periksa ulang** mempertahankan perilaku pemeriksaan manual yang sudah ada. Fixture menolak domain yang belum terdaftar dan memverifikasi timeout profil, status HTTP yang diterima, ambang latency, timing, serta kesetaraan data rutin sebelum dan sesudah diagnostik. Sebanyak 94 tes unit backend, tiga regresi TimescaleDB, 43 tes frontend, dan build produksi frontend lulus.

- **APP-13** Tag memakai metadata domain yang sudah tersimpan sebagai teks pisah koma, termasuk tag operasional `monitor-critical`. Administrator dapat menambah, mengubah, atau menghapus tag di Metadata Domain. Manajemen Domain mendukung pencarian potongan tag dan filter pilihan ganda dengan kecocokan tag utuh. Pilihan tag memakai logika OR dan dapat digabung dengan filter lain. Dashboard memakai tag domain yang sama dan tetap menampilkan kategori lingkungan untuk domain tanpa tag. Identitas tag mengabaikan kapitalisasi dan menormalisasi Unicode, dengan ejaan pertama sebagai label tampilan. Pembaruan tag memakai kontrak API yang sudah ada dan mempertahankan generasi domain serta revisi jadwal. Empat tes integrasi TimescaleDB lulus, termasuk simpan, baca, dan hapus tag. Sebanyak 45 tes frontend dan build produksi lulus, termasuk fixture kapitalisasi, Unicode, duplikasi, dan tag bernama All.

- **APP-14** Metadata Domain menyediakan lingkungan Production, Staging, Internal, dan Development serta kategori layanan yang memakai field `service_type` yang sudah ada. Lingkungan kosong tetap tanpa penetapan. Dashboard dapat dikelompokkan menurut lingkungan atau kategori setelah filter status dan tag diterapkan. Tampilan datar tetap menjadi bawaan. Manajemen Domain dapat mencari dan menyaring lingkungan serta kategori. Nilai Internal diterima melalui API dan impor, tanpa mengubah visibilitas, tag, generasi, atau revisi jadwal domain. Verifikasi lulus untuk empat tes integrasi TimescaleDB, 11 tes importer tanpa database, 47 tes frontend, dan build produksi. Fixture memeriksa domain yang belum dikelompokkan, kategori yang melintasi lingkungan, serta penyimpanan dan pengosongan lingkungan.

- **APP-15** Metadata Domain menyediakan kritikalitas Critical, High, Normal, Low, atau Bawaan. Pilihan eksplisit lebih dulu daripada tag lama `monitor-critical`. Scheduler menggeser kunci urutan domain yang sudah jatuh tempo masing-masing sebesar +5, +3, 0, dan −3 detik prioritas. Jadwal berikutnya, interval, serta urutan FIFO job yang sudah masuk antrean tetap memakai mekanisme lama. Tanpa pilihan eksplisit, tag `monitor-critical` mempertahankan bonus 5 detik dan semua domain memakai severity insiden `critical` seperti sebelumnya. Pilihan eksplisit menetapkan severity insiden baru dan alert offline menjadi `critical`, `high`, `medium`, atau `low`. Alert pemulihan, SSL, dan latency mengikuti kebijakan masing-masing. Severity tercatat pada insiden saat dibuka dan tersedia lewat API. Mengubah kritikalitas tidak mengubah generasi atau revisi jadwal. Fixture memverifikasi batas prioritas terhadap domain yang lebih lama menunggu, prioritas Critical tanpa tag, Low yang mengesampingkan tag lama, serta severity High pada insiden dan alert offline dengan pemulihan tetap info. Sebanyak 94 tes unit backend, 12 tes integrasi TimescaleDB, 47 tes frontend, dan build produksi frontend lulus. Tes metadata cache restore sempat mengalami deadlock saat pembersihan skema dan lulus pada pengulangan di fixture baru.

- **APP-16** Administrator dapat memilih hingga 50 domain di Manajemen Domain lalu memilih kolom yang ingin diubah. `POST /monitor/domains/bulk/preview` membaca metadata dan mengembalikan nilai sebelum dan sesudah, tanpa menulis. Validasi memakai aturan edit tunggal, termasuk hubungan ambang SSL setelah perubahan digabung dengan metadata masing-masing domain. `POST /monitor/domains/bulk/apply` menerima domain yang siap beserta versi pratinjau yang terikat ke identitas domain, revisi row, instans, dan isi perubahan. Perubahan setelah pratinjau menghasilkan konflik untuk domain yang terdampak. Penerapan memakai transaksi, audit, lifecycle, dan rekonsiliasi scheduler yang sama dengan edit tunggal. Setiap domain memiliki hasil sendiri, sehingga kegagalan satu domain tidak membatalkan perubahan domain lain. Fixture memverifikasi pratinjau tanpa penulisan, penolakan akses pengguna biasa, validasi SSL per domain, domain tanpa perubahan, domain hilang, patch yang berbeda dari pratinjau, konflik metadata, serta keberhasilan parsial dengan audit dan lifecycle. Sebanyak 94 tes unit backend, 5 tes integrasi TimescaleDB, 48 tes frontend, dan build produksi frontend lulus.

- **APP-17** Dari pilihan domain di Manajemen Domain, administrator dapat menerapkan satu profil pada hingga 50 domain. Override interval, timeout, latency, SSL, dan konfirmasi dipertahankan secara bawaan. Pengosongan override adalah pilihan eksplisit dan tidak mengubah tag, kritikalitas, atau aturan validasi aplikasi. Pratinjau menampilkan perubahan konfigurasi dan nilai efektif per domain, jumlah domain siap, tanpa perubahan, dan gagal, serta jumlah override yang dipertahankan atau dikosongkan. Versi pratinjau profil terikat juga ke revisi konfigurasi global agar perubahan nilai bawaan tidak diterapkan dengan pratinjau lama. Penerapan memakai transaksi per domain, audit, dan lifecycle APP-16. Fixture memverifikasi profil dengan override dipertahankan, override dikosongkan, nilai efektif sebelum dan sesudah simpan, dan pratinjau yang ditolak setelah revisi global berubah. Sebanyak 94 tes unit backend, 11 tes integrasi TimescaleDB, 48 tes frontend, dan build produksi frontend lulus.

- **APP-20** Audit konfigurasi global mencatat revisi sebelum dan sesudah, aktor, waktu, dan perubahan field yang aman. Edit domain tunggal, massal, dan penerapan profil massal memakai revisi metadata per domain, disertai revisi global saat perubahan disimpan. Edit domain tanpa perubahan nilai tidak menambah revisi metadata. Riwayat memakai audit transaksional yang sudah ada dan tidak mengubah generasi atau revisi jadwal untuk edit yang sebelumnya tidak mengubah keduanya. Nilai numerik, boolean, enum, dan kode status yang diizinkan ditampilkan sebelum dan sesudah. Field bebas, data PIC, keyword, URL, aturan jaringan, serta secret dicatat sebagai perubahan tanpa nilai mentah. Administrator dapat membuka **Riwayat konfigurasi** dari Konfigurasi atau Metadata Domain, atau memakai `GET /config/revisions` dengan domain opsional dan paginasi berbasis cursor. Fixture memverifikasi aktor, urutan revisi, perubahan nilai yang aman, perubahan tanpa nilai mentah, edit tanpa perubahan, paginasi, dan penolakan akses pengguna biasa. Nilai sintetis untuk secret, jaringan, kontak, keyword, dan path URL tidak ditemukan pada audit tersimpan maupun respons riwayat. Sebanyak 94 tes unit backend, 7 tes integrasi TimescaleDB, 49 tes frontend, dan build produksi frontend lulus.

- **APP-49** Bandingkan himpunan A dan AAAA secara terpisah dari hasil resolusi hostname awal yang sudah lolos kebijakan jaringan. Urutan, duplikat, dan representasi IPv4-mapped tidak mengubah hasil. Himpunan yang masih berbagi alamat dianggap rotasi. Himpunan tanpa irisan dikonfirmasi setelah muncul identik pada dua observasi DNS valid berturut-turut. Kegagalan DNS, target IP literal dan Quick Diagnostics tidak memperbarui acuan. Detail domain menampilkan status dan jumlah alamat per jenis record. Acuan dan kandidat disimpan sebagai state internal per generasi domain, sementara riwayat hasil menyimpan status dan jumlah. Pemeriksaan memakai resolver yang sama tanpa kueri tambahan. Sebanyak 96 tes unit backend, 8 tes integrasi TimescaleDB, 49 tes frontend, dan build produksi frontend lulus.

- **APP-50** Riwayat DNS internal menyimpan kumpulan IP kanonis pertama dan setiap perubahan kumpulan berikutnya per generasi domain. Setiap entri mencatat waktu observasi, kumpulan saat itu, dan kumpulan sebelumnya jika ada. Rotasi yang menghasilkan kumpulan berbeda tetap tercatat sebagai observasi, dengan klasifikasi APP-49 tetap berlaku. Urutan, duplikat, kegagalan resolusi, dan Quick Diagnostics tidak menambah entri. Penulisan memakai transaksi pemeriksaan rutin. Fixture memverifikasi nilai sebelumnya, waktu observasi, deduplikasi, dan pemisahan data dari hasil monitoring. Sebanyak 96 tes unit backend dan 8 tes integrasi TimescaleDB lulus.

- **APP-51** Inventaris SSL di Manajemen Domain menampilkan jenis dan waktu perubahan terakhir pada TLS port 443. Pemeriksaan rutin membandingkan sidik jari SHA-256 sertifikat leaf, identitas penerbit yang tercantum di sertifikat, dan waktu awal serta akhir masa berlaku hingga tingkat detik. Sertifikat terverifikasi pertama pada setiap generasi domain menjadi acuan. Kegagalan verifikasi, port alternatif dan Quick Diagnostics tidak memperbarui acuan. Pemeriksaan berikutnya yang tidak menemukan perubahan tetap membawa waktu perubahan terakhir. Deteksi memakai sertifikat dari handshake yang sudah ada. Fixture memverifikasi pergantian identitas dan penerbit, perubahan masa berlaku dalam hari yang sama, serta penerusan indikator melalui API ringkasan inventaris. Sebanyak 96 tes unit backend, 9 tes integrasi TimescaleDB, 49 tes frontend, dan build produksi frontend lulus.

- **APP-52** Riwayat internal mencatat renewal ketika sertifikat TLS 443 terverifikasi berganti sidik jari, waktu mulai tidak mundur, dan waktu kedaluwarsa bertambah. Setiap entri menyimpan waktu observasi, sidik jari, dan masa berlaku lama serta baru. Penulisan berlangsung dalam transaksi pemeriksaan dan deduplikasi berlaku per sertifikat dalam generasi domain. Digest terjadwal dan manual menggunakan kedaluwarsa sertifikat terverifikasi terbaru dengan dukungan hasil lama. Setelah renewal, pengingat yang masih mengantre diperiksa saat akan dikirim. Isi dan severity diperbarui jika masih memenuhi ambang domain, atau pengingat dibatalkan jika sudah di luar ambang. Jadwal harian, ambang per domain, dan notifikasi yang telah terkirim tetap dipertahankan. Sebanyak 96 tes unit backend, 14 tes integrasi TimescaleDB, 49 tes frontend, dan build produksi frontend lulus.

- **APP-53** Bandingkan tujuan akhir antar pemeriksaan rutin per generasi domain. Gunakan skema, host kanonis, port efektif, dan path yang dinormalisasi. Encoding karakter unreserved yang ekuivalen tidak memicu perubahan. Query diabaikan dan path hanya disimpan sebagai sidik jari di acuan internal. Kebijakan APP-05 untuk rantai, batas pengalihan, kredensial dan fragmen tetap berlaku. Rantai yang belum mencapai respons akhir dan Quick Diagnostics tidak mengubah acuan. Detail domain menampilkan waktu dan jenis perubahan terakhir, origin sebelum dan sesudah, serta penanda jika path berbeda. Fixture memverifikasi variasi encoding, perubahan lintas dan dalam origin, penambahan dan penghapusan redirect, serta bahwa sidik jari path tidak masuk riwayat hasil. Sebanyak 97 tes unit backend, 10 tes integrasi TimescaleDB, 49 tes frontend, dan build produksi frontend lulus.

- **APP-58** Detail Domain menampilkan timeline perubahan kumpulan IP DNS, tujuan redirect, sertifikat, renewal, dan revisi konfigurasi. Setiap entri menunjukkan waktu WIB, tingkat kepentingan, dan nilai sebelum serta sesudah yang tersedia. Tingkat tinggi berlaku untuk perubahan origin redirect, penerbit, atau masa berlaku sertifikat yang memendek. Renewal ditampilkan sebagai informasi. Perubahan lain diberi tingkat sedang. Nilai path dan field konfigurasi yang dilindungi disembunyikan. Revisi konfigurasi hanya tersedia bagi administrator. Untuk perubahan sertifikat lama yang tidak merekam nilai sebelumnya, timeline membiarkannya kosong. API memakai sumber riwayat yang sudah ada dengan paginasi cursor dan urutan deterministik ketika waktu sama. Fixture memverifikasi deduplikasi, izin akses, penyamaran, nilai sebelum dan sesudah, dan paginasi lintas sumber. Sebanyak 97 tes unit backend, 17 tes integrasi TimescaleDB, 49 tes frontend, dan build produksi frontend lulus.

- **APP-95** Metadata Domain menerima maksimal tiga path unik per domain, dengan pilihan wajib atau opsional. Pemeriksaan menggunakan domain terdaftar dan kebijakan jaringan yang sama, termasuk fallback HTTP yang sudah diotorisasi untuk pemeriksaan utama. Endpoint diperiksa berurutan setelah pemeriksaan utama, memakai pembatas koneksi yang sudah ada dan sisa tenggat pemeriksaan, dengan batas satu detik per path. Setiap path mendapat satu GET dan dinilai lulus pada HTTP 2xx. Pemeriksaan berhenti setelah header dan tidak mengikuti redirect. Hasil per path berisi status HTTP aktual, durasi dan alasan gagal atau dilewati. Endpoint wajib yang gagal membuat status domain Application Error saat aplikasi utama dapat dijangkau. Endpoint opsional atau yang tidak sempat diperiksa tidak mengubah status domain. Kode HTTP dan latensi pemeriksaan utama tetap ditampilkan. Detail Domain dan Quick Diagnostics menampilkan hasil per path. Fixture lokal memverifikasi batas permintaan, validasi path, hasil wajib dan opsional, serta pemeriksaan terjadwal dan manual. Sebanyak 98 tes unit backend, 17 tes integrasi TimescaleDB, 49 tes frontend, dan build produksi frontend lulus.

  Verifikasi ulang APP-95 setelah APP-94. [Hasil endpoint](../frontend/src/components/EndpointResults.jsx) digunakan bersama oleh detail domain, Quick Diagnostics dan aksi cepat Diagnostik di dashboard tanpa permintaan tambahan. Chrome dengan API simulasi pada 360, 390, 1.150 dan 1.200 piksel memverifikasi hak akses, hasil wajib dan opsional, status dilewati, HTTP, durasi nol, validasi JSON dan alasan kegagalan. Sebanyak 107 tes frontend dan 3 tes backend dengan filter `endpoint_` lulus, termasuk batas permintaan dan kontribusi endpoint wajib. Tes integrasi scheduler dengan TimescaleDB terisolasi dan TLS wildcard dilewati pada pengujian ulang ini. ESLint berkas terkait, detektor Impeccable dan build produksi lulus dengan peringatan ukuran bundel Vite.

- **APP-07** Endpoint API dapat mengaktifkan validasi field JSON di Metadata Domain. Aturan menggunakan JSON Pointer dan nilai skalar yang diharapkan. Pemeriksaan menerima `application/json` dan `application/*+json`, meminta respons tanpa kompresi dan membaca maksimal 64 KiB, dengan satu byte tambahan untuk mendeteksi kelebihan batas. Batas waktu, kebijakan jaringan dan kontribusi wajib atau opsional mengikuti APP-95. Detail Domain dan Quick Diagnostics menampilkan kode HTTP aktual dan membedakan tipe konten, kompresi yang tidak didukung, JSON rusak atau tidak lengkap, ukuran melebihi batas, field hilang dan nilai tidak sesuai. Isi respons dan nilai aktual field tidak disimpan. Fixture memverifikasi konfigurasi, pemisahan status wajib dan opsional, validasi pada TLS, penyimpanan hasil, dan diagnostik. Sebanyak 99 tes unit backend, 10 tes integrasi TimescaleDB, 49 tes frontend, dan build produksi frontend lulus.

- **APP-06** Metadata Domain menyediakan batas minimum dan maksimum inklusif, masing-masing opsional, untuk ukuran body respons akhir setelah decoding. Nilai dapat dikonfigurasi dari 0 byte hingga 1 MiB. Pemeriksaan memakai aliran respons dan batas pembacaan yang sudah ada. Ukuran aktual dicatat hanya setelah body selesai dibaca. Jika pembacaan terpotong, hasil mencatat byte yang terbaca dan hanya menyatakan pelanggaran maksimum bila jumlah tersebut sudah melampaui batas. Hasil lengkap di bawah minimum atau di atas maksimum menghasilkan Application Error dengan kode HTTP aktual tetap tersedia. Detail Domain dan Quick Diagnostics membedakan ukuran aktual, byte yang terbaca, dan riwayat lama yang kelengkapannya tidak diketahui. Fixture memverifikasi respons kosong, batas inklusif, respons di luar batas, respons terpotong, dan penyimpanan konfigurasi. Sebanyak 100 tes unit backend, 17 tes integrasi TimescaleDB, 49 tes frontend, dan build produksi frontend lulus.

- **APP-18** Administrator dapat memilih sampai 50 domain tujuan di Manajemen Domain lalu memilih sumber melalui **Salin konfigurasi**. Pratinjau mengambil profil, override interval, timeout, latency, SSL, dan konfirmasi, kebijakan dan kode HTTP, batas ukuran respons, serta kritikalitas dari daftar field yang eksplisit. Identitas, metadata kepemilikan, status aktif dan publik, fallback HTTP, endpoint, aturan konten, secret, dan riwayat tetap milik domain masing-masing. Nilai kosong pada sumber menghapus override terkait pada tujuan. Penerapan memakai nilai sumber saat pratinjau dan memeriksa versi setiap tujuan serta isi patch. Perubahan tujuan setelah pratinjau menghasilkan konflik untuk tujuan tersebut. Validasi, audit, dan rekonsiliasi scheduler memakai alur edit massal yang sudah ada. Fixture memverifikasi izin, pratinjau tanpa penulisan, penolakan patch yang berubah, keberhasilan parsial, dan integritas identitas serta riwayat. Sebanyak 100 tes unit backend, 8 tes integrasi TimescaleDB, 50 tes frontend, dan build produksi frontend lulus.

- **APP-19** Metadata Domain menyediakan catatan operasional teks biasa hingga 4.000 byte, terpisah dari deskripsi. Pengguna terautentikasi dapat membaca dan administrator dapat mengedit atau mengosongkan catatan melalui editor satu domain. Waktu dan nama pengguna terautentikasi disimpan bersama perubahan dalam transaksi metadata yang sama. Tampilan menampilkan waktu dalam WIB, termasuk setelah penghapusan catatan. Penyimpanan tanpa perubahan isi dan edit kolom lain tidak mengganti pengubah terakhir. Audit mencatat field catatan yang berubah dengan nilai disamarkan. Penyalinan konfigurasi dan penjadwalan pemeriksaan tetap mengikuti alur yang ada. Fixture memverifikasi akses baca dan tulis, penolakan identitas pengubah dari klien, batas byte, dua administrator, edit tanpa perubahan, penghapusan, dan audit. Sebanyak 100 tes unit backend, 9 tes integrasi TimescaleDB, 50 tes frontend, dan build produksi frontend lulus.

- **APP-21** Administrator dapat mengarsipkan domain dan mengaktifkannya kembali dari Arsip Domain di Manajemen Domain. Daftar arsip memakai paginasi. Arsip menghentikan jadwal tanpa menghapus identitas, konfigurasi, atau riwayat yang tersimpan. Aktivasi kembali memakai identitas yang sama, menandai hasil lama sebagai usang sampai observasi baru tersedia, serta memulai generasi pemantauan baru dengan urutan observasi satu. API histori menampilkan generasi yang tercatat. Fixture memverifikasi riwayat tetap sama saat domain diarsipkan, pekerjaan generasi lama dibatalkan, jeda arsip dikecualikan dari SLA, jadwal aktif kembali, dan hasil baru tersimpan terpisah dari observasi lama. Sebanyak 100 tes unit backend, 12 tes integrasi TimescaleDB, 50 tes frontend, dan build produksi frontend lulus.

- **APP-54** Administrator dapat mengaktifkan deteksi perubahan judul di Metadata Domain dan menentukan hingga tiga pola regex pengecualian. Deteksi memakai judul HTML respons akhir yang lengkap setelah decoding dan normalisasi APP-04. Bagian yang cocok dengan pola diabaikan untuk perbandingan perubahan. Validasi judul eksak dan status kesehatan tetap mengikuti aturan yang sudah ada. Hanya sidik jari judul stabil disimpan sebagai acuan internal per generasi domain. Detail Domain menampilkan hasil perbandingan dan waktu perubahan terakhir tanpa menyimpan judul mentah di riwayat. Respons terpotong, judul yang tidak tersedia, dan Quick Diagnostics tidak memperbarui acuan. Fixture memverifikasi perubahan dinamis dan stabil, konfigurasi, respons terpotong, validasi eksak dan API riwayat. Sebanyak 102 tes unit backend, 20 tes integrasi TimescaleDB, 50 tes frontend, dan build produksi frontend lulus.

- **APP-55** Pemeriksaan rutin membandingkan ukuran body aktual hasil decoding dengan median hingga tujuh respons 2xx lengkap sebelumnya pada generasi domain yang sama. Perbandingan dimulai setelah tiga sampel awal. Kenaikan atau penurunan ditandai jika selisih mencapai minimal 50% dari median dan 128 byte. Acuan bergulir menyesuaikan ukuran yang bertahan. Respons terpotong, hasil tanpa ukuran aktual, respons non-2xx, dan Quick Diagnostics tidak mengubah acuan atau menghasilkan penanda. Detail Domain menampilkan median dan selisih, sementara Histori Pemeriksaan menandai sampel yang berubah signifikan. Penanda tidak mengubah penilaian kesehatan atau SLA. Fixture memverifikasi ambang, pemisahan generasi, sampel yang dikecualikan, hasil histori, dan pemisahan diagnostik dari pemeriksaan rutin. Sebanyak 104 tes unit backend, 12 tes integrasi TimescaleDB, 50 tes frontend, dan build produksi frontend lulus.

- **APP-56** Metadata Domain menyediakan hingga tiga selektor sederhana berbasis tag, ID, atau kelas. Pemeriksaan memakai satu parsing HTML respons akhir yang sama dengan pemeriksaan judul. Setiap selektor harus cocok dengan tepat satu elemen dan teks yang dibandingkan dibatasi 4 KiB per elemen. Spasi dan Unicode dinormalisasi sebelum sidik jari dihitung. Halaman dan teks mentah tidak disimpan. Acuan sidik jari disimpan per selektor dan generasi. Elemen hilang, ambigu, kosong, melebihi batas, serta respons tidak lengkap ditampilkan sebagai kondisi terpisah tanpa mengganti acuan. Quick Diagnostics melaporkan hasil ekstraksi tanpa memperbarui acuan rutin. Detail Domain menampilkan hasil dan waktu perubahan terakhir per elemen tanpa mengubah status kesehatan. Fixture memverifikasi seleksi, normalisasi, batas, diskualifikasi respons terpotong, perbandingan independen dan API histori. Sebanyak 106 tes unit backend, 22 tes integrasi TimescaleDB, 50 tes frontend, dan build produksi frontend lulus.

- **APP-57** Bandingkan sembilan header dari respons HTTP akhir, mencakup Content-Type, HSTS, CSP, X-Frame-Options, X-Content-Type-Options, Referrer-Policy, Permissions-Policy, Cross-Origin-Opener-Policy, dan Cross-Origin-Resource-Policy. Perbandingan memakai sidik jari internal per generasi domain. Cookie, otorisasi, Location dan header di luar daftar tidak masuk perbandingan. Rotasi nilai nonce dan perubahan tujuan pelaporan CSP diabaikan. Header yang tidak dapat dibaca atau melampaui 4 KiB per nama tidak mengubah acuan. Quick Diagnostics dan rantai redirect yang belum selesai tidak memperbarui acuan. Detail Domain dan Timeline Perubahan mencatat penambahan, penghapusan dan perubahan dengan waktu observasi serta nilai aman, seperti max-age HSTS. Nilai mentah CSP dan header bertipe teks bebas tidak dicatat. Fixture memverifikasi daftar aman, rotasi nonce, penambahan, penghapusan, perubahan dan deduplikasi timeline. Sebanyak 108 tes unit backend, 14 tes integrasi TimescaleDB, 50 tes frontend, dan build produksi frontend lulus.

- [x] Gunakan fixture untuk HTTP 200 dengan konten salah, redirect, TLS gagal, timeout, JSON rusak, rotasi DNS dan endpoint tambahan yang gagal saat halaman utama sehat.
- [x] Domain lama tetap berjalan dengan konfigurasi bawaan. Status, alasan dan durasi dapat ditelusuri. Ulangi uji kapasitas dengan beberapa endpoint per domain sebelum menaikkan batas.

**Verifikasi regresi.** Fixture mencakup HTTP 200 dengan konten salah, redirect, TLS gagal, timeout, JSON rusak, rotasi DNS, dan kegagalan endpoint wajib ketika respons utama diterima. Regresi scheduler, diagnostik, arsip, dan digest SSL terjadwal serta manual juga lulus. Domain yang dibuat pada skema migrasi 0002 mempertahankan identitas, tag, dan observasi lama setelah migrasi penuh. Domain tersebut kembali diperiksa dengan profil Standard dan kebijakan HTTP bawaan. Hasil menyimpan status HTTP aktual dan durasi, sementara fixture negatif memverifikasi alasan kegagalan. Lulus 108 tes unit backend, 28 tes integrasi TimescaleDB, 50 tes frontend, serta build produksi frontend.

**Uji kapasitas lokal.** Dua skenario masing-masing memakai jendela 30 detik, 8 slot scheduler, 100 domain dengan 3 endpoint dan 1 domain lama tanpa endpoint. Worker dan TimescaleDB berjalan di kontainer masing-masing dengan 2 vCPU. Fixture memakai TCP dan TLS loopback pada build debug. Jumlah observasi dan hasil endpoint mencakup pemeriksaan ulang yang selesai dalam jendela.

| Jeda respons fixture | Domain teramati | Observasi | Endpoint lulus | Timeout | P95 durasi probe | Puncak job aktif teramati |
|---|---:|---:|---:|---:|---:|---:|
| 10 ms | 101/101 | 141 | 417 | 0 | 90,9 ms | 7 |
| 150 ms | 101/101 | 142 | 423 | 0 | 1.020,2 ms | 8 |

Fixture dapat dijalankan ulang dengan filter `scheduler_phase3_endpoint_capacity_and_legacy_upgrade` memakai sertifikat TLS dan database disposable seperti pada Baseline BE-01 (arsip `OFI-BE-01-BASELINE.md`). Batas produksi yang berlaku tetap tiga endpoint per domain. Hasil kapasitas mencakup beban lokal yang diuji.

**Verifikasi ulang Fase 3** pada kode aplikasi `154b444` dengan tambahan asersi tes. Prosedur pengujian (arsip `TESTING.md#verifikasi-penutup-fase-3`) memakai Rust 1.100.0, TimescaleDB 2.17.2 pada PostgreSQL 16, TLS loopback dan database disposable. Lulus 118 tes pustaka, 2 tes batas API dan 24 tes dengan database termasuk kapasitas. Format Rust, 117 tes frontend dan build produksi lulus. Peringatan chunk melebihi 500 kB masih ada.

- **Preserve** Domain dari migrasi 0002 mempertahankan ID, tag, histori HTTP 404 dan profil Standard dengan kebijakan `legacy_lt500`. Observasi baru mencatat HTTP 200 dan durasi. Regresi scheduler, diagnostik, arsip dan digest SSL lulus.
- **Optimize** Pisahkan jumlah domain unik dari pemeriksaan ulang. Pada 10 ms terdapat 141 observasi dengan endpoint dan satu tanpa endpoint. Pada 150 ms terdapat 138 dengan endpoint dan dua tanpa endpoint. Kedua profil memakai delapan slot selama 30 detik, masing-masing kontainer dibatasi dua vCPU.
- **Extend** Fixture memverifikasi HTTP 200 dengan kata kunci hilang, loop redirect, TLS tidak valid, tenggat terlampaui, JSON rusak dan rotasi DNS. Ketika halaman utama HTTP 200, nilai JSON endpoint yang tidak sesuai hanya membuat domain offline jika endpoint wajib. Asersi baru memeriksa durasi dan status gagal. Tes integrasi juga memastikan rincian kegagalan `JSON_CONTENT_TYPE` pada endpoint opsional sama di hasil awal, histori dan setelah muat ulang.

| Jeda | Domain unik | Observasi | Endpoint lulus | Timeout | P95 probe | Puncak job aktif |
|---|---:|---:|---:|---:|---:|---:|
| 10 ms | 101/101 | 142 | 423 | 0 | 89,5 ms | 6 |
| 150 ms | 101/101 | 140 | 414 | 0 | 1.070,8 ms | 8 |

P95 pada 150 ms naik 50,6 ms dibanding catatan awal. Satu pengulangan lokal belum cukup untuk menentukan penyebab selisih. Batas tetap tiga endpoint per domain.

### Checklist rilis umum · Fase 3

Laporan rilis 32 ID Fase 3 (arsip `OFI-PHASE3-RELEASE.md`) memisahkan pengulangan lokal, bukti instalasi baru pada kode produksi yang sama dan catatan per ID terdahulu.

- [x] Petakan Preserve, Optimize, Extend, alasan, kompatibilitas dan bukti per ID.
- [x] Catat kondisi awal, perubahan, hasil yang diharapkan dan regresi dengan data sintetis.
- [x] Verifikasi Rust, lint, tes dan build frontend serta 18 tes pilihan rilis di dua database disposable terpisah.
- [x] Verifikasi instalasi baru dan upgrade Compose skema 17 ke 66 pada volume lama, termasuk profil domain, histori, konfigurasi, pengguna dan API WebShield.
- [x] Uji restore native dan NetWatch, interupsi, aktivasi, observasi baru dan rollback. Fixture privat tidak tersedia.
- [x] Dokumentasikan penonaktifan aturan dan uji rollback tiga volume ke skema 17.
- [x] Catat metrik awal dan ulang, batasan, serta tindak lanjut P95 tanpa data sensitif.

<a id="fase-4"></a>

## Fase 4 — Incident dan notifikasi

Gunakan observasi fase 3. Kerjakan konfirmasi dan bukti sebelum timeline, pengelompokan dan pengiriman. Alur Open → Acknowledged (opsional) → Recovered → Closed memungkinkan recovery tanpa intervensi. RCA dan catatan tetap opsional.

Mulai dari [Incident](../backend/src/incidents.rs), [aturan alert](../backend/src/alerts.rs), [pengiriman](../backend/src/alert_delivery.rs).

### Fase 4 · P1

- [x] **APP-24** Buat satu incident saat kegagalan terkonfirmasi. Simpan waktu kegagalan pertama dan waktu konfirmasi.
- [x] **APP-25** Pulihkan incident otomatis setelah konfirmasi sukses meskipun belum diakui operator.
- [x] **APP-26** Tambahkan acknowledge opsional dengan identitas pengguna dan waktu. Cegah perubahan ganda saat dua operator bertindak bersamaan.
- [x] **APP-27** Gabungkan observasi, konfirmasi, alert, tindakan operator dan recovery dalam timeline berurutan.
- [x] **APP-28** Simpan catatan investigasi dengan waktu dan penulis.
- [x] **APP-29** Sediakan kolom RCA opsional. Bedakan dugaan awal dari penyebab yang sudah diverifikasi.
- [x] **APP-31** Tentukan severity berdasarkan kritikalitas dan jenis kegagalan. Catat perubahan severity.
- [x] **APP-32** Sediakan riwayat incident yang dapat difilter berdasarkan domain, waktu, status, severity dan jenis gangguan.
- [x] **APP-36** Konfirmasi kegagalan beruntun sesuai profil dan simpan seluruh observasi mentah.
- [x] **APP-37** Konfirmasi pemulihan beruntun dan uji penghitung saat hasil kembali gagal.
- [x] **APP-38** Deteksi flapping dari perubahan status dalam jendela waktu dan tandai Unstable sampai kondisi stabil.
- [x] **APP-39** Deduplikasi notifikasi berdasarkan kejadian dan transisi, termasuk setelah retry atau restart.
- [x] **APP-40** Terapkan cooldown per domain dan jenis alert tanpa menahan pemberitahuan recovery penting.
- [x] **APP-41** Kirim pengingat berkala selama downtime panjang dan hentikan setelah pulih.
- [x] **APP-42** Korelasikan waktu, tipe error, status HTTP, IP teramati dan kategori. Tampilkan alasan korelasi sebagai indikasi.
- [x] **APP-43** Kelompokkan notifikasi gangguan berkorelasi dengan daftar domain dan tautan ke setiap incident.
- [x] **APP-44** Buat pusat notifikasi dengan status dibaca per pengguna dan filter severity, domain, waktu serta status gangguan.
- [x] **APP-45** Tampilkan riwayat pengiriman per kanal, jumlah percobaan, waktu, status dan alasan kegagalan yang aman.
- [x] **APP-48** Jadwalkan maintenance per domain atau grup, termasuk pengulangan, alasan, mute, opsi SLA, akhir otomatis dan ringkasan pascapemeliharaan.
- [x] **APP-99** Simpan snapshot bukti saat kegagalan pertama untuk incident terkonfirmasi. Sertakan waktu, status, IP, durasi, TLS, redirect, ukuran, header aman, validasi, error dan revisi konfigurasi. Batasi retensi dan akses. Kecualikan cookie, token dan isi respons penuh.

### Fase 4 · P2

- [x] **APP-30** Catat tindakan korektif dan hasilnya tanpa proses persetujuan.
- [x] **APP-33** Tandai gangguan berulang berdasarkan domain, jenis kegagalan dan jendela waktu. Tautkan kejadian terkait.
- [x] **APP-46** Jadwalkan ringkasan harian Telegram berisi kondisi domain, incident, SSL dan kesehatan AppMon.
- [x] **APP-47** Tambahkan ringkasan mingguan dan bulanan dengan zona waktu dan periode yang jelas.
- [x] **APP-69** Tambahkan penanda deployment, rollback atau perubahan konfigurasi ke timeline dengan versi, waktu, pengguna dan catatan.

### Hasil implementasi awal Fase 4

- **Preserve** Riwayat pemeriksaan tetap menyimpan setiap observasi rutin. Ambang konfirmasi efektif tetap berasal dari override, profil, atau konfigurasi global. Durasi insiden tetap dihitung dari waktu konfirmasi.
- **Optimize** APP-24 dan APP-36 mencatat waktu kegagalan pertama dan waktu konfirmasi secara terpisah. Hasil sukses mereset rangkaian kegagalan yang belum terkonfirmasi. Konfirmasi dan penyimpanan riwayat berjalan dalam transaksi yang sama. Daftar insiden menampilkan kedua waktu dalam WIB. Fixture profil API memverifikasi konfirmasi pada kegagalan kedua, reset oleh hasil sukses, satu insiden meski kegagalan berlanjut, dan penyimpanan semua observasi.
- **Extend** APP-99 menyimpan snapshot terpilih dari observasi gagal pertama selama 30 hari sejak direkam. Administrator dapat mengambilnya melalui `GET /incidents/{incident_id}/evidence`. Redirect disimpan sebagai origin dan header hanya menggunakan representasi aman. Cookie, token, dan isi respons penuh dikecualikan. Fixture memverifikasi akses admin, ketersediaan setelah pulih, penolakan akses saat kedaluwarsa, dan penghapusan data yang kedaluwarsa. Insiden historis yang belum memiliki snapshot tetap tersedia dalam daftar.

**APP-25** Dengan ambang pemulihan bawaan, pemeriksaan rutin pertama yang sukses dan tercatat memulihkan insiden terbuka tanpa tindakan operator, termasuk saat status alert tertinggal. Quick Diagnostics berada di luar alur pemulihan. Waktu pulih dan referensi observasi dicatat sekali. Fixture memverifikasi waktu dan durasi pada API, bukti awal yang tetap tersedia, serta satu notifikasi pemulihan meski pemeriksaan sukses berlanjut.

**APP-37** Administrator dapat mengatur jumlah sukses beruntun sebelum pulih melalui Pengaturan Alert. Nilai bawaan satu mempertahankan pemulihan APP-25. Penghitung disimpan per insiden dan generasi domain, lalu kembali ke nol jika pemeriksaan rutin gagal. Waktu pulih dan notifikasi mengikuti pemeriksaan yang memenuhi ambang. Fixture dengan ambang dua memverifikasi urutan sukses, gagal, sukses, sukses, termasuk status insiden yang tetap terbuka hingga sukses terakhir dan satu notifikasi pemulihan.

**APP-26** Operator dan Administrator dapat memilih **Akui insiden** pada insiden terbuka. Identitas akun dan waktu server disimpan bersama satu audit dalam transaksi yang sama. Daftar insiden menampilkan pengakuan dalam WIB, termasuk setelah pulih. Fixture menahan baris insiden sampai dua permintaan Operator menunggu, lalu memverifikasi satu keberhasilan, satu konflik HTTP 409, dan satu catatan audit. Pemulihan otomatis tetap berjalan dengan atau tanpa pengakuan.

**APP-27** **Lihat timeline** menampilkan observasi rutin dalam episode, konfirmasi, alert yang tertaut ke observasi, pengakuan operator, dan pemulihan secara kronologis dalam WIB. API `GET /incidents/{incident_id}/timeline` memakai cursor dengan urutan tetap saat waktu kejadian sama. Timeline membaca data yang masih tersedia sesuai retensi sumber. Respons memuat ringkasan observasi serta jenis dan status alert. Isi respons HTTP, payload notifikasi, dan tujuan pengiriman dikecualikan. Fixture memverifikasi urutan lintas halaman, akses Operator, pemisahan Quick Diagnostics dan episode berikutnya, serta proyeksi data aman.

**APP-28** Operator dan Administrator dapat menambahkan catatan teks hingga 4.000 byte dari **Lihat timeline**, termasuk setelah insiden pulih. Catatan tersimpan per insiden dengan identitas akun dari sesi dan waktu database. Timeline menampilkan penulis, waktu dalam WIB, dan isi catatan teks. Audit menyimpan identitas dan ID catatan. Fixture memverifikasi atribusi, batas input, akses tanpa sesi yang ditolak, pemisahan antarinsiden, dan urutan lintas halaman bersama alert pemulihan.

**APP-29** Operator dan Administrator dapat menambah, memperbarui, atau mengosongkan RCA dari **Lihat timeline**, termasuk setelah insiden pulih. Status **Dugaan awal** dan **Terverifikasi** dipilih secara eksplisit. Panel RCA menampilkan uraian, pengguna yang terakhir mengubahnya, dan waktu dalam WIB. Versi tertinggal menghasilkan konflik agar draf lama tidak menimpa perubahan yang sudah tersimpan. Audit mencatat aktor, revisi, dan perubahan status tanpa uraian RCA. Fixture memverifikasi RCA kosong, perubahan dugaan menjadi terverifikasi, atribusi, konflik revisi, penyimpanan tanpa perubahan, pengosongan, dan validasi input.

**APP-30** Operator dan Administrator dapat memilih **Catat tindakan korektif** dari **Lihat timeline**, termasuk setelah insiden pulih. Tindakan dan hasil wajib diisi, masing-masing hingga 4.000 byte. Entri langsung tersimpan dan timeline menampilkan penulis serta waktu dalam WIB. Audit mencatat identitas pencatat dan ID entri. Fixture memverifikasi akses, validasi input, atribusi, pemisahan antarinsiden, dan paginasi timeline.

**APP-31** Severity dimulai dari nilai bawaan kritikalitas domain. Kegagalan DNS, koneksi, TLS, dan deteksi konten terlarang menaikkan satu tingkat. Kegagalan validasi aplikasi, kegagalan endpoint wajib saat respons utama diterima, dan penolakan status HTTP di luar 5xx menurunkan satu tingkat. HTTP 5xx dan jenis lain mempertahankan nilai dasar. Rentang hasilnya Rendah hingga Kritis. Pemeriksaan rutin yang kembali gagal menilai ulang insiden terbuka. Timeline mencatat perubahan aktual beserta nilai sebelum dan sesudah, waktu, jenis kegagalan, kritikalitas domain, dan referensi observasi. Alert pembuka memakai severity awal dan riwayat perubahan tidak menambah notifikasi. Fixture memverifikasi perubahan kritikalitas serta jenis kegagalan, deduplikasi, paginasi timeline, dan pemulihan.

**APP-32** Daftar insiden mendukung gabungan filter domain, waktu konfirmasi, status, severity terkini, dan jenis gangguan terkini. UI memakai WIB. API `GET /incidents` menerima `from` dan `to` dalam RFC 3339, dengan batas mulai inklusif dan batas akhir eksklusif. Status `open` tetap mencakup semua insiden yang belum pulih. Status `acknowledged` membatasi hasil pada insiden terbuka yang sudah diakui. Jenis `unclassified` menemukan catatan lama tanpa klasifikasi. Daftar dan total memakai filter dan snapshot yang sama. Fixture memverifikasi kombinasi filter, kedua batas waktu WIB, offset dan total, serta penolakan filter yang tidak valid.

**APP-33** Daftar insiden menampilkan **Gangguan berulang** jika ada episode sebelumnya dengan ID domain dan jenis kegagalan pembuka yang sama. Episode sebelumnya harus sudah pulih saat episode saat ini terkonfirmasi dan waktu konfirmasinya berada dalam 168 jam sebelumnya, termasuk batas awal. Timeline menautkan hingga 20 episode terbaru. Untuk insiden sebelum migrasi, pencocokan memakai jenis kegagalan terakhir yang tercatat. Insiden tanpa klasifikasi tidak ikut dicocokkan. Fixture memverifikasi batas waktu, pemisahan domain dan jenis, perubahan klasifikasi setelah pembukaan, akses, dan batas hasil.

**APP-38** Flapping memakai perubahan online/offline dari pemeriksaan rutin pada generasi domain yang sama. Jendela bergulir menyimpan waktu transisi dan mengecualikan perubahan yang tepat mencapai usia jendela. Ambang efektif minimal dua transisi. Setelah ambang tercapai, kondisi **Unstable** bertahan sampai pemeriksaan rutin mendapati status yang sama setelah satu jendela penuh tanpa perubahan. Hasil tanpa status online/offline dan Quick Diagnostics tidak menambah transisi. Deteksi tetap aktif ketika notifikasi flapping dimatikan. Fixture memverifikasi ambang, batas jendela, stabilisasi saat masih offline, isolasi diagnostik dan generasi, serta perilaku notifikasi yang sudah ada.

**APP-39** Notifikasi pembukaan dan pemulihan memakai kunci unik per ID insiden dan jenis transisi. Notifikasi berbasis observasi tetap memakai identitas observasi, dan percobaan ulang memakai ID event yang sama. Worker menyimpan penanda pengiriman sebelum memanggil penyedia. Jika proses berhenti sebelum penanda ditulis, restart dapat melanjutkan pengiriman. Jika hasil tidak dapat dipastikan setelah penanda ditulis, antrean menampilkan **Pengiriman belum terkonfirmasi** dan menolak retry otomatis maupun manual. Kebijakan ini menghindari duplikat dengan kemungkinan sebagian pesan belum sampai. Migrasi menahan percobaan lama yang hasilnya tidak dapat dipastikan. Fixture menguji penolakan pasti, replay observasi, penerimaan penyedia sebelum crash, restart sebelum pengiriman, dan penolakan retry manual.

**APP-40** Cooldown alert rutin dihitung terpisah untuk setiap domain dan jenis alert dari waktu observasi alert terakhir yang berhasil masuk antrean. Nilai bawaan adalah 5 menit untuk gangguan, 15 menit untuk latensi, dan 30 menit untuk flapping. Administrator dapat mengatur durasi per jenis. Cooldown tidak menunda pemulihan insiden atau penulisan observasi. Recovery melewati cooldown, termasuk saat flapping apabila alert pembuka insiden sudah masuk antrean. Aturan mute dan maintenance tetap berlaku. Fixture memverifikasi ambang waktu, domain dan jenis yang independen, insiden yang tetap tercatat saat alert ditahan, serta recovery berpasangan saat flapping.

**APP-41** Worker pengingat memeriksa insiden terbuka setiap 30 detik. Pengingat pertama jatuh tempo setelah 60 menit sejak konfirmasi secara bawaan. Administrator dapat mengatur interval atau memakai nol untuk menonaktifkan penjadwalan. Pengingat berkala memakai satu antrean aktif per insiden, tanpa mengejar interval yang terlewat. Penjadwalan menghormati mute dan maintenance. Pemulihan membatalkan pengingat yang masih menunggu atau baru diklaim sebelum pengiriman dimulai. Percobaan manual untuk pengingat insiden yang sudah pulih ditolak. Pengiriman yang sudah dimulai mengikuti aturan konfirmasi APP-39. Fixture memverifikasi batas waktu, scheduler serentak, pengiriman uji, pembatalan antrean, dan timeline.

**APP-42** Panel **Indikasi insiden terkait** membandingkan insiden lintas domain dengan selisih waktu gagal pertama hingga 15 menit. Waktu konfirmasi dipakai jika waktu gagal pertama tidak tercatat. Kandidat memerlukan sedikitnya dua kecocokan dari tipe atau kode error, status HTTP, IP teramati, dan kategori layanan saat insiden dibuka. Hasil diutamakan menurut jumlah kecocokan dan kedekatan waktu. Pemilihan dibatasi pada 1.000 kandidat terdekat dan 20 hasil. Endpoint berbagi alasan kecocokan secara terpisah dari RCA. Alamat IP dan isi snapshot tetap dijaga oleh akses bukti yang sudah ada, dan sinyal dari snapshot kedaluwarsa dikecualikan. Fixture memverifikasi seluruh sinyal, normalisasi IP, kategori historis, urutan kandidat, penolakan kecocokan lemah, batas waktu, serta sanitasi respons.

**APP-43** Administrator mengaktifkan pengelompokan dengan mengisi **Alamat AppMon untuk tautan insiden** di pengaturan Telegram. Alert gangguan menunggu 90 detik sejak waktu observasi untuk mengumpulkan kandidat. Worker menggabungkan alert pembuka yang belum dicoba dikirim, berasal dari domain berbeda, berjarak paling jauh 90 detik, dan memenuhi indikasi APP-42 terhadap insiden acuan. Pesan mencantumkan nama domain dan tautan langsung ke timeline setiap insiden. Susunan grup dan relasi anggota disimpan bersama klaim pengiriman agar retry memakai pesan yang sama. Recovery memakai antrean terpisah tanpa jeda pengelompokan. Fixture memverifikasi tautan final setelah sanitasi, pemisahan gangguan yang tidak berkorelasi, pencatatan anggota grup, dan stabilitas pesan saat retry.

**APP-44** **Pusat notifikasi** pada halaman **Insiden & Alert** menyimpan waktu baca per akun. Pengguna dapat menandai notifikasi dibaca atau belum dibaca. Filter mencakup severity, domain, waktu notifikasi dalam WIB, status gangguan terkini, dan status baca. Notifikasi grup muncul satu kali dengan tautan setiap insiden dan bisa ditemukan melalui domain anggota. Status grup tetap Belum pulih selama setidaknya satu insiden anggotanya terbuka. Notifikasi yang tidak terkait insiden memiliki status tersendiri. Pusat notifikasi membaca ringkasan aman dari antrean pengiriman. Fixture memverifikasi dua akun yang independen, penandaan berulang, filter gabungan, batas waktu, paginasi, dan perubahan status grup setelah pulih.

**APP-45** Panel **Riwayat pengiriman** menampilkan kanal Telegram, jumlah percobaan, jadwal, waktu terkirim, status, dan keterangan yang aman. Detail percobaan menampilkan waktu mulai dan selesai dalam WIB serta status terkirim, dijadwalkan ulang, gagal, atau belum terkonfirmasi. Catatan percobaan baru disimpan bersama penanda dispatch dan hasil pengiriman. Percobaan dari data historis ditampilkan sebagai jumlah agregat yang tersedia. Alasan memakai daftar kode aman dan proyeksi riwayat hanya memuat metadata operasional. Fixture memverifikasi percobaan lintas retry, hasil setelah restart, paginasi histori, pembatasan akses, dan penggantian alasan yang tidak dikenal dengan keterangan umum.

**APP-46** Administrator mengaktifkan **Jadwalkan ringkasan harian pukul 07.00 WIB** di pengaturan Telegram. Worker dapat mengejar jadwal pada hari WIB yang sama setelah restart. Konfigurasi Telegram dan masa maintenance global menentukan kapan ringkasan dapat masuk antrean. Pesan memuat kondisi HTTP terkini berdasarkan interval efektif, insiden terbuka dan jumlah kejadian baru serta pulih pada hari WIB sebelumnya, masa berlaku SSL menurut ambang efektif, serta status basis data, worker scheduler, digest SSL, dan antrean pemeriksaan. Satu kunci per tanggal WIB mencegah antrean ganda. Status pengiriman tersedia di **Riwayat pengiriman**. Fixture memverifikasi batas waktu WIB, kredensial, isi agregat, eksekusi paralel, restart, dan pengiriman melalui penerima Telegram uji.

**APP-47** Administrator dapat mengaktifkan ringkasan mingguan dan bulanan secara terpisah di pengaturan Telegram. Ringkasan mingguan dijadwalkan Senin pukul 07.00 WIB untuk Senin–Minggu sebelumnya. Ringkasan bulanan dijadwalkan tanggal 1 pukul 07.00 WIB untuk bulan kalender sebelumnya. Pesan mencantumkan rentang tanggal inklusif, zona Asia/Jakarta (UTC+07:00), dan waktu pengambilan kondisi terkini. Insiden baru dan pulih dihitung dalam periode yang dicantumkan. Worker dapat mengejar jadwal selama pekan atau bulan pengiriman berjalan, dengan satu kunci per jenis ringkasan dan periode. Fixture memverifikasi pergantian tahun, bulan kabisat, batas 07.00 WIB, jadwal yang bertepatan, restart, dan pengiriman ke penerima uji.

**APP-48** Administrator dapat menjadwalkan maintenance dari **Insiden & Alert** untuk satu domain, lingkungan, atau kategori layanan. Anggota grup dicatat saat jadwal dibuat. Setiap jadwal memiliki alasan, waktu WIB, pengulangan sekali, harian, atau mingguan hingga 52 periode, serta opsi terpisah untuk mute alert otomatis dan pengecualian SLA. Pemeriksaan dan pencatatan insiden tetap berjalan. Mute berakhir otomatis pada batas akhir. Laporan SLA menggabungkan interval pengecualian yang tumpang tindih dan menampilkan durasi yang dikecualikan. Panel jadwal menampilkan ringkasan online, offline, hasil tanpa status, dan jumlah insiden yang masih terbuka saat berakhir. Fixture memverifikasi hak akses, pengulangan grup, batas waktu mute, kelanjutan pengiriman, ringkasan satu kali, dan pengecualian SLA tanpa hitung ganda.

**APP-69** Operator dan Administrator dapat menambahkan penanda **Deployment**, **Rollback**, atau **Perubahan konfigurasi** dari timeline insiden, termasuk setelah insiden pulih. Setiap penanda berisi versi atau revisi, catatan, pengguna dari sesi, waktu kejadian, dan waktu pencatatan server. Waktu kejadian dalam WIB dapat mendahului insiden dan menjadi dasar urutan timeline. Jika waktu kejadian dikosongkan, server memakai waktu pencatatan. Audit menyimpan identitas, jenis perubahan, dan ID penanda. Fixture memverifikasi akses, validasi, atribusi, paginasi untuk waktu yang sama, pencatatan setelah pemulihan, dan pemisahan antarinsiden.

### Verifikasi fase 4

- [x] Putar ulang urutan gagal–pulih, kegagalan bersamaan, flapping, retry, restart dan maintenance yang berakhir saat gangguan masih terjadi. Gunakan penerima notifikasi uji.
- [x] Satu episode terkonfirmasi menghasilkan satu incident per objek sesuai aturan. Bukti tetap tersedia setelah pulih. Mute tidak menghentikan observasi. Grup notifikasi tetap dapat ditelusuri ke tiap domain.

Replay memakai PostgreSQL terisolasi dan penerima notifikasi simulasi. Fixture insiden dan maintenance memverifikasi satu insiden per episode, bukti setelah pulih, serta observasi selama mute. Fixture pengiriman memverifikasi tautan setiap domain pada grup, retry dan restart tanpa kirim ganda, serta alert yang kembali dapat dikirim saat maintenance berakhir ketika insiden masih terbuka. Hasil regresi lulus untuk 111 tes unit backend, 44 tes integrasi PostgreSQL, dan 63 tes frontend.

**Verifikasi ulang Fase 4** pada `c8b6856` dengan tambahan asersi tes. Prosedur replay (arsip `TESTING.md#verifikasi-penutup-fase-4`) memakai Rust 1.100.0, TimescaleDB 2.17.2 pada PostgreSQL 16 dan penerima simulasi tanpa akses eksternal. Format Rust, 118 tes unit backend, 61 tes database (12 tes pustaka dan 49 tes integrasi lintas fase) dan 117 tes frontend lulus. Pada putaran pertama, tes kompatibilitas alert lama menolak hostname Docker sebelum mengakses database. Seluruh 12 tes pustaka lulus saat diulang dengan biner yang sama melalui loopback. Pembatasan host tetap aktif.

- **Preserve** Enam observasi menghasilkan satu insiden terkonfirmasi. Bukti HTTP 503 pada observasi ketiga tetap tersedia untuk pengguna berizin setelah pemulihan. Tes flapping, konfirmasi ulang dan restart lulus. Penerimaan yang tidak dapat dipastikan setelah restart ditandai `DELIVERY_UNCONFIRMED` tanpa pengiriman otomatis kedua.
- **Optimize** Dua kegagalan HTTP 503 berjarak 10 detik membentuk satu grup. HTTP 404 dan kegagalan pada detik ke-91 tetap terpisah. Tes membandingkan pesan sebelum dan setelah retry, termasuk tautan kedua insiden, dan memeriksa satu penerimaan sukses.
- **Extend** Lima observasi tersimpan berurutan selama skenario mute dan pengecualian SLA. Pada skenario terpisah, maintenance berakhir saat satu insiden masih terbuka. Dua proses menghasilkan satu ringkasan. Pesan tertunda menerima satu tanda terima, status `sent` dan waktu kirim. Setelah antrean kembali siap, pesan tidak dapat diklaim ulang.

### Checklist rilis umum · Fase 4

Laporan rilis 25 ID Fase 4 (arsip `OFI-PHASE4-RELEASE.md`) memisahkan pengujian ulang lokal, replay penutup dan bukti instalasi baru untuk kode produksi yang sama.

- [x] Petakan Preserve, Optimize, Extend, alasan, kompatibilitas dan bukti per ID.
- [x] Catat kondisi awal, perubahan, hasil yang diharapkan dan tes regresi dengan fixture sintetis.
- [x] Verifikasi Rust, lint, tes serta build frontend dan 50 tes tambahan pada dua database disposable terpisah.
- [x] Verifikasi instalasi baru serta upgrade Compose skema 40 ke 66 dengan volume lama, histori, konfigurasi, pengguna, WebShield, insiden dan antrean.
- [x] Uji restore native dan NetWatch, penahanan pesan lama, aktivasi, observasi baru dan rollback. Fixture privat tidak tersedia.
- [x] Dokumentasikan penonaktifan pengiriman dan uji pemulihan tiga volume ke skema 40. Pesan ambigu kembali pending pada versi lama sehingga perlu rekonsiliasi sebelum pengiriman.
- [x] Catat metrik sebelum dan sesudah transisi, batas pengujian serta tindak lanjut tanpa artefak sensitif.

<a id="fase-5"></a>

## Fase 5 — Analitik, SLA dan laporan

Gunakan observasi fase 3 dan timeline fase 4. Tetapkan aturan durasi, pembulatan, cakupan dan zona waktu sebelum menghitung anggaran, tren atau peringkat. Kerjakan penanda deployment sebelum analisis dampaknya.

Mulai dari [Analitik](../backend/src/analytics.rs), [laporan](../backend/src/reports.rs), [fixture](../backend/tests/fixtures).

### Fase 5 · P1

- [x] **APP-59** Tampilkan latency P50, P95 dan P99 per domain dan periode beserta jumlah sampel.
- [x] **APP-60** Tampilkan tren durasi DNS dan jumlah resolusi gagal.
- [x] **APP-61** Tampilkan tren waktu koneksi TCP dan kegagalan koneksi.
- [x] **APP-62** Tampilkan tren TLS handshake dan kegagalan TLS untuk HTTPS.
- [x] **APP-63** Tampilkan tren TTFB dengan definisi titik awal pengukuran yang konsisten.
- [x] **APP-71** Tetapkan target SLA per domain dan simpan periode berlakunya agar perubahan tidak menulis ulang laporan lama.
- [x] **APP-72** Hitung toleransi downtime tersisa dan tandai kelebihan terhadap target.
- [x] **APP-75** Laporkan cakupan observasi dan periode tanpa data secara terpisah dari waktu sehat maupun down.
- [x] **APP-76** Kecualikan hanya maintenance yang ditandai untuk SLA. Gabungkan interval tumpang tindih dan simpan jejak kebijakan.
- [x] **APP-77** Bandingkan SLA antarperiode dengan target, cakupan dan aturan perhitungan yang terlihat.
- [x] **APP-80** Rekap incident bulanan per domain, severity, durasi dan penyebab yang diketahui.

### Fase 5 · P2

- [x] **APP-34** Hitung MTTR dan MTTA dengan definisi awal dan akhir yang terlihat. Laporkan incident tanpa acknowledge secara terpisah.
- [x] **APP-35** Ekspor laporan incident beserta timeline dan catatan yang boleh diakses pengguna.
- [x] **APP-64** Bangun baseline historis per domain untuk jam dan hari sebanding dengan syarat minimum sampel.
- [x] **APP-65** Deteksi anomali melalui statistik lokal seperti median bergerak dan deviasi absolut median. Uji tingkat alarm palsu.
- [x] **APP-66** Urutkan stabilitas berdasarkan downtime, frekuensi incident, P95 dan waktu pulih dengan syarat cakupan data.
- [x] **APP-67** Tampilkan skor kesehatan dengan bobot dan kontribusi tiap komponen. Status Down aktif tetap terlihat.
- [x] **APP-68** Bandingkan performa domain pada dua periode setara, termasuk perubahan absolut dan persentase.
- [x] **APP-70** Bandingkan latency, availability, error dan incident sebelum serta sesudah deployment tanpa menyimpulkan sebab otomatis.
- [x] **APP-73** Tampilkan error budget terpakai dan tersisa beserta laju pemakaian pada periode SLA.
- [x] **APP-74** Estimasikan risiko pelanggaran SLA berdasarkan tren, sisa periode dan kecukupan data.
- [x] **APP-78** Tambahkan kalender jam operasional dengan zona waktu, akhir pekan dan pengecualian hari tertentu.
- [x] **APP-79** Jadwalkan pembuatan dan pengiriman laporan PDF atau Excel. Catat kegagalan dan cegah pengiriman ganda.
- [x] **APP-81** Buat laporan performa aplikasi dengan tren, persentil dan perubahan penting.
- [x] **APP-82** Sediakan rentang tanggal kustom dengan validasi batas, zona waktu dan ekspor konsisten.
- [x] **APP-96** Tampilkan distribusi respons 2xx, 3xx, 4xx, 5xx dan timeout terhadap sampel pemeriksaan. Pisahkan kegagalan tanpa respons HTTP.
- [x] **APP-97** Buat heatmap incident dan latency menurut hari dan jam. Bedakan sel tanpa data dari nol gangguan.
- [x] **APP-98** Bandingkan beberapa domain pada periode yang sama berdasarkan availability, latency, P95, incident, MTTR dan cakupan.

**APP-59** Halaman **SLA & time-series** menampilkan P50, P95, P99, dan jumlah sampel latency untuk setiap domain pada bulan laporan WIB. Ringkasan domain 24 jam juga menampilkan keempat metrik dan rentang waktunya dalam WIB. Persentil memakai interpolasi linear atas pengukuran HTTP mentah yang valid dari status online atau offline yang diketahui, dalam interval awal inklusif hingga akhir eksklusif. Laporan bulanan mengikuti pengecualian maintenance SLA. Sampel kosong menghasilkan jumlah nol dan persentil tanpa nilai. Fixture API memverifikasi bahwa empat sampel 0, 10, 30, dan 100 ms menghasilkan P50 20 ms, P95 89,5 ms, dan P99 97,9 ms. Fixture juga memeriksa batas periode, data impor, pemisahan domain, dan sampel tidak valid.

**APP-60** Panel **Tren resolusi DNS** pada **SLA & time-series** mengikuti domain dan bulan laporan yang dipilih. Grafik dan tabel harian menampilkan rata-rata durasi DNS terukur, jumlah sampel durasi, dan jumlah observasi dengan kegagalan resolusi HTTP termasuk timeout DNS. Durasi terukur dari pemeriksaan gagal tetap dihitung. Kegagalan SSL terpisah, penolakan kebijakan, dan Quick Diagnostics tidak masuk hitungan kegagalan DNS. Hari tanpa bukti tidak diberi rata-rata atau angka kegagalan, dan panel menandai kemungkinan riwayat mentah terpotong oleh retensi. Pengelompokan hari memakai Asia/Jakarta dengan awal periode inklusif dan akhir eksklusif. Fixture API memverifikasi batas hari dan bulan WIB, timeout, pemisahan domain, nilai nol terukur, serta hari tanpa data.

**APP-61** Pilih **Koneksi TCP** pada pemilih **Tahap jaringan** di **SLA & time-series**. Grafik dan tabel memakai domain dan bulan WIB yang sama dengan tren DNS. Rata-rata harian memakai durasi koneksi yang terukur, termasuk durasi pemeriksaan gagal. Timeout koneksi dan kegagalan koneksi HTTP utama dihitung sekali per observasi. Kegagalan DNS, TLS, kebijakan, serta probe SSL terpisah tidak dihitung sebagai kegagalan TCP. Hari tanpa bukti tidak diberi nilai rata-rata atau angka kegagalan. Fixture API memverifikasi batas hari dan bulan WIB, pemisahan DNS dan TCP, timeout, serta perbedaan antara nol dan data yang tidak tersedia.

**APP-62** Pilih **Handshake TLS (HTTPS)** pada pemilih **Tahap jaringan** di **SLA & time-series**. Grafik dan tabel menampilkan rata-rata durasi handshake HTTPS, jumlah sampel durasi, dan jumlah kegagalan per hari untuk domain dan bulan WIB yang dipilih. Timeout dan kegagalan verifikasi handshake dihitung sekali per observasi. Pemeriksaan baru mencatat kegagalan HTTPS walaupun fallback HTTP berhasil. Riwayat lama memakai tahap atau kode kegagalan utama yang tersedia. Pemeriksaan HTTP tanpa handshake terukur dan probe SSL terpisah tidak menambah sampel atau kegagalan. Fixture lokal dan API memverifikasi fallback HTTP, deduplikasi timeout, batas WIB, serta pemisahan probe SSL dari handshake HTTPS utama.

**APP-63** Pilih **TTFB** pada pemilih **Tahap jaringan** di **SLA & time-series**. Grafik dan tabel menampilkan rata-rata harian serta jumlah sampel untuk domain dan bulan WIB yang dipilih. Definisi pada panel mengikuti APP-11. Pengukuran dimulai saat pengiriman permintaan HTTP dimulai setelah koneksi siap dan berakhir saat byte pertama respons diterima. Durasi yang terukur dijumlahkan per pemeriksaan jika ada pengalihan, percobaan ulang, atau fallback. Data lama tanpa pengukuran, percobaan tanpa byte respons, serta hari kosong tidak menghasilkan nilai atau nol pengganti. Fixture lokal membedakan byte pertama dari selesainya header. Fixture API memverifikasi batas WIB, pemisahan domain, dan rata-rata yang hanya memakai sampel TTFB terukur.

**APP-71** Administrator dapat menetapkan target SLA per domain di **SLA & time-series**. Target menerima 0,0001–100 persen dengan maksimal empat desimal dan mulai berlaku saat disimpan menurut waktu server. Setiap perubahan menambahkan revisi dan catatan audit. Jika dua Administrator menyimpan dari revisi yang sama, permintaan kedua harus memuat ulang target sebelum menyimpan. Laporan membagi periode menjadi interval target dengan awal inklusif dan akhir eksklusif, termasuk bagian yang belum memiliki target. Tabel bulanan menandai periode dengan beberapa interval dan panel domain menampilkan rentangnya dalam WIB. PDF rinci memakai periode target yang sama. Fixture memverifikasi hak akses, presisi input, perubahan bersamaan, periode historis yang tetap sama, dan target di PDF.

**APP-72** Toleransi downtime menjumlahkan waktu yang memenuhi syarat pada setiap rentang target dikalikan persentase downtime yang diizinkan. Maintenance yang dikecualikan dari SLA ikut dikurangi. Bulan berjalan dihitung sampai waktu laporan. Downtime yang teramati mengurangi toleransi, dengan sisa minimum nol dan kelebihan ditampilkan terpisah. Jika sebagian observasi hilang, sisa ditampilkan sebagai maksimum dan kelebihan terkonfirmasi sebagai minimum. Periode yang tidak memiliki target untuk seluruh waktu yang memenuhi syarat atau tidak memiliki riwayat lifecycle yang memadai tidak diberi angka toleransi. Tabel dan panel target SLA menandai kelebihan. PDF rinci menampilkan toleransi, sisa, kelebihan, dan status dari perhitungan yang sama. Fixture memverifikasi toleransi 72 detik dan kelebihan 48 detik dari 120 detik downtime, dengan perubahan target serta maintenance yang tumpang tindih.

**APP-75** Panel **Cakupan observasi** pada **SLA & time-series** memisahkan waktu sehat, down, dan tanpa data untuk domain dan bulan yang dipilih. Cakupan membagi waktu dengan status diketahui dengan waktu yang memenuhi syarat SLA. Rentang tanpa data mengikuti batas maksimum dua interval pemeriksaan serta mengecualikan jeda dan maintenance yang ditandai untuk SLA. API menyediakan hingga 100 rentang awal dan dashboard menampilkannya dalam WIB. PDF rinci memuat total setiap jenis waktu dan hingga lima rentang pertama. Jumlah rentang total tetap tersedia.

**APP-76** SLA hanya mengecualikan kejadian maintenance dengan opsi **Kecualikan dari SLA**. Opsi mute berdiri sendiri. Interval dipotong pada batas laporan dan interval yang tumpang tindih atau bersinggungan digabung sebelum menghitung waktu dikecualikan. API dan panel **Cakupan observasi** menautkan hasil ke ID jadwal dan kejadian, waktu, pembuat, serta keputusan pengecualian tiap sumber. Jejak memakai jadwal, keanggotaan domain, dan jendela yang sudah tersimpan. Audit pembuatan jadwal juga mencatat versi aturan, rentang jadwal, pengulangan, dan opsi SLA. Fixture memverifikasi bahwa mute saja tetap dihitung dan dua jendela yang bertumpang tindih menghasilkan satu pengecualian berdurasi 180 detik.

**APP-77** Panel **Bandingkan periode SLA** membandingkan bulan laporan dengan bulan pembanding yang dipilih untuk domain yang sama. Kedua hasil dihitung menggunakan aturan dan snapshot basis data yang sama. Panel menampilkan batas WIB, target historis per rentang, cakupan, availability, waktu tanpa data, downtime, dan maintenance yang dikecualikan. Selisih availability dan cakupan dinyatakan sebagai nilai bulan laporan dikurangi bulan pembanding dalam poin persentase. Jika salah satu nilai kosong, selisih tidak dihitung. Bulan berjalan berhenti pada waktu laporan. Fixture memverifikasi target historis yang berbeda, pembatasan maintenance, cakupan 100% dan 75% dengan selisih −25 poin, serta selisih kosong bila data pembanding tidak tersedia.

**APP-80** Analitik domain menampilkan rekap catatan insiden bulanan menurut severity, durasi dalam bulan WIB, dan jumlah catatan dengan penyebab terverifikasi. Tabel rincian menampilkan RCA terverifikasi sebagai penyebab, sementara pemicu teramati tetap tersedia pada detail insiden. Durasi lintas bulan dipotong pada batas laporan. Durasi catatan impor yang tidak dapat dipastikan dan severity yang belum tercatat ditampilkan sebagai belum diketahui. Penjumlahan durasi per catatan dapat mencakup waktu yang sama pada catatan tumpang tindih. PDF insiden menampilkan severity, durasi dalam periode, dan cuplikan penyebab terverifikasi. Fixture memverifikasi insiden 420 detik dengan 120 detik dalam bulan laporan, pemisahan domain, dan penyebab terverifikasi di API serta PDF.

**APP-34** MTTR merata-ratakan durasi insiden pulih yang beririsan dengan bulan laporan, dari waktu konfirmasi atau mulai yang tercatat untuk impor hingga pulih, dengan durasi dipotong pada batas bulan WIB. MTTA merata-ratakan waktu dari konfirmasi sampai acknowledge pertama untuk insiden yang dikonfirmasi pada bulan itu dan diakui sebelum batas akhir. Insiden tanpa acknowledge pada batas akhir serta catatan dengan status acknowledge yang belum diketahui dilaporkan terpisah. Keduanya tidak menambah sampel MTTA. Analitik domain menampilkan status acknowledge per insiden dan PDF rinci memuat nilai serta jumlah sampel. Fixture memverifikasi MTTR 115 detik dari 6 sampel, MTTA 60 detik dari 2 sampel, dan pemisahan catatan tanpa acknowledge dari catatan impor.

**APP-35** Operator dan Administrator dapat memilih **Unduh laporan PDF** dari timeline insiden. Ekspor memakai snapshot dan urutan timeline yang sama, termasuk observasi, alert, acknowledge, pemulihan, catatan investigasi, tindakan korektif, penanda perubahan, dan RCA berlabel. PDF memakai WIB, menyamarkan data sensitif, dan tidak mengambil snapshot bukti khusus Administrator. Ekspor yang melampaui kapasitas mengembalikan galat ukuran sehingga pengguna tidak menerima laporan yang tampak lengkap tetapi terpotong. Fixture memverifikasi akses kedua peran, penolakan tanpa sesi, isolasi insiden dan bukti terbatas, catatan panjang, serta batas ekspor.

**APP-64** Panel **Baseline historis latency** memilih hari dan jam WIB yang sama dari delapan minggu sebelum waktu acuan. Median ditampilkan jika tersedia sedikitnya 10 sampel online terukur dari tiga tanggal sebanding dalam generasi pemantauan yang sama. Pemantauan nonaktif dan maintenance yang ditandai untuk SLA dikecualikan. Timestamp ganda memakai observasi terakhir. Panel menampilkan jumlah sampel dan hari sebanding, serta menandai baseline yang belum cukup. Baseline ini tersedia terpisah dari evaluator alert dan baseline bergulir. Fixture memverifikasi median 65 ms dari 12 sampel pada tiga tanggal, serta nilai kosong ketika sampel belum cukup.

**APP-65** Analitik dan evaluator alert memakai median bergerak dan deviasi absolut median (MAD) atas sampel online sebelumnya dalam generasi yang sama. Aturan ambang minimum, fallback pengali saat MAD nol, dan mode pengali tetap tersedia. Panel menampilkan jumlah evaluasi, median, MAD, serta ambang per anomali. Replay sintetis dengan konfigurasi bawaan menghasilkan 52 penandaan salah dari 5.985 evaluasi normal (0,87%) dan 8 awal rangkaian salah yang memenuhi syarat dua anomali berturut-turut (0,13% per evaluasi). Kedua lonjakan berlabel terdeteksi. Regresi antrean tetap menguji syarat beruntun, grace, dan cooldown.

**APP-66** Pilih **Stabilitas** pada **Urutan domain SLA** untuk mengurutkan seluruh domain pada bulan laporan dari downtime, jumlah insiden baru, P95, lalu MTTR yang terkecil. Nama domain memecahkan seri. Peringkat mensyaratkan cakupan minimal 95%, riwayat lengkap, dan sedikitnya 20 sampel latency. MTTR dapat kosong jika tidak ada insiden yang beririsan dengan periode. Domain yang tidak memenuhi syarat tetap terlihat setelah domain yang mendapat peringkat, disertai alasannya. Fixture memverifikasi urutan setiap metrik, pengecualian data parsial, dan pemeringkatan lintas halaman API.

**APP-67** Tabel SLA bulanan menampilkan skor 0–100 dan status pemantauan terkini dalam kolom terpisah. Panel domain menampilkan bobot dan kontribusi availability (60%), cakupan observasi (25%), dan latensi P95 (15%). Komponen P95 bernilai 100 hingga 500 ms, lalu memakai 100 × 500 ms dibagi nilai P95. Skor memerlukan riwayat lengkap, cakupan minimal 80%, dan 20 sampel latensi. Status **Down** tetap terlihat ketika observasi terkini gagal, termasuk saat flapping dan ketika skor bulanan tinggi. Fixture memverifikasi komposisi skor, penolakan data parsial, serta status Down, Stale, dan Unknown.

**APP-68** Opsi **Samakan durasi dari awal masing-masing bulan** pada panel **Bandingkan periode SLA** membatasi kedua periode dari awal bulan WIB sampai durasi terpendek yang tersedia. Ini juga berlaku jika salah satu bulan masih berjalan. Perbandingan menampilkan availability, cakupan, downtime, P50/P95/P99, insiden baru, dan MTTR. Perubahan absolut dihitung dalam satuan metrik, termasuk poin persentase untuk rasio. Perubahan relatif memakai nilai pembanding sebagai penyebut. Nilai relatif kosong jika penyebut nol atau salah satu metrik tidak tersedia. Mode bulan penuh APP-77 tetap tersedia. Fixture memverifikasi penyamaan bulan 31 dan 30 hari, P95 100 ke 200 ms, perubahan relatif saat penyebut nol, dan periode kosong.

**APP-70** Penanda **Deployment** pada timeline insiden menyediakan perbandingan sebelum dan sesudah pada domain yang sama. Kedua jendela berpusat pada waktu deployment, menggunakan durasi sama, dan dipersingkat bersama bila waktu sesudah deployment belum mencukupi. Sampel tepat pada waktu deployment masuk sisi sesudah. Panel menampilkan latency P50/P95, availability, cakupan, jumlah serta persentase pemeriksaan gagal, dan jumlah insiden baru. Persentase gagal memakai pemeriksaan dengan status diketahui sebagai penyebut. Hasil adalah perbandingan deskriptif dan tidak menetapkan penyebab. Fixture memverifikasi batas deployment, perubahan P95 dari 100 ke 300 ms, data kosong, dan pemendekan kedua jendela.

**APP-73** Panel **Target SLA** dan PDF rinci menampilkan error budget terpakai dan tersisa, persentase pemakaian, burn rate, serta laju downtime per jam yang memenuhi syarat. Burn rate adalah downtime teramati dibagi toleransi APP-72 dalam periode laporan yang sama. Toleransi nol menghasilkan burn rate dan persentase kosong. Untuk observasi parsial, pemakaian dan laju adalah batas minimum, sedangkan sisa adalah batas maksimum. Ketika tidak ada pengamatan atau hasil observasi bertentangan, angka pemakaian dan laju tidak ditampilkan. Fixture memverifikasi 120 detik terpakai dari 72 detik toleransi, sisa nol, burn rate 1,6667×, dan hasil pada observasi parsial.

**APP-74** Panel **Target SLA** dan PDF rinci menampilkan risiko pelampauan error budget bulanan dan perkiraan waktu habis. Proyeksi meneruskan laju downtime per jam yang memenuhi syarat hingga akhir bulan WIB, dengan asumsi domain tetap aktif dan target terakhir tetap berlaku. Budget akhir bulan menjumlahkan toleransi historis dan toleransi waktu tersisa setelah mengurangi maintenance terjadwal yang ditandai untuk SLA. Perkiraan waktu memerlukan observasi lengkap selama minimal satu jam dan dua pemeriksaan. Peringatan pelampauan tetap muncul jika downtime teramati sudah melebihi proyeksi budget akhir bulan. Fixture memverifikasi waktu habis dengan jeda maintenance, data tidak cukup, toleransi nol, dan periode tertutup.

**APP-78** Admin dapat mengatur kalender SLA per domain pada panel **Target SLA**. Kalender memakai zona waktu IANA dan satu rentang jam lokal untuk hari mingguan yang dipilih, termasuk akhir pekan bila diperlukan. Pengecualian tanggal lokal dapat menutup hari atau mengganti jamnya. Pada transisi DST, batas lokal yang hilang maju ke menit valid berikutnya. Jika jam berulang, pembukaan memakai kejadian pertama dan penutupan memakai kejadian terakhir. Kalender default berlaku 24/7. Revisi efektif sejak disimpan, sehingga laporan lama mempertahankan kebijakan saat observasi. Waktu di luar kalender dikurangi dari waktu yang memenuhi syarat SLA dan proyeksi error budget. Laporan memisahkan detik di luar jam operasional dari maintenance dan menghitung irisan satu kali. Fixture memverifikasi DST, hari tutup dan pembukaan akhir pekan, perubahan jam pada tanggal tertentu, irisan maintenance, serta laporan historis setelah kalender dikembalikan ke 24/7.

**APP-79** Opsi Telegram pada pengaturan admin menjadwalkan ringkasan SLA bulan sebelumnya sebagai PDF pada tanggal 1 pukul 07.00 WIB. Opsi ini nonaktif secara bawaan dan laporan memakai tujuan Telegram yang sudah dikonfigurasi. Setelah restart, scheduler mengejar periode terakhir yang sudah jatuh tempo. Satu kunci outbox per bulan mencegah antrean ganda. PDF dibuat dengan renderer manual yang sama, disimpan ketika menunggu pengiriman, dan memakai batas 100 domain serta 2 MiB. Kegagalan pembuatan dan pengiriman muncul di **Riwayat pengiriman**. Pengiriman yang mungkin sudah diterima penyedia ditandai belum terkonfirmasi dan tidak dikirim ulang. Fixture memverifikasi dua scheduler bersamaan, lampiran PDF, retry setelah respons 429, restart setelah penerimaan ambigu, dan pencatatan kegagalan saat batas laporan terlampaui.

**APP-81** Pilih satu domain dan bulan WIB pada **Laporan PDF → Performa**. PDF menampilkan ringkasan P50, P95, P99 dan jumlah sampel, serta tabel tren harian dengan availability dan cakupan. Perhitungan memakai aturan lifecycle, kalender dan maintenance SLA yang sama. Perbandingan memakai durasi setara dari awal bulan sebelumnya dan bulan laporan. Perubahan penting ditandai jika selisih absolut P95 mencapai nilai terbesar antara 25 ms dan 20% baseline, jika availability berubah minimal 1 poin persentase, atau jika cakupan berubah minimal 5 poin persentase. Perbandingan P95 memerlukan lima sampel untuk setiap periode, dan perbandingan availability memerlukan cakupan minimal 80%. Data yang belum cukup ditandai, dan perbandingan tidak menyimpulkan sebab. Fixture PostgreSQL memverifikasi perubahan P95 48 menjadi 96 ms, batas bulan, data kosong, hak akses, dan kondisi saat coverage belum cukup. Chromium memverifikasi domain dan bulan yang dipakai saat mengunduh PDF.

**APP-82** Pemilih **Rentang tanggal · WIB** tersedia di **Analitik Domain** dan **Laporan PDF**. Tanggal mulai dan akhir inklusif dalam Asia/Jakarta, dengan maksimal 31 hari kalender dan tanggal akhir paling lambat hari ini. Perhitungan memakai tengah malam WIB sebagai awal, tengah malam setelah tanggal akhir sebagai batas eksklusif, dan waktu laporan sebagai batas untuk hari berjalan. Ekspor dari Analitik Domain meneruskan cutoff respons SLA ke PDF. PDF SLA dan Performa memakai validasi yang sama. Pembanding Performa untuk rentang kustom memakai durasi setara tepat sebelum awal periode. Pemilih bulan dan laporan bulanan tetap tersedia. Fixture memverifikasi rentang lintas bulan dan cutoff yang sama pada API serta kedua PDF, dengan P95 9004 ms dari tiga sampel. Chromium memverifikasi penolakan rentang lebih dari 31 hari, penerusan cutoff saat ekspor, dan kembali ke mode bulanan.

**APP-96** Panel **Distribusi respons HTTP** di Analitik Domain dan PDF rinci SLA serta Performa memakai himpunan sampel yang sama dengan periode laporan SLA. Jumlah dan persentase memakai seluruh sampel pemeriksaan yang memenuhi lifecycle, generasi, kalender, dan pengecualian maintenance. Satu sampel masuk satu kelompok utama berdasarkan kode HTTP tercatat, timeout tanpa kode, kegagalan tanpa respons lain, atau hasil yang tidak diketahui. Timeout dengan kode tercatat ditampilkan sebagai rincian dari kelompok kode HTTP. Timeout ditentukan dari bukti pemeriksaan utama atau penanda timeout NetWatch yang dikenal. Bukti endpoint tambahan dan probe SSL terpisah tidak menambah hitungan. Periode tanpa sampel menghasilkan jumlah nol dan persentase kosong. Fixture mencocokkan 13 sampel yang memenuhi syarat, termasuk 2 timeout tanpa status dan 3 kegagalan tanpa respons lainnya, pada API, Chromium, dan kedua PDF.

**APP-97** Heatmap di **Analitik Domain** menampilkan tanggal dan jam WIB pada bulan atau rentang kustom yang dipilih. Mode insiden menghitung catatan yang beririsan dengan tiap jam, termasuk kejadian lintas tengah malam. Nol hanya muncul saat seluruh waktu yang memenuhi syarat SLA dalam sel teramati dan riwayat mendukung kesimpulan tersebut. Sel tanpa data yang cukup menampilkan tanda pisah, dan jam di luar rentang diberi tanda titik. Mode latensi memakai P95 dan jumlah sampel yang memenuhi aturan SLA, termasuk kalender dan pengecualian maintenance. Nilai nol milidetik yang terukur tetap terlihat. Data heatmap diminta bersama respons detail domain sehingga memakai snapshot yang sama. Fixture memverifikasi nol teramati, jam kosong, insiden lintas tengah malam, retensi, dan P95 290 ms setelah pengecualian maintenance. Chromium memverifikasi pergantian metrik serta gulir keyboard pada layar sempit.

**APP-98** Panel **Bandingkan domain** di **SLA & time-series** menerima 2–8 domain berbeda. Panel memakai bulan laporan bersama atau rentang tanggal kustom WIB. Satu permintaan membaca domain terpilih dalam snapshot database yang sama dan memakai aturan lifecycle, kalender, maintenance, serta sumber analitik SLA yang sudah ada. Tabel menampilkan availability berbasis waktu, latensi rata-rata dan P95 beserta jumlah sampel, insiden yang beririsan dengan periode, MTTR beserta jumlah pemulihan, serta cakupan dan detik observasi. Cakupan 0% tetap terlihat pada periode yang memenuhi syarat tanpa observasi. Metrik yang belum dapat dihitung ditandai, termasuk jumlah insiden yang memerlukan rekonsiliasi. Fixture memverifikasi kesesuaian metrik dengan laporan satu domain, perubahan availability pada cutoff kustom, domain kosong, serta batas dan duplikat pilihan. Chromium memverifikasi pemilihan domain dan satu permintaan per perbandingan bulanan atau kustom.

### Verifikasi fase 5

- [x] Hitung pembanding manual untuk incident lintas bulan, maintenance tumpang tindih, data kosong, perubahan target, sampel jarang dan periode tanpa acknowledge. Bandingkan history NetWatch dan data baru.
- [x] Angka API, UI dan ekspor konsisten pada presisi yang sama. Selisih dari laporan lama bisa dijelaskan dan diuji. Data tidak cukup ditandai secara eksplisit.

Fixture rekonsiliasi periode November WIB menggabungkan observasi NetWatch sintetis dan observasi runtime. Dari 720 detik lifecycle, dua jendela maintenance mengecualikan 90 detik setelah digabung. Dari 630 detik yang memenuhi syarat, 220 detik sehat, 170 detik down, dan 240 detik tanpa data. Cakupan 61,9048% dan availability 56,4103%. Revisi target memberi toleransi 45 detik. MTTR 40,3333 detik berasal dari durasi tumpang tindih 50, 40, dan 31 detik. MTTA 20 detik memakai satu acknowledge, serta satu insiden runtime tercatat tanpa acknowledge. Riwayat mempertahankan durasi NetWatch tersimpan sebesar 81 detik. Laporan bulanan memakai 50 detik dari irisan cap waktu insiden dengan periode. Replay importer sumber ke target memverifikasi histori sintetis tetap utuh setelah observasi baru masuk.

PDF ringkas dan rinci mempertahankan presisi empat desimal untuk metrik durasi dan persentase yang sama dengan API dan UI. UI melokalkan separator tanpa mengubah nilai. PDF rinci menyertakan P50, P95, P99, serta jumlah sampel latency. Untuk domain dengan lifecycle tetapi tanpa observasi, coverage tercatat 0% dan availability tetap belum diketahui. Fixture `phase5_sla_reconciles_netwatch_and_runtime_history_with_pdf` dapat menulis respons API dan PDF ke direktori `APP_MON_PHASE5_FIXTURE_OUTPUT`. Pemeriksaan Chromium menggunakan respons dan PDF tersebut pada fixture browser (arsip `../deploy/production/tests/phase5-sla-browser.cjs`).

Verifikasi ulang setelah APP-98 mencakup seluruh 28 item Fase 5. Lulus 118 tes unit backend, 55 regresi PostgreSQL, satu replay importer NetWatch dari sumber sintetis ke target terisolasi, dan 82 tes frontend. Tujuh skenario Chromium mencakup kesesuaian API, UI dan unduhan PDF, laporan performa, rentang kustom, distribusi HTTP, heatmap, perbandingan domain dan riwayat pengiriman. Lint pada berkas frontend terkait serta build produksi lulus setelah pembaruan state sinkron pada riwayat pengiriman diganti dengan hasil yang terikat pada kanal, halaman dan revisi permintaan. Pengiriman Telegram diuji dengan penerima simulasi.

**Verifikasi ulang Fase 5** pada `c8b6856` dengan tambahan tes di workspace. Prosedur rekonsiliasi (arsip `TESTING.md#verifikasi-penutup-fase-5`) menggunakan Rust 1.100.0, PostgreSQL 16 dan TimescaleDB 2.17.2 terisolasi. Lulus 118 tes unit backend, 61 tes database (49 integrasi lintas fase dan 12 tes pustaka), satu replay importer NetWatch, 117 tes frontend, lint pilot 97 berkas, format Rust dan build produksi. Pengulangan untuk membuat artefak tidak dihitung dua kali. Build masih memperingatkan ukuran chunk di atas 500 kB.

- **Preserve** Histori NetWatch menyimpan durasi sumber 81 detik. Waktu mulai 23.59.30 WIB pada 31 Oktober dan waktu pulih 00.00.50 pada 1 November memberi rentang 80 detik. Laporan November memakai irisan 50 detik tanpa menulis ulang nilai sumber. MTTR = (50 + 40 + 31) / 3 = 40,3333 detik. MTTA = 380 − 360 = 20 detik dari satu sampel. Pada fixture periode tanpa sampel acknowledge, MTTA bernilai null.
- **Optimize** Pembanding terpisah menghitung gabungan maintenance 60 + 50 − 20 = 90 detik. Dari 630 detik yang memenuhi syarat, cakupan = 390 / 630 = 61,9048% dan availability = 220 / 390 = 56,4103%. Toleransi = 270 × 10% + 360 × 5% = 45 detik. Tiga sampel 80, 100 dan 160 ms menghasilkan P50 100, P95 154 dan P99 158,8 ms. Domain kosong memiliki cakupan 0% dan availability tidak diketahui.
- **Extend** Fixture lama mengirim PDF yang sama untuk semua domain dan satu domain. Runner kini membandingkan tiga unduhan Chromium dengan berkas API masing-masing untuk SLA seluruh domain, SLA satu domain dan performa. Tes Rust memeriksa domain lain tidak muncul dalam PDF tunggal serta mencocokkan lima metrik pada empat desimal. Tujuh skenario Chromium lulus menggunakan halaman React dan respons fixture. Lima skenario tambahan memakai skrip lokal untuk rentang kustom, distribusi HTTP, heatmap, perbandingan domain dan riwayat pengiriman. Telegram memakai penerima simulasi.

### Checklist rilis umum · Fase 5

Laporan rilis 28 ID Fase 5 (arsip `OFI-PHASE5-RELEASE.md`) mencatat kegagalan awal akibat cache Cargo, perbaikan build, hasil pengujian ulang lokal dan batas verifikasi.

- [x] Petakan Preserve, Optimize, Extend, alasan, kompatibilitas dan bukti per ID.
- [x] Catat kondisi awal, perubahan, hasil yang diharapkan dan tes regresi dengan data sintetis.
- [x] Verifikasi Rust, lint, tes dan build frontend serta 50 tes tambahan pada dua database disposable terpisah.
- [x] Uji instalasi baru, build ulang, pembuatan ulang container dan upgrade Compose dari skema 61 ke 66 pada volume lama. Periksa histori, konfigurasi, pengguna, WebShield, target SLA dan kalender.
- [x] Uji restore native dan NetWatch termasuk aktivasi, observasi baru dan rollback pada image hasil perbaikan. Fixture privat tidak tersedia.
- [x] Dokumentasikan penonaktifan laporan dan uji rollback tiga volume ke skema 61.
- [x] Lampirkan hasil, pembanding SLA, batasan dan tindak lanjut tanpa data sensitif.

<a id="fase-6"></a>

## Fase 6 — Dashboard dan kemudahan operasional

Bangun UI minimum bersama fitur masing-masing fase. Gunakan fase ini untuk menyatukan alur dashboard → domain → bukti → incident → laporan berdasarkan API yang telah stabil.

Mulai dari [Dashboard](../frontend/src/pages/DashboardPage.jsx), [detail](../frontend/src/pages/DetailPage.jsx), [aplikasi](../frontend/src/App.jsx).

### Fase 6 · P1

- [x] **APP-83** Ringkas kesehatan aplikasi, SSL, keamanan dan cakupan tanpa menghitung domain ganda.
- [x] **APP-84** Tampilkan ringkasan incident aktif dan gangguan 24 jam terakhir dengan tautan ke detail.
- [x] **APP-85** Filter berdasarkan seluruh status kesehatan dan cocokkan jumlah pada kartu dengan tabel.
- [x] **APP-86** Sediakan pencarian global domain, tag dan incident sesuai izin pengguna.
- [x] **APP-87** Tampilkan umur data, waktu pembaruan terakhir dan indikator kegagalan refresh tanpa menghapus hasil terakhir.
- [x] **APP-91** Tambahkan aksi cepat untuk pemeriksaan manual, diagnostik, catatan dan riwayat sesuai hak akses.
- [x] **APP-92** Satukan overview, performa, timeline, incident, DNS, SSL, keamanan dan konfigurasi di detail domain.
- [x] **APP-93** Tampilkan status scheduler, lag, antrean, worker, penyimpanan dan backup dengan tautan ke rincian.
- [x] **APP-94** Tampilkan jumlah notifikasi belum dibaca dan sinkronkan saat dibaca di pusat notifikasi.

### Fase 6 · P2

- [x] **APP-22** Simpan domain favorit per pengguna dan tampilkan di bagian atas daftar.
- [x] **APP-23** Simpan filter per pengguna dan tangani tag atau domain yang sudah dihapus.
- [x] **APP-88** Tambahkan grafik kecil latency per domain dan tandai celah observasi.
- [x] **APP-89** Sediakan tabel ringkas untuk banyak domain sambil menjaga keterbacaan dan akses keyboard.
- [x] **APP-90** Tambahkan mode layar penuh dengan waktu, status koneksi dan pembaruan terakhir.

### Bukti APP-83

- **Preserve** Dashboard tetap memakai domain aktif yang digunakan, status utama dari `domainHealth` seperti pada baris domain, ambang SSL konfigurasi dan persentase online dari hasil HTTP terkini. Ringkasan mencakup seluruh domain aktif sebelum filter tabel. Cakupan terkini adalah jumlah domain dengan hasil HTTP yang masih berlaku dibagi jumlah domain aktif. SLA historis tidak berubah.
- **Optimize** Sebelumnya total mengikuti jumlah baris. Sekarang ringkasan dan tabel memakai observasi terbaru per nama domain tanpa membedakan kapitalisasi dan titik akhir. Setiap domain masuk tepat satu kategori pada masing-masing aspek. Fixture 2.000 baris menghasilkan 1.000 domain pada setiap aspek. Angka antar-aspek tidak dijumlahkan.
- **Extend** Panel aplikasi dan keamanan melengkapi SSL dan cakupan. Hasil pemindaian terakhir mengikuti jadwal terpisah dari HTTP. Respons penuh dan delta menambahkan `security_grade` (A/B/C, partial atau null) tanpa rincian temuan maupun request tambahan per domain. Backend lama menghasilkan kategori tanpa nilai. Tidak ada migrasi skema.
- **Verifikasi** `npm test` lulus 87 tes termasuk [fixture APP-83](../frontend/src/lib/dashboard-summary.test.js). ESLint pada berkas yang berubah dan build produksi lulus. Render React dengan data kosong dan dua entri identik menghasilkan masing-masing nol dan satu baris. Tes Rust `health_inputs_survive_the_summary_without_copying_content` dan empat tes integrasi [history](../backend/tests/history.rs) lulus pada TimescaleDB terisolasi, termasuk delta yang memilih hasil parsial terbaru tanpa membocorkan rincian.

### Bukti APP-84

- **Preserve** Panel menggunakan filter dan total dari `GET /incidents`, label halaman insiden, serta timeline berdasarkan ID. Insiden aktif mencakup semua yang belum pulih, termasuk yang sudah diakui. Gangguan 24 jam dihitung dari waktu konfirmasi `opened_at` sejak 24 jam sebelum waktu acuan (inklusif) hingga waktu acuan (eksklusif), termasuk yang sudah pulih. Kedua kelompok bisa beririsan dan tidak dijumlahkan.
- **Optimize** Dashboard sebelumnya belum menampilkan insiden. Dua permintaan paralel mengambil maksimal tiga baris terbaru per kelompok, tanpa permintaan per domain. Pergantian kelompok memakai data yang sudah dimuat. Panel mengikuti pergantian menit pada jam server, memakai jam perangkat bila waktu server tidak tersedia, dan melewati pemuatan di tab tersembunyi.
- **Extend** [Panel insiden](../frontend/src/components/IncidentSummary.jsx) menampilkan status, domain, jenis gangguan, tingkat keparahan dan waktu WIB. Tautan membuka timeline dalam aplikasi. Saat pembaruan gagal, panel menandai data terakhir dan menyediakan aksi coba lagi. Tidak ada perubahan kontrak API atau skema.
- **Verifikasi** 89 tes frontend lulus termasuk [fixture batas waktu, total dan ID](../frontend/src/lib/dashboard-incidents.test.js). Build produksi lulus. Fixture Chrome 1.050 dan 345 piksel memeriksa dua permintaan awal, perpindahan kelompok, tautan dan pengiriman ID melalui Enter, navigasi semua insiden, kegagalan pembaruan, coba lagi dan kondisi kosong. Pengujian menggunakan respons sintetis. Dua temuan ESLint `react-hooks/set-state-in-effect` di IncidentsPage sudah ada sebelum APP-84.

### Bukti APP-85

- **Preserve** Klasifikasi utama tetap menggunakan `domainHealth` seperti baris domain. Online, Offline dan Peringatan SSL tetap tersedia terpisah. Pemeriksaan ulang massal tetap ditujukan ke domain aktif yang tidak dijeda. Riwayat global, insiden, API dan SLA tidak berubah.
- **Optimize** Sebelumnya sidebar menghitung SSL dengan ambang hari saja dan domain yang dijeda tersaring sebelum klasifikasi. Kini [ringkasan](../frontend/src/lib/dashboard-summary.js) menghitung panjang kelompok baris unik untuk setiap filter. Sertifikat tidak valid dengan sisa 60 hari masuk peringatan yang sama di sidebar dan daftar. Tidak ada permintaan API baru.
- **Extend** Cakupan APP-83 kini mengikuti filter status dan tag untuk total, HTTP, SSL, keamanan, latensi terkini dan cakupan observasi. Semua domain aktif mencakup Maintenance. Jeda ditampilkan terpisah dari hasil lama. [Kontrol kesehatan](../frontend/src/components/DashboardFilters.jsx) menunjukkan pilihan yang tersedia dalam tag aktif. Angka tag mengikuti status terpilih. Hapus filter mengembalikan seluruh domain aktif.
- **Verifikasi** 91 tes frontend lulus termasuk [regresi](../frontend/src/lib/dashboard-summary.test.js) 2.000 entri untuk 1.000 domain unik, status berubah, tag dan kelompok. Fixture Chrome 1.200 dan 360 piksel mencocokkan angka delapan status, total dan baris di Kartu serta List dengan Enter. Kombinasi tag tanpa hasil mempertahankan tag aktif bernilai nol. Reset, grup lingkungan dan filter SSL lulus. ESLint berkas JS/JSX yang berubah, detektor Impeccable dan build produksi lulus. Vite memperingatkan ukuran bundel.

### Bukti APP-86

- **Preserve** [Palet global](../frontend/src/components/CommandPalette.jsx) mempertahankan Ctrl/⌘ K, halaman, fokus keyboard dan pembatasan perintah admin. Pencarian lokal hanya memakai inventaris sesi aktif. Pengguna biasa dan admin memiliki izin baca insiden yang sama seperti pada daftar. Tidak ada perubahan skema atau izin.
- **Optimize** Sebelumnya palet hanya mencocokkan nama domain, halaman dan perintah. Kini domain dan tag dicari lokal saat palet terbuka. Pencarian insiden mulai dari dua karakter setelah jeda 300 ms dan membatalkan permintaan sebelumnya. Palet menampilkan maksimal 50 domain, 10 tag dan 8 insiden terbaru yang cocok. Pencarian insiden tidak menambah polling dashboard.
- **Extend** Domain membuka detail, tag memilih seluruh status pada dashboard untuk tag tersebut dan insiden membuka timeline menurut ID. Parameter opsional `q` pada [GET /incidents](../backend/src/incidents.rs) mencari substring literal pada domain, UUID, kode severity dan jenis gangguan sebelum paginasi. Catatan dan bukti tidak dicari. Klien lama tetap dapat memakai daftar tanpa `q`.
- **Verifikasi** 95 tes frontend lulus termasuk [inventaris dan proyeksi insiden](../frontend/src/lib/global-search.test.js). Dua tes Rust modul insiden lulus di TimescaleDB terisolasi, termasuk pencarian admin dan pengguna biasa, penolakan tanpa login, validasi dan limit. Fixture Chrome dengan API simulasi menguji admin pada 1.200 piksel dan pengguna biasa pada 360 piksel, visibilitas perintah, Ctrl+K, panah, Enter, Escape, tujuan pilihan, pembatalan hasil lama dan respons 403. ESLint berkas JS/JSX yang berubah, detektor Impeccable dan build produksi lulus. Vite tetap memperingatkan ukuran bundel.

### Bukti APP-87

- **Preserve** Snapshot terakhir tetap tersedia saat pembaruan gagal. Aturan BE-17 tetap berlaku. Umur dihitung dari `checked_at` dan jam server yang berjalan di browser. Kegagalan sinkronisasi tidak dianggap sebagai domain offline. Hasil lama dan gagal refresh tetap dikecualikan dari ringkasan terkini.
- **Optimize** Sebelumnya filter yang memerlukan data terkini bisa menyembunyikan seluruh hasil saat koneksi gagal. Kini dashboard menjeda filter tersebut selama kegagalan dan menampilkan seluruh hasil terakhir dalam tag aktif. Pilihan kembali berlaku setelah pulih. Jam yang sudah tersedia diperbarui setiap lima detik pada tab aktif tanpa polling tambahan untuk usia. Pembaruan status scheduler saja tidak mengubah waktu sinkronisasi hasil.
- **Extend** [Indikator dashboard](../frontend/src/components/MonitoringFreshness.jsx) menampilkan waktu sinkronisasi hasil terakhir dalam WIB, umur observasi terbaru dalam pilihan, status gagal dan aksi coba lagi. Kartu dan daftar menampilkan umur masing-masing observasi, termasuk saat latensi tidak tersedia. Kegagalan pertama tidak menampilkan waktu sukses fiktif. Tidak ada perubahan API atau skema.
- **Verifikasi** 98 tes frontend lulus termasuk [jam server, batas umur dan observasi kosong](../frontend/src/lib/observation-freshness.test.js). Chrome dengan API simulasi pada 1.200 dan 360 piksel memverifikasi pembaruan status saja, kegagalan saat filter Healthy aktif, retensi latensi dan waktu sukses, transisi ke Stale, pemulihan dengan Enter dan pengembalian filter. Pada 390 piksel, pemuatan awal gagal lalu pulih. ESLint berkas JS/JSX yang berubah, detektor Impeccable dan build produksi lulus. Peringatan ukuran bundel Vite masih ada.

### Bukti APP-91

- **Preserve** Tombol pemeriksaan manual tetap tersedia di kartu dan daftar untuk admin. Diagnostik memakai job APP-12 di luar SLA rutin. Pengguna biasa dapat membaca catatan dan riwayat. Admin dapat menyunting atau mengosongkan catatan APP-19. Domain dijeda atau sedang diperiksa tidak dapat memulai pemeriksaan baru melalui panel. Arsip tetap memerlukan konfirmasi.
- **Optimize** Satu [panel aksi cepat](../frontend/src/components/DomainActions.jsx) untuk domain terpilih menggantikan dialog arsip per baris. Catatan berasal dari metadata yang sudah dimuat. Riwayat diminta saat dibuka, lima hasil per halaman. Panel dan halaman detail berbagi [pengambilan riwayat dan pemantauan job diagnostik](../frontend/src/components/useDomainChecks.js). Tidak ada perubahan skema, API atau peran.
- **Extend** Tombol tiga titik membuka aksi cepat tanpa meninggalkan dashboard. Panel menampilkan hasil diagnostik, status job yang dapat dilanjutkan, catatan dengan pengubah dan waktu WIB, serta riwayat HTTP dan latensi. Penyimpanan hanya mengirim kolom catatan dengan batas 4.000 byte.
- **Verifikasi** 101 tes frontend lulus termasuk [regresi izin dan batas catatan](../frontend/src/lib/domain-actions.test.js). Dua tes integrasi TimescaleDB terisolasi untuk matriks peran dan catatan operasional lulus. Chrome dengan API simulasi pada 360, 390, 1.150 dan 1.200 piksel memverifikasi kartu dan daftar, dua peran, jeda, pemeriksaan manual, kelanjutan job tanpa submit ulang, edit catatan, paginasi, pembatalan arsip dan pengembalian fokus setelah Escape. ESLint berkas JS/JSX yang berubah, detektor Impeccable dan build produksi lulus. Peringatan ukuran bundel Vite tetap ada.

### Bukti APP-92

- **Preserve** [Detail domain](../frontend/src/pages/DetailPage.jsx) mempertahankan identitas, metrik, aksi dan riwayat. Editor konfigurasi memakai validasi dan hak akses manajemen domain. Hanya admin dapat menyunting.
- **Optimize** Grafik performa, timeline, tren DNS bulan berjalan (WIB) dan daftar insiden dimuat saat tab dibuka. Draf konfigurasi tetap tersedia saat berpindah tab dalam domain yang sama.
- **Extend** Delapan tab NOC custom menyatukan Overview, Performa, Timeline, Insiden, DNS, SSL, Keamanan dan Konfigurasi. [Insiden domain](../frontend/src/components/DomainIncidents.jsx) mendukung filter, paginasi dan tautan detail. Respons lintas domain atau ID tidak valid ditolak.
- **Verifikasi** 102 tes frontend lulus. Chrome dengan API simulasi pada lebar 360, 390, 1.150 dan 1.200 piksel memverifikasi delapan tab, keyboard, izin pengguna dan admin, draf dan simpan konfigurasi, filter, penolakan insiden lintas domain, coba lagi dan navigasi detail insiden. ESLint berkas yang diubah, detektor Impeccable dan build produksi lulus. Peringatan ukuran bundel Vite tetap ada.

### Bukti APP-93

- **Preserve** Rincian worker, digest SSL, observasi dan pool database tetap tersedia. Hanya admin dapat membuka pengelolaan backup.
- **Optimize** Dashboard memakai sampel status monitoring dan kesehatan sistem yang sudah dimuat. Rincian penyimpanan dan status worker digunakan bersama sidebar tanpa menambah polling.
- **Extend** [Panel mesin monitoring](../frontend/src/components/MonitoringEngineHealth.jsx) menyediakan enam indikator dengan tombol rincian custom. Lag mengukur keterlambatan jadwal paling awal terhadap waktu sampel server, terpisah dari usia antrean. Status backup menunjukkan hasil terakhir, bukan jaminan arsip masih tersedia.
- **Verifikasi** 105 tes frontend lulus, termasuk [lag, status volume dan hasil backup](../frontend/src/lib/engine-health.test.js). Chrome dengan API simulasi pada 360, 390, 1.150 dan 1.200 piksel memverifikasi enam rincian melalui keyboard, akses pengguna biasa dan navigasi admin ke pengelolaan backup. ESLint berkas terkait, detektor Impeccable dan build produksi lulus. Peringatan ukuran bundel Vite tetap ada.

### Bukti APP-94

- **Preserve** Status baca tetap per akun melalui API yang ada. Filter, paginasi dan tautan insiden tetap tersedia. Kegagalan menyimpan tidak mengubah jumlah.
- **Optimize** [Penghitung bersama](../frontend/src/components/useUnreadNotifications.js) memakai total server untuk `read=false` dengan batas satu item, terpisah dari filter pusat notifikasi. Pembaruan berjalan setiap 60 detik saat tab terlihat, saat kembali ke tab, membuka pusat dari lonceng, memuat ulang atau berhasil mengubah status baca. Respons usang diabaikan.
- **Extend** Lonceng custom membuka dan memfokuskan pusat notifikasi. Badge menampilkan 0 sampai 99 lalu 99+. Label aksesibel dan pusat notifikasi menampilkan angka lengkap. Jika pembaruan gagal, angka terakhir tetap ditandai dan tersedia tombol coba lagi.
- **Verifikasi** 107 tes frontend lulus. Chrome dengan API simulasi untuk admin dan pengguna biasa pada lebar 320, 360, 390, 1.150 dan 1.200 piksel memverifikasi akses keyboard, sinkronisasi dua arah hingga nol, filter, gagal simpan, respons terlambat dan pemulihan setelah gagal refresh. Detektor Impeccable dan build produksi lulus. Peringatan ukuran bundel Vite dan dua temuan ESLint lama di IncidentCorrelations serta IncidentRecurrence tetap ada. Tidak ada temuan ESLint baru.

### Bukti APP-22

- **Preserve** Filter status dan tag tetap menentukan domain yang terlihat. Urutan A–Z atau Z–A berlaku di dalam Favorit dan grup lain. Setiap domain muncul sekali dan perhitungan kesehatan tetap memakai sampel yang sama.
- **Optimize** Daftar domain memuat penanda favorit lewat satu join berdasarkan akun. Tidak ada polling atau permintaan baca tambahan. [Pengelompokan dashboard](../frontend/src/lib/domain-groups.js) memisahkan favorit dalam satu lintasan setelah filter dan pengurutan.
- **Extend** Bintang custom di kartu dan daftar menyimpan pilihan lewat `PUT /monitor/domains/{domain}/favorite`. Server memakai identitas sesi. [Migrasi 0065](../backend/migrations/0065_domain_favorites.sql) menyimpan pasangan pengguna dan domain secara unik. Grup Favorit muncul paling atas. Bila penyimpanan gagal, urutan sebelumnya tetap terlihat.
- **Verifikasi** 110 tes frontend termasuk 1.000 domain sintetis dan 10 tes integrasi konfigurasi domain di TimescaleDB terisolasi lulus. [Tes favorit](../backend/tests/config_domains.rs) mencakup dua akun, permintaan berulang, akses tanpa sesi dan domain tidak ditemukan. Chrome dengan API simulasi pada 360, 390, 1.150 dan 1.200 piksel memverifikasi kartu, daftar, fokus keyboard setelah berpindah grup, muat ulang, batal favorit dan gagal simpan. ESLint berkas terkait, detektor Impeccable dan build produksi lulus. Peringatan ukuran bundel Vite tetap ada.

### Bukti APP-23

- **Preserve** Kartu kesehatan dan daftar memakai cakupan domain serta tag yang sama. Favorit, urutan dan grup tetap berlaku. Filter status yang ditangguhkan saat gagal refresh tetap dipertahankan.
- **Optimize** Preferensi dibaca sekali per sesi dan ditulis saat pengguna memilih Simpan filter. [Validasi pilihan](../frontend/src/lib/dashboard-preferences.js) memakai inventaris aktif sehingga hasil status kosong tidak dianggap sebagai penghapusan domain atau tag.
- **Extend** [Migrasi 0066](../backend/migrations/0066_dashboard_filters.sql) menyimpan satu kombinasi status, tag dan ID domain per akun. GET dan PUT `/monitor/dashboard-filter` memakai identitas sesi. Kontrol custom memulihkan pilihan saat login, mengabaikan referensi yang tidak tersedia dan memberi pemberitahuan. Hapus filter mengosongkan pilihan sementara. Simpan filter memperbarui preferensi setelah konfirmasi server.
- **Verifikasi** 113 tes frontend dan 11 tes integrasi konfigurasi domain di TimescaleDB terisolasi lulus, termasuk pemisahan akun dan penolakan domain arsip. Chrome dengan API simulasi pada 360, 390, 1.150 dan 1.200 piksel memverifikasi dua peran, keyboard, muat ulang, pemulihan, penghapusan domain dan tag, gagal simpan dan coba ulang setelah gagal muat. ESLint berkas terkait, detektor Impeccable dan build produksi lulus. Peringatan ukuran bundel Vite tetap ada.

### Bukti APP-88

- **Preserve** Latensi terakhir, umur data, status, aksi cepat dan tren armada tetap tersedia. Nilai 0 ms tetap terukur. Sampel kosong tidak diisi nol.
- **Optimize** [Ringkasan monitoring](../backend/src/history.rs) menyertakan maksimal 16 pasangan waktu dan latensi dalam 24 jam terakhir per domain pada generasi aktif. Respons delta hanya mengambil seri untuk domain yang berubah. Tidak ada request histori per kartu.
- **Extend** [Grafik SVG custom](../frontend/src/components/DomainLatency.jsx) di kartu dan daftar memakai jarak waktu aktual, rentang ms dan titik untuk sampel tunggal. Garis terputus dan tanda celah muncul bila latensi kosong atau jarak observasi melewati interval efektif ditambah toleransi 30 detik. Data kedaluwarsa ditandai di ujung grafik kecuali saat monitoring dijeda.
- **Verifikasi** 116 tes frontend dan 5 tes integrasi histori TimescaleDB terisolasi lulus, termasuk batas sampel, pemisahan generasi, pembaruan delta dan ambang celah. Chrome dengan API simulasi pada 360, 390, 1.150, 1.200, 1.440 dan 1.920 piksel memverifikasi kedua tampilan, garis terputus, satu titik 0 ms dan keadaan kosong. ESLint berkas terkait, detektor Impeccable dan build produksi lulus. Peringatan ukuran bundel Vite tetap ada.

### Bukti APP-89

- **Preserve** Tabel memakai hasil filter, urutan, grup, favorit, tren latensi dan dialog aksi cepat yang sama dengan Kartu dan List. Pilihan tampilan tersimpan di browser.
- **Optimize** Hanya 50 baris domain per halaman yang dirender. Pergantian halaman menggunakan data dashboard tanpa request tambahan. Fokus mengikuti identitas domain ketika favorit berpindah halaman.
- **Extend** [Tabel ringkas](../frontend/src/components/DomainTable.jsx) memakai header tetap pada layar lebar dan susunan berlabel pada layar kecil. Panah atas/bawah berpindah baris, kiri/kanan memilih kontrol, Home/End menuju batas halaman, Ctrl + Home/End menuju batas tabel, dan Page Up/Down berpindah halaman.
- **Verifikasi** 117 tes frontend lulus. Chrome dengan API simulasi dan 1.000 domain pada lebar 360, 768, 1.200 dan 1.440 piksel memverifikasi 50 baris per halaman, navigasi hingga domain terakhir, pergantian tampilan, fokus setelah Escape dan perubahan favorit, filter, detail serta izin aksi cepat dua peran. ESLint berkas terkait, detektor Impeccable dan build produksi lulus. Peringatan ukuran bundel Vite tetap ada.

### Bukti APP-90

- **Preserve** Dashboard tetap terpasang saat masuk dan keluar layar penuh sehingga filter, pilihan tampilan dan hasil terakhir tetap tersedia. Navigasi ke detail mengakhiri mode layar penuh.
- **Optimize** [Bilah NOC](../frontend/src/components/WallboardHeader.jsx) menggunakan referensi waktu server, status aliran monitoring dan waktu pembaruan hasil yang sudah ada. Jam diperbarui tiap detik secara lokal saat tab terlihat tanpa menambah permintaan jaringan.
- **Extend** Tombol Layar penuh menyembunyikan navigasi dan menampilkan jam serta tanggal WIB, status koneksi dan pembaruan terakhir di luar area gulir. Bila browser menolak atau tidak mendukung layar penuh, dashboard memenuhi area tab. Pengguna dapat keluar dengan tombol Keluar atau Escape.
- **Verifikasi** 117 tes frontend lulus termasuk transisi koneksi. Chrome dengan API simulasi pada 360, 390, 768 dan 1.200 piksel memverifikasi layar penuh, dukungan terbatas, izin ditolak, jam berjalan, peralihan ke pembaruan berkala, gagal refresh, pemulihan, hasil dan waktu terakhir saat gagal, pengembalian fokus dan navigasi detail. ESLint berkas terkait, detektor Impeccable dan build produksi lulus. Peringatan ukuran bundel Vite tetap ada.

### Verifikasi fase 6

- [x] Uji data kosong, 1.000 domain sintetis, tab tersembunyi, koneksi putus lalu pulih, layar kecil, navigasi keyboard dan akun dengan izin berbeda.
- [x] Jumlah di kartu sesuai filter, status tidak mengandalkan warna saja dan data lama tetap ditandai. Ulangi pengukuran request dashboard agar fitur baru tidak menghapus penghematan fase 1.

#### Bukti verifikasi akhir Fase 6

**Pengukuran ulang** pada sumber frontend `c8b6856` dan runner yang diperbaiki (`phase6-dashboard.mjs`, riwayat Git sebelum pembersihan). Kedua checklist lulus. Panduan uji (arsip `TESTING.md#verifikasi-penutup-fase-6`) menjelaskan profil dan cara menghitung trafik. Hasil berikut menggantikan pengukuran lama.

**Preserve** Uji Chrome dengan HTTP sintetis pada loopback mencakup 0 dan 16 domain untuk pengguna biasa pada 360 px serta 1.000 domain untuk admin pada 1.280 px. Ctrl + End mencapai domain terakhir, panah kanan dan Enter membuka aksi cepat, Escape mengembalikan fokus. Diagnostik hanya tampil untuk admin. Delapan kartu kesehatan masing-masing cocok dengan 125 baris berlabel teks pada tiga halaman. Pemeriksaan seluruh halaman menemukan 1.000 nama unik, termasuk 125 baris Stale. Kegagalan HTTP 503 dan pemutusan jaringan Chrome mempertahankan hasil serta waktu terakhir dan menampilkan peringatan. Filter kembali berlaku saat pulih.

**Optimize** Pengukuran ulang memakai tampilan List dengan 1.000 domain per tab, interval 60 detik dan satu revisi massal pada detik ke-28 jendela aktif. Tiga detik awal dihitung terpisah. Jumlah permintaan mencakup semua rute API termasuk autentikasi dan respons 304. Byte dihitung pada soket respons HTTP tanpa kompresi, termasuk header dan frame SSE, tanpa aset statis. Frame pada koneksi terbuka tidak dihitung sebagai permintaan baru.

| Versi | Request awal | Byte awal | Request / 60 detik aktif | Byte / 60 detik aktif | Umur observasi di akhir | Revisi hingga hasil diterima |
|---|---:|---:|---:|---:|---:|---:|
| Sebelum BE-07, `5b6f76f` | 9 | 347.875 | 64 | 4.166.570 | 33 dtk | 4.011 ms |
| Fase 1 setelah BE-12, `2d8e066` | 11 | 348.467 | 20 | 259.522 | 33 dtk | 21 ms |
| Fase 6 dengan APP-90 | 15 | 692.509 | 23 | 603.406 | 33 dtk | 117 ms |

Trafik rutin Fase 6 turun **64,06%** dalam jumlah permintaan dan **85,52%** dalam byte terhadap baseline sebelum BE-07. Target minimal 60% terpenuhi untuk skenario ini. Dibandingkan Fase 1, ada tiga permintaan tambahan per menit untuk dua kelompok insiden dan jumlah notifikasi. Ukuran respons naik karena fixture Fase 6 menyertakan 16 sampel latensi per domain dan grade keamanan. Angka ini khusus skenario sintetis dengan SSE sehat dan satu revisi massal. Frekuensi revisi, ukuran payload dan kondisi jaringan produksi dapat berbeda.

**Koreksi byte SSE** Pada Node.js 24.24.0, pembacaan sinkron setelah penulisan heartbeat menghasilkan 0 byte, sedangkan pembacaan pada siklus berikutnya menghasilkan 18 byte. Runner kini mempertahankan cap waktu penulisan dan membaca penghitung soket pada `process.nextTick`. Pada Fase 1 dan 6, pembukaan stream menambah 264 byte pada angka awal. Enam heartbeat dan satu revisi menambah 183 byte dalam jendela aktif. Angka lama Fase 6 sebesar 603.223 byte menjadi 603.406 byte. Jumlah request tidak berubah. Jeda revisi 117 ms adalah satu pengamatan lokal, bukan persentil produksi.

**Extend** Runner memeriksa kode HTTP terakhir pada baris yang terlihat dan pemberitahuan bahwa filter dijeda saat refresh gagal. Selama 61 detik simulasi tab tersembunyi melalui Page Visibility, tidak ada permintaan polling dashboard. Dua pemeriksaan sesi `/auth/me` tetap berjalan dan koneksi SSE yang sudah terbuka menerima frame. Dari 567 byte respons pada jendela tersembunyi, 183 byte berasal dari frame SSE. Saat tab aktif kembali, permintaan ringkasan berhasil. Skrip regresi Fase 6 (`phase6-dashboard.mjs`, riwayat Git sebelum pembersihan) memakai Vite, Chrome dan Playwright. Untuk menemukan lokasi skrip pada revisi lama, gunakan `git ls-tree -r --name-only f510f2e | grep phase6-dashboard.mjs`. Pengujian memerlukan riwayat Git kedua revisi dan Playwright melalui modul lokal atau `PLAYWRIGHT_MODULE`. Opsi `--ui` dan `--measure` menjalankan tiap bagian terpisah. Pada pengulangan ini, lint pilot 97 berkas, 117 tes frontend dan build produksi lulus. Pemeriksaan Impeccable sebelumnya tidak diulang karena tidak ada perubahan UI. Peringatan ukuran bundel Vite tetap ada.

### Checklist rilis umum · Fase 6

Status berikut hanya berlaku untuk Fase 6. [Checklist lintas fase](#checklist-rilis-untuk-setiap-fase) tetap menjadi templat. Implementasi `d491bf3..cfb7514`, verifikasi ulang pada `c8b6856` dengan perubahan lokal. Tabel mencakup 14 ID. Integrasi diagnostik APP-95 mengikuti bukti Fase 3 (arsip `OFI-PHASE3-RELEASE.md`) dan tidak dihitung ulang.

- [x] Kompatibilitas, alasan Preserve, Optimize, Extend dan bukti per ID termasuk migrasi serta pemulihan.
- [x] Kondisi awal, hasil yang diharapkan dan regresi pada fixture sintetis tercatat per ID.
- [x] Pemeriksaan Rust, dua database disposable dan frontend sesuai panduan pengujian. Hasil tes database digabung dari beberapa eksekusi.
- [x] Compose baru dan upgrade dengan volume lama termasuk histori, konfigurasi, akun dan WebShield.
- [x] Restore sintetis untuk perubahan data.
- [x] Cara menonaktifkan fitur dan kembali ke versi serta data lama.
- [x] Metrik, batasan dan tindak lanjut tercatat pada [verifikasi akhir](#bukti-verifikasi-akhir-fase-6) dan catatan di bawah.

| ID dan bukti | Commit | Kondisi awal → kriteria regresi |
|---|---|---|
| [APP-83](#bukti-app-83) | `fd8633f` | Total berbasis baris → satu domain masuk sekali per dimensi |
| [APP-84](#bukti-app-84) | `e081e06` | Insiden terpisah → total aktif dan 24 jam serta ID tujuan sesuai |
| [APP-85](#bukti-app-85) | `2e9806c` | Filter terbatas → delapan hitungan sama dengan tabel |
| [APP-86](#bukti-app-86) | `517185a` | Pencarian lokal → domain, tag dan insiden sesuai izin |
| [APP-87](#bukti-app-87) | `14a2406` | Kesegaran tidak jelas → kegagalan terlihat dan hasil terakhir bertahan |
| [APP-91](#bukti-app-91) | `ab98f5c` | Aksi tersebar → menu hanya menawarkan aksi yang diizinkan |
| [APP-92](#bukti-app-92) | `c7208ac` | Detail terpisah → delapan bagian mengikuti domain terpilih |
| [APP-93](#bukti-app-93) | `b579bd3` | Status mesin di halaman lain → indikator dan tautan mengikuti hak akses |
| [APP-94](#bukti-app-94) | `d042532` | Jumlah belum sinkron → berubah saat notifikasi dibaca |
| [APP-22](#bukti-app-22) | `29ec8f6` | Urutan umum → favorit akun sendiri tampil dahulu |
| [APP-23](#bukti-app-23) | `add7530` | Filter sementara → pilihan tersimpan dan referensi hilang ditangani |
| [APP-88](#bukti-app-88) | `4f65e98` | Latency terkini → grafik tidak menyambungkan celah observasi |
| [APP-89](#bukti-app-89) | `3d9d8db` | Daftar panjang → tabel 1.000 domain dapat dijelajahi dengan keyboard |
| [APP-90](#bukti-app-90) | `cfb7514` | Tampilan biasa → jam, koneksi dan pembaruan terlihat di layar penuh |

**Preserve** Kontrak lama tetap digunakan untuk pembacaan hasil. Kolom tambahan `security_grade` dan `latency_samples` melengkapi respons. Deploy frontend dan backend bersama karena penyimpanan preferensi membutuhkan API baru. Migrasi 0065 dan 0066 menambahkan tabel favorit dan filter tanpa menulis ulang histori. Tidak ada perubahan retensi, format backup atau rumus SLA.

**Optimize** Pada verifikasi sebelumnya, `npm ci --ignore-scripts` dan `npm audit --audit-level=high` lulus setelah pembaruan transitif es-toolkit 1.45.1 → 1.54.0 (satu temuan tinggi → nol). `npm run lint:pilot` lulus untuk 97 berkas setelah memindahkan reset galat ke aksi coba lagi dan mengikat halaman revisi ke domain, revisi dan posisi. `npm test` lulus 117/117. Build produksi lulus dengan peringatan ukuran chunk di atas 500 kB. Uji ulang lint, 117 tes dan build memberikan hasil yang sama. [Pengukuran dashboard dengan koreksi SSE](#bukti-verifikasi-akhir-fase-6) mencatat 23 request rutin dan 603.406 byte, turun 64,06% dan 85,52% terhadap baseline sebelum BE-07. Evaluasi pemuatan bertahap dan tambahan tiga request dibandingkan Fase 1.

**Extend** Uji ulang `node scripts/phase6-dashboard.mjs --ui` di Chrome lulus untuk 0, 16 dan 1.000 domain, koneksi terputus lalu pulih, serta tab tersembunyi. Fixture Chrome terpisah memeriksa coba lagi setelah gagal pada korelasi dan gangguan berulang, halaman revisi lama/terbaru serta membuka ulang panel. Impeccable detect tidak melaporkan temuan pada berkas dashboard dan panel yang diperiksa. Kontrol custom yang ada dipertahankan.

**Pemeriksaan Rust** Pada Rust 1.100.0, BuildKit memakai kembali hasil yang lulus untuk input identik pada `cargo fmt --all -- --check` dan `cargo clippy --locked --workspace --all-targets -- -D warnings`. Eksekusi ulang `cargo test --locked --workspace` menghasilkan 167 lulus, 0 gagal dan 110 ignored. Koreksi format, penyederhanaan kondisi dan referensi serta alias tipe di tes mengikuti lint tanpa menonaktifkan aturan. Perubahan ini juga menyentuh modul autentikasi, backup, restore dan pemilihan role migrasi.

**Uji ulang database** 67/67 tes integrasi terpilih lulus secara serial pada TimescaleDB 2.17.2 dengan PostgreSQL 16. Database disposable `phase3_ci` dan `phase3_importer` terpisah. Cakupan meliputi [konfigurasi dan domain](../backend/tests/config_domains.rs) (11), [histori](../backend/tests/history.rs) (5), [monitoring](../backend/tests/monitoring.rs) (1), [impor](../backend/tests/importer.rs) (1) serta [insiden dan notifikasi](../backend/tests/alerts_phase5.rs) (49). Regresi mencakup isolasi favorit, filter dan status baca per akun, penolakan domain arsip serta batas sampel latency per generasi.

**Riwayat pengujian database** Angka berikut tidak dijumlahkan dengan uji ulang. Pada revisi sebelumnya, 108/108 tes terpilih lulus secara gabungan di TimescaleDB 2.17.2 dan PostgreSQL 16 dengan YARA. Seleksi mengikuti `cargo test --locked --workspace --no-fail-fast -- --ignored --skip pilot_test::serve --test-threads=1`. URL aplikasi dan impor menunjuk ke database disposable berbeda (`phase3_be19` dan `phase3_importer`). Hasil eksekusi utama 102 lulus dan enam gagal. Enam hasil uji ulang berikut melengkapi bukti tanpa menghitung ulang tes yang sama.

- Backup BE-19 lulus pada instance khusus dengan dua lokasi penyimpanan terpisah. Uji `migration_and_schema_readiness` lulus pada `phase3_f6clean` yang kosong karena tes backup telah memigrasikan database awal.
- Tiga tes scheduler lulus dengan sertifikat wildcard fixture DER dan kunci PKCS#8 DER. BE-01 dan kapasitas endpoint memakai jendela standar 30 detik setelah 10 detik terbukti terlalu pendek. BE-03 memakai 10 detik dan minimum 45 detik pada skenario manual. Kedua skenario endpoint mengamati 101 domain termasuk domain lama.
- Tes impor streaming gagal saat pembersihan karena satu sesi masih terhubung. Pembersihan kini memakai `WITH (FORCE)` hanya pada database UUID buatan tes seperti pada `migration_shadow`. Dua eksekusi ulang berurutan lulus.

**Batas verifikasi** Ini hasil lokal, belum membuktikan workflow CI dapat lulus dalam satu eksekusi. Siapkan sertifikat DER, isolasikan BE-19 dengan dua mount, dan sediakan database kosong untuk uji kesiapan skema di CI. Tes server interaktif dikecualikan sesuai workflow. Tidak ada persetujuan deployment produksi dalam checklist ini.

**Preserve · Compose** Uji instalasi (arsip `../deploy/production/tests/repository-compose-smoke.cjs`) lulus dari volume baru, build ulang dan force-recreate. Login, API histori, penanda backup serta sidik kunci tetap sama. Uji upgrade terpisah memakai Compose loopback dari arsip Git `d491bf3` dengan Dockerfile terkini untuk memaksa kompilasi sumber arsip saat cache Cargo tersedia. Setelah login MFA dan verifikasi konfigurasi, stack dihentikan dan ketiga volume disalin. Versi baru memakai volume lama (0064 → 0066). ID dan peran admin, status aktif, ID domain, satu baris histori, interval 300 detik, sidik kunci, login, API histori dan pembacaan WebShield (aturan, agen, statistik) lolos di skema baru dan salinan pemulihan 0064. Uji ulang memakai pasangan `scheduler_interval=300` dan `scheduler_interval_label="5m"`. Target SLA 995.000 ppm, ID insiden aktif dan notifikasi berstatus pending dengan dua percobaan tetap sama setelah migrasi, restart dan rollback.

**Extend · Preferensi** Kedua tabel baru kosong saat upgrade. Setelah penulisan melalui SQL dan restart backend, favorit dan filter tetap terhubung ke akun serta domain fixture yang sama dengan status filter `healthy`. GET `/api/monitor/dashboard-filter` mengembalikan HTTP 200. Salinan 0064 tidak memuat kedua tabel.

**Restore** [Drill sintetis BE-20](../deploy/production/tests/restore-roundtrip-fixture.py) lulus dengan image hasil build akhir. Satu observasi native dan dua observasi NetWatch termasuk satu chunk terkompresi terverifikasi. Kedua jalur menerima observasi baru dan mempertahankan satu entri outbox dengan `import_hold` per jalur. Interupsi, pembersihan staging, aktivasi dan rollback lulus. Uji backup BE-19 terpisah lulus dengan klien PostgreSQL 16, database kosong dan dua perangkat penyimpanan berbeda. Pemeriksaan menolak salinan di perangkat yang sama atau dengan ruang tidak cukup. Tidak ada simulasi di instalasi aktif. Dump privat tidak digunakan atau diverifikasi. Uji ulang BE-20 mengaktifkan dan meluluskan pemeriksaan audit serta kebijakan jaringan. UI dump privat tidak diuji. Hasil BE-19 berasal dari verifikasi sebelumnya.

**Pemulihan** Tidak ada sakelar global Fase 6. Hentikan penulisan dan simpan salinan konsisten volume database, configuration dan backups sebelum upgrade. Untuk mundur, hentikan stack baru, pertahankan volumenya untuk rekonsiliasi dan jalankan image lama dari `d491bf3` pada salinan volume sebelum upgrade dengan kunci yang sesuai. Jangan menjalankan backend lama pada ledger 0066. Periksa readiness, login MFA, histori, konfigurasi dan WebShield sebelum mengalihkan trafik. Perubahan setelah snapshot, termasuk preferensi baru, tidak ikut kembali. Jangan menghapus volume instalasi.

## Checklist rilis untuk setiap fase

Ikuti panduan pengujian (arsip `TESTING.md`), [workflow CI](../.github/workflows/ci.yml) dan panduan deployment (arsip `DEPLOYMENT.md`). Tandai langkah yang tidak berlaku disertai alasan.

- [ ] Untuk setiap ID, catat apa yang dipertahankan, dioptimalkan atau ditambahkan beserta alasan dan bukti verifikasinya. Jelaskan setiap perubahan kompatibilitas dan hasil uji migrasi serta pemulihannya.
- [ ] Catat ID, kondisi awal, perubahan perilaku, hasil yang diharapkan dan tes regresi. Gunakan fixture sintetis atau salinan terisolasi yang diizinkan.
- [ ] Jalankan pemeriksaan Rust untuk perubahan backend dan lint, tes serta build untuk perubahan frontend. Jalankan tes database dengan dua database disposable terpisah sesuai CI.
- [ ] Untuk perubahan skema, konfigurasi atau deployment, uji instalasi baru dan upgrade Compose dengan volume lama. Verifikasi history, konfigurasi, pengguna dan fungsi WebShield yang terdampak.
- [ ] Untuk perubahan backup, data atau SLA, jalankan pengujian restore relevan sesuai panduan. Catat jika fixture privat tidak tersedia. Jangan menjalankan simulasi pada instalasi aktif.
- [ ] Dokumentasikan cara menonaktifkan perubahan dan memulihkan versi atau data sebelumnya. Uji jalur pemulihan sebelum mengaktifkan retensi destruktif atau migrasi yang sulit dibalik.
- [ ] Lampirkan hasil uji, metrik sebelum dan sesudah, batasan dan pekerjaan tertunda. Jangan sertakan dump pelanggan, kunci, token atau log mentah sensitif.

### Format catatan verifikasi

| Fase dan ID | Commit atau PR | Lingkungan dan skenario | Hasil serta bukti | Keputusan dan tindak lanjut |
|---|---|---|---|---|
| … | … | … | … | … |
