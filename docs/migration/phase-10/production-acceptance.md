> **Keputusan pengguna15Desember2026: G10 DITUTUP/DITERIMA untuk deployment internal sementara.** appmon-dev sudah aktif pada http://10.224.18.154:3223. Fase11 belum diotorisasi/dimulai; NetWatch produksi tidak diubah. [Rencana dan dampak Fase11](../phase-11-plan.md). Status historis di bawah tidak menggantikan keputusan terbaru ini.

# Penerimaan deployment internal dan batas cutover

Pembaruan 15 Desember 2026: pengguna menetapkan target tetap pada server yang diuji, membatalkan syarat kapasitas nominal 200 GB, dan mengizinkan deployment sementara melalui IP/domain internal tanpa prasyarat URL/TLS/proxy eksternal. Bukti historis tidak diubah. Kapasitas dinilai dari pemakaian aktual, ruang bebas minimal 20% pada peak, dan hasil restore/I/O. Fase 11 tetap belum diotorisasi.

Dokumen ini memisahkan bukti pengujian lokal dari penerimaan server produksi. Keberhasilan container Linux AMD64 melalui emulasi pada host ARM64 tidak membuktikan kondisi server Ubuntu target. Fase 11 belum diotorisasi.

| Syarat | Bukti yang diperlukan | Status |
|---|---|---|
| Server target | Ubuntu 24.04 LTS, x86_64, 4 vCPU, RAM 8 GB; hasil pemeriksaan host dan runtime | Target 10.224.18.154 dikonfirmasi; Ubuntu24.04 x86_64, 4CPU, RAM 8.277.651.456 byte terukur |
| Storage | Kapasitas aktual terukur tanpa minimum nominal, ruang bebas minimal 20% setelah peak import/restore dan backup; kondisi IO nyata | Filesystem target 105.355.948.032 byte; minimum free 34,8341% pada run penuh 12 Desember; mount/fsync terverifikasi. Ekspansi direncanakan tanpa syarat 200 GB |
| Akses jaringan | IP/domain internal kantor; frontend dan routing API berfungsi, listener DB/metrics tetap terbatas | URL/domain publik, TLS aplikasi dan proxy eksternal tidak diwajibkan untuk deployment internal sementara; kebijakan BNPB dan target private nyata sudah diuji |
| Pemulihan key | Signing key dan configuration master key mempunyai salinan terpisah dari runtime.env sesuai cakupan pilihan pengguna; operator dapat membuka konfigurasi backup dengan key yang cocok | PASS pemulihan lokal15Des2026 memakai salinan /home/pc/appmon-recovery/ pada server yang sama, sesuai pilihan pengguna; key salah ditolak. Tidak melindungi kehilangan seluruh server |
| Titik pemulihan | Backup lokal terpilih bertanggal 18 Juni 2026, SHA256 tercatat, timestamp naive WIB/Asia-Jakarta | Rehearsal salinan lulus; perubahan setelah checkpoint tersebut tidak termasuk backup |
| Keputusan operasi | Nama penanggung jawab, cutoff validasi, waktu pemulihan dan jendela rollback dalam downtime maksimal 24 jam | Pengguna menjadi pengambil keputusan; maksimal 18 jam mencoba perpindahan dan 6 jam cadangan pemulihan disetujui. Drill native terisolasi15Des2026: freeze0,446detik, restore/resume5,204detik; ini bukan estimasi downtime penuh produksi |

Periksa identitas image terhadap bukti final sebelum menjalankan kandidat. Jangan memakai credential fixture. Gunakan namespace/database baru, satu writer/sender, serta prosedur [runbook](runbook.md). Sebelum writer Rust dibuka, dataset legacy tetap checkpoint rollback. Setelah ada write Rust, jalur yang sudah dibuktikan adalah backup/restore ke database Rust baru dan fix-forward; tidak ada exporter delta balik ke Python yang menjanjikan zero-loss.

Pengguna sudah menerima migrasi berbasis backup/reset dan memilih backup tersebut. Persetujuan itu tidak mengubah umur backup menjadi RPO nol atau memberi izin menghapus data produksi sekarang. Operator tetap mencatat checkpoint dan dampak perubahan setelah backup pada change record sebelum cutover.

G10 penuh tidak disahkan hanya berdasarkan semua tes lokal yang lulus. Prasyarat di atas harus mempunyai bukti atau keputusan operasional yang sesuai sebelum menyetujui Fase 11.

Status terbaru15Desember: pemulihan key lokal, sender native dan writer/rollback terisolasi lulus; URL/TLS/proxy eksternal bukan prasyarat deployment internal sementara. Lihat [ledger operasional](domain-monitoring-simplification/evidence/ops-20261215/review.md). Fase11 tetap belum diotorisasi.

## Keputusan deployment internal sementara

Pembaruan keputusan15Desember2026: kandidat siap untuk deployment sementara di jaringan internal kantor menggunakan IP atau domain internal. Pengguna menghapus prasyarat URL/domain publik, TLS aplikasi dan reverse proxy eksternal untuk cakupan ini; HTTP internal diperbolehkan sementara. Routing /api bawaan frontend tetap bagian aplikasi, bukan persyaratan memasang proxy eksternal. Keputusan ini tidak mengubah validasi TLS target monitoring, tidak menyatakan HTTPS telah diuji, dan tidak memberi izin menjalankan Fase11/cutover. Bukti G10 historis tidak diubah.
