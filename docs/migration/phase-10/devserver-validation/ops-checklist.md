# Checklist operator devserver dan penerimaan server

Isi observasi aktual dalam `host-profile.json` dan keputusan dalam `ops-checklist.json`; dua template di direktori ini mulai dengan status PENDING. Jangan mengisi PASS berdasarkan spesifikasi yang diinginkan. Lampirkan file observasi yang di-hash dalam bundle dan cocokkan run/source/image. Nama penanggung jawab boleh dicatat; nilai key, token, password, private CIDR inventory dan credential tidak dimasukkan bundle publik.

| Pemeriksaan | Observasi/keputusan yang harus dicatat | Awal |
|---|---|---|
| Identitas OS/CPU | Hasil OS release Ubuntu24.04LTS, arsitektur host x86_64, runtime AMD64; emulasi harus dilaporkan | PENDING |
| Budget CPU/RAM | 4vCPU/8GB yang tersedia, quota/cgroup runtime dan RAM aktual; jangan mengganti pengukuran dengan nama instance | PENDING |
| Disk | Device/mount data PostgreSQL dan backup aktual, kapasitas minimal200GB, free bytes sebelum/selama peak import/restore dan setelah cleanup; minimum20% tersisa | PENDING |
| IO aktual | Ukuran uji, filesystem/mount, read/write bytes, durasi, throughput, metode fsync dan waktu uji; jalankan hanya pada direktori fixture dengan ruang cukup | PENDING |
| Beban | 50domain/60detik,50agent,10file dan10perubahan/menit/agent; normal60menit+mixed6jam tanpa putus | PENDING |
| Allowlist internal | Tetap kosong/deny sampai admin memasukkan inventory CIDR/host/port/scheme sebenarnya; cukup bundle mencatat reviewed dan hash inventory privat | PENDING |
| Key recovery | Owner penyimpanan key, akses terpisah, recovery key yang sesuai backup, dan restore terisolasi berhasil; hanya identitas keputusan dan hasil yang dipublikasikan | PENDING |
| Writer/sender | Bukti freeze, nol dual writer/sender, dan resume/rollback terukur; Telegram nyata tidak dibutuhkan untuk fixture | PENDING |
| Waktu dan keputusan | Owner keputusan perpindahan/rollback serta owner recovery; anggaran18jam percobaan+6jam pemulihan dari24jam | Pengguna menyetujui18+6; owner teknis/waktu aktual belum diisi |
| Cutover | G10 dan konfirmasi pengguna sebelum Fase11; runner ini tidak memberi otorisasi produksi | Belum diotorisasi |

Server belum tersedia pada keputusan terakhir pengguna. Pengujian native devserver dapat memberikan bukti kapasitas untuk mesin yang diuji; hasil itu tidak otomatis berlaku bagi server produksi lain. Persetujuan owner dan pengecekan mount/network/key harus diulang pada target aktual. Jika inventory internal belum ada, jangan memperluas allowlist demi membuat test lulus.
