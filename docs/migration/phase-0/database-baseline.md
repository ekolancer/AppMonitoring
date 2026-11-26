# Baseline Database NetWatch — Fase 0

> **Document Type:** Source-derived Database Baseline
> **Status:** Source inventory complete; live schema belum diverifikasi
> **Owner:** Pengembang NetWatch
> **Last Updated:** 2026-11-26
> **Related Documents:** [Indeks Fase 0](README.md), [Inventaris mesin](database-inventory.json), [Rencana implementasi](../implementation-plan.md)

## 1. Ruang lingkup dan identitas bukti

Baseline branch `master`, commit `8d7cb4aa9e36efadc8c7040c2f7b7cd7e2ef9701`. Pemeriksaan AST/text membaca model ORM (Object Relational Mapping), startup DDL (Data Definition Language), dan semua empat SQL migration. Tidak mengimpor aplikasi, menghubungi database, mengeksekusi DDL, atau membaca nilai secrets.

Ditemukan **15 tabel sumber** (14 model ORM + `backup_log` dari startup), **161 kolom** (155 ORM + 6 startup), **4 foreign key**, **13 deklarasi index eksplisit/column-index**, dua continuous aggregate, satu extension, satu hypertable bersyarat. Jumlah index tidak memasukkan index implisit primary key/unique constraint; status fisik di database belum diketahui.

`database-inventory.json` memuat tipe/nullable/default/index/FK setiap kolom, source line, SHA-256 source, semua field AppConfig, startup SQL, serta metadata TimescaleDB. Nilai default credential/sensitive config disunting. Semua fakta dokumen ini adalah **observasi statis source**; akibat migrasi adalah inferensi yang perlu rehearsal.

## 2. Inventaris tabel dan seluruh kolom

Konvensi: `PK` primary key, `UQ` unique, `IDX` index, `FK` foreign key. Nullable implicit berasal dari konvensi SQLAlchemy, bukan katalog live. Default `default=` pada ORM dieksekusi sisi Python, bukan SQL server default. `PG_UUID(as_uuid=True)` adalah deklarasi UUID PostgreSQL. `DateTime` tanpa argumen timezone menyatakan timestamp tanpa timezone; `DateTime(timezone=True)` menyatakan timestamp ber-timezone pada dialect PostgreSQL.

### `check_history`

Sumber: `backend/models.py:19`; model: `CheckHistoryDB`.

| Kolom | Tipe deklarasi | Nullable | Constraint/index | Default sisi Python / SQL | Bukti |
|---|---|---|---|---|---|
| `id` | `Integer` | tidak | PK | `—` | `backend/models.py:21` |
| `domain` | `String(255)` | tidak | IDX | `—` | `backend/models.py:22` |
| `checked_at` | `DateTime(timezone=True)` | tidak | IDX | `—` | `backend/models.py:23` |
| `http_online` | `Boolean` | ya | — | `—` | `backend/models.py:24` |
| `http_status_code` | `Integer` | ya | — | `—` | `backend/models.py:25` |
| `http_latency_ms` | `Float` | ya | — | `—` | `backend/models.py:26` |
| `http_version` | `String(20)` | ya | — | `—` | `backend/models.py:27` |
| `http_server` | `String(255)` | ya | — | `—` | `backend/models.py:28` |
| `http_content_type` | `String(100)` | ya | — | `—` | `backend/models.py:29` |
| `http_response_size` | `Integer` | ya | — | `—` | `backend/models.py:30` |
| `http_redirect_count` | `Integer` | ya | — | `—` | `backend/models.py:31` |
| `http_final_url` | `Text` | ya | — | `—` | `backend/models.py:32` |
| `http_note` | `Text` | ya | — | `—` | `backend/models.py:33` |
| `http_error` | `Text` | ya | — | `—` | `backend/models.py:34` |
| `ssl_valid` | `Boolean` | ya | — | `—` | `backend/models.py:35` |
| `ssl_subject` | `String(255)` | ya | — | `—` | `backend/models.py:36` |
| `ssl_issuer` | `String(255)` | ya | — | `—` | `backend/models.py:37` |
| `ssl_expiry_date` | `String(20)` | ya | — | `—` | `backend/models.py:38` |
| `ssl_issued_date` | `String(20)` | ya | — | `—` | `backend/models.py:39` |
| `ssl_days_remaining` | `Integer` | ya | — | `—` | `backend/models.py:40` |
| `ssl_tls_version` | `String(20)` | ya | — | `—` | `backend/models.py:41` |
| `ssl_cipher_suite` | `String(100)` | ya | — | `—` | `backend/models.py:42` |
| `ssl_grade` | `String(5)` | ya | — | `—` | `backend/models.py:43` |
| `ssl_wildcard` | `Boolean` | ya | — | `—` | `backend/models.py:44` |
| `ssl_self_signed` | `Boolean` | ya | — | `—` | `backend/models.py:45` |
| `ssl_verified` | `Boolean` | ya | — | `—` | `backend/models.py:46` |
| `ssl_note` | `Text` | ya | — | `—` | `backend/models.py:47` |
| `ssl_error` | `Text` | ya | — | `—` | `backend/models.py:48` |

Index deklaratif:
- `ix_check_history_domain_checked_at` (domain, checked_at) — `backend/models.py:52`
- `ix_check_history_domain` (domain) — `backend/models.py:22` (nama inferensi konvensi SQLAlchemy)
- `ix_check_history_checked_at` (checked_at) — `backend/models.py:23` (nama inferensi konvensi SQLAlchemy)

### `app_config`

Sumber: `backend/models.py:55`; model: `AppConfigDB`.

| Kolom | Tipe deklarasi | Nullable | Constraint/index | Default sisi Python / SQL | Bukti |
|---|---|---|---|---|---|
| `key` | `String(100)` | tidak | PK | `—` | `backend/models.py:57` |
| `value` | `Text` | tidak | — | `—` | `backend/models.py:58` |

### `monitored_domains`

Sumber: `backend/models.py:60`; model: `MonitoredDomainDB`.

| Kolom | Tipe deklarasi | Nullable | Constraint/index | Default sisi Python / SQL | Bukti |
|---|---|---|---|---|---|
| `domain` | `String(255)` | tidak | PK | `—` | `backend/models.py:62` |
| `added_at` | `DateTime` | tidak | — | `—` | `backend/models.py:63` |
| `tags` | `String(500)` | ya | — | `Python: ''` | `backend/models.py:64` |
| `unit_owner` | `String(255)` | ya | — | `—` | `backend/models.py:66` |
| `pic_name` | `String(255)` | ya | — | `—` | `backend/models.py:67` |
| `pic_contact` | `String(255)` | ya | — | `—` | `backend/models.py:68` |
| `description` | `Text` | ya | — | `—` | `backend/models.py:69` |
| `environment` | `String(50)` | ya | — | `—` | `backend/models.py:70` |
| `is_public` | `Boolean` | tidak | — | `Python: True` | `backend/models.py:71` |
| `is_active` | `Boolean` | tidak | — | `Python: True` | `backend/models.py:72` |
| `in_use` | `Boolean` | tidak | — | `Python: True` | `backend/models.py:73` |
| `service_type` | `String(100)` | ya | — | `—` | `backend/models.py:74` |
| `scan_interval_override` | `Integer` | ya | — | `—` | `backend/models.py:75` |
| `public_label` | `String(100)` | ya | — | `—` | `backend/models.py:76` |

### `incidents`

Sumber: `backend/models.py:79`; model: `IncidentDB`.

| Kolom | Tipe deklarasi | Nullable | Constraint/index | Default sisi Python / SQL | Bukti |
|---|---|---|---|---|---|
| `id` | `Integer` | tidak | PK | `—` | `backend/models.py:81` |
| `domain` | `String(255)` | tidak | IDX | `—` | `backend/models.py:82` |
| `started_at` | `DateTime(timezone=True)` | tidak | — | `—` | `backend/models.py:83` |
| `resolved_at` | `DateTime(timezone=True)` | ya | — | `—` | `backend/models.py:84` |
| `duration_secs` | `Integer` | ya | — | `—` | `backend/models.py:85` |
| `trigger_reason` | `String(500)` | ya | — | `—` | `backend/models.py:86` |
| `resolved` | `Boolean` | tidak | — | `Python: False` | `backend/models.py:87` |

Index deklaratif:
- `ix_incidents_domain_started` (domain, started_at) — `backend/models.py:90`
- `ix_incidents_domain` (domain) — `backend/models.py:82` (nama inferensi konvensi SQLAlchemy)

### `alert_state`

Sumber: `backend/models.py:94`; model: `AlertStateDB`.

| Kolom | Tipe deklarasi | Nullable | Constraint/index | Default sisi Python / SQL | Bukti |
|---|---|---|---|---|---|
| `domain` | `String(255)` | tidak | PK | `—` | `backend/models.py:96` |
| `last_alert_at` | `DateTime` | ya | — | `—` | `backend/models.py:97` |
| `last_status` | `String(20)` | ya | — | `—` | `backend/models.py:98` |
| `last_ssl_grade` | `String(5)` | ya | — | `—` | `backend/models.py:99` |
| `last_days_remain` | `Integer` | ya | — | `—` | `backend/models.py:100` |
| `alerted_offline` | `Boolean` | ya | — | `Python: False` | `backend/models.py:101` |
| `consecutive_failures` | `Integer` | ya | — | `Python: 0` | `backend/models.py:103` |
| `alerted_ssl_warn` | `Boolean` | ya | — | `Python: False` | `backend/models.py:105` |
| `alerted_ssl_crit` | `Boolean` | ya | — | `Python: False` | `backend/models.py:106` |
| `ssl_warn_last_date` | `Date` | ya | — | `—` | `backend/models.py:108` |
| `ssl_crit_last_date` | `Date` | ya | — | `—` | `backend/models.py:109` |
| `ssl_exp_last_date` | `Date` | ya | — | `—` | `backend/models.py:110` |
| `ssl_digest_last_date` | `Date` | ya | — | `—` | `backend/models.py:111` |
| `offline_since` | `DateTime` | ya | — | `—` | `backend/models.py:113` |
| `last_escalation_at` | `DateTime` | ya | — | `—` | `backend/models.py:114` |
| `last_escalation_step` | `Integer` | ya | — | `—` | `backend/models.py:115` |
| `latency_spike_last_at` | `DateTime` | ya | — | `—` | `backend/models.py:117` |
| `consecutive_anomalies` | `Integer` | ya | — | `Python: 0` | `backend/models.py:119` |
| `recovered_at` | `DateTime` | ya | — | `—` | `backend/models.py:120` |
| `status_change_count` | `Integer` | ya | — | `Python: 0` | `backend/models.py:122` |
| `flap_window_start` | `DateTime` | ya | — | `—` | `backend/models.py:123` |
| `flap_last_alert_at` | `DateTime` | ya | — | `—` | `backend/models.py:124` |
| `is_flapping` | `Boolean` | ya | — | `Python: False` | `backend/models.py:125` |
| `muted_until` | `DateTime` | ya | — | `—` | `backend/models.py:127` |
| `muted_until_resolved` | `Boolean` | ya | — | `Python: False` | `backend/models.py:129` |

### `alert_outbox`

Sumber: `backend/models.py:132`; model: `AlertOutboxDB`.

| Kolom | Tipe deklarasi | Nullable | Constraint/index | Default sisi Python / SQL | Bukti |
|---|---|---|---|---|---|
| `id` | `Integer` | tidak | PK | `—` | `backend/models.py:134` |
| `domain` | `String(255)` | tidak | IDX | `—` | `backend/models.py:135` |
| `payload` | `Text` | tidak | — | `—` | `backend/models.py:136` |
| `severity` | `String(20)` | tidak | — | `Python: 'info'` | `backend/models.py:137` |
| `event_type` | `String(20)` | ya | — | `—` | `backend/models.py:139` |
| `status` | `String(20)` | tidak | — | `Python: 'pending'` | `backend/models.py:140` |
| `attempts` | `Integer` | tidak | — | `Python: 0` | `backend/models.py:141` |
| `created_at` | `DateTime` | tidak | — | `Python: lambda: datetime.now(timezone.utc)` | `backend/models.py:142` |
| `sent_at` | `DateTime` | ya | — | `—` | `backend/models.py:143` |

Index deklaratif:
- `ix_alert_outbox_domain` (domain) — `backend/models.py:135` (nama inferensi konvensi SQLAlchemy)

### `users`

Sumber: `backend/models.py:146`; model: `UserDB`.

| Kolom | Tipe deklarasi | Nullable | Constraint/index | Default sisi Python / SQL | Bukti |
|---|---|---|---|---|---|
| `username` | `String(100)` | tidak | PK | `—` | `backend/models.py:148` |
| `password_hash` | `String(255)` | tidak | — | `—` | `backend/models.py:149` |
| `role` | `String(20)` | tidak | — | `Python: 'viewer'` | `backend/models.py:150` |
| `is_active` | `Boolean` | tidak | — | `Python: True` | `backend/models.py:151` |
| `created_at` | `DateTime` | ya | — | `—` | `backend/models.py:152` |
| `last_login_at` | `DateTime` | ya | — | `—` | `backend/models.py:153` |

### `security_scans`

Sumber: `backend/models.py:654`; model: `SecurityScanDB`.

| Kolom | Tipe deklarasi | Nullable | Constraint/index | Default sisi Python / SQL | Bukti |
|---|---|---|---|---|---|
| `id` | `Integer` | tidak | PK | `—` | `backend/models.py:656` |
| `domain` | `String(255)` | tidak | IDX | `—` | `backend/models.py:657` |
| `scanned_at` | `DateTime(timezone=True)` | tidak | — | `Python: lambda: datetime.now(timezone.utc)` | `backend/models.py:658` |
| `overall_score` | `Integer` | ya | — | `—` | `backend/models.py:660` |
| `overall_grade` | `String(2)` | ya | — | `—` | `backend/models.py:661` |
| `result_json` | `JSON` | tidak | — | `—` | `backend/models.py:662` |

Index deklaratif:
- `ix_security_scans_domain_scanned_at` (domain, scanned_at) — `backend/models.py:665`
- `ix_security_scans_domain` (domain) — `backend/models.py:657` (nama inferensi konvensi SQLAlchemy)

### `agents`

Sumber: `backend/models.py:669`; model: `AgentDB`.

| Kolom | Tipe deklarasi | Nullable | Constraint/index | Default sisi Python / SQL | Bukti |
|---|---|---|---|---|---|
| `id` | `PG_UUID(as_uuid=True)` | tidak | PK | `Python: uuid.uuid4` | `backend/models.py:671` |
| `name` | `String(255)` | tidak | — | `—` | `backend/models.py:672` |
| `server_hostname` | `String(255)` | ya | — | `—` | `backend/models.py:673` |
| `server_ip` | `String(45)` | ya | — | `—` | `backend/models.py:674` |
| `api_key_hash` | `String(64)` | tidak | UQ | `—` | `backend/models.py:675` |
| `watch_dirs` | `JSON` | ya | — | `—` | `backend/models.py:676` |
| `status` | `String(20)` | ya | — | `Python: 'offline'` | `backend/models.py:677` |
| `agent_version` | `String(20)` | ya | — | `—` | `backend/models.py:678` |
| `last_heartbeat` | `DateTime(timezone=True)` | ya | — | `—` | `backend/models.py:679` |
| `config` | `JSON` | ya | — | `—` | `backend/models.py:680` |
| `created_at` | `DateTime(timezone=True)` | ya | — | `Python: lambda: datetime.now(timezone.utc)` | `backend/models.py:681` |

### `scan_jobs`

Sumber: `backend/models.py:683`; model: `ScanJobDB`.

| Kolom | Tipe deklarasi | Nullable | Constraint/index | Default sisi Python / SQL | Bukti |
|---|---|---|---|---|---|
| `id` | `PG_UUID(as_uuid=True)` | tidak | PK | `Python: uuid.uuid4` | `backend/models.py:685` |
| `agent_id` | `PG_UUID(as_uuid=True)` | ya | IDX; FK agents.id {'ondelete': 'CASCADE'} | `—` | `backend/models.py:686` |
| `job_type` | `String(20)` | ya | — | `—` | `backend/models.py:687` |
| `status` | `String(20)` | ya | — | `Python: 'pending'` | `backend/models.py:688` |
| `started_at` | `DateTime(timezone=True)` | ya | — | `—` | `backend/models.py:689` |
| `finished_at` | `DateTime(timezone=True)` | ya | — | `—` | `backend/models.py:690` |
| `summary` | `JSON` | ya | — | `—` | `backend/models.py:691` |
| `created_at` | `DateTime(timezone=True)` | ya | — | `Python: lambda: datetime.now(timezone.utc)` | `backend/models.py:692` |

Index deklaratif:
- `ix_scan_jobs_agent_id` (agent_id) — `backend/models.py:686` (nama inferensi konvensi SQLAlchemy)

### `scan_results`

Sumber: `backend/models.py:694`; model: `ScanResultDB`.

| Kolom | Tipe deklarasi | Nullable | Constraint/index | Default sisi Python / SQL | Bukti |
|---|---|---|---|---|---|
| `id` | `PG_UUID(as_uuid=True)` | tidak | PK | `Python: uuid.uuid4` | `backend/models.py:696` |
| `agent_id` | `PG_UUID(as_uuid=True)` | ya | IDX; FK agents.id {'ondelete': 'CASCADE'} | `—` | `backend/models.py:697` |
| `file_path` | `Text` | tidak | — | `—` | `backend/models.py:698` |
| `file_hash` | `String(64)` | ya | — | `—` | `backend/models.py:699` |
| `file_size` | `Integer` | ya | — | `—` | `backend/models.py:700` |
| `risk_score` | `Integer` | ya | — | `—` | `backend/models.py:701` |
| `risk_level` | `String(10)` | ya | — | `—` | `backend/models.py:702` |
| `threat_type` | `String(50)` | ya | — | `—` | `backend/models.py:703` |
| `yara_matches` | `JSON` | ya | — | `—` | `backend/models.py:704` |
| `ast_findings` | `JSON` | ya | — | `—` | `backend/models.py:705` |
| `entropy_score` | `Float` | ya | — | `—` | `backend/models.py:706` |
| `ml_confidence` | `Float` | ya | — | `—` | `backend/models.py:707` |
| `metadata_json` | `JSON` | ya | — | `—` | `backend/models.py:708` |
| `status` | `String(20)` | ya | — | `Python: 'pending'` | `backend/models.py:709` |
| `scanned_at` | `DateTime(timezone=True)` | ya | — | `Python: lambda: datetime.now(timezone.utc)` | `backend/models.py:710` |

Index deklaratif:
- `ix_scan_results_agent_id` (agent_id) — `backend/models.py:697` (nama inferensi konvensi SQLAlchemy)

### `yara_rules`

Sumber: `backend/models.py:712`; model: `YaraRuleDB`.

| Kolom | Tipe deklarasi | Nullable | Constraint/index | Default sisi Python / SQL | Bukti |
|---|---|---|---|---|---|
| `id` | `PG_UUID(as_uuid=True)` | tidak | PK | `Python: uuid.uuid4` | `backend/models.py:714` |
| `name` | `String(255)` | tidak | UQ | `—` | `backend/models.py:715` |
| `content` | `Text` | tidak | — | `—` | `backend/models.py:716` |
| `category` | `String(50)` | ya | — | `—` | `backend/models.py:717` |
| `is_active` | `Boolean` | ya | — | `Python: True` | `backend/models.py:718` |
| `version` | `Integer` | ya | — | `Python: 1` | `backend/models.py:719` |
| `created_by` | `String(100)` | ya | — | `—` | `backend/models.py:720` |
| `created_at` | `DateTime(timezone=True)` | ya | — | `Python: lambda: datetime.now(timezone.utc)` | `backend/models.py:721` |
| `updated_at` | `DateTime(timezone=True)` | ya | — | `Python: lambda: datetime.now(timezone.utc)` | `backend/models.py:722` |

### `file_baselines`

Sumber: `backend/models.py:724`; model: `FileBaselineDB`.

| Kolom | Tipe deklarasi | Nullable | Constraint/index | Default sisi Python / SQL | Bukti |
|---|---|---|---|---|---|
| `id` | `PG_UUID(as_uuid=True)` | tidak | PK | `Python: uuid.uuid4` | `backend/models.py:726` |
| `agent_id` | `PG_UUID(as_uuid=True)` | ya | IDX; FK agents.id {'ondelete': 'CASCADE'} | `—` | `backend/models.py:727` |
| `file_path` | `Text` | tidak | — | `—` | `backend/models.py:728` |
| `file_hash` | `String(64)` | tidak | — | `—` | `backend/models.py:729` |
| `file_size` | `Integer` | ya | — | `—` | `backend/models.py:730` |
| `last_seen_clean` | `DateTime(timezone=True)` | ya | — | `Python: lambda: datetime.now(timezone.utc)` | `backend/models.py:731` |

Index deklaratif:
- `ix_file_baselines_agent_path` (agent_id, file_path) UNIQUE — `backend/models.py:734`
- `ix_file_baselines_agent_id` (agent_id) — `backend/models.py:727` (nama inferensi konvensi SQLAlchemy)

### `alerts_webshield`

Sumber: `backend/models.py:737`; model: `AlertWebShieldDB`.

| Kolom | Tipe deklarasi | Nullable | Constraint/index | Default sisi Python / SQL | Bukti |
|---|---|---|---|---|---|
| `id` | `PG_UUID(as_uuid=True)` | tidak | PK | `Python: uuid.uuid4` | `backend/models.py:739` |
| `scan_result_id` | `PG_UUID(as_uuid=True)` | ya | IDX; FK scan_results.id {'ondelete': 'CASCADE'} | `—` | `backend/models.py:740` |
| `level` | `String(10)` | tidak | — | `—` | `backend/models.py:741` |
| `message` | `Text` | ya | — | `—` | `backend/models.py:742` |
| `notified_via` | `JSON` | ya | — | `—` | `backend/models.py:743` |
| `notified_at` | `DateTime(timezone=True)` | ya | — | `Python: lambda: datetime.now(timezone.utc)` | `backend/models.py:744` |
| `acknowledged` | `Boolean` | ya | — | `Python: False` | `backend/models.py:745` |
| `acknowledged_by` | `String(100)` | ya | — | `—` | `backend/models.py:746` |
| `acknowledged_at` | `DateTime(timezone=True)` | ya | — | `—` | `backend/models.py:747` |

Index deklaratif:
- `ix_alerts_webshield_scan_result_id` (scan_result_id) — `backend/models.py:740` (nama inferensi konvensi SQLAlchemy)

### `backup_log`

Sumber: `backend/main.py:195`; model: `startup SQL only`.

| Kolom | Tipe deklarasi | Nullable | Constraint/index | Default sisi Python / SQL | Bukti |
|---|---|---|---|---|---|
| `id` | `SERIAL` | tidak | PK | `—` | `backend/main.py:195` |
| `filename` | `TEXT` | tidak | UQ | `—` | `backend/main.py:195` |
| `size_bytes` | `INTEGER` | ya | — | `—` | `backend/main.py:195` |
| `status` | `VARCHAR(20)` | ya | — | `—` | `backend/main.py:195` |
| `error` | `TEXT` | ya | — | `—` | `backend/main.py:195` |
| `created_at` | `TIMESTAMPTZ` | tidak | — | `SQL: NOW()` | `backend/main.py:195` |

## 3. Jalur pembentukan schema dan urutan sumber

1. `backend/models.py:180–183`: `Base.metadata.create_all(engine)` membuat tabel/index model yang belum ada, kemudian `_migrate_schema()` menjalankan daftar ADD COLUMN satu per satu. Tidak ada ledger version migration di jalur ini.
2. `backend/models.py:192–245`: 28 deklarasi ADD COLUMN dan satu perbaikan tipe DATE. Setiap statement commit sendiri; kegagalan ditangkap/rollback, sehingga startup tidak membuktikan semua perubahan berhasil. Elemen keempat tuple `_MIGRATIONS` tidak dipakai untuk UPDATE backfill eksplisit.
3. `backend/main.py:103–104` memanggil `init_db()` lalu `_init_extra_tables()`; `backend/main.py:192–268` membuat `backup_log`, mengulang sebagian ADD COLUMN alert, lalu migrasi timestamp incident bersyarat.
4. `backend/migrations/run_all.sh`: default hanya menjalankan 002, 003, 004; `001_timescaledb.sql` baru dimasukkan dengan `--with-timescaledb`. Runner bisa memilih service DB prod berdasarkan container yang berjalan. **Jangan jalankan runner ini untuk baseline lokal tanpa target disposable eksplisit.**
5. `001_timescaledb.sql` memerlukan tabel check_history sudah ada. Migrasi mengubah PK dan memindahkan data, membuat aggregate/policy dan backfill; bukan migrasi ringan yang cukup disimpulkan aman dari label idempotent.

### Deklarasi ADD COLUMN pada model

| Tabel | Kolom | Deklarasi SQL | Bukti |
|---|---|---|---|
| `alert_state` | `ssl_digest_last_date` | `DATE` | `backend/models.py:193` |
| `alert_state` | `consecutive_failures` | `INTEGER DEFAULT 0` | `backend/models.py:194` |
| `alert_state` | `consecutive_anomalies` | `INTEGER DEFAULT 0` | `backend/models.py:195` |
| `alert_state` | `recovered_at` | `TIMESTAMP WITH TIME ZONE` | `backend/models.py:196` |
| `alert_state` | `status_change_count` | `INTEGER DEFAULT 0` | `backend/models.py:197` |
| `alert_state` | `flap_window_start` | `TIMESTAMP WITH TIME ZONE` | `backend/models.py:198` |
| `alert_state` | `flap_last_alert_at` | `TIMESTAMP WITH TIME ZONE` | `backend/models.py:199` |
| `alert_state` | `is_flapping` | `BOOLEAN DEFAULT FALSE` | `backend/models.py:200` |
| `alert_state` | `muted_until` | `TIMESTAMP WITH TIME ZONE` | `backend/models.py:201` |
| `alert_state` | `muted_until_resolved` | `BOOLEAN DEFAULT FALSE` | `backend/models.py:202` |
| `alert_state` | `offline_since` | `TIMESTAMP WITH TIME ZONE` | `backend/models.py:203` |
| `alert_state` | `last_escalation_at` | `TIMESTAMP WITH TIME ZONE` | `backend/models.py:204` |
| `alert_state` | `last_escalation_step` | `INTEGER` | `backend/models.py:205` |
| `alert_state` | `latency_spike_last_at` | `TIMESTAMP WITH TIME ZONE` | `backend/models.py:206` |
| `alert_outbox` | `event_type` | `VARCHAR(50)` | `backend/models.py:208` |
| `alert_outbox` | `attempts` | `INTEGER DEFAULT 0` | `backend/models.py:209` |
| `alert_outbox` | `sent_at` | `TIMESTAMP WITH TIME ZONE` | `backend/models.py:210` |
| `monitored_domains` | `unit_owner` | `VARCHAR(255)` | `backend/models.py:212` |
| `monitored_domains` | `pic_name` | `VARCHAR(255)` | `backend/models.py:213` |
| `monitored_domains` | `pic_contact` | `VARCHAR(255)` | `backend/models.py:214` |
| `monitored_domains` | `description` | `TEXT` | `backend/models.py:215` |
| `monitored_domains` | `environment` | `VARCHAR(50)` | `backend/models.py:216` |
| `monitored_domains` | `is_public` | `BOOLEAN DEFAULT TRUE` | `backend/models.py:217` |
| `monitored_domains` | `is_active` | `BOOLEAN DEFAULT TRUE` | `backend/models.py:218` |
| `monitored_domains` | `in_use` | `BOOLEAN DEFAULT TRUE` | `backend/models.py:219` |
| `monitored_domains` | `scan_interval_override` | `INTEGER` | `backend/models.py:220` |
| `monitored_domains` | `public_label` | `VARCHAR(100)` | `backend/models.py:221` |
| `monitored_domains` | `service_type` | `VARCHAR(100)` | `backend/models.py:222` |

### SQL migration terpisah

| File | Perubahan | Kondisi/risko |
|---|---|---|
| `001_timescaledb.sql` | Extension, PK `(id, checked_at)`, hypertable, aggregate, compression, retention, backfill | Opsional; rewriting/locking dan retensi data; butuh snapshot dan rehearsal |
| `002_add_in_use.sql:4–5` | `monitored_domains.in_use BOOLEAN NOT NULL DEFAULT TRUE` | Bisa berbeda nullable dengan ADD COLUMN startup model |
| `003_add_public_label.sql:2–3` | `monitored_domains.public_label VARCHAR(100)` | Jika sudah ada, tipe tidak dikoreksi |
| `004_add_service_type.sql:4–5` | `monitored_domains.service_type VARCHAR(100)` | Jika sudah ada, tipe tidak dikoreksi |

## 4. TimescaleDB dan data turunan

| Objek | Definisi source | Bukti |
|---|---|---|
| Extension | `timescaledb` | `001_timescaledb.sql:25` |
| Hypertable | `check_history`, partition `checked_at`, chunk 1 hari, `migrate_data=TRUE` | `001_timescaledb.sql:29–47` |
| PK setelah migrasi | `(id, checked_at)` menggantikan `(id)` | `001_timescaledb.sql:37–38` |
| `check_history_hourly` | `domain`, bucket 1 jam, total, online, avg_ms, max_ms, min_ms; dari raw | `001_timescaledb.sql:54–66` |
| `check_history_daily` | Kolom sama, bucket 1 hari; dari raw langsung | `001_timescaledb.sql:69–81` |
| Real-time aggregation | `materialized_only=false` pada kedua view | `001_timescaledb.sql:89–90` |
| Hourly refresh | start offset 3 hari, end offset 1 jam, tiap 1 jam | `001_timescaledb.sql:93–97` |
| Daily refresh | start offset 7 hari, end offset 1 jam, tiap 6 jam | `001_timescaledb.sql:99–103` |
| Compression | Raw >7 hari, segment by domain, order checked_at DESC | `001_timescaledb.sql:106–112` |
| Retention raw/hourly/daily | 90 hari / 2 tahun / tanpa policy retention | `001_timescaledb.sql:118–120` |
| Backfill awal | Refresh kedua aggregate dari NULL sampai NULL | `001_timescaledb.sql:124–125` |

Semua objek di atas **kondisional pada migrasi pernah berhasil dijalankan**. Bucket `time_bucket` tidak memasukkan parameter timezone pada SQL. Jangan mengasumsikan daily aggregate berarti hari kalender WIB; kesesuaian dengan SLA periode lokal perlu diuji. Jangan menyalin tabel internal `_timescaledb_*` lewat importer row-by-row; pilih dump/restore compatible extension atau pembangunan ulang aggregate yang direhearsal.

## 5. Konfigurasi bukan kolom per setting

`app_config` hanya mempunyai `key` dan `value`. `save_config()` (`backend/models.py:258–265`) menulis satu baris per field AppConfig dengan `json.dumps`. `load_config()` (`:267–279`) mem-parse JSON per baris, mengabaikan JSON rusak, menggabungkan default, lalu memvalidasi. Terdapat **52 field AppConfig deklaratif**; semuanya ada pada JSON inventaris, bukan kolom tambahan tabel.

Risiko: perubahan nama/type/default setting dapat mengubah perilaku setelah import; string JSON harus tetap string, boolean tetap boolean dan port configuration tetap array object. Token Telegram dan identitas chat masuk key/value yang sama; importer harus memisahkan konfigurasi operasional dari credential aktif. Field `security_scan_ports` berisi `PortConfig`, bukan integer saja; startup `main.py:117–121` mempunyai compatibility conversion integer→object.

## 6. Drift dan konflik yang harus diverifikasi

| ID | Observasi source | Dampak inferensi | Validasi berikutnya |
|---|---|---|
| DB-01 | `check_history.id` PK ORM tunggal vs PK composite opsional Timescale | Importer/idempotency key tidak boleh mengasumsikan constraint sama pada semua deployment | Schema dump + hypertable catalog |
| DB-02 | `alert_state.recovered_at`, flap timestamps dan mute fields: ORM DateTime naive, ADD COLUMN models TIMESTAMPTZ, main sebagian TIMESTAMP | Schema bergantung jalur pembuatan dan umur deployment; penambahan IF NOT EXISTS tidak memperbaiki tipe existing | Bandingkan per kolom information_schema; jangan cast timezone global |
| DB-03 | `alert_outbox.event_type`: ORM/main VARCHAR(20), models migration VARCHAR(50) | Kapasitas field fisik bervariasi | Catalog dan sampel panjang tanpa mencetak payload |
| DB-04 | Boolean domain `is_public/is_active/in_use`: ORM NOT NULL + Python default; models ADD COLUMN memakai DEFAULT tanpa NOT NULL; migration 002 in_use memakai NOT NULL | Legacy NULL mungkin tetap ada; constraint target perlu cleanup/reconciliation eksplisit | Count NULL, default, constraint per kolom |
| DB-05 | Users role ORM default viewer/comment admin-operator-viewer; auth Role hanya admin/user (`auth.py:29–31`) | Role legacy dapat tidak valid pada validator auth/Rust | Inventaris role distinct dari salinan data; mapping disepakati |
| DB-06 | Incident legacy conversion mengasumsikan timestamp naive adalah wall-clock Asia/Jakarta; sla `_as_utc` menganggap naive UTC | Reimport dengan konversi salah dapat menggeser 7 jam atau konversi dua kali | Catat physical type + sample known event/time source; jangan menebak |
| DB-07 | App default `history_retention_days=30`; Timescale retention raw 90 hari; komentar migration meminta app retention=0 | App cleanup dapat menghapus raw lebih awal dari policy; backfill/aggregate behavior perlu dicek | Konfigurasi tersanitasi + policy jobs/history |
| DB-08 | Tidak ada FK domain pada history/incidents/alert tables dalam source | Data domain yang dihapus/orphan mungkin sengaja dipertahankan | Kebijakan purge + count orphan sebelum constraints baru |
| DB-09 | Tidak ada constraint enum/range pada status/role/score di model DB | Import bisa membawa nilai yang tidak dikenal tipe Rust | Distinct/status/range validation; unknown diekspor ke reconciliation report |
| DB-10 | `backup_log` tidak ada model ORM dan bisa berbeda karena legacy ALTER filename nullable | Hanya mengekspor model akan kehilangan log backup; UNIQUE menerima beberapa NULL | Catalog backup_log + import policy log |

## 7. Strategi union dan urutan import yang diusulkan

Ini rancangan fase berikutnya, bukan operasi yang sudah dilakukan:

1. Ambil schema-only dump dari **salinan DB** plus versi PostgreSQL/Timescale, daftar extension, hypertable, aggregate, index, constraints, sequence, policies. Tidak perlu membagikan credential atau payload privat.
2. Bandingkan katalog dengan manifest source; pilih baseline aktual per versi lalu migration SQLx versioned. Tetap simpan semua drift sebagai decision record.
3. Snapshot data harus quiescent/consistent. Load parent `agents`, kemudian `scan_jobs`, `scan_results`, `file_baselines`; `alerts_webshield` setelah `scan_results`. `yara_rules`/users/config/domain/history/incident/security/outbox/backup_log tidak punya FK domain deklaratif, tetapi operasional domain/config/auth harus siap sebelum worker dibuka.
4. Preserve UUID dan integer ID; reset sequence integer pada check_history, incidents, alert_outbox, security_scans dan backup_log setelah import. Serial/sequence names aktual ditanyakan ke katalog, bukan ditebak.
5. Validasi counts, PK uniqueness (termasuk composite hypertable), FK, NULL/default, max string length, JSON parsability, timestamps dan role/status distinct. Data gagal tidak dibuang diam-diam.
6. `users.password_hash` adalah bcrypt melalui auth saat ini; Argon2id target memerlukan verifier compatible atau rehash ditunda selama rollback window. Hash tidak dapat dikonversi offline tanpa password plaintext.
7. `agents.api_key_hash` adalah SHA-256 hex dari API key (`webshield.py:83–86`, `:95–103`), bukan key plaintext; mempertahankan hash tidak memulihkan key. Onboarding/rotasi/revocation diputuskan pada protokol target.
8. `alert_outbox` payload dapat mengandung teks/user-target information dan state sent/pending/failed; jangan replay sent. Hentikan sender lama sebelum memindah pending, tandai status pengiriman ambigu.
9. Watch_dirs/config/result_json/yara_matches/ast_findings/metadata_json/notified_via adalah JSON model yang belum dijamin bentuknya oleh DB. Versi protokol dan validasi payload harus eksplisit.
10. Aggregate/retention/compression dibangun atau direstore sesuai versi target dengan worker disabled. Reconcile SLA/report terbaru serta periode historis sebelum writer dibuka.

## 8. Pemeriksaan yang belum tersedia dan batas G0

- Tidak ada salinan schema/dump DB aktif yang diberikan/diperiksa; semua status objek fisik, data counts, extension installed/running, index names dan sukses migrasi belum diketahui.
- Tidak ada DB row yang dibaca; tidak ada klaim data bersih, retention benar, constraint enforce atau restore berhasil.
- SHA-256 di inventaris mengikat source yang diperiksa, bukan identitas database atau runtime.
- `default=lambda datetime.now(timezone.utc)` bersama DateTime naive tidak membuktikan timezone stored; driver/dialect/timezone session perlu diuji.
- Inventory source lengkap dapat dipakai untuk G0 dengan unknown tercatat; katalog live/snapshot harus direkonsiliasi sebelum baseline schema final dan importer fase 3.

## 9. Manifest source

| File | SHA-256 |
|---|---|
| `backend/models.py` | `46b9fd885ce3c0e4e643c9b236f066726347a18e24c57a51e387422c426cc00f` |
| `backend/main.py` | `1e67ebfc4bd778fd2d719b70f82801b50d57fa0d3ff4f2a1853074edc111121f` |
| `backend/migrations/001_timescaledb.sql` | `a08f92b83d98bcdf3937115d2bd0bf3ec0a8740a10433d8c9279644c98de9686` |
| `backend/migrations/002_add_in_use.sql` | `659709eaebb6742a79e78b9f21c19ac7526686a0b83d785230efb38848f73303` |
| `backend/migrations/003_add_public_label.sql` | `6e4969f2b08a33627cc1879769635cd7d7e1be8382d48863e41733676ebfdbe2` |
| `backend/migrations/004_add_service_type.sql` | `2f8aa93d9923b8542391da3449f8124424cb1752c20e77385b7f8b5900f82f54` |
| `backend/migrations/run_all.sh` | `dd5185031867a99d7ce34c1860e5d3a3a2e38d63a604c4221383805cc1fb9709` |
