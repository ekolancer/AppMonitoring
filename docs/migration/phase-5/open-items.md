# Inventaris penutupan G5

Diperbarui2026-11-27. **Seluruh kriteria G5 ditutup berdasarkan bukti lokal; Fase6 menunggu konfirmasi.** Audit awal menemukan tiga fitur alert dan sejumlah kekurangan queue/concurrency/recovery; tabel ini mencatat hasil akhirnya.

| Kriteria/acuan | Perbaikan dan bukti | Status |
|---|---|---|
| TEST017 retry/deadline | Max2 transient attempt, jitter, DNS/IP revalidation, cancellation permit; fixture network tests | Confirmed lokal |
| TEST021 accepted durable | Job hanya202sesudah commit; pending bertahanSIGKILL, gagalDB tidak sukses | Confirmed PostgreSQL/proses |
| TEST022 queue/catch-up | Global100/manual20 guard bersama, active8/manual2DB, latest slot/coalescing/FIFO; registry tunggal jobs | Confirmed PostgreSQL |
| TEST023 lease/fencing | Dua instance concurrent claim, token baru, stale ack ditolak, max2claims lalu exhaustion | Confirmed PostgreSQL |
| TEST024 rollback | Forced outbox persist failure dan SIGKILL di transaksi: history/incident/outbox/ledger tidak parsial | Confirmed PostgreSQL/proses |
| TEST025 committed restart | Completed result bertahan restart; replay tidak menambah history | Confirmed PostgreSQL/proses |
| TEST026 order | Sequence/generation monoton; stale job tidak menimpa latest/incident | Confirmed PostgreSQL |
| TEST027 shutdown | SIGTERM saat SQLcommit dan socketTLSaktif; pending/recovery durable; sender cancelled lease dapat reclaimed | Confirmed proses/sink lokal |
| TEST028 lifecycle race | Lock membuktikan writer menunggu mutation; stale rejected, paused no claim, unpause seq1 | Confirmed PostgreSQL |
| TEST029 alert parity | Debounce/recovery/flapping/mute, MADfloor/sustained/cooldown/grace, digest07WIB/dedup/expiry/maintenance/pause/catch-up | Confirmed unit/PostgreSQL |
| TEST030 delivery | Sender independent, onegloballease,429retry-after/5xxbackoff/4xxdead-letter, auditedretry/reset | Confirmed sink lokal/PostgreSQL |
| TEST031 ambiguous delivery | Provider receipt sebelum ack, expiredlease/reclaim, eventIDtetap, staleowner tidak ack | Confirmed sink lokal/PostgreSQL |
| TEST032 no live Telegram | Unit transport live ditolak sebelumDNS/socket; tests injectsink; Compose featurefalse/syntheticsecrets | Confirmed untuk suite lokal |
| API001–006 | Test/state/outbox/manualdigest/reset/webhook tersedia; RBAC/header+allowlist/dedup/audit/bodycap/credentialoverride diuji | Confirmed API/PostgreSQL |
| Resource/invariants | DetachedDBsession dihapus, boundedqueries/response/payload, importedhold tidak dikirim | Confirmed source+tes |

Lihat README dan evidence/verification-results.json untuk jumlah tes/log. Telegram nyata, hostedCI/AMD64 dan benchmark50domain/60detik tetap belum dijalankan; tidak dipakai untuk mengklaim kapasitas produksi. Tidak ada target/data produksi yang diakses. Default deliveryfalse; aktivasi bersyarat disetujui pengguna pada2026-11-27.
