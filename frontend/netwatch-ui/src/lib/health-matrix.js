export const HEALTH_LEVELS = [
  { key: "healthy", label: "Healthy", color: "#2EE5B5" },
  { key: "good", label: "Baik", color: "#34D399" },
  { key: "stable", label: "Stabil", color: "#A3E635" },
  { key: "slow", label: "Lambat", color: "#FBBF24" },
  { key: "degraded", label: "Degraded", color: "#FB923C" },
  { key: "critical", label: "Kritis", color: "#F87171" },
  { key: "offline", label: "Offline", color: "#EF4444" },
  { key: "empty", label: "Tanpa data", color: "#394654" },
];

export function jakartaDateKey(now = new Date()) {
  return new Intl.DateTimeFormat("en-CA", {
    timeZone: "Asia/Jakarta",
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
  }).format(now);
}

export function dateKey(year, month, day) {
  return `${year}-${String(month + 1).padStart(2, "0")}-${String(day).padStart(2, "0")}`;
}

export function monthLength(year, month) {
  return new Date(Date.UTC(year, month + 1, 0)).getUTCDate();
}

export function summarizeHealth(days, year, today) {
  const byDate = new Map();
  for (const day of days ?? []) {
    if (typeof day.date !== "string" || !/^\d{4}-\d{2}-\d{2}$/.test(day.date))
      continue;
    const [y, m, d] = day.date.split("-").map(Number);
    if (
      y !== year ||
      m < 1 ||
      m > 12 ||
      d < 1 ||
      d > monthLength(y, m - 1) ||
      day.date > today
    )
      continue;
    if (
      !Number.isFinite(day.total) ||
      day.total <= 0 ||
      !Number.isFinite(day.online)
    )
      continue;
    if (day.online < 0 || day.online > day.total) continue;
    byDate.set(day.date, {
      ...day,
      offline: day.total - day.online,
      uptimePct: (day.online / day.total) * 100,
      // The daily API returns zero for a missing latency aggregate. A wholly
      // offline day therefore has no latency value, rather than a false 0 ms.
      avgLat:
        Number.isFinite(day.avg_latency_ms) &&
        (day.avg_latency_ms > 0 || day.online > 0)
          ? day.avg_latency_ms
          : null,
    });
  }
  let total = 0,
    online = 0;
  for (const day of byDate.values()) {
    total += day.total;
    online += day.online;
  }
  return {
    byDate,
    total,
    online,
    uptime: total ? (online / total) * 100 : null,
    activeDays: byDate.size,
  };
}

export function dayHealth(day, config) {
  let key = "empty";
  const multiplier = config?.latency_spike_multiplier || 3.0;
  if (day?.total > 0) {
    const { uptimePct, avgLat } = day;
    if (uptimePct === 0) key = "offline";
    else if (uptimePct < 50) key = "critical";
    else if (uptimePct < 75) key = "degraded";
    else if (uptimePct < 90) key = "slow";
    else if (uptimePct < 95 || avgLat > 400 * multiplier) key = "stable";
    else if (uptimePct < 99 || avgLat > 200 * multiplier) key = "good";
    else key = "healthy";
  }
  const opacity = !day?.total
    ? 0.55
    : day.avgLat > 600 * multiplier
      ? 0.65
      : day.avgLat > 300 * multiplier
        ? 0.8
        : 1;
  return { ...HEALTH_LEVELS.find((level) => level.key === key), opacity };
}
