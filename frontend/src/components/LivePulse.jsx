import { useState, useEffect, useRef } from "react";
import { cn } from "@/lib/utils";

/**
 * Circular countdown ring showing time until next scheduler check.
 * schedStatus: { next_run, interval_label, scheduler_interval (seconds) }
 */
export function LivePulseRing({ schedStatus, size = 32 }) {
  const [progress, setProgress] = useState(1);
  const [secsLeft, setSecsLeft] = useState(null);
  const rafRef = useRef(null);

  useEffect(() => {
    if (!schedStatus?.next_run || !schedStatus?.scheduler_interval) return;
    const interval = schedStatus.scheduler_interval * 1000;

    const tick = () => {
      const now = Date.now();
      const nextMs = new Date(schedStatus.next_run).getTime();
      const remaining = Math.max(0, nextMs - now);
      const pct = Math.min(1, remaining / interval);
      setProgress(pct);
      setSecsLeft(Math.ceil(remaining / 1000));
      rafRef.current = setTimeout(tick, 1000);
    };
    tick();
    return () => clearTimeout(rafRef.current);
  }, [schedStatus?.next_run, schedStatus?.scheduler_interval]);

  const r = (size - 4) / 2;
  const circ = 2 * Math.PI * r;
  const dash = circ * progress;
  const gap = circ - dash;

  const strokeColor = progress > 0.5 ? "#10B981" : progress > 0.2 ? "#F59E0B" : "#EF4444";

  return (
    <div className="relative flex items-center justify-center flex-shrink-0" style={{ width: size, height: size }}>
      <svg width={size} height={size} className="-rotate-90">
        {/* Track */}
        <circle
          cx={size / 2} cy={size / 2} r={r}
          fill="none"
          stroke="rgba(255,255,255,0.05)"
          strokeWidth={2}
        />
        {/* Progress */}
        <circle
          cx={size / 2} cy={size / 2} r={r}
          fill="none"
          stroke={strokeColor}
          strokeWidth={2}
          strokeDasharray={`${dash} ${gap}`}
          strokeLinecap="round"
          className="transition-all duration-1000 ease-linear"
          style={{ 
            filter: `drop-shadow(0 0 3px ${strokeColor})`,
          }}
        />
      </svg>
      {secsLeft !== null && (
        <span
          className="absolute text-center font-black leading-none uppercase tracking-tighter"
          style={{
            fontSize: size < 36 ? 8 : 10,
            color: strokeColor,
          }}
        >
          {secsLeft > 99 ? `${Math.ceil(secsLeft / 60)}m` : `${secsLeft}s`}
        </span>
      )}
    </div>
  );
}

/**
 * Pulsing dot for online status with softer feel than StatusDot
 */
export function PulseDot({ status, size = 8, className = "" }) {
  const config = {
    online:   { color: "bg-emerald-500", glow: "shadow-emerald-500/50", pulse: true  },
    offline:  { color: "bg-red-500",    glow: "shadow-red-500/50",    pulse: false },
    checking: { color: "bg-indigo-500",   glow: "shadow-indigo-500/50",   pulse: true  },
    unknown:  { color: "bg-slate-700",  glow: "shadow-transparent",    pulse: false },
  }[status] ?? { color: "bg-slate-700", glow: "shadow-transparent", pulse: false };

  return (
    <span
      className={cn(
        "rounded-full flex-shrink-0 inline-block shadow-[0_0_8px]",
        config.color,
        config.glow,
        config.pulse && "animate-pulse",
        className
      )}
      style={{ width: size, height: size }}
    />
  );
}
