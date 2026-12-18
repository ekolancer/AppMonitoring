import { useEffect, useId, useRef, useState } from "react";
import {
  Activity,
  ChevronLeft,
  ChevronRight,
  RefreshCw,
  X,
} from "lucide-react";
import { api } from "../lib/api";
import {
  HEALTH_LEVELS,
  dateKey,
  dayHealth,
  jakartaDateKey,
  monthLength,
  summarizeHealth,
} from "../lib/health-matrix";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "./ui/select";
import "./health-matrix.css";

const MONTHS = [
  "Januari",
  "Februari",
  "Maret",
  "April",
  "Mei",
  "Juni",
  "Juli",
  "Agustus",
  "September",
  "Oktober",
  "November",
  "Desember",
];
const SHORT_MONTHS = [
  "Jan",
  "Feb",
  "Mar",
  "Apr",
  "Mei",
  "Jun",
  "Jul",
  "Agt",
  "Sep",
  "Okt",
  "Nov",
  "Des",
];
const format = (value, decimals = 0) =>
  value == null
    ? "—"
    : new Intl.NumberFormat("id-ID", {
        maximumFractionDigits: decimals,
      }).format(value);
const fullDate = (key) =>
  new Intl.DateTimeFormat("id-ID", {
    day: "numeric",
    month: "long",
    year: "numeric",
    timeZone: "Asia/Jakarta",
  }).format(new Date(`${key}T05:00:00Z`));

export function HealthMatrix({ entry, config }) {
  const today = jakartaDateKey();
  const [currentYear, currentMonth] = today.split("-").map(Number);
  const [year, setYear] = useState(currentYear);
  const [month, setMonth] = useState(currentMonth - 1);
  const [retry, setRetry] = useState(0);
  const [result, setResult] = useState(null);
  const [active, setActive] = useState(null);
  const [focusDate, setFocusDate] = useState(null);
  const root = useRef(null),
    lastTrigger = useRef(null);
  const skipFocus = useRef(false);
  const tooltipId = useId();
  const { domain, checked_at: checkedAt } = entry;

  useEffect(() => {
    const controller = new AbortController();
    api
      .getDailySummary(domain, year, { signal: controller.signal })
      .then((data) => {
        if (!Array.isArray(data.days))
          throw new Error("Ringkasan harian tidak valid.");
        if (!controller.signal.aborted)
          setResult({ domain, year, checkedAt, retry, days: data.days });
      })
      .catch((error) => {
        if (!controller.signal.aborted)
          setResult({ domain, year, checkedAt, retry, error: error.message });
      });
    return () => controller.abort();
  }, [domain, year, checkedAt, retry]);

  useEffect(() => {
    const closeOutside = (event) => {
      if (!root.current?.contains(event.target)) setActive(null);
    };
    const escape = (event) => {
      if (event.key === "Escape") setActive(null);
    };
    document.addEventListener("pointerdown", closeOutside);
    document.addEventListener("keydown", escape);
    return () => {
      document.removeEventListener("pointerdown", closeOutside);
      document.removeEventListener("keydown", escape);
    };
  }, []);

  const snapshot =
    result?.domain === domain &&
    result.year === year &&
    result.checkedAt === checkedAt &&
    result.retry === retry
      ? result
      : null;
  const loading = !snapshot,
    error = snapshot?.error;
  const summary = summarizeHealth(snapshot?.days, year, today);
  const activeDay = active && summary.byDate.get(active.key);
  const activeHealth = dayHealth(activeDay, config);
  const annualFocus =
    focusDate ?? (year === currentYear ? today : dateKey(year, 0, 1));
  const monthStart = dateKey(year, month, 1),
    monthEnd = dateKey(year, month, monthLength(year, month));
  const calendarFocus =
    focusDate && focusDate >= monthStart && focusDate <= monthEnd
      ? focusDate
      : today >= monthStart && today <= monthEnd
        ? today
        : monthStart;
  const changeMonth = (value) => {
    setMonth(value);
    setActive(null);
    setFocusDate(null);
  };
  const moveFocus = (event, key, calendar) => {
    const [y, m, d] = key.split("-").map(Number);
    let next;
    if (["ArrowLeft", "ArrowRight"].includes(event.key)) {
      const date = new Date(
        Date.UTC(y, m - 1, d + (event.key === "ArrowLeft" ? -1 : 1)),
      );
      next = date.toISOString().slice(0, 10);
    } else if (["ArrowUp", "ArrowDown"].includes(event.key)) {
      const direction = event.key === "ArrowUp" ? -1 : 1;
      next = calendar
        ? new Date(Date.UTC(y, m - 1, d + 7 * direction))
            .toISOString()
            .slice(0, 10)
        : dateKey(
            y,
            m - 1 + direction,
            Math.min(d, monthLength(y, m - 1 + direction)),
          );
    } else if (event.key === "Home") next = dateKey(y, m - 1, 1);
    else if (event.key === "End")
      next = dateKey(y, m - 1, monthLength(y, m - 1));
    else return;
    event.preventDefault();
    const target = event.currentTarget
      .closest(calendar ? ".health-month-grid" : ".health-annual-grid")
      ?.querySelector(`button[data-date="${next}"]:not(:disabled)`);
    target?.focus();
  };
  const showDay = (event, key, pinned = false) => {
    if (!pinned && active?.pinned) return;
    const box = event.currentTarget.getBoundingClientRect(),
      bounds = root.current.getBoundingClientRect();
    lastTrigger.current = event.currentTarget;
    setActive((previous) =>
      pinned && previous?.pinned && previous.key === key
        ? null
        : {
            key,
            pinned,
            left: Math.max(
              16,
              Math.min(box.left - bounds.left - 140, bounds.width - 300 - 16),
            ),
            top: Math.max(
              16,
              Math.min(
                box.top - bounds.top > 290
                  ? box.top - bounds.top - 280
                  : box.bottom - bounds.top + 12,
                bounds.height - 280 - 16,
              ),
            ),
          },
    );
  };
  const cell = (m, day, calendar = false) => {
    const key = dateKey(year, m, day),
      future = key > today,
      data = summary.byDate.get(key),
      health = dayHealth(data, config);
    const selected = active?.key === key;
    const label = `${fullDate(key)} · ${future ? "Hari mendatang" : health.label}${data ? ` · ${format(data.uptimePct, 2)}% online · ${format(data.avgLat, 2)} ms` : ""}`;
    return (
      <button
        key={key}
        type="button"
        className={`health-day${selected ? " is-selected" : ""}`}
        data-date={key}
        data-health={health.key}
        disabled={future || loading || Boolean(error)}
        tabIndex={key === (calendar ? calendarFocus : annualFocus) ? 0 : -1}
        style={{
          "--health-color": health.color,
          "--health-opacity": future ? 0.3 : health.opacity,
        }}
        aria-label={label}
        aria-pressed={Boolean(selected && active.pinned)}
        aria-describedby={selected ? tooltipId : undefined}
        onPointerEnter={(event) => {
          if (event.pointerType === "mouse") showDay(event, key);
        }}
        onPointerLeave={() =>
          setActive((previous) => (previous?.pinned ? previous : null))
        }
        onFocus={(event) => {
          setFocusDate(key);
          if (skipFocus.current) skipFocus.current = false;
          else showDay(event, key);
        }}
        onBlur={() =>
          setActive((previous) => (previous?.pinned ? previous : null))
        }
        onClick={(event) => showDay(event, key, true)}
        onKeyDown={(event) => moveFocus(event, key, calendar)}
      >
        <span className="health-day-shape" aria-hidden="true" />
        {calendar && (
          <span className="health-day-number" aria-hidden="true">
            {day}
          </span>
        )}
      </button>
    );
  };
  const startOffset = (new Date(Date.UTC(year, month, 1)).getUTCDay() + 6) % 7;
  const daysInYear = MONTHS.reduce((total, _, index) => total + monthLength(year, index), 0);
  const footer = [
    ["Total observasi", summary.total ? format(summary.total) : "—"],
    [
      "Sampel online",
      summary.uptime == null ? "—" : `${format(summary.uptime, 2)}%`,
      !loading && !error && summary.uptime != null && (
        <span className="health-uptime-ring" style={{ "--health-uptime": `${summary.uptime}%` }} aria-hidden="true" />
      ),
    ],
    [
      "Hari dengan data",
      summary.activeDays ? `${format(summary.activeDays)} hari` : "—",
      !loading && !error && summary.activeDays > 0 && (
        <small>dari {daysInYear} hari</small>
      ),
    ],
  ];

  return (
    <section
      ref={root}
      className="monitoring-panel health-matrix"
      aria-label="Health Matrix"
      aria-busy={loading}
    >
      <header className="health-matrix-header">
        <div className="health-matrix-title">
          <Activity size={20} aria-hidden="true" />
          <h2>Health Matrix</h2>
        </div>
        <p className="health-matrix-description">
          <span className="health-description-wide">
            Kesehatan harian berdasarkan uptime dan rata-rata latency
          </span>
          <span className="health-description-mobile">
            Kesehatan harian · uptime dan latency
          </span>
        </p>
        <Select
          value={String(year)}
          onValueChange={(value) => {
            setYear(Number(value));
            setMonth(Number(value) === currentYear ? currentMonth - 1 : 11);
            setFocusDate(null);
            setActive(null);
          }}
        >
          <SelectTrigger
            aria-label="Tahun Health Matrix"
            className="health-year-trigger"
          >
            <SelectValue />
          </SelectTrigger>
          <SelectContent align="end" className="health-select-menu">
            {Array.from(
              { length: currentYear - 1969 },
              (_, i) => currentYear - i,
            ).map((value) => (
              <SelectItem key={value} value={String(value)}>
                {value}
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
        <ul className="health-legend" aria-label="Legenda Health Matrix">
          {HEALTH_LEVELS.map((level) => (
            <li key={level.key}>
              <i style={{ background: level.color }} aria-hidden="true" />
              {level.label}
            </li>
          ))}
        </ul>
      </header>
      {error ? (
        <div role="alert" className="health-state">
          <h3>Health Matrix belum tersedia</h3>
          <p>{error}</p>
          <button
            className="monitoring-button"
            onClick={() => {
              setActive(null);
              setRetry((value) => value + 1);
            }}
          >
            <RefreshCw size={16} />
            Coba lagi
          </button>
        </div>
      ) : loading ? (
        <div className="health-state health-state-loading" role="status">
          <RefreshCw size={20} className="animate-spin" />
          <p>Memuat Health Matrix…</p>
        </div>
      ) : (
        <>
          {!summary.activeDays && (
            <p role="status" className="health-empty">
              Belum ada observasi pada tahun {year}.
            </p>
          )}
          <div
            className="health-annual-grid"
            role="group"
            aria-label={`Kalender kesehatan tahunan ${year}. Gunakan tombol panah untuk berpindah tanggal.`}
          >
            <div
              className="health-grid-row health-day-labels"
              aria-hidden="true"
            >
              <span>HARI</span>
              {Array.from({ length: 31 }, (_, i) => (
                <span key={i}>{i + 1}</span>
              ))}
            </div>
            {MONTHS.map((name, m) => (
              <div className="health-grid-row" key={name}>
                <span className="health-month-label" aria-hidden="true">
                  {SHORT_MONTHS[m]}
                </span>
                {Array.from({ length: monthLength(year, m) }, (_, i) =>
                  cell(m, i + 1),
                )}
              </div>
            ))}
          </div>
          <div className="health-month-calendar">
            <div className="health-month-controls">
              <Select
                value={String(month)}
                onValueChange={(value) => changeMonth(Number(value))}
              >
                <SelectTrigger
                  className="health-month-trigger"
                  aria-label="Bulan Health Matrix"
                >
                  <SelectValue />
                </SelectTrigger>
                <SelectContent className="health-select-menu">
                  {MONTHS.map((name, i) => (
                    <SelectItem
                      key={name}
                      value={String(i)}
                      disabled={year === currentYear && i >= currentMonth}
                    >
                      {name} {year}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
              <button
                className="health-month-arrow"
                aria-label="Bulan sebelumnya"
                disabled={month === 0}
                onClick={() => changeMonth(month - 1)}
              >
                <ChevronLeft size={18} />
              </button>
              <button
                className="health-month-arrow"
                aria-label="Bulan berikutnya"
                disabled={
                  month === 11 ||
                  (year === currentYear && month >= currentMonth - 1)
                }
                onClick={() => changeMonth(month + 1)}
              >
                <ChevronRight size={18} />
              </button>
            </div>
            <div className="health-weekdays" aria-hidden="true">
              {["Sen", "Sel", "Rab", "Kam", "Jum", "Sab", "Min"].map((day) => (
                <span key={day}>{day}</span>
              ))}
            </div>
            <div
              className="health-month-grid"
              role="group"
              aria-label={`Kalender ${MONTHS[month]} ${year}`}
            >
              {Array.from({ length: startOffset }, (_, i) => (
                <span key={`blank-${i}`} />
              ))}
              {Array.from({ length: monthLength(year, month) }, (_, i) =>
                cell(month, i + 1, true),
              )}
            </div>
            <p className="health-calendar-hint">
              Pilih tanggal untuk rincian pemeriksaan
            </p>
          </div>
        </>
      )}
      <dl className="health-matrix-stats">
        {footer.map(([label, value, detail]) => (
          <div key={label}>
            <dt>{label}</dt>
            <dd>
              {loading || error ? "—" : value}
              {detail}
            </dd>
          </div>
        ))}
      </dl>
      <p className="monitoring-strip">Periode tahunan · Rekap pemeriksaan domain · WIB</p>
      {active && !loading && !error && (
        <div
          id={tooltipId}
          role={active.pinned ? "group" : "tooltip"}
          aria-label={`Rincian ${fullDate(active.key)}`}
          className="health-day-detail"
          style={{ left: active.left, top: active.top }}
        >
          <h3>{fullDate(active.key)}</h3>
          <p
            style={{
              color: activeDay
                ? activeHealth.color
                : "var(--nw-text-secondary)",
            }}
          >
            {activeHealth.label}
          </p>
          {active.pinned && (
            <button
              className="health-detail-close"
              aria-label="Tutup rincian tanggal"
              onClick={() => {
                setActive(null);
                skipFocus.current = true;
                lastTrigger.current?.focus({ preventScroll: true });
              }}
            >
              <X size={16} />
            </button>
          )}
          {activeDay ? (
            <>
              <dl>
                <div>
                  <dt>Sampel online</dt>
                  <dd>{format(activeDay.uptimePct, 2)}%</dd>
                </div>
                <div>
                  <dt>Rata-rata latency</dt>
                  <dd>
                    {format(activeDay.avgLat, 2)}
                    {activeDay.avgLat != null && " ms"}
                  </dd>
                </div>
                <div>
                  <dt>Total observasi</dt>
                  <dd>{format(activeDay.total)}</dd>
                </div>
              </dl>
              <p>
                {format(activeDay.online)} online · {format(activeDay.offline)}{" "}
                offline
              </p>
            </>
          ) : (
            <p>Belum ada observasi pada tanggal ini.</p>
          )}
          <small>Agregat harian · WIB</small>
        </div>
      )}
    </section>
  );
}
