export function jakartaMonth(date = new Date()) {
  const parts = new Intl.DateTimeFormat("en-CA", { timeZone: "Asia/Jakarta", year: "numeric", month: "2-digit" }).formatToParts(date);
  return `${parts.find(p => p.type === "year").value}-${parts.find(p => p.type === "month").value}`;
}

export const wibTimestamp = value => value ? `${value}${value.length === 16 ? ":00" : ""}+07:00` : undefined;


const jakartaDateFormat = new Intl.DateTimeFormat("sv-SE", { timeZone: "Asia/Jakarta", dateStyle: "short" });
export const jakartaDate = (date = new Date()) => jakartaDateFormat.format(date);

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
