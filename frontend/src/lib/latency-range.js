export const presets = [
  ["30m", "30 menit terakhir", 30],
  ["1h", "1 jam terakhir", 60],
  ["6h", "6 jam terakhir", 360],
  ["24h", "24 jam terakhir", 1440],
  ["7d", "7 hari terakhir", 7 * 1440],
  ["30d", "30 hari terakhir", 30 * 1440],
  ["today", "Hari ini"],
  ["month", "Bulan ini"],
  ["year", "Tahun ini"],
];
const offset = 7 * 60 * 60 * 1000;
export const localInput = (time) => new Date(Date.parse(time) + offset).toISOString().slice(0, 16);

export function latencyPreset(id, now = new Date()) {
  const [, label, minutes] = presets.find(([key]) => key === id);
  const end = now.toISOString();
  const localDay = localInput(end).slice(0, 10);
  const midnight = id === "year" ? localDay.slice(0, 4) + "-01-01" :
    id === "month" ? localDay.slice(0, 7) + "-01" : localDay;
  const start = minutes ? now.getTime() - minutes * 60000 :
    Date.parse(midnight + "T00:00:00+07:00");
  return { id, label, start: new Date(start).toISOString(), end };
}

