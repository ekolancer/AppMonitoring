# Restore NetWatch melalui UI — release lokal 15 Desember 2026

**PASS_UI_NETWATCH_RESTORE_LOCAL.** User meminta satu file .dump tanpa manifest manual, uji dengan backup terbaru, lalu paket produksi diperbarui. Semua pekerjaan di Mac/Docker lokal; tidak ada SSH, perubahan server DEV, penghentian NetWatch produksi, atau cutover server.

## Hasil yang teramati

Input netwatch-backup-20261215-065330.dump berukuran25.296.904byte, SHA2568fc92a15df1491a9ba429a79ab3309ff5e2a776e958a4f07d6565c3107ef42f0. Uji browser memilih file ini melalui formulir Pulihkan backup NetWatch, bukan menyuntikkan manifest. Nginx menerima binary upload ke endpoint baru. Satu input file, persetujuan arsip tepercaya, progres durable/resume, serta konfirmasi aktivasi diuji.

- Restore terverifikasi1.563.984history,66domain,3user. Termasuk1.435.089row compressed dan128.895row raw. Hitungan fisik chunk dibandingkan dengan query logis; setiap field history sumber dibandingkan terhadap tujuan sesudah konversi timestamp naive WIB.
- Selama validasi, database aktif tetap memuat1history sentinel fixture; kandidat memiliki1.563.984. Database lama tetap ada sesudah aktivasi. Runtime.env/key byte-hash tidak berubah.
- Izin BNPB disetujui secara eksplisit lewat checkbox konfigurasi sebelum restore; kebijakan tersebut tetap sama setelah aktivasi. Tidak ada perluasan blanket private-CIDR dari backup dan tidak ada pengabaian verifikasi TLS.
- Backend restart terkontrol ke DB terverifikasi; layar meminta login ulang. Sesi admin hasil restore dapat membaca config encrypted. Telegram tetap nonaktif, outbox impor tetap hold.
- Scheduler nyata menambah6observasi pada checkpoint browser; full hash seluruh history impor tidak berubah. Latest/history, SLA dan PDF sesudah aktivasi lulus. Tidak memakai observasi sintetis untuk membuktikan kontinuitas pada uji ini.
- Sebelum backup native akhir terdapat1.564.066history (82hasil baru;71HTTP-online). Backup/restore native setelah pemilihan DB memverifikasi35tabel/schema11/sequence/checksum dan audit. Source DB aktif tidak ditimpa; target restore native baru.
- 31pemeriksaan browser lulus,9pengaman negatif lulus,0browser error,65unit backend lulus/18DB test ignored,16frontend test lulus, lint4file UI/API berubah0error/0warning. Pengujian DB nyata di workflow ini bukan klaim bahwa18ignored test telah dijalankan.

## Alur implementasi

POST /backup/netwatch menerima raw .dump maksimal50MiB dengan bearer admin, X-Backup-Filename dan konfirmasi X-Backup-Trusted. GET pada path itu/ID menampilkan progres. POST /backup/netwatch/ID/activate hanya menerima target yang lulus. POST /backup/netwatch/ID/discard membuang kandidat yang belum dipakai. Body/cross-role/filemagic/parallel-job guards diuji. Status dan pointer disimpan persisten pada volume backups, bukan pada DB lama yang akan diganti.

Worker Python/pg_restore bekerja pada database generated-name baru di cluster Rust, menonaktifkan job Timescale hasil salinan, membuka mode query setelah restore, dan memakai scalar decompression. Importer Rust tetap atomic dan menolak destination berisi data. Manifest internal/stream dan upload sementara dibersihkan setelah proses. Tidak memerlukan Docker socket dalam aplikasi.

Aktivasi mempertahankan key serta network policy operator, mengaudit pilihan, menulis status sebelum atomic pointer commit, lalu menghentikan worker lama dan mengakhiri proses. Compose restart unless-stopped memulai backend pada DB pilihan; health/ready membawa restore_id dari boot yang baru. Native backup juga memakai URI database pilihan, sehingga pg_dump tidak mengambil DB bootstrap lama.

## Kegagalan yang ditemukan dan diperbaiki

Mapping nginx awal sempat menunjuk uploader JSON lama dan sudah diperbaiki. Worker awal salah membaca stdout kosong migrate sebagai JSON. Restore mode Timescale awal menyembunyikan chunk compressed: external expected-count test menolak kandidat parsial128.895 dan kandidat dibatalkan sebelum aktivasi; source jobs kemudian dinonaktifkan dan post_restore dijalankan dengan verifikasi count fisik independen. Network-policy default fresh tidak boleh dianggap izin untuk semua target private; aktivasi sekarang mempertahankan izin Rust yang disetujui, dan uji memperagakan persetujuan BNPB melalui UI. Backup native awal masih membaca raw URI lama sementara pool sudah pindah; kedua jalur pg_dump/restore kini menyelesaikan URI yang sama. Percobaan gagal tersebut tidak dihitung PASS.

Runner Chrome sistem sempat timeout dan inspector-cache gagal membaca body respons upload besar. Runner final menggunakan Chromium headless yang sesuai dan membaca progres durable dari API, bukan cache inspector. Reload/resume tetap diuji terhadap aplikasi nyata.

## Paket dan batas bukti

Paket terbaru: artifacts/production/appmon-production-ui-restore-20261215.tar.gz, 991998642byte, SHA256 ace5d49b677d8d1bdba74d2c4dd705b34af8e3817d1830c7e05bb40427cd8763. Backend final sha256:65b6fab751ae59ef781b156cb6610b2071177b52af6d151066de7262da72a4ee; frontend sha256:fbb9688034dd36534e37a31c0556406c5f1281d9ab1f065487ccb0d74c9cb93a; DB sha256:8b12100d9633f34465d87d96516757f35966087b10b8e97d9ebafdd7ebd1407e. HTTP smoke setelah perbaikan native backup memakai image backend final yang sama. Manifest paket memuat pin image/file/source hashes. Tidak berisi dump NetWatch, normalized snapshot, runtime.env atau key. Panduan utama sekarang UI-first: deploy/production/README-ID.md.

Uji LinuxAMD64 pada Mac memakai emulasi, bukan benchmark atau deployment server produksi. Password admin awal benar-benar diuji melalui UI. Password akun NetWatch asli tidak diketahui: sesi browser pascarestore ditandatangani dengan key fixture dan identitas admin hasil restore; hanya respons login fixture diganti, restore/aktivasi/auth-me/data nyata. Restore tetap mempertahankan hash password sumber. Google Fonts diblokir pada runner; tidak mengklaim audit visual font eksternal atau hosted CI. SLA sejarah dapat partial karena lifecycle sebelum capture tidak tersedia.

Ini menyelesaikan scope UI restore dan paket lokal. Penutupan G10 internal sebelumnya tetap berlaku; tidak ada izin atau klaim bahwa NetWatch server telah dialihkan ke Rust.

Cleanup PASS: seluruh container/volume fixture lokal, upload/stream sementara dan key uji dihapus. Backup NetWatch asli tetap ada dan SHA256 tidak berubah. Tidak ada global prune atau operasi server.

## Koreksi akses HTTP internal: UUID pekerjaan

Pemanggilan langsung crypto.randomUUID menyebabkan manual re-scan, Check All Now, Security Scan dan bulk scan gagal sebelum request dikirim pada HTTP origin non-localhost. API client kini memakai crypto.getRandomValues untuk UUID v4 jika randomUUID tidak tersedia; tidak memakai Math.random.

Validasi: 17/17 tes frontend lulus, ESLint file API dan test lulus, build frontend lokal dan image linux/amd64 lulus. Chromium pada http://internal.appmon.test mengonfirmasi isSecureContext=false dan randomUUID=undefined; keempat request menerima respons pending. Respons API pada uji browser disimulasikan, bukan bukti eksekusi scanner/backend. Lihat http-uuid-result.json. Tidak ada perubahan visual atau server. Gate fungsi perbaikan PASS; audit visual menyeluruh tidak diulang karena tidak ada perubahan layout/copy.

Paket produksi dibangun ulang dengan frontend sha256:5b2e0eba4668844706956dfab1eb97f15c51e1dc3643448c380009e4961d48e1. Bukti restore sebelumnya tetap berlaku untuk backend yang tidak berubah; checksum paket terbaru berada pada file .sha256 di artifacts/production.
