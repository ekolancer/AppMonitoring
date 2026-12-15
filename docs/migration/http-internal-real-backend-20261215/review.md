# Pemeriksaan HTTP internal dan smoke backend nyata

Status: PASS_INTERNAL_HTTP_REAL_BACKEND. Hanya Docker lokal di Mac; tidak ada SSH, akses server, perubahan NetWatch produksi atau cutover.

## Audit kode

Pencarian lintas source frontend/backend dan skrip meliputi randomUUID, crypto/subtle, Clipboard, service worker, file picker, notification, geolocation, credentials, shared memory, browser hardware, storage persistence, navigator locks/share/wakeLock serta transport fetch/URL. Source aktif frontend seluruhnya memakai request API same-origin /api dan bearer session in-memory; tidak membutuhkan secure cookie. Download memakai Blob/object URL/anchor. localStorage/sessionStorage yang dipakai untuk state memiliki guard. Backend tidak menambahkan syarat HTTPS untuk transport UI. TLS target monitoring tetap diverifikasi. Hasil pencarian pada skrip evidence Node bukan pemanggilan API browser produk. Audit ini terarah pada kompatibilitas HTTP, bukan audit keamanan/fungsional seluruh fitur.

UUID pekerjaan sudah memakai fallback getRandomValues. Temuan tambahan: dua clipboard.writeText langsung pada komponen lama AgentsTab, yang tidak diimpor navigasi aktif WebShieldPage. Direproduksi pada Chromium HTTP: Clipboard API undefined dan TypeError. Diperbaiki dengan helper copyText, fallback copy saat user gesture, pemulihan fokus/seleksi, pembersihan field credential, pesan error salin manual, serta indikator sukses setelah benar-benar berhasil. Tidak ada perubahan layout/desain.

## Backend nyata

Browser membuka http://appmon.internal.test:39223 dengan resolusi lokal ke 127.0.0.1; isSecureContext=false, crypto.randomUUID=undefined dan navigator.clipboard=undefined. UI/image produksi asli, login dengan password fixture nyata, nginx, Rust worker, PostgreSQL/Timescale dan socket target nyata. Tidak ada mock respons API/login atau injeksi JWT. Font eksternal diblokir agar tidak menjadi dependensi pengujian.

Dua hostname fixture diarahkan oleh DNS Docker ke satu target lokal; allowlist hanya hostname/IP /32/port 80 dan 443 tersebut. Tidak ada pemindaian server kantor/internet. Scheduler interval fixture 86400 detik.

| Aksi klik UI | Penerimaan | Hasil backend | Bukti persisten |
|---|---|---|---|
| Recheck smoke-http.internal | 202, UUID valid | completed | 1 histori HTTP berhasil |
| Check All Now | 202, UUID valid | completed | 2 histori HTTP berhasil |
| Scan domain | 202, UUID valid | completed | 1 security_scans terkait job |

Kueri SQL memverifikasi 3 histori dari job uji ini/children parent, seluruhnya http_online=true. Tidak ada manual job failed. Ada percobaan harness terdahulu; total jobs agregat di JSON termasuk itu. Bukti per aksi memakai ID pada real-backend-result.json. Tidak ada error JavaScript browser. Hasil dan screenshot security tersimpan di direktori ini.

Fixture sertifikat self-signed sengaja tidak dipercaya. Security result partial, score null, TLS_VERIFICATION_FAILED, 19 path attempt tanpa mengambil konten HTTPS tak terverifikasi; TCP 80/443 open. Ini keberhasilan pemrosesan dan pelaporan kondisi TLS, bukan klaim target bersertifikat valid atau scanner lengkap pada semua kondisi.

## Regresi dan batasan

21/21 tes frontend lulus. ESLint semua file frontend yang disentuh lulus. Build Vite lulus (peringatan ukuran bundle yang sudah ada). Clipboard diuji dengan klik nyata pada origin HTTP: fallback melaporkan berhasil, field sementara dibuang dan fokus kembali; penolakan fallback menampilkan instruksi manual. Tes unit juga mencakup native clipboard berhasil dan ditolak. Helper diuji pada harness, bukan komponen lama yang tidak dirutekan.

Percobaan harness pertama me-reload halaman sehingga sesi in-memory memang hilang; harness dibetulkan tanpa mengubah kebijakan sesi aplikasi. Percobaan verifikasi SQL memakai nama kolom source_job_id untuk histori; skema sebenarnya job_id, lalu kueri dibetulkan dan seluruh smoke diulang sampai lulus. Tidak ada kegagalan produk baru pada tiga aksi yang diminta.

Runtime bundle frontend yang diuji identik SHA256 dengan hasil build source saat ini. Perubahan clipboard berada pada komponen lama yang tree-shaken, sehingga image/paket produksi yang sudah dibuat pada perbaikan UUID tetap menghasilkan bundle yang sama; tidak ada kebutuhan mengganti image hanya untuk perubahan source yang tidak masuk bundle. ID image dan hash tertera pada status.json. Bukti restore backup sebelumnya tidak diulang karena backend dan jalur restore tidak berubah.

Gate perubahan: fungsi PASS (klik UI dan persistence SQL nyata); error-state PASS (copy denied jujur); credential cleanup PASS; lint/build PASS. Gate visual tidak diperluas karena layout dan styling tidak diubah.

Cleanup PASS: container target, tiga service fixture, network dan dua volume appmon-prod dihapus; key/password fixture serta key TLS sintetis dihapus. Volume lokal lain tidak disentuh.
