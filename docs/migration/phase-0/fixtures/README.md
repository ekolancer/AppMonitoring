# Fixture Migrasi — Fase 0

> **Document Type:** Synthetic Fixture Catalogue
> **Status:** Baseline terkumpul; sebagian direplay
> **Owner:** Pengembang NetWatch
> **Last Updated:** 2026-11-26
> **Related Documents:** [Indeks Fase 0](../README.md), [Hasil test](../baseline-test-results.md), [Observasi replay](../evidence/fixture-observations.json)

Seluruh isi sintetis, memakai domain `.example.test`, path dummy dan credential dummy. URL fixture tidak boleh di-fetch. Anchor `2026-11-26T00:00:00Z` tidak menunjukkan waktu event produksi.

| File | Kasus | Scope |
|---|---:|---|
| [http.json](http.json) | 11 | Kode status, fallback, timeout, redirect private dan batas body |
| [tls.json](tls.json) | 5 | Validity vs verification, expiry dan missing expiry |
| [incidents-sla.json](incidents-sla.json) | 6 | Transisi, sample counts, no-data, lintas bulan dan out-of-order |
| [alerts.json](alerts.json) | 6 | Once/recovery/debounce/mute/retry dan pengiriman palsu |
| [reports.json](reports.json) | 4 | Input monitoring/SLA/pagination/WebShield untuk render fase 7/8 |
| [webshield.json](webshield.json) | 7 | Clean/keyword/iframe/link ambiguous, agent risk threshold, action mismatch |

Total **39 skenario**. `expected_current` merekam perilaku lama dari source atau replay; `expected_target`/`target_note` adalah kandidat requirement yang belum diimplementasikan. Keduanya sengaja tidak disamakan.

Replay tambahan mengeksekusi **19 observasi**: 7 HTTP result builder, 5 TLS result builder, 4 blackbox classifier dengan mocked HTTP/guard, dan 3 perhitungan SLA SQLite. Kasus `SLA-CROSS-PERIOD` merekam incident count/downtime nol pada source lama, bukan menyatakan algoritma target benar. Kasus link `/beta` menunjukkan substring `bet` menyebabkan false positive legacy. HTTP404/429 online dan TLS valid=true/verified=false adalah perilaku baseline yang harus ditangani eksplisit saat desain.

116 existing tests mencakup state alert dan guard; jumlah tersebut tidak berarti seluruh 39 fixture baru sudah menjadi automated tests. Report PDF tidak dirender, TLS handshake nyata tidak dijalankan, dan agent filesystem tidak dieksekusi. Network guard pada runner memblokir DNS/socket nyata; Telegram delivery existing tests dimock.

Perintah replay, sesudah salinan source dan venv dibuat sesuai [hasil baseline](../baseline-test-results.md):

```bash
/private/tmp/netwatch-phase0-venv/bin/python docs/migration/phase-0/evidence/probe-fixtures.py
```

Runner memakai salinan backend temporary yang tercatat; lokasi output evidence mengikuti lokasi script, sehingga dapat dijalankan dari dokumentasi source NetWatch atau salinan `App-Mon-Rust`. File DB yang dihapus/dibuat ulang oleh probe hanya `/private/tmp/netwatch-phase0-baseline/fixture-probe.db`, tidak ada koneksi DB produksi.
