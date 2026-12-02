# Pilot kapasitas, soak dan fault injection

Status: normal final lulus; mixed masih berjalan tetapi kontinuitas sudah gagal, 2026-11-30 WIB. Dokumen ini belum menyatakan G10 lulus.

## Target dan batas lingkungan

Pengguna memperbarui target menjadi Ubuntu24.04LTS, AMD64/x86_64,4vCPU,8GBRAM,200GBstorage; minimal50domain dan50host agent. Profil agent yang diberikan: minimal10file/host,10perubahanfile/menit/host. Pertumbuhan domain/agent tidak mempunyai klaim kapasitas tak berbatas.

Runner Hub memakai50nama `d00.pilot.test` sampai `d49.pilot.test`, interval60detik dan lima pembaca API konkuren. Semua target dipetakan oleh DNS fixture ke server privat disposable; nama di luar namespace tidak diberi jawaban target. Allowlist admin mengikat host,IPfixture/32,port80/443 dan schemeHTTP/HTTPS. Tidak ada request ke domain produksi, Telegram nyata atau target publik.

Backend pilot merupakan entrypoint `#[cfg(test)]` yang memakai router, auth, configuration, scheduler, checker, commit, incident dan outbox implementasi sebenarnya. Satu adapter test memasukkan CA fixture agar TLS tetap benar-benar diverifikasi. Adapter tidak berada pada executable produksi dan bukan opsi untuk menonaktifkan TLS verification. Tools migration/bootstrap pada pengujian ulang memakai executable produksi kandidat final `63320f6f…`; seluruh workload backend memakai pilot `0632f5a7…`. CA/leaf mempunyai SAN `*.pilot.test` dan certificate terpisah yang sengaja invalid untuk profil error.

Docker network target/DB dibuat internal. Karena host-port tidak diterbitkan pada network internal-only di runtime lokal, backend juga dihubungkan ke bridge untuk jalur host-loopback8323(API) dan9323(metrics). DNS probe tetap menunjuk fixture; actual target scope tetap50nama privat. DB memakai56432. Tidak ada resolver eksternal yang digunakan oleh target fixture. Private CIDR produksi masih harus diisi administrator; fixture allowlist bukan template wildcard produksi.

CPU/memori container Hub saat window final:DB1,5CPU/3072MiB,backend2CPU/1536MiB,fixture0,25CPU/256MiB; total3,75CPU/4864MiB, di bawah4CPU/8GB dengan sisa headroom. Agent ditempatkan pada host terpisah dalam arsitektur sehingga budget agent tidak ditambahkan diam-diam pada budget Hub. Root runner agent50host mengukur beban masuk pada Hub yang sama selama fase mixed.

AMD64 container pada host development ARM64 adalah emulasi, bukan benchmark native Ubuntu24.04 pada server pengguna. Digest image, platform requested dan binary/source identity harus dibaca bersama hasil. Hasil lokal dapat menunjukkan correctness dan boundedness; validasi target host nyata tetap diperlukan untuk penerimaan produksi.

## Durasi dan dataset

Fase1 mewajibkan60menit normal dan6jam mixed. Runner memakai120detik warmup dua siklus sebelum window normal; keduanya tidak diperpendek atau memakai jam simulasi. Window dihitung dengan monotonic clock dan timestampUTC, disertai timeseries15detik. Menjalankan smoke singkat tidak meluluskan kedua persyaratan durasi.

Seed database adalah2.160.000historyrows:50domain×43.200sampel60detik, mencakup30hari. Data berasal dari generator deterministik, bukan data produksi. Total relation parent Timescale tidak mewakili ukuran chunk; runner mencatat `hypertable_detailed_size` dan ukuran database sesungguhnya. Run persiapan ARM64 mencatat647.512.064byte historychunks dan660.099.555byteDB; hasil AMD64 final ditulis terpisah.

Run ARM64 awal hanya smoke/preparation karena pengguna kemudian mengonfirmasi arsitektur AMD64. Bukti tersebut tidak dihitung sebagai window penerimaan AMD64. `pilot-load-launch-snapshot.py` menyimpan runner yang digunakan pada smoke, sedangkan `pilot-load.py` adalah runner ulang AMD64 final. Interrupt persiapan dipisahkan sebagai diagnostic; jangan memperlakukan `pilot-preparation-interruption.json` sebagai hasil soak final.

## Profil

- Normal:50target TLS terverifikasi dan HTTP200 cepat. Dua siklus warmup memeriksa50latest dengan `ssl.verified=true`, bukan hanya socket terbuka.
- Mixed:35fast(termasuk satuTLSinvalid dengan fallbackHTTP admin eksplisit,satuDNSNXDOMAIN,satu body2MiB),10slow4detik dan5streamedtimeout. Body timeout mengirim byte berkala agar absolute20detik benar-benar diuji, bukan sekadar idle timeout5detik.
- Setiap5menit mixed:securityjob4target dan manualmonitoring2target dengan idempotency key baru, tetap melalui admission/worker sebenarnya.
- Menit30mixed:SIGKILL/start backend, mempertahankan DB dan job identity.
- Menit60mixed:DBstop45detik, lalu restart dan recovery.
- Menit120–135mixed:seluruh50target streamed-body memegang deadline20detik. Tidak ada klaim freshness60detik pada profil yang secara matematis overload. Setelah itu target kembali mixed dan catch-up diamati.
- Akhir window:pending/running dari due timestamp dalam window harus drain ke status terminal sebelum laporan akhir dihitung. Sumber schedule baru tidak dihapus untuk menyembunyikan backlog.

## Metrik dan kriteria

`pilot-timeseries.jsonl` menyimpan Docker CPU/working-set, backendRSS `/proc/1/status`, Prometheus fixed-cardinality histogram/gauges, DBconnections, queueage, coalesced slots, ledger reconciliation, outboxage, runtime/network error counts, DBbytes dan fixtureconnections. `pilot-api.jsonl` hanya menyimpan timing/status/path terkontrol, bukan response data atau token.

API p95/p99 memakai nearest rank atas request pembaca yang sukses; jumlah non200 dilaporkan terpisah. Lima client membaca summary,domainlist danlatest. Token refresh yang terjadi pada expired session termasuk latensi retry, bukan disembunyikan. CPU Docker100%=satu core; sumCPUPerc dibagi4 untuk persentase budget host4core.

Commit histogram `app_mon_monitor_commit_seconds` mencakup pool acquire, transaction dan commit, outcome success/failure. Logical-slot duration mempunyai histogram tersendiri. `pilot-evaluate.py` menghitung delta counter termasuk reset saat restart; kuantil adalah batas atas bucket, dengan resolusi batas fase sesuai interval polling. Tidak mengklaim p95 exact dari bucket kasar.

Normal acceptance mengikutiFase1:50domain/60detik selama60menit,startlagp95≤5s/max≤15s,freshnessp95≤30s/max≤60s,APIreadp95≤300ms/p99≤1000ms,commitp95≤250ms/absolute≤5s,CPUmean≤70% dari4core danRSS dalam limit. Mixed/fault membuktikan queue/socketbounded,recovery dan tidak ada orphan/duplicate committed history; degraded window tidak dianggap normalSLO.

Sender sengaja nonaktif dan credential Telegram tidak disediakan. Oldest pending outbox age tetap diukur; SLOdelivery30detik untuk healthy sender tidak diklaim ketika pengiriman dipause. Uji sender/retry/ambiguous commit ke sink lokal tersedia pada regresi PostgreSQL terpisah. Agent spool age/usage menjadi bukti runner50agent, tidak disimpulkan dari rowcountHub.

Storage200GB adalah kapasitas target yang dinyatakan pengguna, bukan partisi lokal yang dibuat runner. UkuranDB/chunk,peakrehearsal dan free-space host dicatat; free-space server produksi≥20% tetap harus diverifikasi pada host nyata. TimeseriesRSS awal/akhir dan backlog dilaporkan untuk6jam, bukan bukti matematis tidak akan pernah leak.

## Cara menjalankan

Setelah image testAMD64 final dibangun:

```sh
python3 docs/migration/phase-10/evidence/pilot-load.py \
  --runtime-image app-mon-rust-backend:phase10-pilot-release-amd64 \
  --production-image app-mon-rust-backend:phase10-release-amd64 \
  --fixture-image appmon-agent-verify:phase10-amd64 \
  --platform linux/amd64
python3 docs/migration/phase-10/evidence/pilot-evaluate.py \
  --cpu-cores 4 --backend-memory-mib 1536
```

Runner membuat namespace `appmon-phase10-pilot-*` sendiri. State credential berada pada file600 di `/private/tmp` untuk supervisi crash, tidak disimpan dalam Git/evidence. SIGINT controller menjalankan cleanup resource miliknya. Jangan menghapus namespace lain atau backup pengguna. `pilot-progress.json` mencantumkan current runID/phase/pid; hasil/cleanup harus mempunyai runID yang cocok. Status akhir berada di `pilot-results.json`, `pilot-metrics-evaluation.json` dan `pilot-cleanup.json` setelah window dan drain selesai.

## Pengujian ulang kandidat final

Run `appmon-phase10-pilot-1795992359` dimulai pada2026-11-29T22:45:59UTC (30November05:45:59WIB). Seed2.160.000row selesai17,358detik, history647.921.664byte danDB660.509.155byte. Pemanasan120detik memverifikasi seluruh50target mempunyai TLS terverifikasi danHTTP online.

Window normal selesai22:48:28.796073–23:48:29.147455UTC selama3.600,330detik monotonic:3.001/3.001scheduledjob completed,0failed;8.979APIreads tanpa error. APIp95=205,358ms/p99=410,117ms; startlagp95=1,060s/max1,838s; freshnessp95=1,155s/max1,973s. Histogram2.994commitobservations memberi p95bucket250ms,0failure dan0diatas5detik. CPUmean7,455%dari4core; backendRSSpeak25.759.744byte.

Mixed mulai23:48:29.489813UTC (06:48:29WIB). Durasi wajib21.600detik penuh, perkiraan selesai30November05:48:29UTC (12:48:29WIB), dilanjutkan drain120detik. Durasi mixed belum selesai dan belum dinyatakan lulus. Seluruh window memakai satu kandidat final `0632f5a7…`, production tools `63320f6f…`; hash source dan image lengkap ada pada `evidence/pilot-release-build-source.json` dan `evidence/pilot-release-launch.json`.

Assertion `caffeinate -is` dibatasi pada lifetime proses runner. Interval pengamatan di atas120detik atau selisih wallclock terhadap monotonic di atas5detik menggagalkan kontinuitas hasil; timer tidak dipendekkan untuk mengganti waktu yang hilang. Komputer tetap harus menyala dan VM tetap berjalan.

Runner merekam status, alasan penolakan danUUID setiap admission manual/security. Sebelum cleanup, status durable seluruh job diterima dan child diekspor. Masing-masing kelas harus menerima minimal80% percobaan aktual; penolakan429 hanya dikenal untuk `QUEUE_FULL`/`SECURITY_RATE_LIMIT`. Seluruh kegagalan transport, admission, runtime dan pembacaanAPI di luar window SIGKILL/DBstop yang benar-benar tercatat menggagalkan acceptance. Buffer klasifikasi adalah10detik sebelum dan120detik setelah fault; host suspend tidak dikategorikan sebagai fault yang dapat diterima. Bukti akhir berada pada `evidence/pilot-workload-audit.json`.

## Pengujian sebelumnya gagal menyelesaikan mixed

Run `appmon-phase10-pilot-1795927993` diarsipkan pada `evidence/interrupted-amd64-1795927993/`. Normal60menit pada29November04:58–05:58UTC lulus pada kandidat awal, dengan3.000job selesai dan8.977APIreads tanpa error. Hasil tersebut merupakan bukti historis; tidak dipindahkan sebagai acceptance kandidat final.

Mixed sebelumnya hanya mempunyai14.044,007detik sampel aktif (sekitar3jam54menit), dengan jeda host/VM panjang dan observasi terakhir14:56:41UTC menunjukkanDB tidak tersedia bagi sampler. Pada17:12:57UTC, auxiliaryPOST `/jobs/security` timeout8detik dan exception menghentikan controller. Bukti tidak cukup untuk menyimpulkan akar masalah aplikasi dari timeout tersebut. Controller akhirnya membersihkan container/state pada22:31:34UTC; database run tidak tersedia untuk ekspor tambahan. Status mixed adalah gagal/tidak lengkap, bukan enam jam lulus.

Sebanyak50agent masih berjalan setelah Hub hilang karena bug harness yang memeriksa phase tanpa status kegagalan. Agent dihentikan secara terkontrol, dengan50proses hidup tetapi6.700pending pada capture. Statusnya `FAILED_DEPENDENCY`; elapsed14.959,687detik bukan bukti gabungan enam jam. Volume credential dan tiga volume anonim pilot yang tercatat dibersihkan setelah dipastikan tidak terpasang. Tidak digunakan global prune.

## Batas observasi resource

SQLxpool aplikasi dibatasi10; `pg_stat_activity` juga menghitung observer `psql` dan worker Timescale. Total11/12koneksi tidak otomatis menunjukkan pelanggaran pool. Gauge permit tidak disamakan dengan physicalsocket atau handlerfixture yang masih hidup setelah client menutup socket.

Tes saturasi LinuxAMD64 pada kandidat final mengisi shared4 request prioritas rendah sekaligus12 request monitoring, memverifikasi16client socketFD nyata, memblokir request prioritas rendah kelima dan menguji pemulihan permit setelah cancellation. Bukti: `evidence/network-class-limits-release-amd64.log`. Pengamatan socket60detik dari run sebelumnya tetap bukti terbatas dan tersimpan dalam arsip, bukan monitoring fisik kontinu enam jam.

Analyzer logical interval mengecualikan recoveredjobs: `started_at` menyimpan claim pertama sedangkan `finished_at` dapat berasal dari claim terakhir, sehingga interval tersebut mencakup leasewait tanpa worker aktif. Interval unrecovered merupakan saksi parsial; hardcap dan tes konkurensi menjadi bukti terpisah. Analisis plateauRSS/tasks/queue serta pemulihan semua50target dilakukan setelah mixed dan drain selesai.

## Gangguan kontinuitas pada pengujian ulang

Lima gapwall/monotonic tercatat setelah normal selesai, termasuk interval wall3.691detik dengan monotonic18detik. Assertion awake tidak mencegah seluruh gangguan host/VM. Empat pembacaanAPI503 sekitar00:03UTC berada di luar fault window terjadwal dan tidak dikecualikan. `pilot-continuity-review.json` serta `pilot-workload-preflight-audit.json` menyimpan bukti. Normal60menit tetap merupakan hasil lengkap; mixed tidak dapat diberi PASS kontinuitas dari run ini. Controller dan agent sengaja tidak dihentikan atau dimulai ulang tanpa keputusan lanjutan.
