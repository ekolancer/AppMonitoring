export function PBar({ value, max, v = "green" }) {
  const pct = Math.min(100, Math.max(0, ((value ?? 0) / max) * 100));
  const colors = {
    green: "#10b981",
    amber: "#f59e0b",
    red:   "#ef4444",
    blue:  "#3C50E0",
    teal:  "#2dd4bf",
  };
  const barColor = colors[v] || "#3C50E0";

  return (
    <div className="h-1.5 w-full rounded-full" style={{ background: "rgba(255,255,255,0.08)" }}>
      <div
        className="h-full rounded-full transition-all duration-700"
        style={{ width: `${pct}%`, background: barColor }}
      />
    </div>
  );
}
