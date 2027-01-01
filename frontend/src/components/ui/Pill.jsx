import { cn } from "@/lib/utils";

export function Pill({ v = "neutral", children, className = "" }) {
  const variants = {
    green:   "bg-nw-success/15 text-nw-success-ink",
    red:     "bg-nw-danger/15 text-nw-danger-ink",
    amber:   "bg-nw-warning/15 text-nw-warning",
    blue:    "bg-nw-primary/15 text-nw-primary-ink",
    teal:    "bg-teal-500/15 text-teal-400",
    purple:  "bg-purple-500/15 text-purple-400",
    neutral: "bg-white/5 text-nw-text-secondary border border-nw-border",
  };

  return (
    <span className={cn(
      "inline-flex items-center gap-1.5 px-2.5 py-0.5 text-[11px] font-semibold rounded-md transition-colors",
      variants[v] || variants.neutral,
      className
    )}>
      {children}
    </span>
  );
}
