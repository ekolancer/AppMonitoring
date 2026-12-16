> **Finalisasi Rust native 15 Desember 2026:** worker restore/verifikasi/setup produksi dan seluruh image service tanpa Python; instalasi baru melalui Compose. Pengujian lokal lulus; tidak ada deployment/cutover server. [Bukti terbaru](production-rust-native-20261215/review.md). Rencana cutover historis di bawah belum dijalankan.

> **Update15Desember2026: restore NetWatch lewat UI satu file .dump sudah diimplementasikan dan lulus lokal.** Manifest internal otomatis,1.563.984histori pulih, scheduler nyata melanjutkan, backup native35tabel lulus. Paket produksi UI terbaru menggantikan batas CLI-only pada snapshot sebelumnya. [Bukti terbaru](production-ui-restore-20261215/review.md). Server tidak diubah.

> **Finalisasi lokal15Desember2026 selesai: PASS_LOCAL_PRODUCTION_RESTORE.** Backup NetWatch terbaru1.563.984history dipulihkan dan diverifikasi, observasi baru tersambung di fixture serta backup/restore Rust lulus. Paket produksi offline tersedia. Tidak ada deployment DEV, penghentian NetWatch produksi atau pengalihan layanan. [Bukti akhir](production-final-20261215/review.md). Cakupan terbaru pengguna berhenti pada paket produksi dan uji restore lokal; rencana cutover historis di bawah tidak dijalankan.

# Rencana Fase 11 — belum diotorisasi

Tanggal: 15 Desember 2026 WIB. G10 **ditutup dan diterima pengguna hanya untuk deployment internal sementara**. appmon-dev aktif di http://10.224.18.154:3223. Dokumen ini perencanaan, bukan instruksi eksekusi yang sudah disetujui. NetWatch produksi tetap berjalan tanpa perubahan. G11 belum dimulai.

## Tujuan dan batas persetujuan

Fase 11 mengganti layanan operasional lama dengan Rust secara terkendali dan mengamati hasilnya. Ini berbeda dari pembaruan appmon-dev yang sudah selesai. Sebelum mulai dibutuhkan instruksi pengguna tersendiri untuk cutover dan perubahan NetWatch produksi. Tidak ada jadwal, penghentian, import, listener atau credential yang diubah melalui dokumen ini.

Kebijakan internal sementara tetap berlaku: IP/domain internal, HTTP internal diperbolehkan; URL publik, TLS aplikasi dan proxy eksternal bukan prasyarat tambahan. Storage berdasarkan ukuran dataset dan ruang bebas minimal20%, tanpa minimum200GB. Verifikasi TLS target monitoring tetap aktif.

## Urutan pelaksanaan setelah diotorisasi

| Tahap | Pekerjaan | Dampak dan bukti sebelum lanjut |
|---|---|---|
| 1. Change record/preflight | Tetapkan dataset authoritative (data produksi terbaru atau checkpoint yang dipilih), waktu freeze, tujuan DB/service, akses operator, jendela observasi, backup dan rollback. Periksa kapasitas serta jadwal backup aktual | Read-only; tidak menimpa appmon-dev. Dataset DEV yang terus bertambah tidak otomatis dianggap data produksi authoritative |
| 2. Freeze layanan lama | Hentikan perubahan UI dan penerimaan job; drain pekerjaan; catat jobs/outbox/receipt; hentikan scheduler/sender/backup otomatis lama dalam jendela yang diotorisasi | Mulai maintenance: monitoring/alert lama berhenti sementara; jangan membiarkan dua writer/sender aktif |
| 3. Snapshot final dan migrasi | Ambil backup+manifest+checksum, simpan key yang sesuai. Import/restore ke DB Rust tujuan baru; cek jumlah/hash/ID/FK/sequence/timestamp, encrypted config, ledger dan outbox | Memakai disk/I/O bersama; tetapkan kehilangan data yang disengaja terhadap checkpoint. Backup18Juni bukan data terbaru dan bukan RPO0. Jangan overwrite DB aktif atau menghapus volume lama |
| 4. Validasi sebelum pembukaan | Jalankan CLI offline/maintenance untuk rekonsiliasi; read smoke dengan helper yang tidak memulai worker; siapkan health dan rollback. Terapkan indeks baca legacy yang dibuktikan pada G10 bila dataset tujuan memerlukannya | Writer/sender belum dibuka. Jangan menjalankan server normal dengan APPMON_MAINTENANCE=1; flag itu hanya untuk CLI offline |
| 5. Pindahkan akses dan buka Rust | Setelah validasi, pindahkan endpoint/link akses internal yang dipilih, hidupkan satu scheduler/writer; aktifkan sender sesuai keputusan operator; atur agen melalui re-enrollment/rotasi yang disetujui | Pengguna mulai memakai Rust; session/credential agen mungkin perlu login/enroll ulang. Cegah resend outbox impor; jangan mengasumsikan API key lama kompatibel |
| 6. Observasi dan penerimaan G11 | Pantau error503, latency/commit, lag/freshness, incident, queue/receipt, agent, I/O/free disk. Uji backup/restore; cakup batas digest dan jadwal backup nyata | Durasi mengikuti jadwal yang disepakati, bukan janji selesai pada waktu tertentu. Hentikan/rollback jika integrity, satu writer, SLO atau alert correctness gagal |
| 7. Retensi versi lama | Pertahankan layanan/data lama read-only selama jendela rollback; catat penerimaan owner G11 | Penghapusan data/image/volume lama memerlukan instruksi terpisah; tidak dilakukan otomatis |

## Rollback dan dampak data

Sebelum write Rust, checkpoint lama dapat dipakai sesuai batas kehilangan data yang dicatat. Setelah Rust menerima write, mengganti endpoint kembali ke Python saja tidak memindahkan data baru. Jalur yang sudah diuji adalah freeze Rust, backup/restore ke DB Rust baru, rekonsiliasi dan fix-forward. Export delta Rust→Python belum tersedia; zero-loss rollback ke Python tidak dijanjikan.

Anggaran yang sudah dibahas: maksimal18jam percobaan+6jam pemulihan dalam24jam; ini cadangan operasional, bukan estimasi downtime wajib atau RTO5detik. Durasi maintenance aktual baru ditentukan setelah dataset dan kecepatan migrasi target ditinjau. Rehearsal fixture5,20detik tidak dipakai sebagai janji produksi.

## Status saat handoff

G10 CLOSED_ACCEPTED_G10_INTERNAL_TEMPORARY pada15Desember2026 atas instruksi pengguna. G11 NOT_STARTED, phase11_authorized=false, production_changed=false. Pemeriksaan server berikutnya harus tetap read-only kecuali pengguna memberi scope perubahan baru. Bukti utama: [penutupan G10](phase-10/domain-monitoring-simplification/evidence/deploy-20261215/g10-closure-review.json), [scheduler dan503](phase-10/domain-monitoring-simplification/evidence/deploy-20261215/scheduler-closure-review.md), [checklist](g10-checklist-status-20261215.md).
