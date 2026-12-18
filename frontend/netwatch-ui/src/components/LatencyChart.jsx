import { useId, useState } from "react";
import {
  ComposedChart,
  Area,
  Line,
  XAxis,
  YAxis,
  CartesianGrid,
  Tooltip,
  ResponsiveContainer,
  ReferenceLine,
} from "recharts";
import { TrendingUp, TrendingDown } from "lucide-react";
import { cn } from "@/lib/utils";
import { fmtShort, fmtDt } from "../lib/helpers";

export function LatencyChart({
  data = [],
  baseline,
  config,
  loading = false,
  error = null,
  observationCount = data.length,
  onClose,
}) {
  const fillId = useId();
  const [plotWidth, setPlotWidth] = useState(0);
  const format = (value) =>
    value == null
      ? "—"
      : new Intl.NumberFormat("id-ID", { maximumFractionDigits: 2 }).format(
          value,
        );
  const multiplier = config?.latency_spike_multiplier || 3.0;
  const validBaseline =
    Number.isFinite(baseline) && baseline >= 0 ? baseline : null;
  const spikeThreshold =
    validBaseline != null ? validBaseline * multiplier : null;
  const series = data
    .map((sample) => ({
      ...sample,
      time: Date.parse(sample.ts),
      latency_ms:
        Number.isFinite(sample.latency_ms) && sample.latency_ms >= 0
          ? sample.latency_ms
          : null,
    }))
    .filter((sample) => Number.isFinite(sample.time))
    .sort((a, b) => a.time - b.time);
  const values = series
    .filter((sample) => sample.latency_ms != null)
    .map((sample) => sample.latency_ms);
  const sampleCount = values.length;
  const minimum = sampleCount ? Math.min(...values) : null;
  const peak = sampleCount ? Math.max(...values) : null;
  const average = sampleCount
    ? values.reduce((sum, value) => sum + value, 0) / sampleCount
    : null;
  const oneTime = series.length > 0 && series[0].time === series.at(-1).time;

  const times = [...new Set(series.map((sample) => sample.time))];
  const tickCount = Math.min(times.length, plotWidth < 500 ? 3 : 6);
  const timeTicks =
    tickCount < 2
      ? times
      : Array.from(
          { length: tickCount },
          (_, i) =>
            times[Math.round((i * (times.length - 1)) / (tickCount - 1))],
        );
  return (
    <section
      className="monitoring-panel monitoring-chart"
      aria-label="Tren latency"
    >
      <div className="monitoring-chart-topline">
        <h2>Tren latency</h2>
        {onClose && (
          <button
            className="monitoring-button monitoring-chart-close"
            onClick={onClose}
          >
            Tutup
          </button>
        )}
      </div>
      <p className="monitoring-section-description">
        {sampleCount} sampel latency · {observationCount ?? 0} observasi · halaman ini
      </p>
      {!loading && !error && validBaseline != null && (
        <div className="monitoring-chart-reference">
          <span title="Rata-rata seluruh histori domain">
            Baseline: {format(validBaseline)} ms
          </span>
          <span>Ambang: {format(spikeThreshold)} ms</span>
        </div>
      )}
      {loading ? (
        <p role="status" className="monitoring-empty">
          Memuat analitik latency…
        </p>
      ) : error ? (
        <p role="alert" className="monitoring-notice tone-red">
          Analitik belum tersedia: {error}
        </p>
      ) : sampleCount === 0 ? (
        <p className="monitoring-empty">
          Belum ada sampel latency pada halaman ini.
        </p>
      ) : (
        <>
          <div
            className="monitoring-chart-plot"
            role="img"
            aria-label={`Grafik ${sampleCount} sampel latency dalam milidetik`}
          >
            <span className="monitoring-chart-unit" aria-hidden="true">
              ms
            </span>
            <ResponsiveContainer
              width="100%"
              height="100%"
              minWidth={0}
              debounce={50}
              onResize={(width) => setPlotWidth(width)}
            >
              <ComposedChart
                data={series}
                margin={{ top: 16, right: 12, left: 0, bottom: 4 }}
              >
                <defs>
                  <linearGradient id={fillId} x1="0" x2="0" y1="0" y2="1">
                    <stop offset="0%" stopColor="var(--monitoring-cyan)" stopOpacity={0.24} />
                    <stop offset="100%" stopColor="var(--monitoring-cyan)" stopOpacity={0.02} />
                  </linearGradient>
                </defs>
                <CartesianGrid vertical={false} stroke="var(--nw-border)" />
                <XAxis
                  dataKey="time"
                  type="number"
                  domain={
                    oneTime
                      ? [series[0].time - 60000, series[0].time + 60000]
                      : ["dataMin", "dataMax"]
                  }
                  scale="time"
                  ticks={timeTicks}
                  padding={{ left: 4, right: 4 }}
                  axisLine={false}
                  tickLine={false}
                  tick={{ fill: "var(--nw-text-secondary)", fontSize: 11 }}
                  tickFormatter={(value) =>
                    fmtShort(new Date(value).toISOString()).split(", ").pop()
                  }
                  minTickGap={44}
                  dy={8}
                />
                <YAxis
                  width={40}
                  domain={[
                    0,
                    (maximum) => Math.max(200, Math.ceil(maximum / 100) * 100),
                  ]}
                  tickCount={3}
                  axisLine={false}
                  tickLine={false}
                  tick={{ fill: "var(--nw-text-secondary)", fontSize: 11 }}
                  tickFormatter={(value) => `${value}`}
                  unit=""
                />
                <Tooltip
                  cursor={{
                    stroke: "var(--nw-primary)",
                    strokeDasharray: "3 3",
                  }}
                  content={({ active, payload }) => {
                    const point = payload?.find((item) => item.value != null);
                    if (!active || !point) return null;
                    const value = Number(point.value);
                    if (!Number.isFinite(value)) return null;
                    const diff =
                      validBaseline != null ? value - validBaseline : 0;
                    const isSpike = spikeThreshold && value >= spikeThreshold;
                    const Icon = diff > 0 ? TrendingUp : TrendingDown;
                    return (
                      <div className="monitoring-chart-tooltip">
                        <time>{fmtDt(point.payload.ts)} WIB</time>
                        <strong className={cn(isSpike && "text-nw-warning")}>
                          {format(value)} ms
                        </strong>
                        {isSpike && (
                          <span className="text-nw-warning">
                            Lonjakan latency
                          </span>
                        )}
                        {validBaseline != null ? (
                          <span
                            className={cn(
                              "monitoring-tooltip-diff",
                              diff > 0
                                ? "text-nw-danger-ink"
                                : "text-nw-success-ink",
                            )}
                          >
                            <Icon size={14} />
                            {format(Math.abs(diff))} ms{" "}
                            {diff > 0
                              ? "di atas"
                              : diff < 0
                                ? "di bawah"
                                : "dari"}{" "}
                            baseline
                          </span>
                        ) : null}
                      </div>
                    );
                  }}
                />
                {validBaseline != null ? (
                  <ReferenceLine
                    y={validBaseline}
                    stroke="var(--nw-text-secondary)"
                    strokeDasharray="4 4"
                    strokeWidth={1}
                  />
                ) : null}
                {spikeThreshold ? (
                  <ReferenceLine
                    y={spikeThreshold}
                    stroke="var(--nw-warning)"
                    strokeDasharray="6 2"
                    strokeWidth={1.5}
                    label={{
                      position: "insideTopRight",
                      value: "Ambang lonjakan",
                      fill: "var(--nw-warning)",
                      fontSize: 11,
                    }}
                  />
                ) : null}
                <Area
                  type="linear"
                  dataKey="latency_ms"
                  stroke="none"
                  fill={`url(#${fillId})`}
                  baseValue={0}
                  tooltipType="none"
                  connectNulls={false}
                  isAnimationActive={false}
                />
                <Line
                  type="linear"
                  dataKey="latency_ms"
                  stroke="var(--monitoring-cyan)"
                  strokeWidth={2}
                  dot={{ r: 2.5, fill: "var(--nw-surface)", strokeWidth: 2 }}
                  connectNulls={false}
                  isAnimationActive={false}
                  activeDot={{
                    r: 4,
                    strokeWidth: 0,
                    fill: "var(--monitoring-cyan)",
                  }}
                />
              </ComposedChart>
            </ResponsiveContainer>
          </div>
          <p className="monitoring-chart-caption">
            WIB · Celah menandakan nilai latency tidak tersedia
          </p>
        </>
      )}
      <dl className="monitoring-chart-stats">
        {[
          ["Minimum", minimum],
          ["Rata-rata", average],
          ["Puncak", peak],
        ].map(([label, value]) => (
          <div key={label}>
            <dt>{label}</dt>
            <dd>
              {loading || error
                ? "—"
                : value == null
                  ? "—"
                  : `${format(value)} ms`}
            </dd>
          </div>
        ))}
      </dl>
      {!loading && !error && sampleCount > 0 && (
        <p className="monitoring-strip">
          Rentang latency pada halaman ini · {format(peak - minimum)} ms
        </p>
      )}
    </section>
  );
}
