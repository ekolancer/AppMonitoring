> **Update15Desember2026: restore NetWatch lewat UI satu file .dump sudah diimplementasikan dan lulus lokal.** Manifest internal otomatis,1.563.984histori pulih, scheduler nyata melanjutkan, backup native35tabel lulus. Paket produksi UI terbaru menggantikan batas CLI-only pada snapshot sebelumnya. [Bukti terbaru](production-ui-restore-20261215/review.md). Server tidak diubah.

> **Finalisasi lokal15Desember2026 selesai: PASS_LOCAL_PRODUCTION_RESTORE.** Backup NetWatch terbaru1.563.984history dipulihkan dan diverifikasi, observasi baru tersambung di fixture serta backup/restore Rust lulus. Paket produksi offline tersedia. Tidak ada deployment DEV, penghentian NetWatch produksi atau pengalihan layanan. [Bukti akhir](production-final-20261215/review.md). Cakupan terbaru pengguna berhenti pada paket produksi dan uji restore lokal; rencana cutover historis di bawah tidak dijalankan.

> **Keputusan pengguna15Desember2026: G10 DITUTUP/DITERIMA untuk deployment internal sementara.** appmon-dev sudah aktif pada http://10.224.18.154:3223. Fase11 belum diotorisasi/dimulai; NetWatch produksi tidak diubah. [Rencana dan dampak Fase11](phase-11-plan.md). Status historis di bawah tidak menggantikan keputusan terbaru ini.

# Migrasi NetWatch ke Rust

> Pembaruan keputusan15Desember2026: kandidat siap untuk deployment sementara di jaringan internal kantor menggunakan IP atau domain internal. Pengguna menghapus prasyarat URL/domain publik, TLS aplikasi dan reverse proxy eksternal untuk cakupan ini; HTTP internal diperbolehkan sementara. Routing /api bawaan frontend tetap bagian aplikasi, bukan persyaratan memasang proxy eksternal. Keputusan ini tidak mengubah validasi TLS target monitoring, tidak menyatakan HTTPS telah diuji, dan tidak memberi izin menjalankan Fase11/cutover. Bukti G10 historis tidak diubah. Keterangan URL/TLS sebagai blocker di snapshot sebelumnya sudah digantikan oleh keputusan ini.


> Status terkonsolidasi15Desember2026: [seluruh checklist G0–G11, rincian G10 dan60skenario](g10-checklist-status-20261215.md). Profil penuh12Des dan drill native15Des lulus; keputusan G10 final belum dicatat dan Fase11 belum diotorisasi. URL/TLS final adalah prasyarat sebelum traffic produksi, bukan syarat menjalankan ulang rehearsal. Keterangan kegagalan/load atau batas200GB pada snapshot lama di bawah sudah digantikan oleh bukti/keputusan terbaru.

> **Document Type:** Documentation Index
> **Status:** Draft
> **Owner:** Pengembang NetWatch
> **Last Updated:** 2026-12-01
> **Related Documents:** [Portal proyek](../../README.md), [Assessment awal](../../Optimization_Report.md)

| Dokumen | Isi |
|---|---|
| [Review G10](phase-10/g10-review.md) | Keputusan 1 Desember 2026, bukti lulus/gagal, blocker dan penahanan Fase 11 |
| [Hasil Fase 10](phase-10/README.md) | Rehearsal dan regresi lokal lulus; run mixed/agent gagal, G10 belum lulus; lihat review akhir |
| [Hasil Fase 9](phase-9/README.md) | Agent Rust Linux, spool/ack/recovery, YARA-X dan paket; G9 lulus lokal; Fase10 sedang diverifikasi |
| [Hasil Fase 8](phase-8/README.md) | Security scanning dan WebShield backend; G8 lulus lokal; Fase9 selesai lokal |
| [Hasil Fase 7](phase-7/README.md) | SLA/time-series, PDF dan backup/restore; G7 lulus lokal; Fase8 selesai lokal |
| [Hasil Fase 6](phase-6/README.md) | Frontend pilot Rust, kontrak API, aksesibilitas dan bukti G6 lokal; Fase7 selesai |
| [Hasil Fase 5](phase-5/README.md) | Scheduler/incident/alert lengkap; sender bersyarat dan buktiG5 lokal; Fase6 selesai lokal |
| [Hasil Fase 4](phase-4/README.md) | HTTP/TLS dengan IP tervalidasi, histori lengkap dan fondasi job manual; bukti G4 |
| [Hasil Fase 3](phase-3/README.md) | Schema/importer, auth/RBAC, config encrypted, domain lifecycle dan bukti G3; implementasi monitoring dilanjutkan pada Fase4 |
| [Hasil Fase 2](phase-2/README.md) | Fondasi Rust, migration runner, health/metrics, shutdown, Compose/CI dan bukti G2; fondasi Fase3 telah dibangun |
| [Hasil Fase 1](phase-1/README.md) | TDS, kontrak API, desain data/network/migrasi, kapasitas dan60testplanned; desain diterapkan bertahap |
| [Hasil Fase 0](phase-0/README.md) | Inventory, test baseline, agent dan unknown ledger pada checkpoint G0 |
| [Rencana implementasi](implementation-plan.md) | Fase 0–11, bukti source, target modul, kriteria selesai, pengujian, estimasi dan rollback |
| [Assessment awal](../../Optimization_Report.md) | Dasar teknis rencana; scope statis terbatas dan keterbatasannya |

Urutan baca: rencana bagian 1–6 untuk scope/tahapan, bagian 8–12 untuk data dan operasi, bagian 13–14 untuk estimasi dan pekerjaan berikutnya. Rencana belum merupakan implementasi atau izin menjalankan perubahan produksi. Dokumen existing pada `docs/runbooks/` tetap menjadi referensi operasi versi Python.
