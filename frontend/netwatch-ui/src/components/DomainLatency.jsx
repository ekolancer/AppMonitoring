import { memo } from "react";
import { latencyTrace } from "../lib/domain-latency";

const number = new Intl.NumberFormat("id-ID", { maximumFractionDigits: 1 });

export const DomainLatency = memo(function DomainLatency({ samples, interval, stale, paused }) {
  const trace = latencyTrace(samples, interval, stale && !paused);
  if (!trace) return <div className="domain-trace empty">Belum ada sampel latensi</div>;
  const { gaps, segments, min, max, count } = trace;
  const range = min === max ? number.format(min) : number.format(min) + "–" + number.format(max);
  const label = `Latensi · ${count} sampel · ${range} ms${gaps.length ? " · Ada celah data" : ""}`;
  return <div role="img" className="domain-trace" aria-label={label}>
    <svg viewBox="0 0 160 28" preserveAspectRatio="none" aria-hidden="true">
      <path d="M4 26H156" className="trace-axis" />
      {segments.map((points, i) => points.length === 1
        ? <circle key={i} cx={points[0][0]} cy={points[0][1]} r="2.2" fill="currentColor" />
        : <polyline key={i} points={points.join(" ")} fill="none" stroke="currentColor"
            strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" vectorEffect="non-scaling-stroke" />)}
      {gaps.length > 0 && <path className="trace-gap" fill="none" vectorEffect="non-scaling-stroke"
        d={gaps.map(x => `M${x - 3} 19l4 -10m0 10l4 -10`).join(" ")} />}
    </svg>
    <span>{range} ms</span>
    <span className={gaps.length ? "trace-gap-label" : ""}>{gaps.length ? "Ada celah" : `${count} sampel`}</span>
  </div>;
});
