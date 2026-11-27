// ─── Domain helpers ───────────────────────────────────────────────────────────

export const clean = (d) =>
  d.trim().toLowerCase().replace(/^https?:\/\//i, "").replace(/\/.*$/, "");

export const statusOf = (e) =>
  e._checking
    ? "checking"
    : e.stale
      ? "unknown"
    : e.checked_at == null
      ? "never"
      : e.http?.online
        ? "online"
        : e.http
          ? "offline"
          : "unknown";

export const sslDaysV = (d) =>
  d == null ? "neutral" : d > 60 ? "green" : d > 14 ? "amber" : "red";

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
