# Desain Network dan Security

> **Document Type:** Security Requirements / Network LLD
> **Status:** In Review — desain Fase 1, belum implementasi
> **Owner:** Pengembang NetWatch; admin kebijakan jaringan
> **Last Updated:** 2026-11-26
> **Related Documents:** [TDS](technical-design-specification.md), [API](api-design.md), [Job/data](scheduler-and-data-design.md), [Keputusan](decisions.md), [Tests](test-matrix.csv)

## 1. Boundary dan requirement

FR-NET berlaku pada HTTP/TLS monitoring, fallback, redirect, header/path/port scanner, blackbox, serta setiap URL turunan. Bot Telegram hanya memakai endpoint vendor tetap, bukan URL target user. Agent tidak menerima URL dashboard arbitrary dari remote job; dashboard origin adalah konfigurasi deployment administrator.

Pengguna mengonfirmasi ada target internal/private dan memilih allowlist admin. Default tetap menolak alamat non-global yang tidak diberi izin eksplisit. Internal allowance terikat canonical domain atau IP target, kumpulan CIDR, port dan capability scan; bukan tombol 'allow all private networks'. Daftar aktual belum diberikan dan harus diisi sebelum target tersebut dipantau.

Proteksi ini dirancang dari [observasi Fase0](../phase-0/existing-system.md), bukan hasil pentest. Existing blackbox sudah memiliki DNS guard/body cap/no redirects; gap yang hendak ditutup adalah konsistensi policy seluruh jalur dan pengikatan hasil DNS pada koneksi aktual.

## 2. Algoritme outbound connection plan

1. Parse URL/hostname dengan parser URL dan IDNA, normalisasi case/trailing dot; tolak userinfo, fragment, port invalid, embedded control characters, IPv6 zone identifier dan host kosong. Hanya HTTP/HTTPS untuk fetch; TLS/port scan memakai typed host/port, bukan string command.
2. Cek capability principal, domain lifecycle, policy revision dan approved target/port pada admission. Pengguna tidak dapat memperluas CIDR lewat payload check.
3. Resolve seluruh jawaban A/AAAA memakai resolver deployment yang eksplisit, dengan deadline DNS maksimal5s dan tetap di bawah hard deadline20s job. IP literal melewati address classifier yang sama. Kegagalan resolve tidak berubah menjadi nama host untuk koneksi bebas.
4. Normalisasi IPv4-mapped IPv6 sebelum klasifikasi. Untuk domain publik, semua hasil harus global-routable dan tidak termasuk blok yang dilarang. Untuk internal allowlisted, setiap hasil harus memenuhi binding domain+CIDR+port yang sama. Mixed approved/forbidden answers ditolak seluruhnya; tidak cukup memilih satu alamat publik.
5. Larangan permanen: loopback, unspecified, multicast, link-local/cloud metadata, IPv6 scoped link-local dan alamat administrasi infrastruktur yang diblok eksplisit oleh deploy. CIDR internal allowlist tidak mengesampingkan blok tersebut. Special-use ranges dievaluasi memakai library/address policy yang diuji, bukan hanya `is_private`.
6. Pilih **satu IP approved per dial attempt**. Bangun request dengan URL hostname asli agar Host dan SNI benar, tetapi resolution override/connector hanya mengizinkan IP itu. Jangan validasi DNS lalu membiarkan client melakukan lookup lain. Port akhir harus sesuai policy; override IP tidak boleh menyelundupkan URL port.
7. Akuisisi permit sebelum TCP dial, tahan sampai response/stream/socket ditutup. Total16 active outbound dial/probe permits; low-priority manual+security gabungan maksimal4. TLS probe diagnostic dan retry memakai permit yang sama/setara; bukan jalur bypass. Tidak mengaktifkan multi-address racing/Happy Eyeballs tanpa menghitung setiap socket pada limiter.
8. Automatic redirect, automatic transport retry, cookie jar dan system/environment proxy dimatikan untuk client target. HTTP/3/alternative service discovery tidak diaktifkan pada fondasi; transport yang dapat mengganti endpoint sendiri harus melalui validasi yang sama sebelum digunakan.
9. Redirect diproses aplikasi, maksimal3 hop: close body lama, resolve/validasi/approve setiap destination, pilih IP dan buat plan baru, gunakan sisa deadline. Relative Location di-resolve terhadap URL saat ini; reject malformed/scheme terlarang. Cross-origin tidak menerima Authorization/Cookie/Referer target sebelumnya. Self-loop/limit menjadi bounded outcome.
10. Stream body dengan cap terdekompresi; monitoring1MiB (body boleh dibuang setelah menghitung batas), blackbox5MiB. Batasi encoded input/headers juga; header budget32KiB merupakan kandidat awal yang harus diuji pada HTTP1/2 parser implementation. Jangan percaya Content-Length atau berasumsi gzip kecil aman.
11. Batas network job20s mencakup DNS, wait permit, connect, TLS, redirects, retries dan read. Connect individual maksimal5s; read idle maksimal5s; gunakan minimum dengan sisa budget. Maksimal2 attempts per probe, termasuk fallback yang diizinkan, tidak me-reset clock. Retry hanya kegagalan sementara; policy denial/TLS trust failure tidak diulang secara tidak aman.
12. Simpan evidence minimum: requested host, policy revision, approved connected IP, final URL yang disanitasi, hop count, TLS verification result, failure stage dan byte/truncation metadata. Jangan menyimpan body, cookies, auth headers atau query token ke logs.

Reqwest menyediakan resolver override, no-proxy dan redirect configuration, tetapi penggunaan aman di atas adalah desain aplikasi yang masih perlu diuji. Referensi primer: [ClientBuilder](https://docs.rs/reqwest/latest/reqwest/struct.ClientBuilder.html) dan [source Reqwest](https://github.com/seanmonstar/reqwest). Library version dipin pada fase2; API terbaru tidak diasumsikan identik dengan versi yang akhirnya dipilih.

## 3. Pooling, policy change dan fallback

Implementasi pertama memakai client/connection plan berumur satu logical job, idle pooling disabled, dan satu IP pilihan per attempt. Ini menghindari reuse connection melewati DNS/policy revision dengan biaya handshake yang perlu diukur. Reuse dioptimasi hanya bila cache key mencakup hostname, selected IP, TLS mode dan policy revision, TTL berlaku, serta invalidation/cancellation diuji. Tidak membuat global dynamic DNS override yang dapat tercampur lintas job.

Policy tightening menaikkan policy revision/domain generation yang relevan, menolak claim baru lama, dan membatalkan in-flight plan obsolete. Commit memeriksa revision/generation; stale result tidak membuka incident atau alert. Socket yang sudah mengirim request tidak dapat 'ditarik kembali'; audit mencatat cancellation window. Network isolation host dapat menjadi defense tambahan setelah allowlist nyata diketahui, bukan pengganti app validation.

HTTPS validasi chain+hostname adalah default. Jika TLS gagal, diagnostic socket terpisah boleh mengambil metadata sertifikat tanpa melakukan authenticated content fetch; hasil verified=false. HTTP fallback hanya per-target opt-in admin, eksplisit pada config/UI dan semua redirect policy tetap berlaku. HTTP response4xx tetap reachable; default legacy healthy classification <500 terpisah dari TLS trust.

## 4. Authentication dan authorization

FR-AUTH: single-organization role `admin` dan `user`. Roles legacy `viewer`/`operator` pada database tidak dipromosikan diam-diam; importer menghasilkan mapping review/disabled bila tidak jelas. Request nonpublik selalu memeriksa keberadaan user, active flag dan `auth_revision` pada DB selain signature/expiry JWT. Role claim stale tidak memperluas izin. DB auth check gagal → fail closed503, bukan allow cached admin.

JWT memakai algoritme yang dipin, signing key terpisah dari master encryption key, `sub`, `exp`, `iat`, `iss`, `aud`, dan auth revision. Default TTL usulan60menit dengan API response expires_in konsisten. Tidak menerima alg dari token, unsigned token, atau key default development di production. Clock skew bounded30s adalah parameter deploy yang diuji, bukan cara memperpanjang sesi tanpa batas.

Bcrypt lama diverifikasi; Argon2id untuk kredensial baru setelah compatibility gate. Selama rollback window ke Python, jangan membuat satu-satunya password hash yang tidak bisa diverifikasi Python: default menunda automatic rehash dan password format switch sampai window berakhir, atau mewajibkan verifier Python kompatibel yang diuji lebih dahulu. Bootstrap admin eksplisit; last active admin tidak boleh dinonaktifkan/dihapus tanpa pengganti.

Login menggunakan generic invalid-credential response, bounded hashing worker (maksimal2), input/password length limit, rate limit per source dan username, serta audit tanpa password/token. Target awal10 login attempts/menit/IP, maksimal5 failures/menit/username adalah kandidat tuning; test tidak boleh membuat akun terkunci permanen karena serangan pada username. CORS hanya origin UI deployment; tidak wildcard Authorization credentials.

## 5. Konfigurasi, secret dan audit

GET config tidak pernah mengembalikan token Telegram, signing key, agent raw key atau encryption key. Admin mendapat configured marker; public/user hanya settings aman. Canonical PATCH memiliki expected revision dan operasi secret set/clear eksplisit; omission=keep. Legacy PUT adapter mengikuti [API design](api-design.md), tidak menulis mask literal ke DB. Runtime config dipublish setelah DB commit saja.

Secret konfigurasi yang harus dapat diubah lewat UI disimpan terenkripsi menggunakan implementasi AEAD standar (rancangan AES-256-GCM; pemilihan crate dan parameter diuji fase3), key_id dan nonce acak unik, authenticated context mencakup nama secret. Master key berada di secret file/environment deployment, bukan tabel/backup DB yang sama. Tidak membuat algoritme kriptografi sendiri. Signing key dan agent hashed API key tidak ikut dipakai sebagai encryption key.

Payload generic job/outbox menyimpan **reference** ke konfigurasi credential, bukan raw token. `/alerts/test` memakai credential tersimpan; temporary token override legacy ditolak eksplisit. Sender mengambil secret saat send dan memeriksa credential/config revision untuk menghindari tujuan lama yang sudah dicabut. Snapshot/import mengekspor konfigurasi nonsecret terpisah dari secret provisioning; backup terenkripsi membutuhkan prosedur key recovery terpisah.

Audit events: actor/type, action, object ID, old/new revision, outcome, request/job ID dan timeUTC. Config diff menyimpan nama secret yang berubah tanpa plaintext/ciphertext. Domain allowlist edits, role changes, enrollment, restore, purge, rule publish dan triage diaudit. Retensi audit dan akses operator dibekukan sebelum produksi; default import tidak menghapus jejak lama.

## 6. Telegram dan agent

Webhook Telegram memvalidasi `X-Telegram-Bot-Api-Secret-Token` secara constant-time, body size, update ID dedup serta chat/user allowlist untuk command. Header itu shared-secret authentication, bukan HMAC signature atas body. Referensi: [Telegram setWebhook](https://core.telegram.org/bots/api#setwebhook). Origin dengan valid secret belum otomatis boleh menjalankan admin command untuk sembarang chat.

Sender outbox retry transient/429 dengan retry_after dan backoff; invalid credential/permanent4xx menjadi terminal/dead-letter, tidak looping tanpa batas. Crash setelah Telegram menerima sebelum commit tetap dapat menghasilkan duplicate delivery; event ID disertakan untuk audit. Tidak menjanjikan external exactly-once.

Agent v2 memakai scoped API key hashed-at-rest, raw key ditampilkan sekali ke admin; heartbeat/results/rules hanya untuk agent pemilik key. Secret key rotation/revocation berlaku pada setiap request. Rule bundle memiliki version+checksum; checksum membuktikan isi, bukan trust publisher. Hanya rule tervalidasi compile yang dipublish, agent mempertahankan last-known-good bila update gagal.

File content tidak diupload pada fase awal: path/hash/size/evidence terbatas. Payload result maksimal1MiB default, strings/match counts bounded, event UUID dedup dan ack hanya sesudah commit. Request same event ID dengan payload berbeda menghasilkan409. Clock agent tidak dipercaya untuk menentukan lifecycle hub. Quarantine bukan status UI biasa: sampai command transport+hash guard+ack+restore diuji, aksi remote filesystem belum tersedia.

## 7. Backup, upload dan report boundaries

Restore/upload admin dibatasi nama aman, extension/format validation, checksum dan schema manifest. Tidak menjalankan SQL/upload arbitrary pada DB live. Backup tools dieksekusi fixed executable+argv tanpa shell interpolation; environment credential tidak masuk logs. Gunakan service account, isolated temporary path, ukuran/disk budget, timeout dan output caps.

Report memakai data DTO yang sudah disanitasi, escape target-generated strings, bounded row count dan blocking worker. PDF yang terlalu besar ditolak/diberi job failure jelas; tidak menghapus rows diam-diam. Browser download filenames tidak memakai raw URL/path. Request JSON default1MiB; backup upload kandidat50MiB mengikuti existing proxy, dengan jalur operator untuk backup lebih besar yang diverifikasi sebelum import. Nilai ini diperiksa ulang pada fase7 terhadap backup aktual.

## 8. Verifikasi wajib

FR-NET/FR-AUTH/FR-CONFIG/FR-AGENT dalam test matrix: mixed IPv4/IPv6, mapped address, DNS rebind, IP koneksi vs hostname/SNI, every redirect/fallback, proxy env ignored, invalid cert diagnostic, decompression cap, deadline, revoked role/key, secret redaction, conflict config revision, callback allowlist, replay/dedup, unsafe backup paths, permission dan no false quarantine. Test memakai stub/target lokal disposable yang sengaja diizinkan, tidak mencoba mengakses metadata host nyata.
