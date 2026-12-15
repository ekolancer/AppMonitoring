> **Keputusan pengguna15Desember2026: G10 DITUTUP/DITERIMA untuk deployment internal sementara.** appmon-dev sudah aktif pada http://10.224.18.154:3223. Fase11 belum diotorisasi/dimulai; NetWatch produksi tidak diubah. [Rencana dan dampak Fase11](../phase-11-plan.md). Status historis di bawah tidak menggantikan keputusan terbaru ini.


> Pembaruan keputusan15Desember2026: kandidat siap untuk deployment sementara di jaringan internal kantor menggunakan IP atau domain internal. Pengguna menghapus prasyarat URL/domain publik, TLS aplikasi dan reverse proxy eksternal untuk cakupan ini; HTTP internal diperbolehkan sementara. Routing /api bawaan frontend tetap bagian aplikasi, bukan persyaratan memasang proxy eksternal. Keputusan ini tidak mengubah validasi TLS target monitoring, tidak menyatakan HTTPS telah diuji, dan tidak memberi izin menjalankan Fase11/cutover. Bukti G10 historis tidak diubah. Keterangan URL/TLS sebagai blocker di snapshot sebelumnya sudah digantikan oleh keputusan ini.

> Pembaruan15Desember2026: [checklist terkonsolidasi G0–G11 dan60skenario](../g10-checklist-status-20261215.md). Profil teknis native12Des dan drill operasional15Des lulus. Keputusan G10 formal belum dicatat; Fase11 ditahan. Syarat nominal200GB dibatalkan pengguna; URL/TLS final wajib sebelum traffic produksi, bukan untuk mengulang rehearsal. Snapshot historis di bawah tetap dipertahankan.

> 9 Desember 2026: [penyederhanaan domain BNPB](domain-monitoring-simplification/README.md) diimplementasikan dan diuji lokal; paket update AMD64 tersedia. Penerimaan Ubuntu/private target dan G10 belum selesai; Fase 11 tetap ditahan.

> 8 Desember 2026: [perbaikan smoke test operasional dan paket update](smokefix/README.md). SLA/timeline diperbaiki dan diuji lokal; monitoring Ubuntu menunggu diagnostik/penerapan update. G10 belum disahkan.

> 6 Desember 2026: profil penuh BACKUPGUARD dev server lulus teknis (42 file terverifikasi); OPS/produksi tetap PENDING. Instalasi dev permanen dan restore drill salinan backup lulus lokal: [panduan](../../../deploy/dev/README.md), [bukti](evidence/dev-install-20261206/results.json). Fase 11 belum dimulai.

> Review terbaru 5 Desember 2026: [G10 COMMITFIX dan diagnosis storage](g10-review-20261205.md). P95 commit sudah lulus; mixed masih gagal. G10 belum disahkan dan Fase11 ditahan.

> Review terbaru 4 Desember 2026: lihat [hasil run tujuh jam dan perbaikan COMMITFIX](g10-review-20261204.md). G10 belum lulus; bukti historis di bawah tetap dipertahankan.

# Fase 10: rehearsal, hardening dan pilot

Status 1 Desember 2026: **uji terakhir telah berakhir; G10 BELUM LULUS. Normal 60 menit lulus, mixed/soak dan penerimaan 50 agent gagal. Fase 11 belum dimulai.**

[Review akhir G10](g10-review.md) menjadi ringkasan keputusan terbaru. Regresi fitur, kontrak dan rehearsal data yang lulus tetap berlaku dalam lingkup lokal masing-masing.

Target pengguna adalah Ubuntu 24.04 LTS AMD64/x86_64, 4 vCPU, RAM 8 GB, storage berdasarkan pengukuran aktual (syarat nominal200GB dibatalkan pengguna15Des2026); minimal 50 domain dan 50 host agent, masing-masing minimal 10 file dan 10 perubahan file per menit. Target dikonfirmasi tetap10.224.18.154 pada15Des2026; URL HTTPS belum ditentukan. [Keputusan pengguna](evidence/operator-decisions.json) mencakup WIB/Asia-Jakarta, backup terpilih, serta keputusan perpindahan oleh pengguna dengan anggaran 18 jam mencoba dan 6 jam cadangan pemulihan.

## Bukti kandidat final

- Backend produksi AMD64: `63320f6f…`; frontend AMD64: `1be3c1c2…`. Pilot memakai binary test-only `0632f5a7…` dengan router/worker/storage yang sama dan CA fixture khusus `cfg(test)`. Executable produksi tidak memperoleh bypass atau perluasan trust TLS.
- [Regresi source](final-regression.md): fmt dan clippy lulus, **98 tes Rust normal dan 30 tes PostgreSQL lulus**; 82 file source stabil. Perbaikan assertion DTO lama dan pembersihan fixture checksum disimpan bersama kegagalan pendahulunya.
- [Kontrak dan browser](evidence/final-runtime-regression-results.json): **69 operasi**, 96 kasus role, 13 request negatif, 5 kelompok persistence dan 16 kelompok data nested; 10 workflow browser ditambah pembacaan state alert. Tema, bantuan dan command palette lulus enam workflow. Total 26 audit axe tanpa violation atau JavaScript error; batas incomplete/manual tetap dijelaskan dalam [review UI](ui-review.md).
- [Rehearsal backup nyata](import-rehearsal.md): **570.670 baris histori**, rekonsiliasi 14 tabel, ID/sequence/FK/incident/latest dan sampel SLA/PDF lulus. Sebanyak 446.158 baris compressed dipulihkan secara logical menggunakan decompressor resmi; raw restore tanpa catalog Timescale tidak diklaim sebagai restore penuh. [Hitung COPY independen](evidence/import-independent-copy-counts.json) mencocokkan 13 tabel metadata dan histori dengan SQL backup asli, terpisah dari chunk agregasi.
- Setelah penambahan data, backup/restore Rust mempertahankan **570.671 baris**, raw/hourly/daily, 35 tabel, schema, sequence dan audit. Backup asli tidak berubah. Mapping waktu naive WIB dikonfirmasi pengguna.
- [Replay dan rollback sebelum writer](migration-shadow-and-freeze.md): snapshot sumber tidak berubah, pending/sent tidak dikirim ulang, serta proses Python/PostgreSQL/proxy lokal benar-benar dihentikan dan dipulihkan. Recovery lokal terakhir 0,755 detik; angka ini bukan RTO server produksi.
- [Storage](storage-capacity.md): delapan pemeriksaan API image final lulus pada tmpfs 64 MiB; warning/critical, penolakan admission, headroom, pemulihan dan file lama diuji. Retensi melindungi checkpoint terbaru dan berhenti bila file checkpoint tidak tersedia.
- Deadline seluruh commit, pool habis dan ack COMMIT terlambat diuji pada PostgreSQL nyata. Saturasi Linux AMD64 membuktikan 16 client TCP FD dengan pembagian shared 4/reserved 12 dan pemulihan permit setelah cancel. [Dependency review](dependency-review.md) menyimpan advisory serta batas reachability; tidak ada klaim seluruh dependency bebas masalah.

## Uji panjang ulang — selesai dengan kegagalan

Run baru: `appmon-phase10-pilot-1795992359`, persiapan 30 November 2026 pukul 05:45:59 WIB. Seed berisi 2.160.000 baris histori untuk 30 hari. Setelah warmup 120 detik, profil harus menyelesaikan **60 menit normal dan enam jam mixed**, kemudian drain. Semua window memakai kandidat pilot final yang sama; tidak ada penggantian image di tengah run.

Profil normal memakai 50 domain/60 detik dan lima client pembaca API langsung. Mixed mencakup slow/timeout/TLS/DNS/body besar, manual/security jobs, process kill, gangguan database dan overload lalu recovery. Lima puluh proses agent dengan key/root/state terpisah bergabung pada mixed; ini simulasi host dalam container, bukan 50 mesin produksi. CPU/memori Hub dibatasi 3,75 core/4.864 MiB; pool agent terpisah dari anggaran Hub.

Run sebelumnya hanya mempunyai normal historis yang lulus dan sekitar 3 jam 54 menit mixed tersampel sebelum timeout/jeda host. Bukti berada di [arsip interrupted](evidence/interrupted-amd64-1795927993/); hasil itu **tidak meluluskan soak enam jam** dan tidak dibawa sebagai durasi run baru. Controller kini mencatat kegagalan auxiliary, memeriksa pekerjaan accepted sampai terminal, serta membatalkan kelulusan bila kontinuitas pengukuran terputus. Pencegahan sleep sementara aktif selama PID run baru.

Status akhir berada di `evidence/pilot-progress.json` dan `evidence/agent50-results.json`. Run telah selesai dengan10jeda kontinuitas dan kegagalan health agent. Timer enam jam aktif tidak meluluskan soak kontinu; baca review akhir untuk error API, interpretasi job dan cleanup. Tidak ada smoke singkat yang disebut lulus uji panjang.

## Batas penerimaan

Lingkungan ini adalah Linux AMD64 melalui emulasi pada host ARM64. [Penerimaan produksi](production-acceptance.md) tetap memerlukan server Ubuntu nyata, ruang/IO volume database, inventory allowlist internal dan pemulihan key oleh operator. Default allowlist internal tetap kosong; fixture bukan konfigurasi produksi.

[Runbook](runbook.md) membedakan rollback sebelum writer dibuka dari pemulihan setelah Rust menerima data. Setelah write, jalur yang sudah dibuktikan adalah backup/restore Rust ke database baru dan fix-forward; tidak ada janji zero-loss kembali ke Python melalui proxy saja. Pengguna memilih backup Juni 2026, sehingga perubahan sesudah checkpoint itu tidak otomatis ikut dipindahkan.

G10 penuh tidak dapat disahkan hanya dari keberhasilan lokal. Fase 11 tetap menunggu G10 dan konfirmasi pengguna; tidak ada produksi, target nyata atau Telegram nyata yang diakses dalam pengujian ini.

## Handoff dev server1Desember2026

Lihat [penyelesaian lokal dan matriks G10](devserver-handoff.md) serta [paket mandiri](devserver-validation/README.md). Regresi kandidat105normal+30PostgreSQL lulus; G10 tetap menunggu bukti profil penuh dan operasi. Chat tidak harus aktif selama pengujian server.
