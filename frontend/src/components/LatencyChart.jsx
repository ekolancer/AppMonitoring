import { useEffect, useState } from "react";
import {
  Area,
  AreaChart,
  CartesianGrid,
  ReferenceLine,
  ResponsiveContainer,
  Tooltip,
  XAxis,
  YAxis,
} from "recharts";
import { api } from "../lib/api";

import { LatencyRangePicker } from "./LatencyRangePicker";
import { latencyPreset } from "../lib/latency-range";

const clock = { hour: "2-digit", minute: "2-digit", hourCycle: "h23" };
const fullDate = { day: "numeric", month: "short", year: "numeric" };
const format = new Intl.NumberFormat("id-ID", { maximumFractionDigits: 2 });
const wib = (value, options) =>
  new Intl.DateTimeFormat("id-ID", {
    ...options,
    timeZone: "Asia/Jakarta",
  }).format(new Date(value));

function latencyTicks(points, baseline) {
  const values = points.map((point) => point.latency_ms).filter(Number.isFinite);
  if (baseline != null) values.push(baseline);
  const low = Math.min(...values);
  const high = Math.max(...values);
  const target = Math.max(high - low, 10) / 5;
  const unit = 10 ** Math.floor(Math.log10(target));
  const step = [1, 2, 2.5, 5, 10].map((factor) => factor * unit)
    .find((candidate) => candidate >= target);
  const start = Math.max(0, Math.floor(low / step) - 1);
  const end = Math.max(start + 4, Math.ceil(high / step) + 1);
  return Array.from({ length: end - start + 1 }, (_, i) => (start + i) * step);
}

export function LatencyChart({ domain, checkedAt, baseline, config, onClose }) {
  const [range, setRange] = useState(() => latencyPreset("24h"));
  const [result, setResult] = useState(null);
  const [plotWidth, setPlotWidth] = useState(0);
  const [retry, setRetry] = useState(0);

  useEffect(() => {
    const controller = new AbortController();
    const key = { domain, checkedAt, range, retry };
    const active = range.id === "custom" ? range : latencyPreset(range.id);
    api.getDomainLatencyHistory(domain, active, { signal: controller.signal })
      .then(({ points, bucket_minutes, resolution }) => {
        if (!Array.isArray(points)) throw new Error("Respons histori tidak valid.");
        if (!controller.signal.aborted) setResult({ ...key, active, resolution, bucketMinutes: bucket_minutes,
          points: points.map((point) => ({ ...point, time: Date.parse(point.ts) })) });
      })
      .catch((error) => {
        if (!controller.signal.aborted) setResult({ ...key, error: error.message });
      });
    return () => controller.abort();
  }, [domain, checkedAt, range, retry]);

  const snapshot = result?.domain === domain && result.checkedAt === checkedAt &&
    result.range === range && result.retry === retry ? result : null;
  const points = snapshot?.points || [];
  const hasSamples = points.some((point) => Number.isFinite(point.latency_ms));
  const validBaseline = Number.isFinite(baseline) && baseline >= 0 ? baseline : null;
  const spikeThreshold = validBaseline * (config?.latency_spike_multiplier || 3);
  const ticks = hasSamples ? latencyTicks(points, validBaseline) : [];
  const active = snapshot?.active || range;
  const start = Date.parse(active.start);
  const end = Date.parse(active.end);
  const duration = end - start;
  const dayMs = 86400000;
  const axisDate = { day: "numeric", month: "short" };
  const crossesMidnight = wib(start, fullDate) !== wib(end, fullDate);
  const raw = snapshot?.resolution === "raw";
  const calendarMonths = snapshot?.resolution === "month";
  const seriesLabel = raw ? "Latency per pemeriksaan" : "Rata-rata latency";
  const chartResolution = raw ? "Waktu pemeriksaan asli" :
    calendarMonths ? "Rata-rata per bulan" :
    snapshot?.bucketMinutes === 60 ? "Rata-rata per jam" :
    snapshot?.bucketMinutes === 1440 ? "Rata-rata per hari" :
    snapshot?.bucketMinutes >= 1440 ? `Rata-rata per ${snapshot.bucketMinutes / 1440} hari` :
    `Rata-rata per ${snapshot?.bucketMinutes} menit`;
  const timeFormat = calendarMonths
    ? { month: "short", ...(duration > 366 * dayMs ? { year: "numeric" } : {}) }
    : duration <= dayMs ? (crossesMidnight ? { ...axisDate, ...clock } : clock)
      : { ...axisDate, ...(duration > 366 * dayMs ? { year: "numeric" } : {}) };
  const targetTickCount = plotWidth < 480 ? 3 : 6;
  const steps = [1, 2, 5, 10, 15, 30, 60, 120, 180, 360, 720, 1440, 2880, 4320, 7200, 10080];
  const minimumStep = duration / 60000 / (targetTickCount - 1);
  const spacing = (steps.find((step) => step >= minimumStep) ||
    Math.ceil(minimumStep / 1440) * 1440) * 60000;
  const wibOffset = 7 * 3600000;
  const firstTick = Math.ceil((start + wibOffset) / spacing) * spacing - wibOffset;
  const innerTicks = calendarMonths
    ? points.filter((_, index) => index % Math.max(1, Math.ceil(points.length / targetTickCount)) === 0)
        .map(({ time }) => time)
    : Array.from({ length: Math.max(0, Math.ceil((end - firstTick) / spacing)) },
        (_, index) => firstTick + index * spacing);
  const endLabel = wib(end, timeFormat);
  const timeTicks = [start, ...innerTicks.filter((time) => time > start && time < end), end]
    .filter((time, index, all) => time === end ||
      (wib(time, timeFormat) !== endLabel &&
        (index === 0 || wib(time, timeFormat) !== wib(all[index - 1], timeFormat))));

  return (
    <section className="monitoring-panel monitoring-chart" aria-label="Tren latency">
      <div className="monitoring-chart-topline">
        <div>
          <h2>Tren Latency</h2>
          <p className="monitoring-section-description">{wib(start, { ...fullDate, ...clock })} – {wib(end, { ...fullDate, ...clock })} WIB</p>
        </div>
        <div className="monitoring-chart-actions">
          <LatencyRangePicker range={active} onChange={setRange} />
          {onClose && (
            <button type="button" className="monitoring-button monitoring-chart-close" onClick={onClose}>
              Tutup
            </button>
          )}
        </div>
      </div>
      {!snapshot ? (
        <p role="status" className="monitoring-empty">Memuat tren latency…</p>
      ) : snapshot.error ? (
        <div className="monitoring-notice tone-red" role="alert">
          Tren latency gagal dimuat.{" "}
          <button type="button" className="monitoring-button" onClick={() => setRetry((count) => count + 1)}>
            Coba lagi
          </button>
        </div>
      ) : !hasSamples ? (
        <p className="monitoring-empty">Belum ada sampel latency pada periode ini.</p>
      ) : (
        <>
          <p className="monitoring-chart-axis-label">Latency (ms) · {chartResolution}</p>
          <div className="monitoring-chart-plot">
            <ResponsiveContainer width="100%" height="100%" minWidth={0} debounce={50} onResize={setPlotWidth}>
              <AreaChart data={points} margin={{ top: 8, right: validBaseline == null ? 12 : 54, bottom: 4 }}>
                <CartesianGrid syncWithTicks stroke="var(--monitoring-chart-grid)" />
                <XAxis dataKey="time" type="number" scale="time" domain={[start, end]}
                  allowDataOverflow ticks={timeTicks} interval="preserveStartEnd" minTickGap={12} axisLine={false}
                  tickLine={false} tickMargin={10} height={30}
                  tick={{ fill: "var(--nw-text-secondary)", fontSize: 11 }}
                  tickFormatter={(value) => wib(value, timeFormat)} />
                <YAxis width={49} domain={[ticks[0], ticks.at(-1)]} ticks={ticks}
                  axisLine={false} tickLine={false}
                  tick={{ fill: "var(--nw-text-secondary)", fontSize: 11 }}
                  tickFormatter={(value) => format.format(value)} />
                <Tooltip filterNull={false} cursor={{ stroke: "var(--nw-border)", strokeDasharray: "3 3" }}
                  content={({ active, label, payload }) => {
                    if (!active || label == null) return null;
                    const point = payload?.[0]?.payload || points.find(({ time }) => time === Number(label));
                    const value = point?.latency_ms;
                    return (
                      <div className="monitoring-chart-tooltip">
                        <time>{wib(point?.time ?? Number(label), calendarMonths
                          ? { month: "long", year: "numeric" }
                          : { ...fullDate, ...clock, ...(raw ? { second: "2-digit" } : {}) })} · WIB</time>
                        {Number.isFinite(value) ? (
                          <>
                            <strong>{format.format(value)} ms</strong>
                            <span>{format.format(point.sample_count)} pemeriksaan</span>
                            {validBaseline != null && (
                              <span>{value === validBaseline ? "Sama dengan baseline" :
                                `${format.format(Math.abs(value - validBaseline))} ms ${value > validBaseline ? "di atas" : "di bawah"} baseline`}</span>
                            )}
                            {spikeThreshold > 0 && value >= spikeThreshold && <span>Lonjakan latency</span>}
                          </>
                        ) : <span>Tidak ada sampel latency</span>}
                      </div>
                    );
                  }} />
                {validBaseline != null && (
                  <ReferenceLine y={validBaseline} stroke="var(--monitoring-baseline)"
                    strokeWidth={1.75}
                    label={{ position: "right", value: format.format(validBaseline),
                      fill: "var(--monitoring-baseline)", fontSize: 11, fontWeight: 700 }} />
                )}
                <Area type="linear" dataKey="latency_ms" name={seriesLabel}
                  stroke={raw ? "none" : "var(--monitoring-chart-series)"} strokeWidth={2.5}
                  fill={raw ? "none" : "var(--monitoring-chart-series)"} fillOpacity={0.15}
                  baseValue={ticks[0]} connectNulls={false}
                  dot={({ cx, cy, index }) => {
                    if (!Number.isFinite(cx) || !Number.isFinite(cy) ||
                      !Number.isFinite(points[index]?.latency_ms)) return null;
                    if (!raw && points.length > 48 && (Number.isFinite(points[index - 1]?.latency_ms) ||
                      Number.isFinite(points[index + 1]?.latency_ms))) return null;
                    return <circle key={index} cx={cx} cy={cy} r={2.5} fill="var(--monitoring-chart-series)" />;
                  }}
                  activeDot={{ r: 4, fill: "var(--monitoring-chart-series)" }} isAnimationActive={false} />
              </AreaChart>
            </ResponsiveContainer>
          </div>
          <div className="monitoring-chart-legend">
            <span><i className={raw ? "monitoring-chart-legend-dot" : undefined} aria-hidden="true" />{seriesLabel}</span>
            {validBaseline != null && (
              <span title="Rata-rata seluruh histori domain">
                <i aria-hidden="true" />Baseline {format.format(validBaseline)} ms
              </span>
            )}
          </div>
        </>
      )}
    </section>
  );
}
