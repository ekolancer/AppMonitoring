export function PBar({ value, max, v = "green" }) {
  const pct = Math.min(100, Math.max(0, ((value ?? 0) / max) * 100));
  const colors = {
    green: "var(--plot-mint)",
    amber: "var(--plot-warn)",
    red:   "var(--plot-fail)",
    blue:  "var(--plot-series)",
    teal:  "var(--plot-mint)",
  };
  const barColor = colors[v] || "var(--plot-series)";

  return (
    <div className="h-1.5 w-full rounded-full" style={{ background: "var(--plot-track)" }}>
      <div
        className="h-full rounded-full transition-all duration-700"
        style={{ width: `${pct}%`, background: barColor }}
      />
    </div>
  );
}
