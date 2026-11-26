# Desain Kontrak API Migrasi NetWatch

> **Document Type:** Phase 1 API Design / Target Contract
> **Status:** In Review — desain Fase 1; belum merupakan implementasi atau API yang berjalan
> **Owner:** Pengembang NetWatch
> **Last Updated:** 2026-11-26
> **Related Documents:** [Mapping seluruh endpoint](api-migration-map.csv), [Baseline API](../phase-0/api-contract.yaml), [Inventaris handler](../phase-0/endpoint-inventory.csv), [Agent baseline](../phase-0/agent-baseline.md), [Rencana implementasi](../implementation-plan.md)
> **Requirement IDs:** FR-API, FR-AUTH, FR-CONFIG, FR-JOB, FR-DATA, FR-ALERT, FR-AGENT, FR-OPS, FR-MIG, FR-UI.

## 1. Scope dan sumber keputusan

Desain ini menetapkan keputusan untuk **69 operasi aplikasi existing** dari inventaris Fase 0; [CSV mapping](api-migration-map.csv) mempunyai satu baris untuk setiap pasangan method/path existing. Empat route dokumentasi FastAPI dan satu `/metrics` conditional merupakan surface framework, bukan tambahan operasi bisnis pada hitungan 69.

Source API baseline adalah commit hub `8d7cb4a`; agent baseline commit `f5fb569fdbd4e5c84e73a9797ac4f0c05b03d63f`. Bukti source bukan runtime parity. `api-contract.yaml` Fase 0 tetap snapshot existing, **bukan target OpenAPI Rust**. Desain DTO di bawah harus diwujudkan menjadi OpenAPI target dan contract tests pada fase implementasinya; tidak mengubah snapshot untuk membuat seolah perubahan sudah berjalan.

Pilihan `preserve`, `change`, `adapter`, dan `deprecate` pada mapping berarti:

- **preserve:** method/path, izin dan public business meaning dipertahankan; error sanitization serta batas input tetap diterapkan.
- **change:** path dipertahankan tetapi terdapat intentional difference yang tertulis, misalnya 202 job atau secret redaction; frontend harus ikut diubah.
- **adapter:** path lama diterjemahkan ke layanan/kontrak baru, tanpa meniru perilaku tidak aman.
- **deprecate:** adapter transisi tersedia hanya setelah izin/input baru terpenuhi; consumer dipindah ke pengganti, kemudian route dapat dinonaktifkan setelah migration ledger menyatakan tidak ada consumer aktif.

Tidak ada operasi existing dihapus diam-diam. Phase pada CSV adalah fase earliest implementation target, bukan klaim modul sudah selesai. Sebuah path bisa baru lengkap saat worker durable pada fase 5 tersedia walaupun check primitive dibangun fase 4.

## 2. Routing dan shared response rules

Backend menerima `/auth`, `/monitor`, `/history`, dan path existing lain tanpa prefix `/api`; reverse proxy existing membuang `/api`. Client dashboard memakai `/api/...`; agent v2 memakai origin proxy + `/api/v2/webshield/...`. Direct backend integration harus dikonfigurasi eksplisit agar prefix tidak terduplikasi.

Canonical tambahan yang dipilih hanya:

| Method/path backend | Izin | Makna |
|---|---|---|
| POST `/jobs/monitoring` | admin | Buat durable logical job single/bulk monitoring |
| POST `/jobs/security` | admin | Buat durable security job untuk domain existing yang diizinkan |
| GET `/jobs/{job_id}` | admin semua; user hanya manual job miliknya | Lihat state dan result reference; internal scheduled jobs tidak dibuka kepada user |
| PATCH `/config` | admin | Mutasi eksplisit settings/secrets dengan revision precondition |
| POST `/v2/webshield/agents` | admin | Buat identitas agent dan API key sekali tampil |
| POST `/v2/webshield/agents/heartbeat` | agent key sendiri | Laporkan version/watch/health metadata terbatas |
| POST `/v2/webshield/results` | agent key sendiri | Terima event dengan dedup dan ack setelah commit |
| GET `/v2/webshield/rules/sync` | agent key: rules read | Manifest rules aktif terverifikasi compile, version dan checksum |

Trigger backup/restore/alert/blackbox tetap pada path POST existing dan bisa mengembalikan referensi job durable. Tidak menambahkan keluarga route job baru untuk tiap fitur.

JSON memakai `Content-Type: application/json`. Timestamp baru UTC RFC3339 dengan `Z`; legacy string/date format kompatibel dijaga pada adapter bila diperlukan. Nomor field lama seperti `latency_ms`, `checked_at`, `duration_secs` tidak diganti hanya untuk konsistensi nama. ID lama dipertahankan pada import; ID job/event baru UUID. Satu JSON field berarti satu unit eksplisit, bukan detik kadang milidetik.

Success sync hanya dikembalikan setelah commit database yang diperlukan. 202 berarti **job sudah committed**, bukan sekadar task ditempatkan di memori. `X-Request-ID` ada pada respons; key/token/password tidak dimasukkan ke header/log/error. Referensi `Location` menggunakan path API yang benar untuk deployment, bukan internal container hostname.

### Error envelope

```json
{
  "code": "JOB_PAYLOAD_CONFLICT",
  "detail": "Idempotency key sudah digunakan untuk permintaan berbeda.",
  "request_id": "req-example-001"
}
```

`code` stabil untuk client, `detail` aman untuk pengguna dan tetap string agar client existing yang membaca `detail` tidak harus mem-parsing stack trace. Server menyimpan sebab teknis pada log yang disanitasi dengan request ID. Error validation boleh menambah `fields` berisi path/code/message tanpa salinan password, token, body penuh atau header credential.

| Status | Code contoh | Aturan |
|---|---|---|
| 400 | INVALID_TARGET, INVALID_ACTION | Input parsing/business constraint tidak sah |
| 401 | AUTH_REQUIRED, INVALID_TOKEN, INVALID_AGENT_KEY, WEBHOOK_AUTH_FAILED | Credential tidak ada/tidak valid/expired/revoked; jangan membedakan key tidak dikenal dari key dicabut |
| 403 | FORBIDDEN, TARGET_NOT_ALLOWED | Credential valid tetapi role/scope/target policy tidak mengizinkan |
| 404 | NOT_FOUND | Entity tidak ada; untuk GET job yang tidak dimiliki user, gunakan 404 agar ID tidak menjadi enumeration oracle |
| 409 | JOB_PAYLOAD_CONFLICT, CONFIG_REVISION_CONFLICT, MAINTENANCE_REQUIRED | Conflict payload/revision/state; tidak ada job baru pada replay mismatch |
| 413 | PAYLOAD_TOO_LARGE | Request/upload melewati cap; outbound body cap monitoring mencatat body_truncated dengan reachability header yang sah; security/classifier tidak menandai clean dari body parsial dan dapat failed BODY_TOO_LARGE; bukan HTTP API413 terlambat setelah accepted job |
| 422 | VALIDATION_FAILED | JSON/type/range/unknown-field validation gagal; tidak diterjemahkan menjadi 500 |
| 429 | RATE_LIMITED | Retry-After tersedia; tidak memasukkan backlog baru tanpa batas |
| 500 | INTERNAL_ERROR | Pesan generik, request ID; tidak memuat SQL/path internal/exception provider |
| 503 | STORAGE_UNAVAILABLE, QUEUE_UNAVAILABLE, CONFIG_APPLY_PENDING | Infrastruktur/activation belum siap; tidak menyatakan durable acceptance tanpa commit |

401/403 yang sebelumnya berbeda karena FastAPI HTTPBearer menjadi intentional difference. Target blocked pada submit canonical menghasilkan 403; bila DNS berubah setelah acceptance, job tercatat failed dengan code TARGET_NOT_ALLOWED. HTTP check timeout/domain down adalah hasil observasi valid dan dapat membuat job `completed` dengan `http.online=false`; job `failed` dipakai untuk tidak adanya hasil yang sah atau kegagalan orchestration/persistence.

## 3. Auth dan batas izin

Role tetap `admin` dan `user`. User dapat melihat domain/result/incident/SLA/report sesuai current global read views, tetapi tidak memperoleh izin membuat scan/manual monitoring hanya karena memiliki read access. Khusus old GET `/security/{domain}`, izin existing user-trigger diubah menjadi admin-only agar GET tersebut tidak menjadi jalur eskalasi scan.

Token JWT diverifikasi signature/expiry/issuer-audience sesuai konfigurasi target, lalu status akun/role terkini diperiksa melalui identity revision/state yang dapat dicabut. Update role, disable atau delete akun berlaku pada request berikutnya menurut mekanisme revocation yang ditentukan TDS, bukan sampai JWT berakhir. Bootstrap tidak memakai password atau signing key fallback untuk production. Last active admin tidak dapat dihapus/dinonaktifkan/downgrade.

Login success menjaga field `access_token`, `token_type`, `username`, `role`, `expires_in`. Invalid credentials tidak mengungkap apakah akun ada. Bcrypt lama diverifikasi. Selama rollback window Python tidak boleh menerima hash baru yang tidak dapat dibacanya: default transisi mempertahankan penulisan bcrypt; aktivasi Argon2id/rehash ditunda sampai window ditutup atau verifier Python kompatibel sudah diuji. Password reset, user creation dan change password mengikuti batas yang sama; tidak hanya login rehash.

GET `/auth/me` mengembalikan declared public identity fields; `last_login_at` hanya ditambahkan bila target schema dan UI menyepakatinya secara eksplisit. Constructor argument existing yang diabaikan model bukan kontrak yang otomatis diwarisi.

## 4. Monitoring job contract dan legacy adapter

### Canonical submit

```http
POST /jobs/monitoring
Authorization: Bearer <token>
Idempotency-Key: check-request-001
Content-Type: application/json
```

```json
{
  "domains": ["example.com", "example.org"],
  "timeout_seconds": 20,
  "tls_port": 443,
  "override_pause": false
}
```

Domains dinormalisasi dan didedup sebelum payload hash; array canonical diurutkan untuk identity job, namun hasil legacy bulk diurutkan mengikuti daftar input normalized pertama kali. 1–50 domain per request pada target, berbeda secara eksplisit dari syntax cap bulk existing 100; lebih dari 50 ditolak422, tanpa auto-split atau silent truncation; timeout client 1–20 detik hanya dapat memperketat budget server. `tls_port` integer 1–65535 serta harus termasuk port policy; field ini berlaku untuk probe TLS, bukan membolehkan port arbitrer HTTP keluar. Public HTTP monitoring memakai policy HTTP(S) server. Unknown fields ditolak pada canonical DTO. Public target default mengikuti network policy; private/internal memerlukan entry admin allowlist host+CIDR+port+scheme yang cocok, dicek saat admission dan koneksi aktual. `override_pause` default false; hanya admin dapat menetapkan true secara eksplisit untuk manual check domain paused. Flag ini tidak mengaktifkan schedule atau memasukkan paused time ke eligible SLA. Disabled/deleted domain selalu ditolak. Canonical timeout yang tidak diberikan memakai budget server 20 detik, bukan timeout baru untuk setiap attempt.

Ad hoc check untuk hostname yang belum managed memakai identity/state record `managed=false` tanpa schedule otomatis; domain canonical yang sama tetap memakai ownership gate/ledger yang sama, bukan bypass lock. Identity dipertahankan selama referensi job/history masih diperlukan. Existing disabled/deleted identity tidak dapat diakali sebagai ad hoc baru; re-enrollment adalah aksi admin eksplisit. Domain management listing default hanya managed domains, sedangkan history by-domain dapat membaca hasil ad hoc sesuai role existing.

```http
HTTP/1.1 202 Accepted
Location: /api/jobs/550e8400-e29b-41d4-a716-446655440000
```

```json
{
  "job_id": "550e8400-e29b-41d4-a716-446655440000",
  "kind": "monitoring",
  "status": "pending",
  "status_url": "/api/jobs/550e8400-e29b-41d4-a716-446655440000",
  "submitted_at": "2026-11-26T10:00:00Z",
  "request_id": "req-example-001"
}
```

`Idempotency-Key` wajib untuk canonical POST jobs; 1–128 printable ASCII tanpa whitespace/control. Scope adalah principal + operation kind + key, bukan global antar-user. Hash payload mencakup normalized domains, effective timeout, TLS port dan parameter semantik lain. Replay key/payload sama mengembalikan job ID yang sama dengan current status; mismatch 409, tanpa mutasi baru. Key/job mapping tidak boleh kedaluwarsa selama job masih nonterminal; retention setelah terminal mengikuti state/migration policy yang dibakukan TDS. Role/policy tetap diperiksa saat replay, sehingga key tidak melewati revocation.

Untuk bulk, satu aggregate parent job memiliki child logical monitoring job per domain dan progress total/completed/failed. Parent dan seluruh child tersimpan pada ordinary table `jobs` yang sama, menggunakan `job_role=parent|standalone|child`, `parent_job_id`, `job_type` dan `source_kind`. Parent tidak menjalankan probe, tidak memiliki domain lease atau monitoring commit ledger. Status parent dihitung dari child dalam satu pembacaan database konsisten; tidak ada salinan status authoritative pada registry lain. Child ID diturunkan deterministik dari parent/domain normalized sehingga replay tidak membuat tree baru. Budget 20 detik berlaku **per logical domain check setelah worker mulai**, berbagi maksimum dua attempts per probe dan maksimum tiga redirect, tanpa reset clock pada retry/hop/fallback. Commit/fencing dapat memakai grace sampai lima detik setelah network deadline. Aggregate completion dapat melebihi 20 detik karena bounded queue; tidak boleh memulai semua domain tanpa concurrency limit. Nilai worker awal: delapan logical monitoring worker, maksimum 16 koneksi target aktif lintas pekerjaan monitoring/scanner; lease 45 detik dan heartbeat setiap 10 detik sesuai state design.

### Common durable registry dan admission

Semua accepted work yang dibaca melalui GET `/jobs/{job_id}` memakai satu ordinary table `jobs`: `job_type=monitoring|security|backup|report|alert_digest|alert_test`, `source_kind=manual|scheduled`, request owner, logical identity, accepted time, lease/fencing token, safe error dan result reference. `security` membawa subtype/profiles tervalidasi; WebShield blackbox adalah subtype `blackbox`, bukan registry job terpisah. Domain/generation/sequence/schedule fields nullable untuk job non-monitoring dan dibatasi type CHECK. Existing `scan_jobs` menjadi one-to-one extension keyed by job_id; report/backup menyimpan data hasil/file sendiri tanpa status authoritative duplikat. DTO `kind` memetakan job_type; subtype ditampilkan bila perlu.

Admission berlaku **atomik pada seluruh tree** sebelum202: global maksimum100 outstanding rows termasuk queued/running standalone, parent dan child. Batas manual20 menghitung **top-level submissions** saja, yakni standalone atau parent; child tidak dihitung sebagai top-level manual tambahan. Bulk50 menghabiskan51 global rows dan satu manual top-level slot; diterima hanya bila semua slot tersedia, selain itu429 tanpa sebagian job/child committed. Logical manual child aktif maksimum dua di dalam delapan total monitoring slots; scheduled work tidak di-starve. Satu parent subtree memakai owner dan idempotency identity top-level yang sama; replay identik menggunakan tree existing tanpa reservasi baru. Lebih dari50 domains422; tidak menjanjikan semua ukuran request yang valid pasti diterima saat kapasitas penuh.

### Read job

```json
{
  "job_id": "550e8400-e29b-41d4-a716-446655440000",
  "kind": "monitoring",
  "status": "completed",
  "progress": {"total": 2, "completed": 2, "failed": 0},
  "submitted_at": "2026-11-26T10:00:00Z",
  "finished_at": "2026-11-26T10:00:05Z",
  "results": [
    {"domain":"example.com","status":"completed","result_url":"/api/history?job_id=550e8400-e29b-41d4-a716-446655440010","error_code":null},
    {"domain":"example.org","status":"completed","result_url":"/api/history?job_id=550e8400-e29b-41d4-a716-446655440011","error_code":null}
  ],
  "request_id": "req-example-002"
}
```

Sample adalah aggregate job; single-domain job boleh menggunakan `result_url` tunggal. Result reference bersifat immutable untuk logical job yang selesai: optional filter UUID `job_id` ditambahkan pada GET `/history`, atau committed result disertakan pada authorized job detail. Jangan memakai latest-result URL sebagai satu-satunya job result reference karena check berikutnya dapat mengganti latest. Field `results` aggregate berisi `{domain,status,result_url,error_code}` yang dibatasi ukuran maksimum request. Parent status diturunkan dalam satu snapshot query dari semua children; parent tidak menyimpan status/lease duplicate. Semua completed→completed; semua cancelled→cancelled; mixed terminal failures/cancels→failed/PARTIAL_BATCH_FAILURE; ada running atau terminal+pending→running; semua pending→pending. Aggregate completed berarti semua child menghasilkan measurement committed, termasuk target down; jika ada child gagal orchestration/infrastruktur, parent failed dan hasil child yang sah tetap dapat dibaca. All-cancelled menghasilkan cancelled; partial cancelled/failed tidak dilaporkan completed tanpa penjelasan progress. States: pending/running/completed/failed/cancelled. Cancelled/failed disertai code aman dan timestamps; lease owner/fencing token, database payload secret, internal stack dan Telegram message raw tidak dibuka. Job summary tidak mengklaim exactly-once network execution; commit dedup/fencing menentukan durable result.

### Legacy monitoring adapters

- GET `/check/{domain}` tetap **admin-only**, membuat durable single-domain job. Adapter menunggu **maksimum 20 detik total dari request ingress**, mencakup antrean, eksekusi dan commit. Bila result committed dalam batas itu, respons 200 `DomainCheckResult` legacy. Bila belum, respons **202 JobAccepted**, bukan result kosong atau HTTP timeout palsu. Caller yang terputus tidak membatalkan accepted job. Idempotency-Key dianjurkan; bila tidak ada adapter membuat key unik per request, sehingga refresh GET dapat membuat logical check baru. Route diberi deprecation metadata dan `Cache-Control: no-store`.
- POST `/check/bulk` mengembalikan **202 aggregate JobAccepted**, tidak menunggu semua hasil atau mengembalikan BulkCheckResult palsu. Payload `{domains,timeout}` legacy diterjemahkan ke canonical; timeout maksimum 20. Consumer dipindah ke submit + polling dan mengambil hasil committed.
- POST `/monitor/trigger` mengembalikan 202 durable aggregate untuk domain eligible saat request diterima. Domain paused tidak ikut; response progress merefleksikan snapshot target yang benar-benar dijadwalkan. Route bukan `tokio::spawn` tanpa ledger.
- POST `/monitor/domains` mengembalikan 200 added/total hanya setelah domain dan metadata committed. Immediate check bila enabled ditulis sebagai durable job dalam transaksi terkait; optional `job_ids` dapat ditambahkan. Tidak fallback runtime-only bila DB gagal.
- DELETE domain default menghapus/nonaktifkan domain sesuai contract ledger dan menghentikan future scheduling, namun tidak menghapus histori. `purge_data=true` menjadi 202 administrative job terkontrol; UI harus membedakan removed dari purge completed.

Default HTTP health classification adalah `legacy_lt500` agar 4xx tetap online seperti baseline; admin dapat memilih policy `healthy_2xx3xx` secara eksplisit. HTTPS ketat merupakan default: tidak melakukan content fetch dengan TLS tidak terverifikasi atau fallback HTTP diam-diam. Admin opt-in fallback HTTP dicatat per target; certificate diagnostic terpisah tidak menjadikan content trusted. Canonical certificate validity memakai exact notAfter dan verification state; adapter legacy `SSL.valid` mempertahankan floor-days>0 bila contract parity memerlukannya.

Frontend `api.checkOne`, `api.getResults`, `api.triggerNow`, consumer bulk eksternal dan domain-management dialogs harus memahami 202/polling. GET latest/history adalah read view, bukan bukti pekerjaan baru selesai. Pembatalan UI polling tidak membatalkan pekerjaan durable.

## 5. Config dan metadata update semantics

Pengguna mengonfirmasi target internal/private memang diperlukan. Private target hanya diizinkan melalui allowlist administrator, bukan semua private CIDR diaktifkan. Nilai domain/CIDR/port aktual masih TBD; tidak ada nilai jaringan produksi yang diasumsikan. Administrator mengubah `settings.network_policy.private_target_allowlist` melalui config PATCH; setiap entry mempunyai `host` canonical exact, `cidrs`, `ports`, dan `schemes`, dengan seluruh syarat dalam satu entry wajib cocok. Bentuk dan batas field mengikuti network/security design; tidak menerima wildcard host tanpa keputusan policy eksplisit. Config revision/policy revision baru committed dahulu; revocation/narrowing membatalkan generation/ownership lama yang terdampak. Queued job mengambil current policy saat claim; setiap DNS/redirect/koneksi memvalidasi IP/port aktual. User tidak dapat mengubah allowlist atau membacanya sebagai config mentah. Metadata domain/result yang memang dapat dilihat user dalam organisasi tetap mengikuti izin existing; bukan alasan otomatis menyembunyikan semua private-target metadata.

GET `/config` tidak pernah mengembalikan bot token, signing key, password, agent key atau webhook secret. User mendapat nonsecret settings yang memang diperlukan UI. Admin boleh menerima boolean `secret_status` seperti `telegram_bot_token_configured`, bukan nilai asli atau reversible mask. Sensitive secret presence tidak perlu diberikan kepada role user. Respons error/log sama-sama disanitasi.

Canonical mutation memakai PATCH `/config`, admin-only, header `If-Match: "<revision>"` wajib; absent precondition 422, revision stale 409.

```json
{
  "settings": {"scheduler_interval": 60, "telegram_alerts_enabled": true},
  "secrets": {"telegram_bot_token": {"op": "set", "value": "<new-token>"}}
}
```

Secret removal harus eksplisit:

```json
{"secrets":{"telegram_bot_token":{"op":"clear"}}}
```

| Field/input | Canonical PATCH | Legacy PUT `/config` adapter |
|---|---|---|
| Field tidak ada | keep | keep untuk writable field; tidak reset ke default hanya karena Pydantic default |
| Nonsecret nullable setting = null | Clear hanya bila field schema menyatakan nullable | Sama; termasuk interval override pada domain metadata |
| Nonsecret nonnullable setting = null | 422 | 422 |
| Nonsecret string kosong | Valid hanya bagi field teks yang mengizinkannya; field target/enum/timing tetap divalidasi | Sama |
| Secret op:set + nonblank value | Set sesudah validation, tidak echo | Nonblank legacy secret field diterjemahkan menjadi set; admin-only |
| Secret null/kosong | 422; gunakan op:clear | keep, untuk kompatibilitas form lama yang tidak menerima secret asli |
| Secret placeholder seperti `***`/`<configured>` | 422; bukan credential | 422; tidak menulis literal mask ke DB |
| Secret op:clear | Hapus eksplisit, admin-only | Tidak tersedia lewat blank/null; consumer memakai canonical PATCH |
| Unknown field | 422 | 422; tidak menerima arbitrary server config blob |

Legacy PUT tetap menerima `{config:{...}}`; header If-Match dianjurkan dan frontend baru wajib mengirimkannya. Bila client lama tidak memiliki revision, adapter membaca revision pada ingress lalu memakai compare-and-swap saat commit; concurrent perubahan gagal 409, bukan overwrite silent.

Validate snapshot penuh, persist revision + settings + secret ops dalam transaksi, kemudian publish immutable runtime snapshot. Worker mencatat applied revision; response 200 mengembalikan hanya sanitized settings/revision. Bila commit gagal, runtime tidak berubah. Bila persist sukses tetapi runtime apply tidak dapat dikonfirmasi, 503 `CONFIG_APPLY_PENDING` menyebut revision yang sudah committed tanpa secret; caller membaca ulang state sebelum retry. Readiness/applied-revision metric menampakkan divergensi, bukan sukses palsu.

Domain metadata PUT memakai omitted=keep dan explicit null=clear untuk nullable field. `scan_interval_override:null` kembali mengikuti interval global; false untuk `in_use` benar-benar pause, bukan diperlakukan sebagai omitted. `is_active`, `in_use`, dan `is_public` memiliki makna yang dicatat dalam parity/state spec, tidak disatukan menjadi satu boolean.

## 6. Security job dan trigger existing lain

Canonical POST `/jobs/security` admin-only memakai idempotency dan 1–50 domain/admission-tree rule yang sama, `{domains:[...], profiles:["tls","headers","paths","ports"]}`. Profil dipilih dari allowlist server; tidak menerima arbitrary command/path list/port list dari user. Network admission, rate/concurrency dan deadline berlaku pada setiap probe. Target harus domain yang terdaftar/diizinkan; kesalahan policy tidak diterjemahkan menjadi HTTP 500.

GET `/security/{domain}` adalah **deprecated admin-only adapter** ke durable security job. Maksimum wait total 20 detik: 200 legacy result hanya sesudah commit, atau 202 JobAccepted. Consumer `api.securityScan` dipindah ke canonical POST. User tetap dapat GET `/security/{domain}/latest` dan state progress yang disanitasi sesuai read-view existing, tetapi tidak dapat memakai adapter untuk memicu scan.

POST `/security/scan-all` dan `/security/bulk-scan` menjadi 202 durable aggregate adapters. GET `/security/batch-status` menampilkan latest authorized batch summary; untuk consumer baru gunakan job ID, jangan global in-memory batch tunggal. POST `/security/clear-batch` hanya membersihkan pilihan/status tampilan setelah job terminal; tidak menghapus audit/job atau membatalkan running job diam-diam. Conflict running menghasilkan409.

POST alerts/test, ssl-digest/trigger, backup create, backup restore dan WebShield blackbox mengembalikan202 setelah job commit; GET `/jobs/{id}` melacak hasil. `/alerts/test` memakai configured credential reference saja; explicit nonblank token override pada payload legacy ditolak422 `UNSUPPORTED_SECRET_OVERRIDE`. Frontend menyimpan perubahan secret melalui config PATCH terlebih dahulu lalu memanggil test tanpa token. Token tidak ditempatkan dalam generic job JSON atau ephemeral secret store baru. Credential reference dan active destination tervalidasi saat worker claim; job tidak menyalin secret value.

Backup restore hanya diterima saat maintenance gate aktif, scheduler/sender berhenti, backup manifest/version/checksum lolos dan target restore diizinkan. Sebelum gate itu,409 MAINTENANCE_REQUIRED tanpa spawn restore. Upload stream dibatasi dan nama file dinormalisasi oleh registry backup; tidak menerima arbitrary filesystem path. Delete backup path tetap admin-only dan diaudit.

PDF/report read endpoints mempertahankan binary PDF, filename Content-Disposition dan filtering yang disepakati, dengan bounded range/output. POST WebShield report generate tetap synchronous read/compute bila memenuhi resource budget; bukan dianggap scan job. Besar data yang tidak dapat dilayani bounded harus ditolak eksplisit, bukan menghasilkan laporan lengkap palsu.

## 7. Agent v2, legacy v1 dan rules delivery

### Enrollment minimal

POST `/v2/webshield/agents`, admin JWT, body `{name,server_hostname,server_ip,watch_dirs}` tervalidasi. Server membuat agent UUID serta random API key; response201 `{agent_id,api_key}` sekali tampil, `Cache-Control:no-store`. Hanya key digest tersimpan; key tidak dapat diambil kembali melalui GET agents/config. Admin mengirimkan credential ke host agent melalui prosedur operasi yang aman; tidak ada self-registration agent dengan key lama atau mengirim seluruh config credential sebagai metadata.

Key mengizinkan heartbeat/result/rules untuk **identitas agent tersebut saja**, bukan rules CRUD atau registry admin. Revocation berlaku pada request berikutnya. Request dengan agent_id lain ditolak403; v2 payload tidak memerlukan agent_id karena berasal dari key.

### Heartbeat

POST `/v2/webshield/agents/heartbeat`, `X-API-Key`, body berikut:

```json
{"version":"0.1.0","watch_dirs":["/var/www/html"],"rule_version":3,"spool_pending":0}
```

Heartbeat capability metadata dapat menyatakan bounded list analyzer aktif (fim/yara/php_ast/ml) dan unsupported components; tidak mengklaim analyzer clean bila tidak tersedia. Version wajib nonblank; watch_dirs bounded list dengan root path policy. Omitted watch_dirs berarti keep; explicit [] berarti no directories only bila kebijakan agent mengizinkan; tidak terhapus karena default DTO. `rule_version`/`spool_pending` opsional, integer nonnegative. Unknown fields ditolak. Heartbeat server received-at dipakai untuk online state; client time tidak menggeser TTL. Response200 `{status:"ok",received_at:...,request_id:...}` sesudah commit.

### Event results dan ack

```json
{
  "event_id":"550e8400-e29b-41d4-a716-446655440001",
  "observed_at":"2026-11-26T10:00:00Z",
  "file_path":"/var/www/html/example.php",
  "file_hash":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
  "file_size":123,
  "risk_score":40,
  "risk_level":"medium",
  "threat_type":"suspicious_content",
  "yara_matches":[{"rule":"ExampleRule","namespace":"default","tags":[],"meta":{"severity":"medium"}}],
  "ast_findings":[],
  "entropy_score":4.1,
  "rule_version":3,
  "metadata":{}
}
```

POST `/v2/webshield/results` require event UUID, observed_at, file path, SHA-256 hash untuk file-content event, nonnegative file_size, score0–100 dan enum low/medium/high/critical yang konsisten. Explicit event type untuk deleted/unreadable/no-content event dibakukan sebelum agent fase9; jangan mengirim empty hash sebagai clean result. File payload/body/array size dibatasi; metadata allowlist, bukan arbitrary secret-bearing config.

Server menyimpan event dan dedup key `(agent_id,event_id)` serta payload hash dalam transaksi hasil/alert-outbox terkait. Respons201 `{event_id,result_id,status:"stored",received_at,request_id}` hanya setelah commit. Replay payload sama respons200 status `duplicate`, result_id sama; payload beda dengan event_id sama409 `EVENT_PAYLOAD_CONFLICT`. Client boleh menghapus spool item hanya sesudah ack ini, bukan berdasarkan keberhasilan menulis socket. Invalid event422 dan offline/503 tidak menghilangkan item spool. Detail event type, retention dan hash normalization mengikuti state spec.

### Rules sync

GET `/v2/webshield/rules/sync?version=<current-version>`, agent API key dengan rules-read scope. Respons200 `{version,sha256,rules:[{name,content}],request_id}` untuk manifest aktif yang berhasil divalidasi compile; Checksum adalah lowercase SHA-256 atas UTF-8 JSON object `{version,rules}`; keys diurutkan lexicographic pada setiap object, separators koma/titik-dua tanpa whitespace, Unicode ditulis UTF-8 literal tanpa normalisasi tambahan, rules diurutkan nama rule, setiap rule berisi hanya name/content dan content persis seperti publikasi termasuk newline. Nama duplikat ditolak. Contract fixture mempertahankan exact bytes ini; field sha256/request_id tidak ikut digest. Server tidak menerbitkan rule batch invalid sebagai aktif. `ETag` dari checksum; If-None-Match cocok →304 tanpa body, tidak mengubah rule version lokal. Rule size/count dibatasi dan client memverifikasi checksum serta compile sebelum atomic activation; compile gagal mempertahankan known-good batch dan melaporkan health failure. Version tidak menjanjikan compatibility YARA-X dengan yara-python; corpus compile parity wajib fase8/9.

### v1 compatibility limits

- POST `/v1/webshield/agents/register` tetap admin JWT dan sekali tampil key. API key agent tidak diberi izin enroll. Legacy auto-registration Python perlu consumer fix; tidak menghapus auth untuk membuatnya tampak bekerja.
- POST `/v1/webshield/agents/heartbeat` menerima body legacy id/status melalui adapter: id bila ada harus cocok dengan key, status input tidak mengalahkan server TTL; missing version/watch_dirs mempertahankan metadata. Explicit config dibatasi nonsecret allowlist, bukan entire config.
- POST `/v1/webshield/results` tetap adapter untuk payload field existing. Daftar `yara_matches` string dari agent Python dinormalisasi **eksplisit** menjadi `{rule:<name>}` dan ditandai `evidence_detail:"name_only_legacy"`; tidak mengarang meta/severity dari string. Dict payload tervalidasi diterima. Mixed/invalid member422. Server memberi result_id setelah commit, tetapi tanpa event_id client v1 tidak memiliki jaminan replay dedup; migrasi v2 wajib untuk durable offline delivery.
- Endpoint GET `/v1/webshield/rules/sync` tidak ada dalam baseline. Tidak dibuat unauthenticated/text endpoint untuk memenuhi client yang rusak; client rules sync dipindah ke v2 authenticated manifest. V1 rules CRUD tetap UI JWT admin untuk write/user untuk read.
- V1 registry/results/rules/dashboard/read/report routes tetap adapter dengan DTO compatibility dan pagination/caps; key tidak tampil pada listing.

## 8. Triage action dan quarantine

Canonical UI memakai PATCH `/v1/webshield/results/{result_id}/action`; frontend PUT `/results/{id}` yang salah harus diperbaiki, bukan dibuat alias mutasi tidak terdokumentasi. Allowed triage actions: `fp`, `whitelist`, `acknowledge`; actor/time/reason dan previous state diaudit. Nilai bebas tidak disimpan sebagai status.

`quarantine` dan `quarantined` ditolak409 `ACTION_NOT_AVAILABLE` sebelum agent command/ack workflow fase9 diuji. UI menampilkan fitur belum tersedia, bukan checkbox sukses. Rule/whitelist state tidak berarti file sudah dipindahkan. Ketika quarantine nyata tersedia kelak, desain command `requested/running/succeeded/failed`, hash verification dan acknowledgement dibuat terpisah; tidak diasumsikan selesai oleh API triage ini.

## 9. Health, metrics, webhook dan public surface

GET `/health/live` public →200 `{status:"alive"}` tanpa identitas host/user/config. GET `/health/ready` public →200 `{status:"ready"}` atau503 `{code:"NOT_READY",detail:"Service belum siap.",request_id:...}`; tidak mengembalikan SQL/database connection exception. GET `/health` JWT user/admin mempertahankan health summary yang dibutuhkan dashboard, tetapi infrastructure path/secret/debug detail tetap disanitasi. Detailed diagnostic metric dibatasi jaringan operasi; `/metrics` bukan public internet target walau handler baseline tanpa JWT.

POST `/alerts/telegram-webhook` tidak memakai JWT karena caller Telegram, tetapi **bukan anonymous command API**. Verifikasi `X-Telegram-Bot-Api-Secret-Token` constant-time terhadap secret server dan chat/user allowlist sebelum dispatch. Ini shared-secret header authentication, bukan klaim Telegram menyediakan signature HMAC. Unknown chat/user tidak memperoleh command side effect. Body/update size dibatasi; update_id dedup untuk retry. Token/key tidak dimasukkan ke URL log. `/check`/`pause`/`resume` hanya diaktifkan untuk principal command yang dipetakan admin; `/status` dapat dipetakan read-only. Mapping role eksplisit dan audit, bukan semua chat yang mengetahui bot dapat mengubah domain.

Webhook success200 `{ok:true}` hanya setelah authenticated update dan durable command/outbox yang diperlukan committed; processing async boleh setelah acceptance. Secret invalid401; allowed principal tidak punya izin403; webhook belum terkonfigurasi503. Unknown update yang valid dan tidak didukung di-ack200 sebagai ignored tanpa side effect, agar provider retry tidak menjadi infinite loop. Handler tidak mengirim data ke Telegram selama desain Fase1 ini.

## 10. Consumer migration dan pengujian kontrak

Definisi SLA/no-data mengikuti TDS: `uptime_pct` adalah known-sample ratio, denominator nol menjadi null; `availability_time_pct` dan `coverage_pct` merupakan field tambahan dengan makna terpisah. Period month/day menggunakan Asia/Jakarta→UTC half-open; gap/paused tidak diubah menjadi sehat. `checked_at` target mengacu logical observed_at saat claim sesuai state design, sedangkan `completed_at` menyimpan completion; perubahan timestamp ini merupakan intentional difference pada history/latest/report contract.

1. Contract fixture memuat success/error per endpoint, null/absent, order, timestamp, PDF filename/MIME dan role; intentional difference memakai ID CSV, bukan dinormalisasi hilang.
2. Client API mendapat cabang 202 submit/poll/result, idempotency key per user action, abort polling hanya lokal, dan refresh state dari server. Tombol tidak mengklaim check/backup selesai saat job baru pending.
3. Config UI tidak lagi membaca atau round-trip secret value; blank legacy input berarti keep, clear memakai action eksplisit admin.
4. WebShield client memperbaiki PATCH action dan menolak quarantine unavailable; agent Python registration/rules/result envelope dimigrasikan sebelum protocol v2 dipakai produksi.
5. GET latest/global read tetap user/admin seperti existing; pekerjaan baru admin-only. Job owner filters, account revocation dan agent-key scope mempunyai negative authorization tests.
6. Legacy adapter diuji dengan fixture Python yang sama, serta test queue+probe+commit melebihi wait20s →202 tanpa fake result; admission commit failure tidak pernah200/202 accepted; result commit failure sesudah accepted dapat berakhir job failed/recoverable, tanpa result200 palsu; replay key mismatch409.
7. Agent v2 contract tests mencakup duplicate event, payload conflict, revoked key, name-only v1 YARA conversion, checksum/invalid rules, missing heartbeat fields, secret redaction dan ack-after-commit.
8. Metadata deprecation diterbitkan melalui header `Deprecation`/`Link` yang valid menurut HTTP contract yang dipilih saat implementasi; tidak mengarang tanggal Sunset sebelum rollout/rollback window disepakati. Penghapusan adapter membutuhkan bukti consumer migration dan keputusan rilis terpisah.

Semua perubahan di dokumen ini merupakan **design choice**, bukan temuan bahwa target Rust telah mengimplementasikannya. Fase1 selesai setelah keterlacakan 69/69, konsistensi TDS/state/security design dan unknown operasional dicatat; tidak menjalankan app, mengubah source atau memulai fase2.
