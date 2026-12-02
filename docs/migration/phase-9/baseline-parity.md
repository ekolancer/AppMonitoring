# Ledger parity agent Python → Rust

Tanggal: 2026-11-29. Sumber baseline: repository eksternal `NetWatch-Agent`, commit `f5fb569fdbd4e5c84e73a9797ac4f0c05b03d63f`, checkout `/private/tmp/netwatch-phase0-agent`. Pemeriksaan ini memakai source lengkap melalui alat repository sesuai routing skill REA, bukan dekompilasi atau REA Evidence ID. Bukti runtime Rust dicatat terpisah pada laporan/evidence Fase 9.

| Perilaku Python terkonfirmasi | Sumber | Kontrak migrasi |
|---|---|---|
| Recursive create/modify watch; filter PHP dan `.htaccess` | `wsd_agent/watcher.py` | Initial inventory, rename/delete, debounce, overflow reconciliation dan periodic rescan ditambahkan; jangan menyebut baseline sudah memiliki ini |
| Full scan memakai `os.walk`, mengirim score positif | `wsd_agent/full_scanner.py` | Traversal/content/queue bounded; failure eksplisit; event content bernilai nol adalah observation, bukan sertifikat clean |
| SHA-256 dan baseline last-observed | `wsd_agent/integrity.py` | Persistensi baseline tidak menyatakan approval clean; perubahan saat scan ditolak/retry, bukan hash evidence campuran |
| Tiga rules bundled | `wsd_agent/rules/default.yar` | Uji aktual compile/match YARA-X terhadap exact source, bukan asumsi kompatibel karena Hub YARA 4.2.3 berhasil |
| YARA metadata severity: critical40/high30/lain15, maksimum40 | `wsd_agent/risk_scorer.py` | Pertahankan field rule/meta yang tersedia; jangan mengarang detail dari legacy string-only match |
| AST PHP riil menggunakan phply: eval; shell calls; dynamic call; decoding | `wsd_agent/scanner/ast_analyzer.py` | AST membutuhkan parser riil. String/regex matching tidak boleh diberi label AST parity. Komponen tanpa implementasi harus dilaporkan unsupported |
| AST high30/medium15/low5; entropy >5.8→15, >5.5→10 | `wsd_agent/risk_scorer.py` | Score heuristic bukan ukuran akurasi atau bukti malware |
| World-writable/executable anomaly15; FIM berubah/new5, gabungan capped15 | `wsd_agent/scanner/metadata.py`, `risk_scorer.py` | Evidence owner/permission bukan otomatis compromise; platform/permission gagal bukan clean |
| Score bands low0–39/medium40–59/high60–79/critical80–100 | `wsd_agent/risk_scorer.py` | Cocok kontrak Hub v2, termasuk score0 untuk deleted/unreadable no-content |
| ML hook load pickle/joblib dan dummy trainer | `wsd_agent/scanner/ml_classifier.py` | Tidak ada artifact model tracked. Jangan menjalankan pickle/training dummy atau mengklaim ML inference/akurasi; laporkan ML unsupported |
| Heartbeat/report/rules client tanpa durable spool | `wsd_agent/api_client.py`, `cli.py` | v2 memakai verified TLS, checksum compile-then-activate, durable UUID event, ack-after-commit dan resend dedup |
| Tidak ada quarantine command/ack source | Bounded seluruh 23 tracked file | Pilot hanya deteksi; tidak menganggap status DB `quarantined` sebagai aksi filesystem |

## Batas parity dan bukti

Baseline hanya 16 file Python dan tiga YARA rules tracked. Model produksi, rules tambahan, filesystem host, jumlah agent, actual file churn dan konfigurasi live tidak tersedia. Karena itu compile/match corpus lokal membuktikan fixture yang diperiksa saja; bukan seluruh rules produksi, false-positive rate operasional atau dukungan seluruh sintaks PHP. Perbedaan analyzer/capability Rust harus disebut terang pada README dan heartbeat, beserta dampaknya pada score. Rule version adalah snapshot known-good yang aktif di agent, bukan sekadar version terakhir diunduh.

Karantina nyata memerlukan requested/running/succeeded/failed, root allowlist, verifikasi hash sebelum aksi, backup/restore, audit dan ack. Fase 9 plan mengizinkan pilot deteksi sampai workflow tersebut diuji; paket ini mempertahankan detection-only dan tidak membuka endpoint quarantine.

## Implementasi Rust yang diperiksa

Rust memakai tree-sitter PHP untuk AST nyata, dengan fungsi baseline eval/shell/dynamic/encoding yang sama. Komentar dan string literal tidak diperlakukan sebagai function call. PHP yang tidak dapat diparse menghasilkan `php_ast_parse_error` pada unsupported, bukan verdict clean. ML tetap unsupported karena artifact model tidak tersedia. Metadata permission/FIM, Shannon entropy dan score bands dipertahankan; format evidence kini object bertipe dan no-content event eksplisit.

YARA-X 1.24.0 memakai build tanpa default external modules. Tiga rules baseline exact-byte memiliki SHA-256 `5e5cc731f4a21f397fe7f971d7d315e1d2ac2bfbfc8ce1fdea155632ff5727c7`. Ini tidak menjanjikan rule produksi yang membutuhkan module YARA tertentu dapat berjalan. Warning compiler, include, sintaks invalid, checksum salah dan timeout harus mempertahankan/menandai known-good atau unknown sesuai kontrak, bukan batch kosong palsu.

Traversal Linux menggunakan anchored descriptor `O_PATH` dan `/proc/self/fd`, no-follow setiap komponen, depth maksimum 32 (sekitar 35 descriptor traversal), maksimum 32 roots, 1.024 direktori watch dan 10.000 paths; traversal juga dibatasi delapan kali max_files entries. Watcher memakai registrasi nonrecursive per inventory direktori bounded dan memperbaruinya saat rekonsiliasi, sehingga recursive kernel watch tidak tumbuh tanpa batas. Development macOS mempunyai fallback pembacaan direktori yang tidak menjadi bukti keamanan traversal Linux. Path non-UTF-8 tidak dikirim sebagai JSON lossy; coverage menjadi degraded. Evidence runtime/test aktual mengikat klaim ini pada source/build yang dicatat laporan fase.
