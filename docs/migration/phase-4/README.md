# Fase 4: monitoring HTTP/TLS dan histori

Status: **Fase 4 selesai untuk review; G4 lulus lokal ARM64 pada 2026-11-26.** Proyek: `App-Mon-Rust`; source Python dan bukti Fase 0–3 tetap menjadi baseline historis.

## Implementasi

- `backend/src/network.rs`: primitive koneksi HTTP/1.1 melalui Hyper dan TLS melalui Rustls. Socket memakai satu IP yang sudah disetujui, dengan hostname asli untuk Host/SNI. Tidak memakai proxy environment, cookie jar, pooling, transport discovery atau resolver kedua saat dial. Seluruh A/AAAA harus lolos; mapped IPv6 dinormalisasi. Loopback, unspecified, multicast, link-local dan metadata tetap terlarang walaupun dimasukkan allowlist.
- Deadline jaringan maksimal20 detik mencakup DNS, permit, TCP/TLS, redirect dan body; batas langkah5 detik, redirect maksimal3, input header32 KiB serta encoded/decompressed body masing-masing1 MiB. Body tidak disimpan. Error berupa kode terbatas, bukan pesan target/driver.
- HTTPS terverifikasi merupakan default. Diagnostic sertifikat terpisah hanya melakukan handshake, tanpa mengambil konten. `verified=false` tidak pernah menjadi hasil trusted. `allow_http_fallback` dan `health_policy` adalah metadata domain yang hanya diubah admin; default false dan `legacy_lt500` (404/429 tetap online). Mode `healthy_2xx3xx` tersedia eksplisit. Perubahan keduanya menaikkan generation.
- `backend/src/history.rs`: satu mapping seluruh field HTTP/TLS lama, ditambah JSON hasil lengkap/evidence, total duration, domainidentity/generation/config revision dan job reference. History, latest, commit ledger dan completion job ditulis dalam satu transaksi. Runtime tidak menjadi sumber authoritative hasil.
- `backend/src/monitoring.rs`: admission job manual committed sebelum202, key idempotency per immutableuseridentity, tree bulk atomik, ownership dan batas antrean. Manualsingle/bulk/trigger memakai checker dan commit service yang sama. Fundamental ini diperlukan untuk alur G4; scheduler berkala, renewablelease/fencing/retry, incident dan outbox tetap Fase 5.

## API

| Route | Perilaku |
|---|---|
| POST `/jobs/monitoring` | Admin; `Idempotency-Key` wajib; domains1–50, timeout_seconds1–20, tls_port1–65535, override_pausefalse.202 setelah commit |
| GET `/jobs/{job_id}` | Admin atau pemilik manual job; status/progress/result; pemilik lain404 |
| GET `/check/{domain}` | Adapter admin; tunggu paling lama20 detik sejak ingress;200 hasil committed atau202 referensi job; no-store/deprecation |
| POST `/check/bulk` | Adapter `{domains,timeout}`;202 bulk durable, bukan hasil kosong |
| POST `/monitor/trigger` | Admin; snapshot domain managed eligible;202 aggregate, maksimal50 |
| GET `/history` | limit1–1000, offset0–100000, optionaldomain/job_id; has_more; exacttotal hanya with_total=true |
| GET `/history/stats` | Sample total/online/offline/avglatency, bukan SLA eligible-time |
| GET `/history/daily-summary` | domain, year; kalender Asia/Jakarta, maksimal366 hari; bukan SLA |
| GET `/monitor/results` | Manageddomains termasuk never checked dengan checked_at=null |
| GET `/monitor/results/summary` | Field ringkas; status stale/paused eksplisit |
| GET `/monitor/results/{domain}` | Detailpersisted;404 bila belum ada hasil |

Hasil legacy import tetap dapat dibaca, dengan `origin=legacy_import`/stale dan field yang tidak pernah tersimpan tetapnull. Query dibatasi dan memakai statementtimeout; exactcount/statistik seluruh riwayat belum memakai continuousaggregate (Fase 7). Headers/cookie target tidak dipublikasikan seluruhnya: hanya descriptive server/content-type. URL hasil check baru membuang query/fragment agar token tidak masuk history/log.

## Batas Fase 4

Worker manual maksimal 2 aktif. Socket permits16 global dan low-priority 4 berlaku pada instance checker bersama; scanner Fase 8 wajib memakai instance ini. Batas antrean100 rows termasuk parent/child dan20top-level manual; bulk50 membutuhkan51 rows. Adhoc identity `managed=false` memakai domain ownership yang sama tetapi tidak masuk daftar monitoring/jadwal. Disable/retire tidak dapat dilewati lewat adhoc; pause hanya dengan override admin.

Ownership sementara memakai dedicated PostgreSQL advisory-lock connection selama network, tanpa transaksi/rowlock sepanjang request. Pendingjob dapat diproses sesudah restart. Runningjob yang terputus ditandai `WORKER_INTERRUPTED` setelah network deadline+5 detik; tidak mengklaim renewablelease/recoveryretry Fase 5. Koneksi ownership diperiksa sebelum commit; celah sesudah pemeriksaan koneksi masih membutuhkan fencing Fase 5. Budget hasil tetap diperiksa saat commit. Tidak mengklaim session lock sebagai pengganti lease/fence. Belum ada incident, alert, Telegramsend, schedulerperiodik atau immediatecheck pada domainadd.

Untuk menjalankan, ikuti provisioning key/migrate/bootstrap pada [Fase 3](../phase-3/README.md). Image lokal kini `app-mon-rust-backend:phase4`; startup tidak menjalankan migration otomatis. Migrasi0001/0002 tidak diubah;0003/0004 menambahkan tabel/kolom baru. Konfigurasi CIDR/host target internal nyata masih harus diisi administrator; fixture tidak menjadi allowlist produksi.

## Perbedaan dan referensi

Body cap dihitung pada seluruh member gzip/Zstd, termasuk bomb pada member kedua. Zstd memakai constructor HTTP dengan window maksimal 8 MiB. Total plaintextwire dibatasi1 MiB+32 KiB agar framing/chunk extension tidak menjadi jalur input tanpa batas. Batas Hyper diuji dan dilengkapi header reader yang menghitung seluruh respons informational sebelum final header.

Latency adalah waktu dari awal fetch hingga header responsakhir diterima, termasuk TCP/TLS/redirect; DNS pertama termasuk pada jalur Rust yang menggunakan satu connectionplan. Durasi body terpisah pada total_duration_ms. Ini memperjelas perbedaan dengan baseline Python yang melakukan lookup awal di luar fetch dan dapat memakai pooling. Bukan klaim perbandingan kecepatan langsung.

Classifier memakai daftar special-use konservatif; beberapa prefix khusus yang dapat dirutekan global juga ditolak default. Binding admin yang eksplisit diperlukan untuk pengecualian nonpermanen. Referensi: [IANA IPv4](https://www.iana.org/assignments/iana-ipv4-special-registry/) dan [IANA IPv6](https://www.iana.org/assignments/iana-ipv6-special-registry/), diperiksa2026-11-26; [Hyper HTTP1 builder](https://docs.rs/hyper/1.13.0/hyper/client/conn/http1/struct.Builder.html), [Rustls](https://docs.rs/rustls/0.23.46/rustls/), [async-compression](https://docs.rs/async-compression/0.4.54/async_compression/).

Adapter timeout legacy menerima angka desimal 1–20 detik, lalu membulatkan ke bawah untuk budget job integer; pembulatan hanya memperketat batas. Canonical timeout_seconds tetap integer. Query invalid/unknown menghasilkan422.

DNS gagal/timeout tidak disamakan dengan pelanggaran policy: job dapat diterima dan mencatat observasi offline tanpa socket target. Policy denial saat admission403; denial setelah acceptance membuat job failed tanpa availability history palsu. Stale generation/config revision dibatalkan. DTO referensi ada pada [OpenAPI Fase 4](openapi.json):28 operasi (26 bisnis+2 health), belum seluruh69 operasi baseline.

## Gerbang G4 dan hasil verifikasi

| Kriteria | Bukti |
|---|---|
| Login → tambah domain → check → history → reload | `monitoring::pipeline::login_add_check_history_and_reload_use_real_tls_transport`, PostgreSQL dan handshake TLS sebenarnya; resolver/dial dipetakan hanya dalam build test |
| DNS down tetap menjadi observasi offline | Pipeline DNS kosong, tidak ada HTTP dial, history committed dan terbaca ulang |
| Seluruh field HTTP/TLS lama | Tes histori memeriksa semua 25 kolom HTTP/TLS; OpenAPI memuat seluruh field public DTO lama, termasuk field tambahan yang disimpan pada JSON hasil |
| Mixed DNS, mapped IP, metadata, private allowlist | Fixture classifier dan binding hostname/CIDR/port/scheme; target terlarang tidak didial |
| Rebinding dan Host/SNI | Perubahan jawaban antara admission/execution ditolak; socket fixture menyaksikan Host/SNI dan lookup yang dibatasi |
| Redirect, huge body, gzip bomb, header besar, slow body | Enam tes jaringan, termasuk 103+header40KiB dan bomb pada gzip member kedua; deadline/cancellation melepaskan permit |
| Invalid certificate | Diagnostic handshake tanpa HTTP GET, verified=false; opt-in HTTP fallback diuji terpisah |
| Durable acknowledgement dan konsistensi hasil | Job admission atomik, replay/mismatch, bulk50=51rows, capacity rejection, commitrollback dan latest setelah reload |

Tes menggunakan socket loopback disposable hanya melalui resolver/dial seam `cfg(test)`; build production tidak memiliki seam itu dan tetap menolak loopback. Tidak mengirim request ke IP publik yang digunakan sebagai identitas fixture. Deadline diuji pada permit dan slow transport; perilaku TCP blackhole di OS/deployment nyata, beban50domain/menit, serta AMD64 belum diuji. Tidak mengklaim benchmark atau kesiapan cutover.

## Bukti dan checkpoint

Verifikasi akhir: **35 tes non-database dan 8 integrasi PostgreSQL lulus**, format dan Clippy tanpa warning, build native, image Linux ARM64 dan smoke test Compose. Ringkasan: [verification-results.json](evidence/verification-results.json), [tes](evidence/tests.log), [integrasi database](evidence/database-tests.log), [Compose](evidence/compose-results.json), serta [validasi artefak](evidence/artifact-validation.json). Source/fixture/transport integration bukan pengujian target produksi. Tidak melakukan deployment, migrasi backup aktual, pengiriman Telegram, atau commit/push Git. **Checkpoint:** Fase 5 menunggu konfirmasi pengguna. Fase 5 mencakup scheduler tahan restart, renewable lease/fencing, incident dan alert.
