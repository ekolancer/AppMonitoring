# Uji ulang lokal, bukan deployment server

Load paket image produksi terlebih dahulu. Dari root repo:

```
docker build --platform linux/amd64 -f deploy/production/tests/Dockerfile.verify -t appmon-production-verify:20261215 .
python3 deploy/production/tests/validate-local.py --snapshot /path/private-netwatch-stream --output /path/public-evidence
```

Snapshot dibuat oleh prepare-netwatch.py dengan backup yang dipilih. Helper membuat DB network-none baru, melakukan import/perbandingan seluruh history, menambahkan observasi sintetis melalui commit produksi, memeriksa Latest/SLA/PDF, lalu backup/restore35tabel. Fixture dan key sementara dibersihkan; snapshot input tetap milik operator. Timestamp latest dibandingkan dengan toleransi pembulatan PostgreSQL1µs; integritas baris history impor tetap penuh. Ini bukan benchmark native server atau pengujian jaringan kantor.

Hasil akhir yang sudah dijalankan juga mencakup installer production.py restore penuh, lalu kontinuitas pada salinan hasil restore native. Bukti: docs/migration/production-final-20261215/review.md. Percobaan gagal selama diagnosis tidak ditandai PASS.
