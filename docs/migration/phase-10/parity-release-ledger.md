# Ledger parity dan gerbang rilis Fase10

Tanggal review terbaru: 2026-12-01. Baseline tetap [feature-parity.csv](../phase-0/feature-parity.csv), [feature-traceability.csv](../phase-1/feature-traceability.csv) dan [69-operation migration map](../phase-1/api-migration-map.csv). Nilai `planned`/`implementation-pending` di snapshot desain tidak diubah menjadi bukti runtime. Status Fase10 final ditentukan oleh bukti run baru pada laporan fase, bukan hanya keberadaan route atau jumlah unit test.

## Disposisi fitur

| Kelompok baseline | Kontrak rilis kandidat dan bukti terdahulu | Kebutuhan Fase10 |
|---|---|---|
| AUTH01–03, CFG01–02, DOM01–04 | Auth/RBAC/revision, secret write-only, commit-before-publish dan domain lifecycle; F3/F6/F9 | Regression role/expiry/config, import akun bcrypt dan HTTP contract |
| MON01–08, HIST01, INC01 | Durable jobs, bounded transport/policy, lifecycle incident dan query persisted; F4/F5/F6 | 50domain/60detik, mixed/all-slow, backlog/restart/DBfault, API latency dan integrity |
| ALT01–04 | Persisted state/outbox, conditional sender, digest dan webhook; F5 | Sender off saat replay; tidak mengaktifkan secret impor; fault/queue age diukur |
| SLA01, TS01–02, RPT01–02 | Coverage/unknown, Timescale/raw horizon, PDF; F7 | Sampel dataset backup dan seed30hari, SLA/report oracle serta PDF/browser smoke |
| BKP01–03 | Backup manifest+checksum, restore offline-new-database; F7/F9 | Fullbackup/import/restore, free space, durasi rollback, master-key recovery |
| SEC01–02 | Durable security jobs dan bounded evidence; F8 | Role/contract smoke dan resource fairness selama mixed workload |
| WS01–02,04–07 | v1 adapter/v2, registry/key, rules, blackbox, Linuxagent; F8/F9 | Workload minimum50agenthost baru, actualroot/file/churn dan Hub ingest serta spool growth |
| WS03 | Triage fp/whitelist/acknowledge. Quarantine unavailable409 | Detection-only adalah cabang aman yang diizinkan TEST054; tidak mengklaim legacy status sebagai aksi filesystem |
| UI01–02 | Active Rust dashboard/detail/domain, analytics/report/backup/security/WebShield/config; F6–8 | Browser read/admin/user failure smoke pada image kandidat |
| UI03 | Gap ditemukan dan diperbaiki padaF10: help/theme/palette kini aktif | PASS lokal pada image final:6workflow,14axe0violation, keyboard/focusrestore/search/navigation, ID/EN dan rolefilter; lihat ui-review.md |
| OPS01–02 | live/ready/metrics terpisah, explicit migration, container nonroot/readonly; F2–9 | Readiness/fault, all-operation contract, metric/load/soak serta actualdeployment envelope |

Model ML produksi tidak tersedia pada source baseline; tetap unsupported, bukan false negative clean. Rule corpus aktual pengguna yang tidak diberikan tidak dapat dianggap lolos karena tiga rule bundled berhasil. Quarantine pilot tetap detection-only sesuai rencana, bukan fitur diam-diam dihapus.

## Temuan focused hardening

Pemeriksaan sumber dibatasi ke auth/config/network, canonical identity, backup subprocess/restore, agent spool/Hub transport dan active UI. Ini bukan full penetration test atau vulnerability/advisory audit. Tidak ada klaim semua dependency aman dari inspeksi source.

- Auth guard membaca status/role/auth_revision pada DB; signing/master key wajib nondefault, terpisah dan error config disanitasi. Bcrypt tetap default selama rollback window.
- Outbound policy memvalidasi setiap target/hop, mengikat IP yang disetujui dan tidak memakai proxy environment; secret tidak diberikan ke target monitoring. Agent memakai TLS terverifikasi, tidak mengikuti redirect dan tidak menyalin response body ke error.
- Replay identity JSON memakai recursive sorted object bytes sehingga feature unification tidak mengubah hash. Server receipt dan rule manifest tetap authoritative.
- Agent spool mempertahankan payload/UUID sampai ack stored/duplicate yang cocok; symlink/state root, file size, queue, watch, parser dan disk cap mempunyai batas eksplisit. Tombstone10.000path dan compileinprocess tetap batas pilot yang harus masuk capacity/risk ledger.
- Restore HTTP tidak menimpa DB aktif; maintenance CLI hanya membuat DB baru dan mengecek checksum/count. Ketiadaan re-encryption/dual-key master rotation dan Rust→Python delta exporter harus ditulis sebagai prosedur maintenance/fix-forward, bukan dibuatkan CLI fiktif.
- P2 operasional kandidat: penghapusan backup unlink file sebelum commit metadata/audit (`backend/src/backup.rs::remove`). Bila commit gagal setelah unlink, response gagal dan DB bisa masih menyebut artifact available. Ini tidak menghapus DB aktif, tetapi recovery metadata harus mengakui artifact tidak tersedia. Jangan memakai artifact yang belum lolos checksum/restore sebagai satu-satunya rollback point.

## Prasyarat P1 yang tidak boleh ditutup dengan smoke pendek

| ID | Prasyarat | Status awalF10 / bukti yang harus menyelesaikan |
|---|---|---|
| G10-P1-DATA | Fullbackup terpilih, reconciliation count/period/ID/FK/latest/incident dan SLA/report | CLOSED_LOCAL63320:570.670history/14tabel, COPY-countindependen, ID/FK/sequence/latest/SLA/PDF; lihat import-rehearsal.md |
| G10-P1-CONTRACT | TEST003/009: disposition69ops +role/runtimecontract | CLOSED_LOCAL63320/1be3:69stable nested contracts,96role/13request negatives,5persistence/16nested groups; [review](contract-review.md) dan canonical result menyimpan batas dan intentional differences |
| G10-P1-UI03 | Help/theme/palette wajibport | CLOSED_LOCAL: source+image match,6workflow/14axe0violation; incomplete dan batas manual dicatat dalam ui-review.md |
| G10-P1-CAPACITY | TEST045: 50domain/60s selama60menit, seed30hari,5pembacaUI | CLOSED_LOCAL:60menit,3.001/3.001completed,8.979APIreads0error,p95API205,358ms; lihat g10-review.md |
| G10-P1-SOAK | TEST051: 6jam mixed workload | OPEN/FAILED:timeraktif6jam tetapi10jeda host/VM,134APIerror di luar fault terencana; kontinuitas tidak lulus |
| G10-P1-AGENTS | Minimum50agenthost,10file/host,10perubahan/menit/host | OPEN/FAILED:50proses/10file/3.600round,pending0, tetapi5scan_unknown; final500hash belum diperiksa karena health assertion gagal |
| G10-P1-ROLLBACK | TEST057–059, backup timestamp/loss scope, recovery owner/timebudget | CLOSED_LOCAL_DRILLS:prewriterPython/PG/proxy dan postwriterRustrestore lulus; ownerpengguna18+6jam. Nativeoperator/keyrecovery tetapOPS; bukan zero-loss balikPython |
| G10-P1-OPS | Target Ubuntu24.04LTS AMD64/x86_64,4vCPU8GB200GB dan actualIO/CIDR | OPEN_NATIVE:server belum tersedia menurut pengguna; host/diskIO/CIDR/proxy/keyrecovery belum diverifikasi |

Target baru4vCPU/8GB/200GB, minimum50domain dan50agenthost menggantikan kapasitas awal2vCPU/4GB/100GB. Dokumen Fase1 tetap snapshot historis; hasil uji harus menyebut envelope yang benar-benar ditegakkan. P0 tidak ditemukan pada source review bounded ini; tidak berarti seluruh P1 telah selesai atau G10 penuh boleh dinyatakan PASS.

## Pemetaan test wajib

TEST001–044 dan050/052–054 mempunyai bukti lokal per fase terdahulu, dengan batas dan intentional differences masing-masing. G10 secara eksplisit menambahkan/menuntaskan TEST003,006,009,012,032,039,045–049,051,055–060. Pengujian sebelumnya dapat menjadi regresi, namun tidak menggantikan dataset/backuptimestamp, full load duration dan rollback aktual. Artifact Fase10 membedakan PASS lokal, partial, pending dan prerequisite operator; status penuh tetap no-go sampai semua syarat mandatory lulus.

## Keputusan review akhir

[G10 belum lulus](g10-review.md) pada1Desember2026. `PASS_SAMPLED_METRICS` tidak menggantikan `FAIL_LOCAL_PILOT` dan `FAILED_LOCAL_AGENT50`. Semua17.578job monitoring yang diekspor terminal, termasuk68COALESCED; ini bukan68job hilang. Penghambat SOAK/AGENTS/OPS tetap terbuka. Fase11 belum dimulai.
