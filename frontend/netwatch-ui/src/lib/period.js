export function jakartaMonth(date = new Date()) {
  const parts = new Intl.DateTimeFormat("en-CA", { timeZone: "Asia/Jakarta", year: "numeric", month: "2-digit" }).formatToParts(date);
  return `${parts.find(p => p.type === "year").value}-${parts.find(p => p.type === "month").value}`;
}

export const wibTimestamp = value => value ? `${value}${value.length === 16 ? ":00" : ""}+07:00` : undefined;
