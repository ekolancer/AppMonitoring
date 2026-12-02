# WebShield legacy metadata hardening

Tanggal: 2026-11-29. Pemeriksaan terfokus pada jalur config agent legacy; ini bukan laporan audit keamanan menyeluruh.

## Failure path yang ditemukan

Sebelumnya heartbeat v1 hanya memeriksa nama key dalam `config`, sehingga nilai nested pada `rule_version` atau `spool_pending` tetap dapat diterima dan disimpan. Registry agent mengembalikan object `agents.config` mentah kepada principal user/admin. Selain payload agent, config import legacy dapat memuat key credential yang bukan metadata health. Kombinasi tersebut dapat membocorkan config lintas role melalui registry.

## Perubahan

Heartbeat v1 sekarang menerima object config kosong atau dua key `rule_version`/`spool_pending` dengan nilai integer i64 nonnegative. Nested object, string, float, nilai negatif dan key lain ditolak422 sebelum update. Payload v2 dan semantik event/dedup/checksum tidak diubah.

Registry mengembalikan hanya empat field health: dua integer tersebut serta `capabilities`/`unsupported` yang masing-masing maksimal16string, setiap string nonblank/noncontrol dan maksimal40bytes. Projection SQL lebih dahulu membatasi bentuk/ukuran yang akan dimaterialisasi, lalu sanitizer DTO memeriksa tipe dan rentang final. Key lain maupun nilai nested tidak ikut response. Config asli tetap ada di DB; GET tidak melakukan cleanup/rewrite, sehingga bukti import/hash historis tidak diganti diam-diam.

## Verifikasi

Test unit mencakup legacy credential/nested fixture, angka invalid, mixed array, panjang/jumlah string dan string blank. Test PostgreSQL pada protokol WebShield memakai config legacy sintetis: registry menyembunyikan unknown/nested fields, data DB tetap sama setelah GET, heartbeat angka valid persisted, dan heartbeat nested/string/negatif menghasilkan422 tanpa perubahan data.

Tes terfokus dijalankan setelah normal soak selesai agar kompilasi/fixture tambahan tidak mencemari pengukuran pilot. Status final dicatat pada evidence fase dan hasil regresi root; keberadaan testcase saja bukan bukti sudah dijalankan. Tidak ada credential nyata dalam fixture, endpoint eksternal atau Telegram yang dipanggil.

Pemeriksaan terfokus lulus pada2026-11-29T06:23UTC: unit projection dan protokol PostgreSQL nyata, satu proses tes bersamaan, tanpa mutation pilot. [Hasil](evidence/webshield-metadata-results.json), [log](evidence/webshield-metadata-tests.log) dan [cleanup](evidence/metadata-volume-cleanup.json) mencatat bukti serta source hash final.
