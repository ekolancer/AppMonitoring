# SEC-11 · Bukti pemindaian runtime Linux AMD64

Trivy 0.77.0, database advisory 28 Desember 2026 pukul 01.20 UTC. [Prosedur dan batas hasil](DEPENDENCY-MONITORING.md#sec11-runtime). JSON lengkap lokal berada di `artifacts/tests/sec11-20261228/<label>/image.json`. Hash di bawah mengidentifikasi image lokal dan laporan, terpisah dari digest manifest image dasar di Dockerfile.

| Label | OS | Paket OS | P0 | P1 | P2 | P3 | EOSL |
|---|---|---:|---:|---:|---:|---:|---|
| old-db | alpine 3.21.2 | 103 | 40 | 325 | 369 | 228 | Ya |
| old-backend | debian 12.15 | 161 | 4 | 153 | 351 | 255 | Tidak |
| old-agent | debian 12.15 | 155 | 4 | 153 | 345 | 253 | Tidak |
| compose-db | alpine 3.25.1 | 46 | 0 | 8 | 7 | 4 | Tidak |
| compose-backend | debian 13.8 | 96 | 0 | 64 | 119 | 117 | Tidak |
| new-agent | debian 13.8 | 80 | 0 | 52 | 83 | 96 | Tidak |
| new-db | alpine 3.25.1 | 46 | 0 | 8 | 7 | 4 | Tidak |
| new-client | debian 13.8 | 96 | 0 | 64 | 119 | 117 | Tidak |

`old-*` adalah image sebelum perbaikan. `compose-*` dan `new-agent` adalah hasil akhir. `new-db` serta `new-client` adalah build database dan backend untuk uji upgrade dan restore dengan Dockerfile yang sama. Jangan menjumlahkan build ulang.

## Advisory kritis pada image lama

| Komponen | Advisory unik per komponen |
|---|---|
| anyio | CVE-2026-63374 |
| brotli-libs | CVE-2026-111497 |
| certifi | CVE-2026-144304 |
| github.com/jackc/pgx/v5 | CVE-2026-33815, CVE-2026-33816 |
| h11 | CVE-2025-43859 |
| libcrypto3 | CVE-2026-31789 |
| libsqlite3-0 | CVE-2025-7458 |
| libssl3 | CVE-2026-31789 |
| libxml2 | CVE-2024-56171, CVE-2026-6653 |
| pillow | CVE-2026-112393, CVE-2026-112398, CVE-2026-112403, CVE-2026-112900, CVE-2026-96639 |
| stdlib | CVE-2023-24538, CVE-2023-24540, CVE-2024-24790, CVE-2025-68121 |
| zlib1g | CVE-2023-45853 |

## SHA-256

| Label | Image ID | JSON |
|---|---|---|
| old-db | `635d123087dec17c5d65767a39900a739050350dcdc2eb72dd2cd914a8302cf4` | `6f33836ac3935756358d2b737e7bed06552e84b8fc31b9ab84c7968184d0d867` |
| old-backend | `189eb860c58832334569f4e6cc076bc9053f75281bf1df5b825a18cd1e93b062` | `a8c818d544afe3929a29a80c3fdd78212d486f5ca0fc9a0f30b742a153b85bd2` |
| old-agent | `c08fd2c4902ccff858d31270f7b10735f24c4fc8926aaeea2634b16c2a9beb6f` | `a5559f6ba5455697ffb17245b8d4b399545949d5bc87b6f4a11a1978eab05baa` |
| compose-db | `b283d006ff8de2b28534012137f9d7d48a579abc8c7a230ea4fca49b9a022a3a` | `9ae00c355b0bfdf3cb4bf5070f6dd98034486ef52c600711bb9f6df19cdb3fa9` |
| compose-backend | `5e07175743eb045a6f9843002837fa688950dbc03b77c586dd73c25ad2f00c2d` | `df69c37ca5abacdbf66285b755fb02541257aacf0edbea51b5ec14c96c59ce69` |
| new-agent | `511c96d48a98cada98fe8239f15719eee5485cc957d916c635ddf3d68d9785d8` | `293e438010bbc8576f2391b46f27a1c0d4dd20c08fe561da7bbca0e222d27546` |
| new-db | `d7f7ea689722bad1e29d2ed2b2ee05e1bb5d8acc804f6e200c6e228068be2f0a` | `8dc98b94eadada9f8de19075f82b4d5644e1a6b2c726539c0795cab606816f8e` |
| new-client | `bb20d58ed52e6345ffb6daed4bf79f8899c800f70f56814a89befef8c77ab227` | `dfa37d07901f627523ee7445822fdf8e50da8d51b14977a0eaa0ddc46bdc2804` |
