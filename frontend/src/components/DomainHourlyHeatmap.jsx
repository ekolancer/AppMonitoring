import { LayoutGrid } from "lucide-react";
import { useMemo, useState } from "react";

const shortDay = new Intl.DateTimeFormat("id-ID", { day: "numeric", month: "short", timeZone: "UTC" });
const HOURS = Array.from({ length: 24 }, (_, hour) => String(hour).padStart(2, "0"));
const format = new Intl.NumberFormat("id-ID", { maximumFractionDigits: 4 });
const compact = new Intl.NumberFormat("id-ID", { notation: "compact", maximumFractionDigits: 0 });
const modes = [
  { key: "incident_count", label: "Insiden" },
  { key: "p95_latency_ms", label: "Latensi P95 (ms)" },
];

function HeatmapSlot({ date, hour, cell, mode, maximum, onInspect }) {
  const value = cell?.[mode];
  const time = `${date} pukul ${HOURS[hour]}.00 WIB`;
  const measurement = mode === "incident_count" ? "catatan insiden" : "ms P95";
  let label = "di luar periode";
  let content = "·";
  if (cell) {
    label = mode === "incident_count"
      ? `data insiden belum cukup, ${format.format(cell.observed_secs)} dari ${format.format(cell.eligible_secs)} detik teramati`
      : "tanpa sampel latensi";
    content = "—";
  }
  if (value != null) {
    content = format.format(value);
    label = `${content} ${measurement}`;
    if (mode === "p95_latency_ms") label += `, ${format.format(cell.latency_sample_count)} sampel`;
  }
  const strength = value > 0 ? 12 + 34 * Math.sqrt(value / maximum) : 0;
  return <td data-state={!cell ? "outside" : value == null ? "unknown" : "measured"}
    aria-label={`${time}, ${label}`}
    style={strength > 0 ? { "--da-heat-strength": `${strength}%` } : undefined}>
    <button type="button" data-noc-tip={`${time} · ${label}`} aria-label={`${time}, ${label}`} onClick={() => onInspect(`${time} · ${label}`)}>
      {value != null && content.length > 4 ? compact.format(value) : content}
    </button>
  </td>;
}

export function DomainHourlyHeatmap({ heatmap }) {
  const [mode, setMode] = useState("incident_count");
  const [block, setBlock] = useState(1);
  const [detail, setDetail] = useState("");
  const days = useMemo(() => {
    const result = new Map();
    for (const cell of heatmap?.cells ?? []) {
      if (!result.has(cell.date)) result.set(cell.date, []);
      result.get(cell.date)[cell.hour] = cell;
    }
    return result;
  }, [heatmap]);
  if (!days.size) return null;
  const maximum = Math.max(1, ...heatmap.cells.map(cell => cell[mode] ?? 0));
  return <section className="da-incidents da-heatmap" aria-labelledby="domain-hourly-heatmap">
    <header className="da-table-title">
      <h2 id="domain-hourly-heatmap"><LayoutGrid />Heatmap insiden dan latensi</h2>
      <div className="da-heatmap-controls" data-noc-segments="" role="group" aria-label="Metrik heatmap">
        {modes.map(item => <button key={item.key} type="button" className="da-action"
          aria-pressed={mode === item.key} onClick={() => { setMode(item.key); setDetail(""); }}>{item.label}</button>)}
      </div>
    </header>
    <p className="da-notice" id="domain-heatmap-legend">
      {mode === "incident_count"
        ? "Jumlah catatan insiden yang beririsan dengan tiap jam. 0 berarti waktu yang memenuhi syarat SLA teramati penuh tanpa insiden. — berarti data belum cukup."
        : "P95 dihitung dari sampel latensi yang memenuhi syarat SLA pada tiap jam. — berarti tanpa sampel latensi."}
      {" "}· berarti di luar periode.
    </p>
    {mode === "incident_count" && !heatmap.incident_metrics_complete &&
      <p className="da-notice">Sebagian riwayat insiden atau observasi perlu rekonsiliasi.</p>}
    {detail && <p role="status">{detail}</p>}
    <div data-block={block} className="da-heatmap-scroll" role="region" aria-label="Tabel heatmap, dapat digulir" tabIndex={0}>
      <table className="da-heatmap-table" data-metric={mode} aria-describedby="domain-heatmap-legend">
        <caption className="sr-only">{modes.find(item => item.key === mode).label} menurut tanggal dan jam WIB</caption>
        <thead><tr><th scope="col">Tgl WIB</th>{HOURS.map(hour =>
          <th key={hour} scope="col" aria-label={`Pukul ${hour}.00 WIB`}>{hour}</th>)}</tr></thead>
        <tbody>{Array.from(days, ([date, cells]) => <tr key={date}>
          <th scope="row"><time dateTime={date}>{shortDay.format(new Date(date))}</time></th>
          {HOURS.map((hour, index) => <HeatmapSlot key={hour} date={date} hour={index}
            cell={cells[index]} mode={mode} maximum={maximum} onInspect={setDetail} />)}
        </tr>)}</tbody>
      </table>
    </div>
    <div className="da-hours" data-noc-segments="" role="group" aria-label="Jam WIB">
      {["00–07", "08–15", "16–23"].map((label, index) =>
        <button type="button" className="da-action" key={label} aria-pressed={block === index}
          onClick={() => { setBlock(index); setDetail(""); }}>{label}</button>)}
    </div>
  </section>;
}
