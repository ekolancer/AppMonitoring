import { useState, useEffect } from "react";
import { TrendingUp, TrendingDown } from "lucide-react";
import { cn } from "@/lib/utils";
import React from "react";

function useAnimatedNumber(value, duration = 800) {
  const [display, setDisplay] = useState(0);
  useEffect(() => {
    let start = 0;
    const end = Number(value) || 0;
    const increment = end / (duration / 16);
    const timer = setInterval(() => {
      start += increment;
      if (start >= end) { setDisplay(end); clearInterval(timer); }
      else { setDisplay(Math.floor(start)); }
    }, 16);
    return () => clearInterval(timer);
  }, [value, duration]);
  return display;
}

export function StatCard({ label, value, icon: Icon, iconBg, iconColor, subtext, badge }) {
  const isNumeric = typeof value === "number" || (!isNaN(value) && !isNaN(parseFloat(value)));
  const animatedValue = useAnimatedNumber(isNumeric ? value : 0);
  const displayValue = isNumeric ? animatedValue : value;

  // Badge coloring
  const getBadgeClass = (type) => {
    switch (type) {
      case "success": return "bg-emerald-500/10 text-nw-success-ink border border-emerald-500/20";
      case "warning": return "bg-amber-500/10 text-nw-warning border border-amber-500/20";
      case "danger":  return "bg-rose-500/10 text-nw-danger-ink border border-rose-500/20";
      case "primary": return "bg-indigo-500/10 text-nw-primary-ink border border-indigo-500/20";
      default:        return "bg-white/5 text-nw-text-secondary border border-white/10";
    }
  };

  return (
    <div className="group relative nw-card p-5 transition-all duration-300 hover:-translate-y-0.5 hover:border-nw-border-strong overflow-hidden flex flex-col justify-between min-h-[145px]">
      {/* Glow effect matching icon color */}
      <div className={cn(
        "absolute top-0 right-0 w-32 h-32 blur-[60px] rounded-full -mr-16 -mt-16 opacity-0 group-hover:opacity-100 transition-opacity duration-500 pointer-events-none",
        iconColor?.includes("warning") ? "bg-amber-500/10" : 
        iconColor?.includes("purple") ? "bg-purple-500/10" : "bg-nw-primary/10"
      )} />

      {/* Top Row: Label and Icon */}
      <div className="relative z-10 flex justify-between items-start">
        <span className="text-[12px] font-bold text-[#8A99AF] uppercase tracking-widest">
          {label}
        </span>
        <div className={cn(
          "w-9 h-9 rounded-sm flex items-center justify-center transition-all duration-300 group-hover:scale-105",
          iconBg ? iconBg : "bg-white/5 border border-white/10"
        )}>
          <Icon size={18} className={iconColor} />
        </div>
      </div>

      {/* Middle Row: Big Value */}
      <div className="relative z-10 mt-2 flex items-baseline gap-2">
        <span className="text-3xl font-extrabold text-[#DEE4EE] tracking-tight tabular-nums">
          {displayValue}
        </span>
        {badge?.pulse && (
          <span className="relative flex h-2.5 w-2.5 self-center">
            <span className="animate-ping absolute inline-flex h-full w-full rounded-full bg-emerald-400 opacity-75"></span>
            <span className="relative inline-flex rounded-full h-2.5 w-2.5 bg-emerald-500"></span>
          </span>
        )}
      </div>

      {/* Bottom Row: Subtext and Status Pill */}
      <div className="relative z-10 mt-4 pt-3 border-t border-[#2E3A47]/30 flex items-center justify-between gap-4">
        <span className="text-[11px] text-[#8A99AF] font-medium truncate">
          {subtext}
        </span>
        {badge && (
          <span className={cn(
            "text-[9px] font-extrabold px-2 py-0.5 rounded-sm uppercase tracking-wider shrink-0",
            getBadgeClass(badge.type)
          )}>
            {badge.text}
          </span>
        )}
      </div>
    </div>
  );
}
