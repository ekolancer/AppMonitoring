// API keys must stay ISO-shaped even with a limited ICU locale set.
const jakartaDateFormat = new Intl.DateTimeFormat("en", {
  timeZone: "Asia/Jakarta",
  year: "numeric",
  month: "2-digit",
  day: "2-digit",
});

export function jakartaDate(date = new Date()) {
  const parts = jakartaDateFormat.formatToParts(date);
  return ["year", "month", "day"].map(type => parts.find(part => part.type === type).value).join("-");
}

export const jakartaMonth = (date = new Date()) => jakartaDate(date).slice(0, 7);

export const wibTimestamp = value => value ? `${value}${value.length === 16 ? ":00" : ""}+07:00` : undefined;

export function reportDateRangeError(startDate, endDate, today) {
  const valid = value => {
    if (!/^\d{4}-\d{2}-\d{2}$/.test(value) || value < "1970-01-01" || value > "2200-12-31") return false;
    const date = new Date(value);
    return Number.isFinite(date.getTime()) && date.toISOString().slice(0, 10) === value;
  };
  if (!valid(startDate) || !valid(endDate)) return "Masukkan tanggal mulai dan tanggal akhir yang valid.";
  if (endDate < startDate) return "Tanggal akhir harus sama dengan atau setelah tanggal mulai.";
  if (endDate > today) return "Tanggal akhir tidak boleh melewati hari ini di WIB.";
  if (Date.parse(endDate) - Date.parse(startDate) >= 31 * 86400000) return "Rentang tidak boleh lebih dari 31 hari kalender.";
  return "";
}
