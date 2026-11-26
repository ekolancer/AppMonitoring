# Baseline database dan importer Fase 3

Migration `0002_legacy_baseline.sql` membentuk union 15 tabel/161 kolom baseline source Fase 0. Ini tidak menyatakan bahwa schema produksi sudah diperiksa. Seluruh ID integer, UUID, username dan makna kolom dipertahankan. Target memakai UTC `timestamptz`, JSONB, `check_history` PK `(id, checked_at)`, panjang `alert_outbox.event_type` 50, serta constraint role `admin|user`. Kolom target tambahan meliputi identitas user UUID/revisi auth, identitas/generation/revisi schedule/tombstone domain, revision konfigurasi, audit dan snapshot lifecycle.

Hypertable, continuous aggregate, compression dan retention tidak diaktifkan oleh migration ini. Konfigurasi retention lama dapat tersimpan, tetapi belum ada worker purge. Jangan menjalankan runner migration Python lama pada database tujuan Rust.

## Format snapshot dan dry-run

Input importer adalah JSON format 1 dengan manifest:

```json
{
  "format_version": 1,
  "source_commit": "8d7cb4aa9e36efadc8c7040c2f7b7cd7e2ef9701",
  "captured_at": "2026-11-26T00:00:00Z",
  "consistent_snapshot": true,
  "naive_timezones": {"monitored_domains.added_at": "Asia/Jakarta"},
  "role_mapping": {},
  "reviewed_status_values": {},
  "tables": {"users": [], "monitored_domains": []}
}
```

Contoh di atas dipersingkat. Gunakan [fixture lengkap](../../../backend/tests/fixtures/legacy-snapshot.json) yang memuat seluruh 15 tabel dan setiap kolom source pada masing-masing row, termasuk null eksplisit untuk field nullable. Commit baseline yang benar tercantum di fixture dan manifest Fase 0. Fixture memakai data sintetis dan hash bcrypt dengan password uji `Legacy-Fixture-Password!`; jangan memakai akun tersebut pada deployment.

`parse_snapshot` adalah dry-run tanpa koneksi DB, credential deployment, encryption key atau write filesystem. Data invalid menggagalkan seluruh persiapan. Report hanya memuat jumlah row, keputusan normalisasi dan identitas manifest; tidak menyertakan row, hash password atau secret. Maksimal file 50 MiB. Snapshot besar ditolak eksplisit; importer ini belum merupakan jalur bulk restore berukuran produksi. Rehearsal backup aktual dan strategi volume besar tetap Fase 10.

Timestamp ber-offset dipetakan UTC tanpa konversi kedua. Timestamp naive wajib mempunyai mapping IANA **per kolom**, misalnya `alert_outbox.created_at: UTC` dan `monitored_domains.added_at: Asia/Jakarta`. Importer tidak mengasumsikan semua DateTime naive adalah WIB atau UTC. Waktu lokal DST ambiguous/nonexistent ditolak. Physical type dan asal waktu snapshot aktual harus direview sebelum menentukan mapping.

Domain memakai canonicalizer API yang sama. Collision setelah canonicalization menggagalkan import, tidak digabung diam-diam. Semua PK/unique, UUID, FK, tipe, null, panjang string, JSON dan interval diperiksa. History ID integer yang sama pada timestamp berbeda diperbolehkan sesuai composite PK; duplikasi `(id, checked_at)` ditolak. Orphan history tanpa row domain tetap dapat disimpan seperti source, tanpa membuat FK domain baru yang menghapus histori lama.

Role `admin` dan `user` dipertahankan. Role lain secara default menjadi `user` **inactive** dan dilaporkan. Mapping eksplisit `{"operator":{"role":"user","is_active":true}}` memerlukan review operator; mapping tidak dapat mengaktifkan akun source yang sudah inactive. Username yang tidak memenuhi validator login ditolak untuk review; tidak dinormalisasi diam-diam. Bcrypt source dipertahankan, dengan validasi format/cost 4–14; tidak ada konversi offline ke Argon2id. Status source yang tidak termasuk vocabulary diketahui ditolak sampai operator menambah `reviewed_status_values` untuk field tersebut. Review ini mempertahankan data legacy, bukan menjalankan aksi remote atau menyatakan quarantine baru berhasil.

Config JSON diparse dengan tipe asli, secret dienkripsi melalui service AES-256-GCM target saat apply. Nilai kosong tidak dianggap mask literal atau credential baru. Unknown config keys dan JSON rusak ditolak. High-concurrency legacy values dinormalisasi ke caps desain dan disebut dalam report: monitor max8, bulk2, security1, path4, port4, min tidak melebihi max. Security ports integer lama dikonversi eksplisit ke object `PortConfig`. Retention/backup/alert tidak dieksekusi oleh importer. Semua outbox imported selain `sent` diberi `import_hold=true`; source status dipertahankan. Sender Fase 5 wajib memfilter `import_hold=false` dan operator harus merekonsiliasi hold sebelum replay.

## Apply dan ekspor

Apply hanya untuk database tujuan **kosong**, pada maintenance/offline. Tabel bisnis, audit dan lifecycle yang sudah berisi data ditolak. Satu transaksi mengunci seluruh tabel, memasukkan parent lebih dahulu, mempertahankan ID, mengembalikan sequence integer ke `max(id)+1` memakai `ALTER SEQUENCE RESTART` transactional, menambah audit dan commit. Kesalahan row, FK, audit atau commit tidak menghasilkan report sukses/partial import. Jangan mengulang apply pada database yang sudah terisi; buat destination disposable baru untuk rehearsal.

Lifecycle awal dicatat pada `captured_at`, bukan `added_at`. Metadata `added_at` tetap dipertahankan, tetapi tidak ada klaim bahwa state pause/active/interval pada waktu capture berlaku sejak domain dibuat. Lifecycle sebelum capture tetap unknown untuk perhitungan eligibility/SLA.

Exporter opsional membaca 15 tabel public source yang sudah direstore pada DB disposable. Ia menggunakan transaksi REPEATABLE READ READ ONLY, ACCESS SHARE locks untuk menjaga shape, timeout, pemeriksaan seluruh table/column set, streaming row dan cap 50 MiB. Tidak membaca tabel internal Timescale. Unknown/missing tabel atau kolom memerlukan rekonsiliasi; tidak diabaikan. Nilai manifest commit mengikat shape source yang direview, bukan membuktikan identitas deployment DB aktif.

Hasil ekspor memuat hash user dan secret source. CLI membuat file privat 0600 dan menolak overwrite. Simpan dan pindahkan sebagai backup sensitif; report dry-run tetap tersanitasi. Tidak ada snapshot DB produksi yang diekspor pada fase ini.

## Bukti yang harus diperiksa

Tests pada `backend/tests/importer.rs` mencakup schema drift, nullable/tipe/identity/FK, mapping timezone dan DST, role/status review, hash/secret redaction, transaction rollback melalui trigger DB, sequence, UUID dan empty-destination guard. Fixture `legacy-schema.sql` membentuk shape source pada DB disposable untuk pengujian exporter. Hasil run terintegrasi dicatat root pada laporan Fase 3; keberadaan testcase tidak berarti seluruh layer sudah lulus sebelum dijalankan.
