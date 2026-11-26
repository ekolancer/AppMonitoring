export function StatusDot({ status }) {
  const cls =
    {
      online:   "bg-emerald-400 shadow-[0_0_6px_rgba(52,211,153,.5)] animate-pulse",
      offline:  "bg-red-400",
      checking: "bg-blue-400 animate-pulse",
      unknown:  "bg-slate-600",
    }[status] ?? "bg-slate-600";

  return <span className={`w-2 h-2 rounded-full flex-shrink-0 ${cls}`} />;
}