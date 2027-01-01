import { ContentState } from "@/components/ContentState";
import { useEffect, useState } from "react";
import { CalendarDays } from "lucide-react";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "./ui/select";
import { api } from "../lib/api";
import { jakartaMonth } from "../lib/period";

const months = ["Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des"];
const monthName = new Intl.DateTimeFormat("id-ID", { month: "long", year: "numeric", timeZone: "UTC" });
const decimal = new Intl.NumberFormat("id-ID", { maximumFractionDigits: 1 });
const signedDecimal = new Intl.NumberFormat("id-ID", { maximumFractionDigits: 1, signDisplay: "exceptZero" });
const scaleSteps = 14;

function summarizeMonths(year, days) {
  // Each observed day has equal weight within its month.
  const totals = months.map(() => ({ percentSum: 0, days: 0 }));
  for (const { date, samples, online } of days) {
    const month = Number(date.slice(5, 7)) - 1;
    const total = totals[month];
    if (!total || !date.startsWith(`${year}-`) || samples <= 0) continue;
    total.percentSum += 100 * online / samples;
    total.days += 1;
  }

  return totals.map(({ percentSum, days }, index) => ({
    index,
    label: monthName.format(new Date(Date.UTC(year, index, 1))),
    value: days ? percentSum / days : null,
    days,
  }));
}

function display(value) {
  return value === null ? "—" : `${decimal.format(value)}%`;
}

function MonthColumn({ month, selected, onSelect, onPreview }) {
  const height = month.value > 0 ? Math.max(1, Math.round(month.value * scaleSteps / 100)) : 0;
  return (
    <button type="button" className="dashboard-trend-month" data-empty={month.value === null}
      onMouseEnter={() => onPreview(month.index)} onMouseLeave={() => onPreview(null)}
      onFocus={() => onPreview(month.index)} onBlur={() => onPreview(null)}
      aria-pressed={selected} onClick={onSelect}
      aria-label={`${month.label}, ${month.value === null ? "tanpa data" : display(month.value) + " online"}`}>
      <span className="dashboard-trend-dots" aria-hidden="true">
        {Array.from({ length: scaleSteps }, (_, index) => {
          const level = scaleSteps - index;
          const tip = month.value !== null && level === Math.max(1, height);
          return <i key={index} data-filled={level <= height} data-zero={height === 0 && tip}
            data-edge={level === height || level === height - 1} data-tip={tip} />;
        })}
      </span>
      <span className="dashboard-trend-month-label">{months[month.index]}</span>
    </button>
  );
}

export function GlobalTrend() {
  const currentYear = Number(jakartaMonth().slice(0, 4));
  const [year, setYear] = useState(currentYear);
  const [preview, setPreview] = useState(null);
  const [selection, setSelection] = useState(null);
  const [result, setResult] = useState(null);
  const [retry, setRetry] = useState(0);

  useEffect(() => {
    const controller = new AbortController();
    api.getGlobalTrend(year, { signal: controller.signal })
      .then(({ days }) => {
        if (!controller.signal.aborted) setResult({ year, retry, months: summarizeMonths(year, days) });
      })
      .catch(() => {
        if (!controller.signal.aborted) setResult({ year, retry, error: true });
      });
    return () => controller.abort();
  }, [year, retry]);

  const snapshot = result?.year === year && result.retry === retry ? result : null;
  const series = snapshot?.months ?? [];
  const observed = series.filter(month => month.value !== null);
  const average = observed.length ? observed.reduce((sum, month) => sum + month.value, 0) / observed.length : null;
  const active = series[preview ?? selection];
  const previous = active ? series[active.index - 1] : null;
  const change = active?.value != null && previous?.value != null ? active.value - previous.value : null;

  return (
    <section className="dashboard-panel dashboard-global-trend" aria-label="Global Trend tahunan">
      <header>
        <h2>Global Trend</h2>
        <Select value={String(year)} onValueChange={value => {
          setPreview(null);
          setYear(Number(value));
          setSelection(null);
        }}>
          <SelectTrigger aria-label="Tahun Global Trend" className="dashboard-trend-year-trigger">
            <CalendarDays size={15} aria-hidden="true" />
            <SelectValue />
          </SelectTrigger>
          <SelectContent align="end" className="dashboard-trend-year-menu">
            {Array.from({ length: currentYear - 1969 }, (_, index) => currentYear - index)
              .map(option => <SelectItem key={option} value={String(option)}>Tahun {option}</SelectItem>)}
          </SelectContent>
        </Select>
      </header>
      <div className="dashboard-trend-summary">
        <div className="dashboard-trend-reading">
          <div><strong>{display(average)}</strong><span tabIndex={0} data-noc-tip="Rata-rata bulan yang memiliki data">Uptime tahunan</span></div>

        </div>
        {active && <div className="dashboard-trend-detail" aria-live="polite">
            <div>
              <strong>{display(active.value)}</strong>
              {change !== null && <span className="dashboard-trend-delta" data-negative={change < 0}
                aria-label={`${signedDecimal.format(change)} poin persentase dibanding bulan sebelumnya`}>
                {signedDecimal.format(change)} pp
              </span>}
            </div>
            <span>{active.label} · {active.value === null ? "Tanpa data" : `${active.days} hari dengan data`}</span>
        </div>}
      </div>
      {!snapshot ? <ContentState compact className="dashboard-trend-message" kind="loading" title="Memuat histori tahunan…" />
        : snapshot.error ? <ContentState compact className="dashboard-trend-message" kind="error"
          title="Global Trend gagal dimuat." action="Coba lagi" onAction={() => setRetry(value => value + 1)} /> : <>
          <div className="dashboard-trend-year" aria-label="Rata-rata persentase online per bulan">
            {series.map(month => <MonthColumn key={month.index} month={month}
              selected={selection === month.index} onPreview={setPreview} onSelect={() => setSelection(selected => selected === month.index ? null : month.index)} />)}
          </div>
          {observed.length > 0 && <div className="noc-extremes">
            <span>Tertinggi {display(Math.max(...observed.map(m => m.value)))}</span>
            <span>Terendah {display(Math.min(...observed.map(m => m.value)))}</span>
          </div>}
          {observed.length === 0 && <p className="dashboard-trend-empty" role="status">Belum ada data untuk tahun ini.</p>}
        </>}
    </section>
  );
}
