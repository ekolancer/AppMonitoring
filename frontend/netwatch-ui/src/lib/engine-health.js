export function scheduleLag(status) {
  if (!status?.enabled || !status.next_due_at || !status.observed_at) return null;
  const delta = Date.parse(status.observed_at) - Date.parse(status.next_due_at);
  return Number.isFinite(delta) ? Math.max(0, delta / 1000) : null;
}

export function duration(seconds) {
  if (!Number.isFinite(seconds) || seconds < 0) return "—";
  if (seconds > 0 && seconds < 1) return "<1 dtk";
  if (seconds < 60) return Math.floor(seconds) + " dtk";
  if (seconds < 3600) return Math.floor(seconds / 60) + " m " + Math.floor(seconds % 60) + " dtk";
  return Math.floor(seconds / 3600) + " j " + Math.floor(seconds / 60 % 60) + " m";
}

export function backupState(backup) {
  if (backup?.last_error_present === true) return "Gagal";
  if (backup?.last_error_present !== false) return "—";
  if (backup.last_backup === null) return "Belum ada";
  return Number.isFinite(Date.parse(backup.last_backup)) ? "Berhasil" : "—";
}

export function storageState(health) {
  const volumes = [health?.system, ...(health?.storage ?? [])].filter(Boolean);
  const levels = volumes.map(v => v.storage_state);
  if (levels.includes("critical")) return "Kritis";
  if (levels.includes("warning")) return "Peringatan";
  if (!levels.length || levels.some(level => level !== "healthy")) return "—";
  return "Normal";
}

export function workerState(worker) {
  if (!worker) return { label: "Belum diketahui", tone: "neutral" };
  if (worker.responsive && worker.error_code) return { label: "Terganggu", tone: "warning" };
  if (worker.responsive) return { label: "Online", tone: "ok" };
  if (!worker.last_attempt_at) return { label: "Belum terpantau", tone: "neutral" };
  return { label: "Tidak responsif", tone: "warning" };
}
