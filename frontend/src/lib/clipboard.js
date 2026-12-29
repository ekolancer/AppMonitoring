export async function copyText(text) {
  if (typeof navigator.clipboard?.writeText === "function") {
    try { await navigator.clipboard.writeText(text); return; }
    catch { /* A browser policy may deny the async clipboard even on HTTPS. */ }
  }
  const focused = document.activeElement;
  const selection = document.getSelection();
  const ranges = selection ? Array.from({ length: selection.rangeCount }, (_, i) => selection.getRangeAt(i).cloneRange()) : [];
  const field = document.createElement("textarea");
  field.value = text;
  field.readOnly = true;
  field.style.cssText = "position:fixed;left:-9999px;top:0";
  document.body.appendChild(field);
  try {
    field.select();
    if (typeof document.execCommand !== "function" || !document.execCommand("copy")) {
      throw new Error("Tidak dapat menyalin otomatis. Pilih teks credential lalu salin secara manual.");
    }
  } finally {
    field.remove();
    focused?.focus({ preventScroll: true });
    if (selection) {
      selection.removeAllRanges();
      for (const range of ranges) selection.addRange(range);
    }
  }
}
