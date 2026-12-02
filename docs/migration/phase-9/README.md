# Fase 9 — WebShield Agent Rust

Status: **G9 lulus verifikasi lokal Linux ARM64**, 2026-11-29. Fase 10 belum dimulai dan menunggu konfirmasi pengguna.

Agent Linux berada di `agent/` dalam workspace Rust. Backend dan UI Fase 8 tetap memakai protokol v2 yang sudah diterbitkan. Source Python eksternal pada commit `f5fb569fdbd4e5c84e73a9797ac4f0c05b03d63f` menjadi baseline, bukan binary yang didekompilasi. Sesuai routing skill REA, source lengkap diperiksa dengan alat repository dan runtime lokal; tidak ada REA Evidence ID yang diklaim.

## Implementasi

- Pemindaian awal, event debounce, rename/delete, rekonsiliasi berkala dan rescan ketika antrean/event watcher terlewat. Watch kernel memakai daftar direktori nonrecursive berbatas 1.024, bukan recursive watch tanpa cap.
- Root canonical, larangan symlink traversal, pembukaan file relatif descriptor dengan `O_NOFOLLOW` di Linux, pemeriksaan inode/size/mtime/ctime sebelum dan sesudah pembacaan/analyzer, penolakan special file. Perubahan saat scan menjadi unreadable/unknown, bukan clean.
- SHA-256/FIM, entropy, metadata, YARA-X 1.24.0 dan tree-sitter PHP AST. Rule Python yang dilacak dievaluasi dengan compiler/scan nyata. ML/model tidak tersedia dan dilaporkan unsupported. File yang diperiksa tidak dieksekusi.
- Spool atomik + fsync file/direktori, lock satu proses, ID/payload stabil, ack hanya setelah receipt stored/duplicate dengan UUID yang cocok. Offline/401/422/conflict/response invalid mempertahankan event. Penuh berarti menolak event baru, mempertahankan event lama dan mengumumkan degraded; baseline tidak maju untuk event yang tidak diterima.
- Bootstrap rule bawaan diberi `rule_version=null` dan health `bootstrap_rules`. Manifest Hub diverifikasi checksum/urutan/batas, dikompilasi sebelum ditulis dan diaktifkan atomik. Cache gagal compile tidak menggantikan known-good. Tidak ada fallback TLS tanpa verifikasi, proxy environment, atau redirect credential.
- Pilot hanya deteksi. Quarantine/remote command/backup-restore file belum diaktifkan; API tetap menolak aksi quarantine dan tidak mengklaim keberhasilan filesystem.

## Budget lokal yang ditetapkan Fase 9

Fase 1 belum menetapkan angka agent karena workload belum tersedia. Default sekarang: satu scanner, 2 MiB/file (cap konfigurasi 8 MiB), 10.000 path baseline termasuk tombstone, 1.024 direktori watch, depth 32, maksimum 8×max_files entri discovery, antrean 1.024, spool 64 MiB/10.000 event, jeda scan 10 ms, reconcile/rule-sync 300 detik dan heartbeat 60 detik. Exclusion dibatasi 128 dan root 32. YARA timeout default 2 detik bersifat best effort; PHP parse 250 ms dengan batas node/finding. Compile rule berjalan dalam proses dan dibatasi ukuran/count serta batas proses OS, bukan hard wall timeout terpisah.

Paket systemd menetapkan CPUQuota 25%, MemoryHigh 192 MiB/MemoryMax 256 MiB, TasksMax 32 dan FD 256. Budget tersebut perlu dicocokkan dengan workload host sebenarnya pada Fase 10. Memori kernel/inotify juga dipengaruhi jumlah direktori; registration dibatasi secara eksplisit. Tombstone baseline tidak dipurge otomatis: churn yang menghabiskan 10.000 path menghasilkan `baseline_full`; operator tidak boleh menghapus spool yang belum mendapat ack untuk mengatasi kondisi ini.

`health.json` memuat waktu update, scan_count, initial_complete, rule version, spool dan alasan degraded. `initial_complete` menunjukkan traversal selesai dalam batas, bukan sertifikat semua file clean atau semua event sudah terkirim. `scan_unknown` bersifat sticky sampai proses direstart; alasan detail berada pada evidence event. `overflow_count` menghitung penolakan antrean callback watcher; OS rescan hint/error juga memicu rekonsiliasi tanpa mengklaim jumlah event kernel yang hilang.

## Verifikasi dan batas penerimaan

Hasil final dan checksum artifact dicatat di [verification-results.json](evidence/verification-results.json) dan artifact manifest. Host reboot fisik, arsitektur produksi yang belum diberikan, filesystem/network produksi, workload aktual dan observasi jangka panjang tetap merupakan input pilot Fase 10. Uji kill/start proses dengan volume persisten membuktikan pemulihan state lokal, bukan uji reboot mesin fisik.

- [Baseline parity](baseline-parity.md)
- [Packaging, onboarding dan rollback](packaging.md)
- [Rencana implementasi](../implementation-plan.md)

## Hasil G9

| Gerbang | Hasil dan bukti |
|---|---|
| Heartbeat dan revoke | PASS: Hub nyata menyatakan online; key revoked ditolak401 dan spool dipertahankan |
| Offline→online, ack/dedup | PASS: ID/payload tetap setelah kill/start; precommit dengan ack hilang diselesaikan melalui duplicate receipt yang sama |
| Restart/reboot state | PASS lokal: proses container dihentikan SIGKILL dan dinyalakan lagi dengan volume persisten; bukan reboot host fisik |
| Watch overflow, rename/delete | PASS: queue capacity1 dengan40file burst tetap direkonsiliasi; old path deleted dan renamed path teramati |
| Symlink/special file/file berubah | PASS: Linux unit menolak symlink/FIFO dan perubahan inode/content saat scan; symlink escape tidak masuk baseline E2E |
| YARA-X/rules | PASS: tiga rule baseline compile/match, invalid compile menjaga known-good, checksum/manifest Hub aktif, timeout nyata menjadi unknown |
| CPU/RSS/disk queue | PASS lokal: .25CPU,256MiB;1.000×2KiB+200perubahan, RSS maksimum18.186.240bytes; spool1.000→1.200 tanpa kehilangan |
| Packaging | PASS: release LinuxARM64, systemd-analyze verify offline dan binary configcheck; unit belum dipasang/boot pada host produksi |
| Quarantine | PASS: detection-only; API409 dan tidak ada klaim sukses filesystem |

[Integration results](evidence/integration-results.json) mencatat10skenario PASS terhadap release image final. [Linux tests](evidence/linux-tests.log) mencatat23tes agent; [native tests](evidence/native-tests.log) mencatat89tes workspace normal (67backend+22agent); [PostgreSQL](evidence/postgres-results.json) mencatat21tes database. Clippy seluruh workspace `-D warnings`, fmt dan build release lulus. Frontend tidak diubah pada Fase9 dan audit UI Fase8 tidak diklaim diulang.

Regresi yang ditemukan dan diperbaiki: fitur dependency YARA-X menyatukan `serde_json/preserve_order` pada build workspace. JSON identity hash WebShield, monitoring dan security kini mengurutkan seluruh object secara eksplisit, sehingga checksum rules dan payload replay tetap sama dengan kontrak Fase8. Tes recursive canonical bytes dan seluruh regresi DB lulus. Kegagalan awal runner resource berasal dari membaca seluruh debug binary356MB untuk hashing di dalam cgroup256MiB; runner sekarang memakai chunk1MiB, lalu workload yang sama dan release final diuji ulang tanpa menaikkan budget.

Paket instalasi lokal tersedia di `agent/dist/appmon-agent-0.1.0-linux-arm64.tar.gz` (diabaikan Git), dibuat oleh `agent/scripts/package-linux.py`. [Metadata release](evidence/release-package.json) mengikat archive, binary dan image. Paket memuat binary, unit, contoh config, petunjuk dan checksum; tidak memuat credential/state dan tidak memasang service.

## Yang tetap untuk Fase10–11

OS/arsitektur server nyata, jumlah host/file/churn, CIDR allowlist aktual, corpus pengguna, backup/dataimport rehearsal, retensi/tombstone, uji durasi panjang dan reboot host/systemd aktif belum dibuktikan. AMD64/hostedCI belum dijalankan. Ini batas penerimaan produksi, bukan klaim telah lulus pilot produksi. Quarantine/ML tetap unavailable sesuai scope detection-only. Compiler YARA-X berada dalam proses dengan cap OS; tidak ada hard wall timeout compiler terpisah.
