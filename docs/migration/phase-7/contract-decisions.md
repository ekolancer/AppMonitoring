# Keputusan kontrak Fase 7

| Acuan | Perilaku akhir | Alasan dan bukti |
|---|---|---|
| API015 POST backup |202 + canonical job backup; poll jobs | File baru dinyatakan tersedia setelah dump, manifest dan transaksi registrasi berhasil; browser dan Compose image smoke |
| API016 restore | Runtime HTTP409 MAINTENANCE_REQUIRED; maintenance CLI menuju database baru | Desain awal202 setelah gate diganti jalur operator terpisah agar service aktif tidak mendapat kemampuan overwrite database. CLI menjaga target baru, validasi, audit dan rekonsiliasi; native drill dan image smoke membuktikan restore, bukan sekadar membuat dump |
| API018 upload | JSON manifest + content_base64, decoded50MiB/body70MiB | Manifest wajib sehingga archive tanpa checksum/schema tidak dianggap terverifikasi; bukan kompatibilitas multipart langsung. UI adapter diperbarui dan diuji |
| Backup resource | Server dump2GiB, directory20GiB, upload50MiB | Batas upload tidak membatasi pg_dump server ke50MiB. Data dialirkan ke disk dan checksum dibaca perblok; ukuran aktual produksi belum diukur |
| SLA legacy no-data | Null + coverage/quality flags |0/100 tanpa known samples tidak lagi ditampilkan. Pembulatan4decimal dan oracle eksplisit |
| Incident impor | Provenance + partial/null exact metrics bila ambigu | Tidak mengarang closure/episode merge; pemetaan histori aktual harus direkonsiliasi saat G10 sebelum metrik dinyatakan lengkap |
| Sample timestamp sama | Baris dipertahankan; diagnostik duplicate/conflicting + partial | Tidak bisa membedakan dua observasi sah dari salinan hanya berdasarkan waktu; durasi tidak dijumlahkan dua kali, ratio menjelaskan stored rows |
| PDF | APP-MON letterhead, fontstandar, nonASCII [U+XXXX] | Tidak memerlukan browser/Python runtime atau remoteassets; spike5halaman, numeric extraction dan visual review |
| WebShield PDF |501 eksplisit sampai Fase8 | Fase7 tidak membuat laporan dari finding yang belum dimigrasi; API069 fase8 tetap merupakan pekerjaan fase berikutnya |
| Storage policy | CLI eksplisit; default retention/compression job off | Tidak memicu deletion saat import; enable destructive retention butuh confirm-purge dan shrink refreshhorizon; tested pada DB disposable |

Proof tabel backup dibandingkan sebelum rekonsiliasi restore. Sesudah cocok, perubahan sengaja pada jobs/outbox dan penambahan audit terjadi atomik; tidak mengklaim seluruh tabel kontrol tetap byte-identical setelah langkah tersebut.

Aggregate memakai completeness enum complete/partial dan quality_reasons. Hourly selalu partial secara konservatif karena refresh/summary coverage tidak dibuktikan; raw yang melintasi raw_removed_before juga partial. Ini tidak mengubah nilai bucket, melainkan mencegah klaim kelengkapan pada boundary historis yang raw-nya sudah hilang. Pengujian menghapus raw milik fixture sementara CAGG dipertahankan, lalu memeriksa penurunan count dan flag tersebut.
