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

export const domainHealthLabels = {
  healthy: "Healthy",
  degraded: "Degraded",
  unstable: "Unstable",
  down: "Down",
  application_error: "Application Error",
  maintenance: "Maintenance",
  unknown: "Unknown",
  stale: "Stale",
};

export const domainHealthTones = {
  healthy: "green",
  degraded: "amber",
  unstable: "amber",
  down: "red",
  application_error: "red",
};

export function domainHealth(entry) {
  if (entry.monitoring_paused) return "maintenance";
  if (entry.checked_at == null || ["missing", "unknown"].includes(entry.observationState))
    return "unknown";
  if (entry.observationState === "stale" || entry.stale) return "stale";
  if (entry.refreshFailed || typeof entry.http?.online !== "boolean") return "unknown";
  if (entry.flapping === true) return "unstable";

  const http = entry.http;
  if (
    ["below_minimum", "above_maximum"].includes(http.response_size_validation) ||
    http.required_endpoint_failed === true ||
    http.status_mismatch === true ||
    http.keyword_validation === "missing" ||
    http.forbidden_keyword_validation === "detected" ||
    ["mismatch", "missing", "not_html", "invalid_encoding"].includes(http.title_validation) ||
    http.final_url_validation === "mismatch"
  ) return "application_error";

  if (http.status_code != null && (
    (http.online && http.response_size_validation === "incomplete") ||
    http.keyword_validation === "incomplete" ||
    http.forbidden_keyword_validation === "incomplete" ||
    http.title_validation === "incomplete"
  )) return "degraded";
  if (!http.online) return http.status_code != null && !http.error ? "application_error" : "down";
  if (http.latency_threshold_exceeded === true || entry.latency_anomaly === true || http.error)
    return "degraded";
  return "healthy";
}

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
