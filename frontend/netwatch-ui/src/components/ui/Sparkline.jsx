export function Sparkline({ values = [], color = "#3b82f6", h = 40, w = 80 }) {
  if (values.length < 2) return null;

  const max = Math.max(...values) || 1;
  const min = Math.min(...values);
  const W = typeof w === "number" ? w : 300;

  const pts = values
    .map((v, i) => {
      const x = (i / (values.length - 1)) * W;
      const y = h - ((v - min) / (max - min || 1)) * (h - 6) + 3;
      return `${x},${y}`;
    })
    .join(" ");

  return (
    <svg
      width={typeof w === "number" ? w : "100%"}
      height={h}
      style={{ overflow: "visible", display: "block" }}
    >
      <polyline
        points={pts}
        fill="none"
        stroke={color}
        strokeWidth="1.5"
        strokeLinejoin="round"
        strokeLinecap="round"
      />
    </svg>
  );
}
