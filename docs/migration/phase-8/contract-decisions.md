# Keputusan kontrak Fase 8

Implementasi memakai source legacy dan kontrak Fase 1; hasil runtime lokal dilaporkan terpisah dari requirement produksi.

| Area | Keputusan | Implikasi |
|---|---|---|
| Authorization scan | Admin, domain managed aktif, policy DNS/IP/port saat ini | Input URL tidak memperluas CIDR atau port; target internal memerlukan allowlist admin |
| Network | Shared 16 permit total/4 low priority, TLS verified, tanpa redirect otomatis | Scanner tidak mengulangi perilaku legacy verify=false; TLS gagal menghasilkan unknown/partial |
| Header/path | Header allowlist; path hanya HTTP status, body tidak dibaca | HTTP200 adalah indikasi endpoint menjawab, bukan bukti file sensitif terekspos atau malware |
| Blackbox | HTTPS443, URL tanpa query/fragment/userinfo; body dibatasi; heuristik terukur | Evidence tidak menjadi verdict; obfuscation dan konten dinamis dapat lolos |
| Job |202 setelah transaksi, poll /jobs/{id}; progres per domain persisten | Tidak mengklaim hasil langsung; domain selesai dipertahankan setelah restart |
| Agent | Key acak ditampilkan sekali, SHA256 at rest; revoke/rotate tiap request | Histori dipertahankan saat key dicabut, key lama tidak dipulihkan |
| Result v1 | Adapter nama rule legacy tanpa metadata rekaan | Tanpa eventID, replay dedup tidak dijanjikan |
| Result v2 | Event UUID, observed timeUTC, hash SHA256/file size, ack setelah commit | Identitas sama/payload berbeda409; replay sama mengacu result yang sama |
| Triage | fp/whitelist/acknowledge + reason + audit | Tidak memindahkan file; quarantine409 sampai workflow command Fase9 |
| YARA | Compiler nyata YARA4, batch atomik, invalid/unavailable fail closed | Kompatibilitas YARA-X tetap perlu diuji Fase9; tidak mengklaim engine agent Rust selesai |
| PDF | Renderer Fase7, data committed berbatas, APP-MON header | Unicode direpresentasikan eksplisit, tidak memuat remote asset |

Corpus sintetis menyertakan false positive dan false negative dengan sengaja. Angka corpus bukan estimasi akurasi produksi. Rule dan skor selalu memerlukan penilaian operator.
