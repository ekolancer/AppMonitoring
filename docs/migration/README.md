# Migrasi NetWatch ke Rust

> **Document Type:** Documentation Index
> **Status:** Draft
> **Owner:** Pengembang NetWatch
> **Last Updated:** 2026-11-28
> **Related Documents:** [Portal proyek](../../README.md), [Assessment awal](../../Optimization_Report.md)

| Dokumen | Isi |
|---|---|
| [Hasil Fase 7](phase-7/README.md) | SLA/time-series, PDF dan backup/restore; G7 lulus lokal; Fase8 menunggu konfirmasi |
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
