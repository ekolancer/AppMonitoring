# Rencana penyederhanaan monitoring domain BNPB

Jenis: rencana implementasi operasional Fase 10  
Status: Diimplementasikan dan diuji lokal; penerimaan Ubuntu/G10 masih terbuka
Pemilik: Yodhi, pengambil keputusan dan seluruh eksekutor  
Diperbarui: 9 Desember 2026 WIB
Terkait: [rencana migrasi utama](../../implementation-plan.md), [handoff](session-handoff.md), [review SMOKEFIX](../smokefix/ubuntu-review-20261208.md)

Pelaksanaan dan batas bukti terbaru: [laporan 9 Desember](implementation-report-20261209.md). Kriteria penerimaan di bawah tetap dibedakan dari pengujian lokal; tidak otomatis meluluskan Ubuntu/G10.

## Tujuan dan alur pengguna

Admin cukup mendaftarkan `bnpb.go.id` atau subdomainnya, misalnya `app.bnpb.go.id`. Aplikasi mencari IP melalui DNS server, menjalankan pemeriksaan, menyimpan hasil dan menampilkan waktu pemeriksaan terbaru. Pengguna tidak memasukkan host/CIDR tambahan. CIDR adalah notasi rentang alamat IP; tidak menjadi langkah operasional untuk domain BNPB.

Izin domain tidak melakukan penemuan atau pendaftaran subdomain otomatis. Hanya domain terdaftar dan aktif yang dijadwalkan. Interval yang sudah tersimpan tetap berlaku; UI sekarang menunjukkan 300 detik, sedangkan kebutuhan kapasitas minimal adalah 50 domain per 60 detik. Perubahan interval merupakan pengaturan terpisah.

## Kondisi sumber yang diverifikasi

`backend/src/network.rs::validate_addresses` mencocokkan hostname persis, port, scheme dan CIDR untuk akses private. Jawaban DNS yang termasuk alamat terlarang permanen ditolak lebih dahulu. Tujuan publik pada HTTP 80/HTTPS 443 memiliki jalur izin tersendiri. `backend/src/configuration.rs` mengharuskan setiap entri private mempunyai empat field tersebut. Default berada di `backend/src/configuration-defaults.json`; UI berada di `frontend/netwatch-ui`.

Pada smoke test Ubuntu 8 Desember, dashboard menunjukkan worker berjalan tetapi 59/60 domain belum mempunyai hasil terkini, allowlist kosong, dan banyak data detail masih 18 Juni. Diagnosis sebelumnya menemukan TARGET_NOT_ALLOWED pada target private. SLA 60 domain dan Visual Timeline sudah tampil; ini bukan bukti monitoring baru berhasil. Agent WebShield impor masih offline.

## Kebijakan yang direncanakan

1. Aktifkan kebijakan domain BNPB dalam paket dev: root `bnpb.go.id` dan semua turunannya pada batas label DNS. Bandingkan hostname yang sudah dikanonisasi; jangan memakai pencocokan substring.
2. Contoh yang cocok: `bnpb.go.id`, `app.bnpb.go.id`, `a.app.bnpb.go.id`. Contoh ditolak oleh aturan BNPB: `evilbnpb.go.id`, `bnpb.go.id.example.com`, IP literal, URL berisi user/password.
3. Untuk hostname BNPB, izinkan IP publik maupun private hasil DNS tanpa CIDR manual, dengan HTTP 80 dan HTTPS 443. HTTP diperlukan bagi aplikasi/redirect lama; HTTPS tetap mengikuti validasi sertifikat yang ada. Port lain tidak otomatis diizinkan.
4. Pertahankan penolakan alamat khusus pada `permanent`, termasuk loopback, link-local/metadata, unspecified dan multicast; IPv4-mapped IPv6 harus dinormalisasi. Jangan membuat pengecualian blanket untuk seluruh jaringan private.
5. Resolusi dan koneksi harus memakai jawaban yang telah divalidasi (pinning), batas waktu dan batas jawaban tetap berlaku. Validasi setiap redirect. Redirect ke hostname BNPB lain boleh mengikuti aturan yang sama. Redirect keluar BNPB tidak memperoleh izin private dari aturan BNPB; evaluasi melalui kebijakan tujuan yang sudah ada. Catat penolakan dengan alasan yang dapat dipahami.
6. Kebijakan hostname di luar BNPB tetap mengikuti perilaku existing. Target ini tidak mendapat izin private otomatis. Jangan mengubah scanner port menjadi izin scan semua port; setiap modul memakai batas operasinya sendiri.
7. Simpan kebijakan sebagai konfigurasi admin yang tervalidasi, bukan bypass hardcoded tersembunyi. Nama field/schema final ditentukan saat implementasi setelah memeriksa serializer, revisi konfigurasi dan konsumen. UI utama menampilkan ringkasan “Domain BNPB diizinkan, termasuk IP internal”; daftar host/CIDR existing tersedia sebagai pengaturan lanjutan untuk kebutuhan lain.

## Urutan implementasi

### 1. Telusuri seluruh konsumen kebijakan

Baca aturan repo/skill yang berlaku, configuration, network, monitoring, scanner, blackbox, redirect, defaults dan komponen konfigurasi frontend. Inventarisir jalur yang berbagi validator serta pengecualian yang ada. Rekam status git; jangan menimpa perubahan pengguna.

Hasil: kontrak konfigurasi dan daftar file perubahan yang disepakati oleh implementasi, termasuk dampak terhadap endpoint konfigurasi dan paket dev.

### 2. Implementasikan kontrak dan validator

Tambahkan aturan domain suffix bertipe jelas, normalisasi dan validasi root; pertahankan dukungan konfigurasi lama. Implementasikan kecocokan batas label DNS, batas port/scheme, alamat permanen dan validasi redirect. Gunakan validator yang sama pada jalur monitoring terkait agar scheduler dan recheck tidak berbeda izin.

Hasil: domain BNPB ber-IP private dapat dipantau tanpa entri host/CIDR. Domain lain tidak memperoleh izin tambahan.

### 3. Sederhanakan UI dan pesan kegagalan

Tampilkan ringkasan izin BNPB pada konfigurasi. Hilangkan kebutuhan mengedit JSON untuk alur normal tambah domain. Bedakan worker hidup dari pemeriksaan sukses, dan bedakan DNS gagal, kebijakan menolak, timeout, TLS gagal serta target offline. Hindari status PINGING yang berasal dari histori lama seolah-olah job sedang aktif. Pertahankan gaya aplikasi existing.

Hasil: admin dapat menambah domain dan memahami kegagalan dari UI.

### 4. Migrasi konfigurasi dan siapkan update

Siapkan migrasi/idempotent update yang mengaktifkan kebijakan BNPB pada instalasi dev existing, dengan snapshot konfigurasi sebelumnya. Preserve daftar domain, histori, kredensial terenkripsi dan kunci. Rekam revisi sebelum/sesudah; jangan mengirim ulang outbox impor. Bangun image, paket update, checksum, manifest dan panduan command. Aktivasi izin jaringan melalui UI memerlukan konfirmasi pengguna tepat sebelum penyimpanan sesuai kebijakan tool browser.

Hasil: paket konkret yang bisa diterapkan pada Ubuntu, serta rollback image dan konfigurasi yang terdokumentasi tanpa menghapus data.

### 5. Verifikasi terarah lalu smoke Ubuntu

Uji unit/kontrak untuk root, subdomain bertingkat, domain pengecoh, canonicalization, IPv4/IPv6, alamat permanen, DNS berubah, redirect dan kompatibilitas konfigurasi lama. Uji integrasi memakai DNS/HTTP fixture terkontrol; jangan melonggarkan validator produksi untuk fixture.

Sesudah update dev dan persetujuan aktivasi izin, gunakan satu domain BNPB nyata dahulu. Buktikan job mencapai terminal, hasil baru tersimpan, timestamp dashboard maju, kemudian tunggu minimal dua siklus scheduler. Periksa HTTP/TLS/latency, histori, timeline, SLA raw/hourly dan laporan. Setelah berhasil, periksa seluruh domain terdaftar dan kelompokkan error yang memang berasal dari target/DNS. Jalankan regresi scanner/blackbox hanya pada target dan port yang diotorisasi.

### 6. Review G10

Simpan bukti versi image/config, jumlah job/sampel, waktu WIB, error terklasifikasi dan hasil smoke tiap modul. Tentukan apakah perubahan validator memerlukan pengulangan profil G10 penuh berdasarkan dampaknya; bukti BACKUPGUARD lama tidak otomatis meluluskan image baru. Rekonsiliasi checklist operasional termasuk agent nyata dan rollback drill dengan dokumen penerimaan yang ada. Laporkan sisa item secara eksplisit dan minta konfirmasi sebelum Fase 11.

## Kriteria penerimaan perubahan

- [ ] Tambah root/subdomain BNPB dari UI tanpa host/CIDR tambahan.
- [ ] Domain private BNPB memperoleh observasi baru; timestamp maju pada minimal dua siklus.
- [ ] Recheck dan scheduler menggunakan kebijakan konsisten.
- [ ] Pergantian IP private melalui DNS tetap bekerja tanpa edit per-domain.
- [ ] Domain pengecoh dan alamat khusus tetap ditolak; redirect tidak mewariskan izin private ke domain luar.
- [ ] HTTP 80/HTTPS 443 bekerja sesuai perilaku target; port lain tidak terbuka otomatis.
- [ ] Konfigurasi lama tetap terbaca; revisi, audit dan rollback konfigurasi terverifikasi.
- [ ] SLA, timeline, histori dan ekspor berjalan dengan sampel baru.
- [ ] Tidak ada kehilangan histori/kunci atau pengiriman ulang notifikasi impor.
- [ ] Bukti baru dipetakan ke G10; status G10 tidak disahkan hanya karena checklist perubahan ini selesai.

## Batas pekerjaan

Rencana awal disusun tanpa mengubah kode/izin dev. Pelaksanaan lokal 9 Desember dan aktivasi pada fixture terisolasi dicatat pada laporan implementasi; izin/data Ubuntu belum diubah oleh sesi ini. Fase 11 tetap belum dimulai.
