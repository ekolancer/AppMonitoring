# Penerimaan produksi yang masih diperlukan

Dokumen ini memisahkan bukti pengujian lokal dari penerimaan server produksi. Keberhasilan container Linux AMD64 melalui emulasi pada host ARM64 tidak membuktikan kondisi server Ubuntu target. Fase 11 belum diotorisasi.

| Syarat | Bukti yang diperlukan | Status |
|---|---|---|
| Server target | Ubuntu 24.04 LTS, x86_64, 4 vCPU, RAM 8 GB; hasil pemeriksaan host dan runtime | Spesifikasi diberikan pengguna; pengguna mengonfirmasi server belum tersedia |
| Storage | Kapasitas 200 GB, ruang bebas minimal 20% setelah peak import/restore dan backup; kondisi IO nyata | Belum diukur pada server target; ukuran dataset lokal bukan pengukuran disk produksi |
| Akses jaringan | HTTPS/proxy, listener DB/metrics terbatas, host/CIDR/port/scheme internal yang benar | Allowlist kosong secara default; inventory target belum diberikan |
| Pemulihan key | Signing key dan configuration master key tersimpan terpisah; operator dapat memulihkan backup dengan key yang cocok | Fixture lokal lulus; penyimpanan dan pemulihan key produksi belum diperagakan |
| Titik pemulihan | Backup lokal terpilih bertanggal 18 Juni 2026, SHA256 tercatat, timestamp naive WIB/Asia-Jakarta | Rehearsal salinan lulus; perubahan setelah checkpoint tersebut tidak termasuk backup |
| Keputusan operasi | Nama penanggung jawab, cutoff validasi, waktu pemulihan dan jendela rollback dalam downtime maksimal 24 jam | Pengguna menjadi pengambil keputusan; maksimal 18 jam mencoba perpindahan dan 6 jam cadangan pemulihan disetujui. Waktu pelaksanaan pada server target belum diukur |

Periksa identitas image terhadap bukti final sebelum menjalankan kandidat. Jangan memakai credential fixture. Gunakan namespace/database baru, satu writer/sender, serta prosedur [runbook](runbook.md). Sebelum writer Rust dibuka, dataset legacy tetap checkpoint rollback. Setelah ada write Rust, jalur yang sudah dibuktikan adalah backup/restore ke database Rust baru dan fix-forward; tidak ada exporter delta balik ke Python yang menjanjikan zero-loss.

Pengguna sudah menerima migrasi berbasis backup/reset dan memilih backup tersebut. Persetujuan itu tidak mengubah umur backup menjadi RPO nol atau memberi izin menghapus data produksi sekarang. Operator tetap mencatat checkpoint dan dampak perubahan setelah backup pada change record sebelum cutover.

G10 penuh tidak disahkan hanya berdasarkan semua tes lokal yang lulus. Prasyarat di atas harus mempunyai bukti atau keputusan operasional yang sesuai sebelum menyetujui Fase 11.
