// ─── Domain helpers ───────────────────────────────────────────────────────────

export const clean = (d) =>
  d.trim().toLowerCase().replace(/^https?:\/\//i, "").replace(/\/.*$/, "");

export const monitoringFailure = (entry) => {
  const code = entry.evidence?.error_code || entry.http?.error;
  if (typeof code !== "string" || !code) return null;
  if (code.startsWith("DNS")) return "DNS gagal; periksa nama domain dan DNS server";
  if (["TARGET_NOT_ALLOWED", "HTTPS_DOWNGRADE_DENIED", "INVALID_TARGET"].includes(code)) return "Target ditolak kebijakan jaringan; periksa konfigurasi";
  if (code.startsWith("TLS")) return "TLS gagal; periksa sertifikat target";
  if (code.includes("TIMEOUT") || code === "DEADLINE_EXCEEDED") return "Pemeriksaan melewati batas waktu";
  if (code === "CONNECT_FAILED") return "Koneksi gagal; periksa layanan dan jaringan target";
  return `Pemeriksaan gagal: ${code}`;
};

export function statusOf(entry) {
  if (entry._checking) return "checking";
  if (entry.monitoring_paused) return "paused";
  if (entry.observationState === "missing" || entry.checked_at == null) return "never";
  if (entry.observationState === "stale" || (!entry.observationState && entry.stale)) return "stale";
  if (entry.refreshFailed) return "refresh_failed";
  if (entry.observationState === "unknown") return "unknown";
  if (entry.http?.online === true) return "online";
  if (entry.http?.online === false) return "offline";
  return "unknown";
}

export const monitoringStatusLabels = {
  checking: "Memeriksa…",
  paused: "Dijeda",
  never: "Belum ada observasi",
  stale: "Hasil lama",
  refresh_failed: "Gagal memperbarui",
  online: "Online",
  offline: "Offline",
  unknown: "Belum diketahui",
};

export const sslDaysV = (d, warn, critical) =>
  d == null ? "neutral" : d > (warn ?? 60) ? "green" : d > (critical ?? 14) ? "amber" : "red";

export const gradeV = (g) =>
  !g
    ? "neutral"
    : g.startsWith("A")
      ? "green"
      : g === "B"
        ? "blue"
        : g === "C"
          ? "amber"
          : "red";

// ─── Date formatting (WIB / Asia/Jakarta) ─────────────────────────────────────

export const toDate = (d) => {
  if (!d) return null;
  if (typeof d === "string") {
    let s = d.trim();
    // Handle microsecond stripping for better browser compatibility
    s = s.replace(/\.\d{3,6}/, "");
    if (!/[Zz]$/.test(s) && !/[+-]\d{2}:?\d{2}$/.test(s)) {
      return new Date(s.replace(" ", "T") + "Z");
    }
    return new Date(s);
  }
  return new Date(d);
};

export const fmtShort = (d) => {
  const dt = toDate(d);
  if (!dt) return "—";
  try {
    return new Intl.DateTimeFormat("id-ID", {
      timeZone: "Asia/Jakarta",
      day: "2-digit",
      month: "short",
      hour: "2-digit",
      minute: "2-digit",
      hour12: false,
    }).format(dt);
  } catch {
    return dt.toLocaleString();
  }
};

export const fmtDt = (d) => {
  const dt = toDate(d);
  if (!dt) return "—";
  try {
    return new Intl.DateTimeFormat("id-ID", {
      timeZone: "Asia/Jakarta",
      day: "2-digit",
      month: "short",
      year: "numeric",
      hour: "2-digit",
      minute: "2-digit",
      hour12: false,
    }).format(dt);
  } catch {
    return dt.toLocaleString();
  }
};

export const fmtSecs = (s) => {
  if (s == null) return "—";
  const h = Math.floor(s / 3600),
    m = Math.floor((s % 3600) / 60),
    sec = Math.round(s % 60);
  if (h) return `${h}h ${m}m`;
  if (m) return `${m}m ${sec}s`;
  return `${sec}s`;
};
