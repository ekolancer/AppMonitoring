# Penutupan operasional G10 — 15 Desember 2026

> Pembaruan keputusan15Desember2026: kandidat siap untuk deployment sementara di jaringan internal kantor menggunakan IP atau domain internal. Pengguna menghapus prasyarat URL/domain publik, TLS aplikasi dan reverse proxy eksternal untuk cakupan ini; HTTP internal diperbolehkan sementara. Routing /api bawaan frontend tetap bagian aplikasi, bukan persyaratan memasang proxy eksternal. Keputusan ini tidak mengubah validasi TLS target monitoring, tidak menyatakan HTTPS telah diuji, dan tidak memberi izin menjalankan Fase11/cutover. Bukti G10 historis tidak diubah. Keterangan URL/TLS sebagai blocker di snapshot sebelumnya sudah digantikan oleh keputusan ini.


> Koreksi interpretasi setelah penelusuran gerbang utama: URL/TLS produksi harus diverifikasi sebelum traffic produksi dibuka, bukan syarat menyelesaikan uji dan rehearsal G10. Kalimat di bawah yang menyebut URL sebagai satu-satunya blocker G10 merekam interpretasi awal dan digantikan oleh [checklist terkonsolidasi](../../../../g10-checklist-status-20261215.md). G10 final belum disahkan dan Fase11 tetap ditahan.

## Perubahan kriteria oleh pengguna

Target tetap `pc@10.224.18.154`. Pengguna membatalkan syarat kapasitas nominal 200 GB; ekspansi masih direncanakan tanpa angka minimum tersebut. Gate kini tetap memerlukan kapasitas aktual terukur, ruang bebas minimum 20%, mount data benar, serta bukti I/O/fsync. Batas CPU/RAM, durasi workload, error dan p95 commit tidak diubah.

URL HTTPS produksi belum ditentukan oleh pengguna. Pemeriksaan endpoint/proxy produksi belum dapat disahkan. Fase 11 tetap tidak diotorisasi.

Pengguna memilih salinan key pada server yang sama. Ini menjadi cakupan pemulihan lokal yang diuji; tidak diklaim sebagai perlindungan jika seluruh disk/server hilang. Vault, rotasi tambahan atau kapasitas disk200GB tidak dijadikan syarat baru.

## Pemulihan key lokal: PASS

Salinan empat field JWT_SIGNING_KEYS_JSON, JWT_ACTIVE_KID, CONFIG_MASTER_KEY_B64 dan CONFIG_MASTER_KEY_ID dibuat di `/home/pc/appmon-recovery/keys-20261215T020125Z.env`. Direktori0700, file0600, tidak mengandung credential DB. Nilai key tidak dipublikasikan atau dipindahkan ke Mac/repo. Metadata lokasi ada di `/home/pc/appmon-recovery/latest.json`.

[Hasil pemulihan](key-recovery-report.json) mengikat image kandidat `d6f389e30c7b236f410425eaa32736dffeb3bacdec9cec340ea63ee5149b0640`. Pemeriksaan offline menggunakan salinan key tersebut pada database `appmon_restore_g10_fixed_20261209`, hasil restore terverifikasi dari backup dev sebelumnya. Konfigurasi terenkripsi dapat dibuka; master key acak yang salah ditolak. Key ring signing cocok dengan konfigurasi aktif dan lolos validasi SecuritySettings. Tidak ada normal server atau worker dijalankan terhadap database restore tersebut; runtime.env aktif tetap identik dan file credential sementara dihapus.

Ini bukan uji token login pengguna nyata dari sebelum bencana atau pemulihan dari media offsite. Uji token/secret pada fixture restore dilakukan terpisah dalam drill writer di bawah.

## Verifikasi target

Ubuntu24.04.5 LTS, x86_64, empat CPU, RAM8.277.651.456byte. Disk fisik107.374.182.400byte; filesystem105.355.948.032byte. Ruang tersedia saat pemeriksaan38.123.339.776byte. Run penuh12Desember merekam minimum free34,8341% dan mount/fsync terverifikasi. Kapasitas ini memenuhi kriteria baru, tanpa mengubah hasil host-profile historis yang sebelumnya PENDING karena batas200GB.

DB container NetWatch/AppMon tidak memublikasikan port host. HTTPS443 yang sudah ada memakai sertifikat self-signed CN web-dev.bnpb.go.id, tanpa SAN, berlaku sampai30Juni2027; ini tidak dipakai untuk menganggap URL AppMon produksi sudah siap. HTTP root200 juga bukan bukti routing AppMon atau penghapusan prefix /api tepat satu kali. Definisi URL dan pengujian TLS/proxy tetap terbuka.

## Sender native: PASS

[Hasil sender](sender-report.json), run `appmon-dev-ops-20261215015844`, memakai binary pilot kandidat G10 `5c25c8c616169995ba7c5b46c5c53ae066bfaf1adf071a87f8ad976e0fc29202` di Ubuntu native. Dua tes DB aktual lulus dalam2,940detik:

- durable_sender_claim_retry_fencing_dead_letter_and_ambiguous_acceptance;
- sender_gate_independence_and_shutdown_preserve_lease.

Tes mencakup klaim konkuren, penolakan ack lama, retry/dead letter, import hold, ketidakpastian provider sudah menerima, gate credential/config, cancellation dengan lease tetap durable dan klaim ulang setelah lease expired. Transport fixture dipakai; tidak ada Telegram nyata. DB berjalan network none; proses tes berbagi loopback namespace DB. Cleanup PASS, credential fixture dihapus, container existing tidak berubah.

## Perubahan verifier dan pengujian

Tes baru membuktikan hasil ukur100GB tidak lagi ditolak oleh batas nominal200GB; tes tersebut gagal sebelum perubahan dan lulus setelahnya. Tes lain memastikan ruang bebas19% tetap ditolak. Seluruh70tes harness/verifier lulus pada Ubuntu native. Source paket G10 yang sudah selesai tidak diubah dan hasil/hashes historis tetap dipertahankan.

## Drill writer/rollback

Drill terisolasi memakai checkpoint setelah writer Rust menerima writes, lalu freeze, backup/verify, restore ke DB baru, rekonsiliasi queue dan resume satu writer. Jalur ini adalah restore/fix-forward Rust; tidak mengklaim ekspor delta balik ke Python. Anggaran operator tetap18jam percobaan dan6jam pemulihan; durasi fixture tidak dianggap estimasi pasti downtime produksi.

Percobaan pertama `appmon-dev-opsrb-20261215020218` berhasil restore35tabel/count/checksum/sequence dan menahan outbox, tetapi skrip gagal membaca port8000 container pemulihan. Cleanup PASS dan sumber tidak berubah. Ini disimpan sebagai kegagalan tool drill, bukan diterima sebagai resume yang lulus. Perbaikan menunggu binding port dan memakai runtime produksi untuk resume.

Percobaan kedua memperbaiki binding, tetapi skrip membaca flag secret tanpa suffix `_configured`; percobaan ketiga sudah membuka config dengan JWT lama, tetapi permintaan job tidak menyertakan Idempotency-Key dan ditolak422 sesuai kontrak API. Semua percobaan gagal dibersihkan dan tidak dihitung sebagai PASS. Skrip juga memakai SIGTERM eksplisit karena image dasar mewariskan StopSignal SIGINT, sedangkan server pilot fixture menangani SIGTERM. Runtime produksi menangani kedua sinyal.

Hasil akhir: **PASS_NATIVE_POSTWRITE_ROLLBACK_DRILL**, run `appmon-dev-opsrb-20261215021523`. Lihat [hasil rollback](rollback-report.json) dan [cleanup](rollback-cleanup.json). Freeze0,446detik, exit code sumber0. Backup SHA256 `2f3747498e1c73429181dfbe3e00dda06d602decac421afa7352e7ba42fb0d43`; restore35tabel, count/checksum, sequence, schema11, audit dan queue reconciliation semuanya lulus. Histori/ledger sumber tetap sama, pending outbox hasil restore held, marker pending tidak dicoba, receipt sent tidak bertambah.

Runtime produksi kandidat membuka database hasil restore, menerima JWT fixture yang terbit sebelum freeze, membaca konfigurasi terenkripsi dan menyelesaikan job monitoring baru. Histori target184→186baris, sementara sumber tetap. Writer sumber tetap berhenti ketika writer target dilanjutkan; exit code penghentian target0. Recovery dari awal restore sampai job baru selesai5,204detik; total hook10,581detik. Ini ukuran fixture, bukan janji durasi restore seluruh data produksi.

Cleanup PASS: container/volume/network milik drill kosong, credential state dan direktori fixture sementara dihapus. Container existing identik sebelum/sesudah. Tidak ada perubahan konfigurasi/proxy/writer/sender produksi atau deployment Fase11 dalam sesi ini.

## Keputusan gerbang dan langkah manual tersisa

Profil teknis G10 penuh12Desember tetap PASS. Pemulihan key **lokal sesuai pilihan pengguna**, penerimaan kapasitas berdasarkan kriteria baru, sender native dan drill writer/rollback kini mempunyai bukti lulus. Ringkasan terikat ke run kandidat ada di [ledger operasional](operational-checklist.json).

**G10 keseluruhan tetap PENDING hanya untuk definisi dan verifikasi URL HTTPS/proxy produksi.** Ini bukan penambahan syarat storage/vault. Pengguna menyatakan URL belum ditentukan; rootHTTP200 dan sertifikat default yang ada tidak membuktikan endpoint AppMon siap. Tindakan manual berikutnya cukup menentukan hostname/URL yang akan dipakai dan skema kepercayaan TLS (CA publik atau CA internal yang dipercaya klien). Setelah tersedia, verifikasi DNS/sertifikat, routing frontend/API, satu penghapusan prefix /api, readiness dan pembatasan listener dilakukan sebelum keputusan gerbang final.

Tidak ada izin cutover yang tersirat dari penutupan item lokal. Fase11 tetap menunggu G10 lulus dan konfirmasi pengguna terpisah.
