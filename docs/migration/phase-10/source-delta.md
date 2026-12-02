# Inventaris ulang source Python

Tanggal pemeriksaan: 2026-11-29. Source Hub: folder sejajar `NetWatch/`; baseline dan HEAD sama-sama `8d7cb4a`. Source agent: `/private/tmp/netwatch-phase0-agent`; baseline dan HEAD sama-sama `f5fb569fdbd4e5c84e73a9797ac4f0c05b03d63f`.

Pemeriksaan memakai Git commit diff, tracked working-tree diff dan inventaris untracked source. Hub tidak mempunyai patch kode sejak baseline. Perubahan tracked hanya README; `Optimization_Report.md` dan `docs/migration/` merupakan dokumentasi migrasi, bukan perubahan Python. Clone agent bersih. Tidak ada commit/source produksi jarak jauh yang di-fetch; perubahan yang belum berada di kedua working tree ini tetap di luar batas bukti.

| Kelompok | Keputusan |
|---|---|
| Patch Python sejak baseline lokal | Tidak ada yang perlu dibawa ke Rust |
| README dan dokumen migrasi Hub | Dokumentasi; tidak memengaruhi perilaku Python |
| Baseline WebShield Python | Tetap memakai ledger Fase0/Fase9, bukan diasumsikan berubah |
| Deployment/working tree lain | Unknown; operator memeriksa commit live sebelum cutover |

[Inventaris JSON](evidence/source-delta.json) mengikat commit, daftar perubahan, jumlah tracked source dan checksum source inventory. Snapshot bukti fase terdahulu tidak diubah untuk menyamarkan statusnya sebagai test baru.

Backup lama mempunyai key `telegram_alert_cooldown` yang tidak ditemukan dalam bounded search seluruh `NetWatch/backend/*.py` pada baseline/HEAD. `flap_cooldown_mins` adalah setting berbeda di `models.py` dan consumer flapping pada `alerts.py`; latency spike juga memiliki cooldown tersendiri. Karena itu key backup-only tidak dipetakan ke cooldown lain. Rehearsal boleh mengecualikannya dengan ledger/count difference dan mempertahankan raw backup; unknown key generik tetap ditolak importer. Tidak ada nilai secret atau isi config lama disalin ke laporan ini.
