# Baseline NetWatch WebShield Agent

> **Document Type:** Phase 0 Source and Protocol Inventory
> **Status:** Source inventory complete; runtime compatibility unverified
> **Owner:** Pengembang NetWatch
> **Last Updated:** 2026-11-26
> **Related Documents:** [Endpoint inventory](endpoint-inventory.csv), [API baseline](api-contract.yaml), [Rencana implementasi](../implementation-plan.md)

## 1. Identitas target dan batas bukti

Source agent diberikan pengguna melalui `git@github.com:ekolancer/NetWatch-Agent.git` dan diklon untuk pemeriksaan ke `/private/tmp/netwatch-phase0-agent`. Repository target analisis ini adalah **NetWatch-Agent**, terpisah dari repository hub NetWatch.

| Item | Observasi |
|---|---|
| Commit | `f5fb569fdbd4e5c84e73a9797ac4f0c05b03d63f` |
| Commit date | 2026-04-20, dari Git metadata |
| Commit subject | Refactor Yara Rules Sync |
| Working tree | Bersih saat diperiksa |
| Tracked inventory | 23 file; 16 file Python; satu file berisi tiga YARA rules |
| Agent version | 0.1.0 di `setup.py` dan `wsd_agent/__init__.py` |
| Project instructions | Tidak ada `AGENTS.md` ditemukan dalam pencarian bounded repository clone |
| Metode | Source read dan Python AST parse; tidak import/menjalankan aplikasi agent |
| Tidak dilakukan | Install dependency, hub/agent network request, compile YARA, load model pickle, build package, perubahan source, scanning filesystem target nyata |

Pernyataan sebelumnya bahwa source agent belum ditemukan berlaku pada inventaris **repo hub lokal saja**. Setelah repo eksternal ini disediakan, implementasi Python agent terkonfirmasi tersedia. Ketersediaan source tidak membuktikan semua workflow berhasil atau kompatibel dengan hub yang diperiksa.

REA skill mengarahkan complete source repository ke alat source biasa. Identitas dan hash dalam dokumen ini adalah bukti Git/SHA-256/source, **bukan REA Evidence record atau bukti runtime**. Tidak ada Evidence ID REA yang dibuat atau diklaim.

## 2. Konteks kapasitas dari pengguna

Pengguna menetapkan 50 domain, interval monitoring satu menit, server 2 vCPU, RAM 4 GB, storage 100 GB dan downtime maksimum 24 jam. Nilai ini adalah requirement dari pengguna, bukan hasil benchmark agent. Jumlah host agent, file per host, laju perubahan file, ukuran file maksimum, jenis filesystem, dan budget agent pada server target belum diberikan. RPO (batas kehilangan data yang diterima) belum ditentukan; downtime maksimum tidak berarti kehilangan data 24 jam diizinkan.

## 3. Stack dan entry point aktual

| Area | Source / perilaku |
|---|---|
| Bahasa/package | Python, setuptools `find_packages`; `wsd-agent=wsd_agent.cli:main` di `setup.py:3–26` |
| Dependencies | pyyaml, httpx, watchdog, yara-python, pydantic, pydantic-settings, phply, scikit-learn, joblib, beautifulsoup4; tidak dipin di `requirements.txt`/`setup.py` |
| Runtime version | README menyebut Python 3.9+; setup classifier menyebut 3.12; tidak ada `python_requires` untuk menegaskan compatibility |
| Config | Pydantic `AgentConfig`, YAML `safe_load`/`safe_dump`; pencarian `/etc/wsd-agent`, home user, CWD; `config.py:7–12,35–42,59–85` |
| Lifecycle CLI | `init`, `start`, `scan`; `cli.py:208–244` |
| Daemon start | Config → identity check → watchdog observer → scheduled scan task + rules sync task → heartbeat loop; `cli.py:77–128` |
| Shutdown | Finally cancels tasks dan stops/joins observer; outstanding tasks/futures tidak di-await sebagai drain di block ini; `cli.py:123–128`, `watcher.py:71–75,85–88` |
| Target OS | Metadata memakai modul `pwd`; README memberi Linux production, macOS development. Dukungan Windows tidak dibuktikan |

## 4. Inventaris fitur source

| ID | Fitur | Observasi dan lokasi | Status bukti |
|---|---|---|---|
| AG-F01 | Inisialisasi manual / otomatis | CLI menerima dashboard URL, API key, optional agent ID, watch directories; copy rules lalu save config; `cli.py:25–70` | Implementasi ada; auto registration berbeda dari auth hub |
| AG-F02 | Realtime filesystem watch | Watchdog recursive observer, `on_created` dan `on_modified`; filter PHP extensions dan `.htaccess`; `watcher.py:12–42,79–83` | Source confirmed; move/delete handler tidak dideklarasikan |
| AG-F03 | Full scan | `os.walk`, filter PHP/`.htaccess`, scanner berurutan, hanya positive-score result disimpan ke list; `full_scanner.py:25–69` | Source confirmed; tidak ada cap jumlah result/ukuran file di fungsi ini |
| AG-F04 | Jadwal full scan | Local `datetime.now`, default jam 02:00; synchronous crawl dalam async loop; `cli.py:145–173`, `config.py:41` | Implementasi ada, belum runtime |
| AG-F05 | SHA-256 integrity | Hash blok 4096 byte; baseline JSON di config directory; baseline baru atau berubah langsung diganti; `integrity.py:10–71` | Source confirmed; baseline 'last observed', bukan approval clean |
| AG-F06 | YARA | Compile file `.yar`, fallback bundled rules, match file, reload dari text hub; `scanner/yara_engine.py:13–98` | Source confirmed, engine/rule execution belum diuji |
| AG-F07 | PHP AST | phply parser, Eval/function signatures, recursive AST walk; syntax/other error menjadi finding kosong; `scanner/ast_analyzer.py:9–103` | Source confirmed, kualitas deteksi belum diukur |
| AG-F08 | Entropy dan metadata | Shannon entropy dari seluruh isi file; permission/owner/timestamps; `scanner/entropy.py:8–38`, `scanner/metadata.py:9–61` | Source confirmed; error menjadi 0/empty output |
| AG-F09 | Scoring | YARA hingga 40, AST hingga 30, entropy hingga 15, metadata/FIM hingga 15, cap 100; threshold 40/60/80; `risk_scorer.py:29–37,64–147` | Source confirmed; bukan validasi akurasi |
| AG-F10 | ML hook | Optional sklearn import; joblib load RF/isolation models; dummy-model training helper; `scanner/ml_classifier.py:9–44,68–134` | Loader/scaffold ada; tidak ada model `.pkl` tracked atau pemanggilan trainer ditemukan |
| AG-F11 | Reporting | Heartbeat, single/batch findings POST, attempts boolean/count; `api_client.py:63–144` | Source confirmed; contract mismatch dicatat di bawah |
| AG-F12 | Rules sync | Fetch setiap 300 detik dan tulis `hub_rules.yar`, reload; `cli.py:131–142`, `api_client.py:150–165`, `yara_engine.py:80–98` | Client ada, hub endpoint yang diminta tidak ditemukan |
| AG-F13 | Blackbox helper | HTTP HTML scan hidden iframe, keyword, outbound link, JS redirect; `scanner/blackbox.py:12–111` | Class ada, tidak ditemukan consumer di CLI/scorer/watch flow dalam repo ini |
| AG-F14 | Quarantine / remote commands / ack | Tidak ada polling/transport command, pemindahan file quarantine atau execution ack ditemukan dalam 23 tracked file | Bounded source absence; tidak menyatakan deployment eksternal pasti tidak memilikinya |

Watcher dan full scan hanya mengirim `risk_score > 0`. FIM menganggap file baru sebagai event dan memberi tambahan score melalui scorer, sehingga 'positive' tidak sama dengan malware terkonfirmasi (`integrity.py:59–69`, `risk_scorer.py:110–113`, `watcher.py:64`, `api_client.py:139–142`).

## 5. Kompatibilitas protocol terhadap hub NetWatch

Path agent berikut selalu menambahkan `/api/v1/webshield` ke `dashboard_url`. Pada hub yang diperiksa, backend route adalah `/v1/webshield`, sedangkan Nginx/Vite menghapus `/api` dari request browser/proxy. Oleh sebab itu dashboard URL yang benar pada client existing adalah origin proxy, bukan direct backend URL atau URL yang sudah berakhiran `/api`.

| ID | Area | Agent existing | Hub existing | Hasil pemeriksaan source |
|---|---|---|---|---|
| AG-P01 | Registration auth | `POST .../agents/register`, hanya `X-API-Key`; `api_client.py:16–19,31–43` | `require_admin` Bearer JWT; `backend/webshield.py:93–94` | Auto-registration tidak memenuhi dependency auth hub. CLI manual ID+key merupakan jalur alternatif yang ada, bukan bukti auto registration bekerja |
| AG-P02 | Registration credential | Response hanya mengambil `agent_id`, lalu save config; `api_client.py:45–51` | Response mengembalikan `agent_id` **dan API key baru**; `backend/webshield.py:95–111` | Client tidak mengganti `config.api_key` atau cached headers dengan key baru. Jika registration diterima melalui middleware lain, reporting masih berisiko memakai credential lama |
| AG-P03 | Registration metadata | Mengirim agent_version, watch_dirs dan entire config; `api_client.py:32–39` | Request model hanya name/server_hostname/server_ip; `backend/webshield.py:25–28` | Extra field bukan kontrak persistensi; jangan mengasumsikan watch config tersimpan. Agent config dapat mengandung API key, sehingga seluruh config tidak boleh dianggap metadata aman |
| AG-P04 | Heartbeat identity | Body `{id,status}`; `api_client.py:69–73` | Identitas dari X-API-Key, body `{version,watch_dirs,config}`; `backend/webshield.py:34–37,113–125` | Key valid masih dapat menandai agent online, tetapi version tidak dikirim; default watch_dirs kosong berpotensi menimpa metadata direktori. Raw payload id tidak menentukan identitas server |
| AG-P05 | Results common fields | size_bytes dipetakan menjadi file_size; threat_types dijoin menjadi threat_type; metadata anomalies; `api_client.py:102–119` | `ScanResultPayload`; `backend/webshield.py:39–50` | Sebagian besar field nama cocok; external agent_id bukan sumber identitas karena hub memakai agent dari key (`:173–177`) |
| AG-P06 | YARA result shape | Scorer mengubah detail match menjadi daftar nama string; `risk_scorer.py:127`; dikirim tanpa konversi `api_client.py:111` | `yara_matches: Optional[List[dict]]`; `backend/webshield.py:46` | Nonempty match list tidak sesuai schema tipe hub; request validation failure diperkirakan dari deklarasi, belum dieksekusi. Empty list tidak membuktikan compatibility matched-file case |
| AG-P07 | Rules sync | GET `/api/v1/webshield/rules/sync`, X-API-Key, berharap text `.yar`; `api_client.py:150–159` | GET `/v1/webshield/rules` mengembalikan JSON dan memakai require_user; tidak ada rules/sync GET pada inventory hub | Tidak cocok path, auth dan media format. Tidak cukup mengganti URL ke `/rules` |
| AG-P08 | Result ack/dedup | Success dari status 200/201; tidak membaca server result ID; tanpa event/idempotency key; `api_client.py:121–132` | Hub insert result baru dan mengembalikan ID; `backend/webshield.py:172–220` | Retry/resend tidak dapat dikorelasikan sebagai logical event; crash/send ambiguity belum ditangani |
| AG-P09 | Action/quarantine | Tidak ada command fetch atau execution acknowledgement ditemukan | PATCH result action hanya update DB status; `backend/webshield.py:277–285` | Status triage bukan bukti file dikarantina. Tidak ada protocol end-to-end quarantine yang terkonfirmasi |

Temuan API frontend terkait tetapi terpisah: `wsApi.updateResultAction` di hub memakai PUT tanpa `/action`, sedangkan backend memakai PATCH dengan `/action`; lihat [endpoint inventory](endpoint-inventory.csv). Tidak ada handler/source yang diperbaiki pada Fase 0 ini.

## 6. Keandalan dan resource: observasi statis

| ID | Observasi | Bukti | Implikasi / batas keyakinan |
|---|---|---|---|
| AG-R01 | Semua client hub menggunakan `verify=False` | `api_client.py:42,76,122,156` | TLS server certificate tidak diverifikasi pada koneksi ini; bukan asumsi produksi memakai TLS yang benar |
| AG-R02 | Send gagal hanya log dan return False; tidak ada retry/spool yang ditemukan pada client/watch flow | `api_client.py:121–144`, `watcher.py:71–75` | Offline disebut 'mode' di CLI, tetapi temuan tidak memiliki durable delivery queue pada source ini |
| AG-R03 | Future dari `run_coroutine_threadsafe` tidak ditampung/drain; tanpa debounce/bounded submission pada handler | `watcher.py:60–75` | Event burst dapat membuat banyak send tertunda; tidak ada pengukuran pressure/runtime |
| AG-R04 | Full scan berjalan synchronous dalam async coroutine | `cli.py:166–172`, `full_scanner.py:41–69` | Event loop heartbeat/rules sync dapat tertahan selama crawl; lama aktual belum diukur |
| AG-R05 | Pergantian hari memakai `replace(day=target.day+1)` | `cli.py:149–156` | Tanggal invalid pada akhir bulan adalah masalah algoritme dari source; pengujian runtime agen belum dilakukan |
| AG-R06 | Watcher tidak mendeklarasikan move/delete/overflow handling atau initial crawl di start | `watcher.py:21–42,79–83`, `cli.py:102–111` | Coverage rename/delete/startup bergantung perilaku event library/scheduled scan; tidak boleh disebut lengkap |
| AG-R07 | Entropy dan AST membaca seluruh file; YARA match tanpa timeout di call; tidak ada cap size/file scan deadline | `entropy.py:15–16`, `ast_analyzer.py:16–17`, `yara_engine.py:54` | RAM/CPU mengikuti file; belum ada benchmark di 2 vCPU/4 GB |
| AG-R08 | Baseline JSON rewrite keseluruhan setiap file baru/berubah, tanpa atomic temp replace/lock di implementasi ini | `integrity.py:24–29,59–69` | Full scan/watch dapat memiliki instance baseline terpisah; crash/race belum diuji |
| AG-R09 | Rule update tulis file sebelum compile; reload menangkap compile error; update method tetap dapat return True | `yara_engine.py:37–43,80–98` | Return success tidak membuktikan rule baru aktif; validasi/rollback rules perlu kontrak terpisah nantinya |
| AG-R10 | File unreadable/deleted dianggap FIM clean; AST/YARA error mengembalikan empty; entropy error nol | `integrity.py:53–55`, `ast_analyzer.py:37–42`, `yara_engine.py:71–73`, `entropy.py:36–38` | Error/no evidence bisa tercampur clean classification; unknown state perlu diuji sebelum parity |
| AG-R11 | Config disimpan dengan open/write tanpa chmod eksplisit | `config.py:74–85` | Permission efektif bergantung umask/parent directory; file secret production belum diperiksa |
| AG-R12 | ML memuat serialized model dengan joblib | `ml_classifier.py:35–44` | Hanya source loader diperiksa; tidak ada model dijalankan atau kepercayaan asal model diasumsikan |

Tidak ada angka akurasi aktual yang dapat diberikan. Persentase pada README berlabel accuracy target; tidak ada corpus/test result yang membuktikannya dalam tracked inventory ini.

## 7. Packaging, deployment dan pengujian

- `setup.py` mendefinisikan package Python dan console entry point; `requirements.txt` serta install_requires tidak dipin. Tidak ada lockfile, image Docker, CI configuration, pytest/test directory, atau file unit `.service` dalam 23 tracked file yang diperiksa.
- README memuat **contoh** systemd service, termasuk `User=root`, `Restart=always`, dan WorkingDirectory `/etc/wsd-agent` (`README.md:60–90`). Ini bukan bukti unit tersebut terpasang/aktif. CPU/memory limit dan hardening service tidak ada dalam contoh itu.
- File `wsd_agent/rules/default.yar` ada dengan tiga deklarasi rule. `setup.py` tidak mendeklarasikan `package_data`/`include_package_data`, dan tidak ada MANIFEST tracked. Keikutsertaan rules dalam wheel/distribution belum diuji; editable install bisa menyembunyikan gap distribusi ini.
- Semua 16 tracked file Python dapat diparse menggunakan `ast.parse` pada pemeriksaan ini. Ini hanya syntax inventory check, bukan import/dependency compatibility atau test agen.
- Tidak ada dependency diinstal, network hub dipanggil, rule dikompilasi, model joblib dibuka, service dijalankan atau file target dipindai. Test baseline backend tidak membuktikan agent integration.

## 8. Ledger pertanyaan Fase 0

| Pertanyaan | Status | Jawaban / unknown |
|---|---|---|
| Apakah source agent tersedia? | Answered | Ya, repo eksternal pada commit yang dicatat |
| Apa fitur dan stack existing? | Answered, static | Inventory bagian 3–4; Linux/PHP-oriented Python agent |
| Apakah protocol agent kompatibel dengan hub saat ini? | Partially answered | Beberapa source mismatch nyata; runtime handshake/report/rules sync belum diuji |
| Apakah quarantine benar-benar berjalan? | Partially answered | Tidak ada source end-to-end ditemukan dalam kedua repo yang diperiksa; deployment/plugin eksternal unknown |
| Apakah rule/ML dapat dipercaya akurasinya? | Unresolved | Corpus, signed/trusted distribution, model artifact dan measurement belum tersedia |
| Apakah budget server cukup? | Unresolved | Requirement 50 domain/minute + 2 vCPU/4 GB/100 GB tersedia; agent hosts/files/event rate dan benchmark belum ada |
| Apakah data event bertahan offline/reboot? | Partially answered | Tidak ada spool pada source; runtime kehilangan event tidak diukur |
| Apa batas cutover? | Partially answered | Downtime maksimum 24 jam dari pengguna; RPO dan agent rollout window belum ditetapkan |

Fase 0 tidak memilih implementation detail Rust, menambah endpoint baru, atau memperbaiki source agent. Temuan ini menjadi input untuk desain fase berikutnya setelah konfirmasi pengguna.

## 9. Identitas file dan checksum

SHA-256 berikut dihitung dari bytes file clone yang diperiksa. Path relatif terhadap root **NetWatch-Agent**, bukan repo hub. Hash mengikat observasi statis ke isi file, tidak memverifikasi signature/authenticity atau executable behavior.

| File | SHA-256 |
|---|---|
| `.gitignore` | `688dc15274cf2139338f43c29deed0c781b3b6083f76327fc0a850ae28b0f32e` |
| `API.md` | `88ee3ca21408738f536306f27ca611f8ef7250b34042d6ab8088c63c8dad106e` |
| `NetWatch_WebShield_PRD_v1.0.md` | `e0741ca6a97b31d4bc57f8899913a74728356723df2e428cb77f8bfd27e7593c` |
| `README.md` | `e6c07d140a04a652249ffb8853c2df295f02900d60c3026907cb624f9773a6f2` |
| `audit.md` | `0da88d094df462b6c0baaa358baf63b0e2ec16e12477afab7a079bafbf27094c` |
| `requirements.txt` | `dd027a5c4256a3a07d229d16e9e4e3b9cfa51db81346033d435642c8e725f9c5` |
| `setup.py` | `9409cfb439890d3239929eede20192cc615681e2f77d0a736372de1590a68a8a` |
| `wsd_agent/__init__.py` | `28c72649b0561150bded16e8fa9de1750bba423b9cb54269dd7392eef69de84b` |
| `wsd_agent/api_client.py` | `eebdda254e4b2fdb2e2a25fbb80177d202d0d6a244832e3d0801d3b76a28c6f1` |
| `wsd_agent/cli.py` | `25f742d000602313290bc4bce3f57a2a8820979014328cd6ec027f76ac83caad` |
| `wsd_agent/config.py` | `7400f1ef5583b5ceb5edbfab8e465e00da31a3a1366e10e3e3896a3a7fcd37b8` |
| `wsd_agent/full_scanner.py` | `0b103974a64a9059f8b96fec757ab71b560fb1c55eb9dc6946108f9bb468c78e` |
| `wsd_agent/integrity.py` | `568e71134a837d039b77832a5e0ae6a0cf345525700b0773b99cf0a9ae6f3eb5` |
| `wsd_agent/risk_scorer.py` | `9869bf747de5235f839e9b38f1fb298d21355aa7d50b5cfc54593adebbedffa4` |
| `wsd_agent/rules/default.yar` | `5e5cc731f4a21f397fe7f971d7d315e1d2ac2bfbfc8ce1fdea155632ff5727c7` |
| `wsd_agent/scanner/__init__.py` | `b1e9ac64d7a9ab51573048b4743a51d230b00d2103bff6816bc34e4871f0f605` |
| `wsd_agent/scanner/ast_analyzer.py` | `a5e1870142d3c094b2f09cb4fbd706b3411061b7bc738f4a008f6cdaae1cc407` |
| `wsd_agent/scanner/blackbox.py` | `764cad396506c99bc9ea70a61c9a7141adab87be931e705007141fcd6e2a1976` |
| `wsd_agent/scanner/entropy.py` | `b5728f901f59f8dbc93081c778b895e8f0889d60da1f8459faa2c14ecf0e8f4b` |
| `wsd_agent/scanner/metadata.py` | `24cdb7f693770dedf9393597967db1c4a338c0e41e78d3d8befc9a91529263b5` |
| `wsd_agent/scanner/ml_classifier.py` | `45995ac9190325ea0d985875dbb108dbdce2de01858253e0c8d84e7692ccc9db` |
| `wsd_agent/scanner/yara_engine.py` | `53c55658c1cf007144b0455ca13805b13a2b99777f706cb705154126d6d9a164` |
| `wsd_agent/watcher.py` | `0301bf69a0217038efafcfed1ee60567b30105caa0970ec91f632b7c4328436b` |
