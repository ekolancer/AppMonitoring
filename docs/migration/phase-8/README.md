# Fase 8 — Security scanning dan WebShield backend

**Status: selesai pada2026-11-28; G8 lulus verifikasi lokal ARM64. Fase9 belum dimulai dan menunggu konfirmasi pengguna.**

Security scanner dan WebShield backend telah dihubungkan ke Rust API, worker persisten dan frontend NW existing. Produksi, filesystem server agent dan Telegram nyata tidak disentuh. Source Python aplikasi lama tetap utuh.

## Bukti gerbang G8

| Kriteria rencana | Hasil terverifikasi |
|---|---|
| TLS/header/path/port, allowlist/limiter/body/rate | Policy jaringan bersama;16 permit total/4 low priority, satu worker security lintas proses,20s/target; TLS verified, no redirects; fixture TLS/path/header/port dan cap body lulus |
| Job/progress/result tahan restart | PostgreSQL lease/fencing/idempotency; item committed dipertahankan. Uji actual SIGKILL/start backend mempertahankan hasil item pertama dan menyelesaikan item kedua; hanya lease fixture dipercepat setelah restart |
| Blackbox clean/signature dan FP/FN | Corpus6 kasus blackbox dan6 kasus rules baseline, masing-masing TP3/FP1/TN1/FN1. Batas deteksi dicatat; bukan klaim akurasi produksi |
| Rules CRUD/registry/heartbeat/results/dashboard/report | Implementasi + frontend aktif; compiler YARA nyata, batch invalid rollback, manifest version/checksum/ETag; PDF diperiksa angka dan visual |
| Protocol agent dan revoke | v2 UUID/hash/observed-time/ack setelah commit, replay dedup/conflict, rotate/revoke key lama401, scope/payload limit dan requestID diuji |
| Evidence/score/triage terpisah | Keyword/status/TCP tidak dianggap bukti malware. Enum/reason/actor/time diaudit. Quarantine409; tidak ada klaim filesystem sudah berubah |

## Hasil pengujian final

- **66 tes Rust**, **21 tes PostgreSQL**, format dan Clippy semua target tanpa warning; native build lulus.
- **13 tes frontend** pada host dan Node20 container; lint **41 berkas** aktif/config/test,0error/0warning/0unresolved.
- **10 alur browser**, **11 audit axe**,0violation/0incomplete pada tampilan yang diuji;0JavaScript pageerror. Ini bukan sertifikasi aksesibilitas menyeluruh.
- Image backend/frontend final dibangun dan cocok dengan image yang diuji. Smoke meliputi auth, route WebShield, job security, PDF serta backup/restore ke DB baru.
- PDF WebShield:4baris fixture dengan path/skor60/high/acknowledge cocok, heading/scope/footer terbaca, tanpa clipping. Renderer multi-page tetap dilindungi regresi Fase7.
- Actual process restart diuji pada namespace disposable. Fixture lease dipercepat setelah proses berjalan kembali; tidak mengklaim pengukuran waktu tunggu produksi.

[Hasil terstruktur](evidence/verification-results.json), [hasil Rust](evidence/rust-results.json), [browser](evidence/browser-results.json), [restart](evidence/restart-results.json), [image](evidence/image-match.json), [PDF](evidence/pdf-review.json).

## Kontrak dan operasi

- [Scanner, policy, resource dan durability](scanner.md)
- [WebShield protocol dan publikasi rule](webshield-protocol.md)
- [Keputusan kontrak migrasi](contract-decisions.md)
- [Inventaris endpoint OpenAPI](openapi.json) — inventaris route/security; bukan DTO schema lengkap
- [Review UI](ui-review.md)
- [Penutupan dan batas fase berikutnya](open-items.md)

Migration0010 menambah security job items/view/profile dan pengikatan hasil;0011 menambah revoke/event identity/provenance serta manifest rules. Migration dijalankan eksplisit. Runtime image menyertakan PostgreSQL16 tools dan YARA4.2.3, berjalan UID65532 dengan root filesystem read-only dan tmpfs32MiB. Sender tetap mengikuti gate bersyarat yang disetujui pada Fase5.

Perbaikan integrasi penting: query worker monitoring kini memfilter job_type sehingga tidak mengambil/reclaim job security. Regresi DB membuktikan job security tidak diambil monitoring. Final commit scanner mengunci/memeriksa domain generation, admin auth revision dan config revision agar hasil policy lama tidak diterima.

## Batas bukti

Blackbox hanya HTTPS443 tanpa query/fragment, membaca identity body≤64KiB, tidak mengikuti redirect. Kompresi/truncation/non200 ditandai partial. Corpus mencatat artikel edukasi dapat terpicu dan obfuscation dapat lolos. Imported rules belum dipercaya sebagai manifest; imported quarantined bukan bukti filesystem action.

YARA-X, watcher/spool/command agent Rust tetap Fase9. Target internal/CIDR nyata, backup/data aktual, benchmark50domain/60s pada2vCPU/4GB/100GB, hostedCI/AMD64 dan cutover tetap gerbang Fase10–11. Tidak ada commit, push atau deployment produksi dilakukan.

Artefak `browser-pre-fixture-failure.png` adalah diagnosis harness sebelum fixture unik/login diperbarui; bukti final ialah browser-results.json dengan PASS. Bukti Fase7 dipertahankan sebagai snapshot historis.
