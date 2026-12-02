# Pemeriksaan bundle offline

`verify_bundle.py` hanya membaca bukti. Python 3 standar cukup (review direktori memakai POSIX no-follow; arsip dapat dibaca tanpa ekstraksi); Docker, akses jaringan, kredensial dan aplikasi berjalan tidak diperlukan. Input berupa direktori hasil koleksi atau arsip tar/tar.gz. File tidak dieksekusi atau diekstrak ke path dari arsip. Batas input: 256 MiB total, 64 MiB per file, 256 file dan 512 member arsip. Symlink, hardlink, device, traversal, duplicate path/field JSON, nama di luar `public/`, dan filename yang tampak menyimpan secret ditolak. Pemeriksaan nama bukan pemindai secret menyeluruh; kolektor tetap hanya boleh membundel inventory publik yang disetujui, tanpa environment, key, credential atau log mentah.

```sh
python3 docs/migration/phase-10/devserver-validation/verify_bundle.py /path/evidence.tar.gz \
  --expected-manifest-sha256 SHA256_DARI_KANAL_TERPERCAYA \
  --expected-run-id RUN_ID_YANG_DISETUJUI \
  --expected-source-sha256 SHA256_SOURCE_MANIFEST_YANG_DIREVIEW \
  --expected-backend-image sha256:ID_BACKEND_YANG_DISETUJUI \
  --expected-agent-image sha256:ID_AGENT_YANG_DISETUJUI \
  --expected-pilot-backend-image sha256:ID_PILOT_YANG_DISETUJUI
```

Exit 0 berarti seluruh kriteria bundle yang diperiksa lulus; exit 1 gagal; exit 2 belum lengkap. Pin pilot wajib bila kandidat memakai image pilot terpisah; runtime pilot dan production tools tidak boleh tertukar. Tanpa seluruh pin identitas terpercaya, hasil maksimal PENDING. Jangan menyalin nilai dari bundle yang belum dipercaya lalu menganggapnya bukti autentik. SHA menguji integritas dan kesesuaian identitas, bukan tanda tangan atau kejujuran pengumpul. Hasil selalu menyatakan `production_gate_passed=false`; tidak mengesahkan Fase 11, host native, atau metrik produksi hanya berdasarkan klaim JSON.

`bundle-manifest.json` schema1 berisi `files`, map nama `public/<file>` ke `{sha256,size}`; manifest tidak mencantumkan dirinya sendiri. Seluruh file harus tercantum persis. `public/run-manifest.json` mengikat `run_id`, mode `g10`, platform `linux/amd64`, SHA file `source-manifest.json`, map source SHA yang sama, serta image backend dan agent dengan ID SHA256. File `image-manifest.json` memuat map image yang sama. Pin `--expected-source-sha256` adalah SHA byte file source-manifest, bukan commit Git.

`status.json`, `analysis.json`, dan seluruh proof mengandung identitas run/source/image yang sama. Analysis wajib mencatat kriteria normal/mixed/agent50/cleanup, kegagalan, dan hash file bukti aktual. Proof index schema1 mempunyai map `proofs` untuk `normal`, `mixed`, `agent50`, `raw_failures`, `cleanup`, `host_profile`, `ops`; setiap entry menunjuk `{file:"public/<role>-proof.json"}`. Proof memiliki status PASS/FAIL/PENDING dan `evidence_files` yang menunjuk file raw lain di inventory. Status FAIL analysis atau mandatory check tidak dapat ditutupi summary PASS.

Normal minimal 3.600 detik, mixed minimal 21.600 detik, sample >0 dan gap maksimal90detik. Agent minimal50, minimal10file/agent dan10perubahan/menit/agent; accepted/sent harus cocok, spool drained, terminal failure nol. `raw500_count` adalah bukti50×10file final, **bukan HTTP500**; wajib minimal500 hash file beserta klasifikasi error. Verifier membandingkan ulang seluruh map `(node,path) → hash` expected dan actual dalam `agent50-hash-proof.json`; summary PASS tidak menggantikan500row aktual. Data kurang tetap PENDING/FAIL, tidak mengakumulasi durasi dari run sebelumnya. Smoke tidak meluluskan G10.

Jalankan tes verifier:

```sh
python3 -m unittest discover -s docs/migration/phase-10/devserver-validation -p test_verify_bundle.py -v
```

Fixture unit bersifat sintetis dan hanya menguji aturan verifier. Fixture PASS tidak merupakan hasil devserver nyata.

Untuk proof PASS, verifier merekonstruksi durasi dari event phase_start/phase_end dan elapsed monotonic aktual; sample JSONL harus berada dalam window yang sama, berurutan, serta selaras waktu wall/monotonic. Summary durasi panjang tidak dapat menggantikan raw window yang pendek. Status SMOKE_NOT_G10 menghasilkan PENDING, kecuali ada kegagalan integritas atau mandatory failure yang tetap FAIL.
