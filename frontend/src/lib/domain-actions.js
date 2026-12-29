export function checkAvailability(entry, isAdmin) {
  if (!isAdmin) return "Hanya administrator yang dapat menjalankan pemeriksaan.";
  if (!entry.is_active || !entry.in_use || entry.monitoring_paused) return "Pemantauan dijeda.";
  if (entry._checking) return "Pemeriksaan sedang berjalan.";
  return null;
}

export function operationalNote(value) {
  const text = value.trim();
  if (text.includes("\0") || new TextEncoder().encode(text).length > 4000) {
    throw new Error("Catatan maksimal 4.000 byte dan tidak boleh berisi karakter NUL.");
  }
  return { operational_note: text || null };
}
