# Regression tests

Deployment aplikasi memakai Compose root. Direktori ini hanya menyimpan harness pengujian: lifecycle Compose, restore NetWatch UI, backup native, config recovery dan HTTP internal. Instruksi lengkap ada di [docs/TESTING.md](../../../docs/TESTING.md). Fixture restore memakai project appmon-restore-test dan menolak volume/container yang sudah ada; jangan arahkan helper ke instalasi aktif.
