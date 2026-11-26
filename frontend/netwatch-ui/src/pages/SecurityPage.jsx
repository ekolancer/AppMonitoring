import { useState, useCallback, useEffect, useRef } from "react";
import {
  Shield,
  ShieldCheck,
  Lock,
  Wifi,
  FileSearch,
  Info,
  RefreshCw,
  CheckCircle2,
  XCircle,
  AlertTriangle,
  ChevronDown,
  X,
  Globe,
  Eye,
  EyeOff,
} from "lucide-react";
import { cn } from "@/lib/utils";
import { api } from "../lib/api";
import { T } from "../lib/i18n";
import { useRole } from "../context/AuthContext";

const GRADE = {
  A: {
    text: "#10b981",
    bg: "rgba(16,185,129,0.12)",
    ring: "rgba(16,185,129,0.25)",
  },
  B: {
    text: "#84cc16",
    bg: "rgba(132,204,22,0.12)",
    ring: "rgba(132,204,22,0.25)",
  },
  C: {
    text: "#f59e0b",
    bg: "rgba(245,158,11,0.12)",
    ring: "rgba(245,158,11,0.25)",
  },
  D: {
    text: "#f97316",
    bg: "rgba(249,115,22,0.12)",
    ring: "rgba(249,115,22,0.25)",
  },
  F: {
    text: "#ef4444",
    bg: "rgba(239,68,68,0.12)",
    ring: "rgba(239,68,68,0.25)",
  },
  "?": {
    text: "#64748b",
    bg: "rgba(100,116,139,0.1)",
    ring: "rgba(100,116,139,0.2)",
  },
};

const SEV_STYLE = {
  high: {
    text: "#ef4444",
    bg: "rgba(239,68,68,0.1)",
    border: "rgba(239,68,68,0.25)",
  },
  medium: {
    text: "#f59e0b",
    bg: "rgba(245,158,11,0.1)",
    border: "rgba(245,158,11,0.25)",
  },
  low: {
    text: "#94a3b8",
    bg: "rgba(148,163,184,0.08)",
    border: "rgba(148,163,184,0.15)",
  },
  info: {
    text: "#3b82f6",
    bg: "rgba(59,130,246,0.1)",
    border: "rgba(59,130,246,0.25)",
  },
};

// ─────────────────────────────────────────────────────────────────────────────
// Helpers
// ─────────────────────────────────────────────────────────────────────────────
function _tls_issues_count(tls) {
  if (!tls) return 0;
  if (!tls.valid && !tls.self_signed && tls.verified !== false) return 1;
  let n = 0;
  const days = tls.days_remaining ?? 999;
  if (days < 0) n++;
  else if (days < 30) n++;
  if ((tls.version || "").match(/1\.[01]/)) n++;
  if (tls.self_signed || tls.verified === false) n++;
  return n;
}

function scoreColor(s) {
  if (s >= 85) return "#34D399";
  if (s >= 70) return "#A3E635";
  if (s >= 50) return "#FCD34D";
  if (s >= 30) return "#FB923C";
  return "#F87171";
}

function gradeColor(g) {
  if (g === "A") return "#34D399";
  if (g === "B") return "#A3E635";
  if (g === "C") return "#FCD34D";
  if (g === "D") return "#FB923C";
  return "#F87171";
}

// ─────────────────────────────────────────────────────────────────────────────
// Micro atoms
// ─────────────────────────────────────────────────────────────────────────────
function GradeBadge({ grade, size = 60 }) {
  const g = GRADE[grade] || GRADE["?"];
  return (
    <div
      className="flex items-center justify-center font-black rounded-xl border flex-shrink-0"
      style={{
        width: size,
        height: size,
        background: g.bg,
        borderColor: g.ring,
        color: g.text,
        fontSize: size * 0.7,
      }}
    >
      {grade || "?"}
    </div>
  );
}

function Chip({ severity, label }) {
  const s = SEV_STYLE[severity] || SEV_STYLE.info;
  return (
    <span
      className="text-[10px] font-black px-2 py-0.5 rounded-md uppercase tracking-widest border"
      style={{
        background: s.bg,
        borderColor: s.border,
        color: s.text,
      }}
    >
      {label || severity?.toUpperCase()}
    </span>
  );
}

function Dot({ on }) {
  return (
    <span
      className={cn(
        "w-2 h-2 rounded-full flex-shrink-0",
        on ? "bg-nw-success" : "bg-nw-border-strong",
      )}
    />
  );
}

// ─────────────────────────────────────────────────────────────────────────────
// Info Modal
// ─────────────────────────────────────────────────────────────────────────────
function InfoModal({ info, onClose }) {
  useEffect(() => {
    const h = (e) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", h);
    return () => window.removeEventListener("keydown", h);
  }, [onClose]);

  if (!info) return null;

  const description = info.body[0];
  const items = info.body
    .slice(1)
    .map((line) => {
      const clean = line.replace(/^•\s*/, "");
      const [key, ...rest] = clean.split(" — ");
      return { key, val: rest.join(" — ") };
    })
    .filter((item) => item.key && item.val);

  return (
    <div
      onClick={onClose}
      className="fixed inset-0 z-[9999] flex items-center justify-center p-4 animate-in fade-in duration-200"
      style={{ background: "rgba(0,0,0,0.7)" }}
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className="w-full max-w-lg rounded-md border border-nw-border overflow-hidden shadow-nw-lg animate-in zoom-in-95 duration-200"
        style={{ background: "#24303F" }}
      >
        {/* Header */}
        <div className="flex items-center justify-between px-5 py-4 border-b border-nw-border">
          <div className="flex items-center gap-3">
            <div className="w-9 h-9 rounded-sm bg-nw-primary/15 border border-nw-primary/25 flex items-center justify-center">
              <Info size={16} className="text-nw-primary" />
            </div>
            <div>
              <h3 className="text-sm font-semibold text-nw-text">
                {info.title}
              </h3>
              <p className="text-[10px] text-nw-text-muted">Reference Guide</p>
            </div>
          </div>
          <button
            onClick={onClose}
            className="w-8 h-8 flex items-center justify-center rounded-sm text-nw-text-muted hover:text-nw-text hover:bg-white/5 transition-all"
          >
            <X size={16} />
          </button>
        </div>

        {/* Body */}
        <div className="p-5 space-y-4 max-h-[60vh] overflow-y-auto custom-scrollbar">
          <div
            className="p-4 rounded-sm border border-nw-border relative overflow-hidden"
            style={{ background: "rgba(255,255,255,0.02)" }}
          >
            <div className="absolute left-0 top-0 w-0.5 h-full bg-nw-primary" />
            <p className="text-sm text-nw-text-secondary leading-relaxed pl-3">
              {description}
            </p>
          </div>

          {items.length > 0 && (
            <div className="rounded-sm border border-nw-border overflow-hidden">
              <table className="w-full text-left border-collapse">
                <thead>
                  <tr
                    className="border-b border-nw-border"
                    style={{ background: "rgba(255,255,255,0.03)" }}
                  >
                    <th className="px-4 py-2.5 text-[10px] font-medium text-nw-text-muted uppercase tracking-wider w-[40%] border-r border-nw-border">
                      Standard
                    </th>
                    <th className="px-4 py-2.5 text-[10px] font-medium text-nw-text-muted uppercase tracking-wider">
                      Details
                    </th>
                  </tr>
                </thead>
                <tbody className="divide-y divide-nw-border">
                  {items.map((item, idx) => (
                    <tr
                      key={idx}
                      className="hover:bg-white/[0.02] transition-colors"
                    >
                      <td className="px-4 py-2.5 border-r border-nw-border">
                        <span
                          className="inline-block px-2 py-0.5 rounded-sm text-[10px] font-medium"
                          style={{
                            background: "rgba(60,80,224,0.12)",
                            color: "#3C50E0",
                          }}
                        >
                          {item.key}
                        </span>
                      </td>
                      <td className="px-4 py-2.5 text-xs text-nw-text-secondary leading-relaxed">
                        {item.val}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </div>

        {/* Footer */}
        <div
          className="px-5 py-3 border-t border-nw-border text-center"
          style={{ background: "rgba(255,255,255,0.02)" }}
        >
          <span className="text-[10px] text-nw-text-muted uppercase tracking-widest">
            Audit Intelligence Engine
          </span>
        </div>
      </div>
    </div>
  );
}

// ─────────────────────────────────────────────────────────────────────────────
// Domain Dropdown
// ─────────────────────────────────────────────────────────────────────────────
function DomainDropdown({ value, onChange, options, placeholder }) {
  const [open, setOpen] = useState(false);
  const [q, setQ] = useState("");
  const ref = useRef(null);
  const inputRef = useRef(null);

  useEffect(() => {
    const h = (e) => {
      if (ref.current && !ref.current.contains(e.target)) setOpen(false);
    };
    document.addEventListener("mousedown", h);
    return () => document.removeEventListener("mousedown", h);
  }, []);

  useEffect(() => {
    if (open) setTimeout(() => inputRef.current?.focus(), 40);
    else setQ("");
  }, [open]);

  const filtered = options.filter(
    (d) => !q || d.toLowerCase().includes(q.toLowerCase()),
  );
  const sel = (d) => {
    onChange(d);
    setOpen(false);
  };

  return (
    <div ref={ref} className="relative flex-1 min-w-0">
      <button
        onClick={() => setOpen((p) => !p)}
        className={cn(
          "w-full flex items-center gap-3 px-3.5 py-2.5 h-10 rounded-sm transition-all border text-left",
          open
            ? "border-nw-primary bg-nw-primary/10"
            : "border-nw-border hover:border-nw-border-strong",
        )}
        style={{ background: open ? undefined : "rgba(255,255,255,0.03)" }}
      >
        <Globe size={15} className="text-nw-text-muted flex-shrink-0" />
        <span
          className={cn(
            "flex-1 text-sm font-medium truncate",
            value ? "text-nw-text" : "text-nw-text-muted",
          )}
        >
          {value || placeholder}
        </span>
        {value && (
          <X
            size={14}
            className="text-nw-text-muted hover:text-nw-text transition-colors cursor-pointer"
            onClick={(e) => {
              e.stopPropagation();
              onChange("");
              setOpen(false);
            }}
          />
        )}
        <ChevronDown
          size={14}
          className={cn(
            "text-nw-text-muted transition-transform duration-200",
            open && "rotate-180 text-nw-primary",
          )}
        />
      </button>

      {/* Dropdown */}
      {open && (
        <div
          className="absolute top-full mt-1.5 left-0 right-0 z-[200] rounded-sm border border-nw-border overflow-hidden shadow-nw-lg animate-in slide-in-from-top-1 duration-150"
          style={{ background: "#24303F" }}
        >
          <div
            className="px-3 py-2 border-b border-nw-border"
            style={{ background: "rgba(255,255,255,0.03)" }}
          >
            <input
              ref={inputRef}
              value={q}
              onChange={(e) => setQ(e.target.value)}
              placeholder="Search domains..."
              className="w-full bg-transparent border-none outline-none text-sm text-nw-text placeholder:text-nw-text-muted"
            />
          </div>
          <div className="max-h-52 overflow-y-auto p-1.5 space-y-0.5">
            {filtered.length === 0 ? (
              <div className="px-3 py-5 text-sm text-center text-nw-text-muted italic">
                No domains found
              </div>
            ) : (
              filtered.map((d) => (
                <button
                  key={d}
                  onClick={() => sel(d)}
                  className={cn(
                    "w-full flex items-center gap-3 px-3 py-2 rounded-sm text-sm transition-all text-left",
                    d === value
                      ? "bg-nw-primary/15 text-nw-primary"
                      : "text-nw-text-secondary hover:bg-white/5 hover:text-nw-text",
                  )}
                >
                  <Dot on={d === value} />
                  <span className="truncate flex-1">{d}</span>
                </button>
              ))
            )}
          </div>
        </div>
      )}
    </div>
  );
}

// ─────────────────────────────────────────────────────────────────────────────
// Collapsible Section
// ─────────────────────────────────────────────────────────────────────────────
function Section({
  icon: Icon,
  title,
  grade,
  issueCount,
  infoKey,
  onInfo,
  children,
  defaultOpen = true,
}) {
  const [open, setOpen] = useState(defaultOpen);
  const hasIssues = issueCount > 0;

  return (
    <div className="nw-card overflow-hidden mb-4 transition-all hover:border-nw-border-strong">
      {/* Row */}
      <div className="flex items-stretch">
        {/* Toggle */}
        <button
          onClick={() => setOpen((p) => !p)}
          className="flex-1 flex items-center gap-4 px-5 py-3.5 bg-transparent border-none cursor-pointer text-left transition-colors hover:bg-white/[0.02]"
        >
          <div className="w-9 h-9 rounded-sm bg-nw-primary/15 border border-nw-primary/20 flex items-center justify-center">
            <Icon size={16} className="text-nw-primary flex-shrink-0" />
          </div>
          <span className="flex-1 text-sm font-semibold text-nw-text">
            {title}
          </span>
          {grade && <GradeBadge grade={grade} size={30} />}
          {issueCount != null && (
            <span
              className={cn(
                "text-[10px] font-medium px-2.5 py-1 rounded-sm",
                hasIssues
                  ? "bg-nw-danger/10 text-nw-danger"
                  : "bg-nw-success/10 text-nw-success",
              )}
            >
              {hasIssues ? `${issueCount} issues` : "clean"}
            </span>
          )}
          <ChevronDown
            size={15}
            className={cn(
              "text-nw-text-muted transition-transform duration-200 ml-2",
              open && "rotate-180 text-nw-primary",
            )}
          />
        </button>

        {/* Info button */}
        <button
          onClick={() => onInfo(infoKey)}
          className="px-5 border-l border-nw-border bg-transparent text-nw-text-muted hover:text-nw-primary transition-colors flex items-center justify-center cursor-pointer"
          title="What does this mean?"
        >
          <Info size={14} />
        </button>
      </div>

      {/* Body */}
      {open && (
        <div
          className="border-t border-nw-border animate-in slide-in-from-top-1 duration-200"
          style={{ background: "rgba(255,255,255,0.01)" }}
        >
          {children}
        </div>
      )}
    </div>
  );
}

// ─────────────────────────────────────────────────────────────────────────────
// TLS Panel
// ─────────────────────────────────────────────────────────────────────────────
function TLSPanel({ tls, t }) {
  if (!tls) return <EmptyRow label="No TLS data" />;

  const isSelfSigned = tls.self_signed === true || tls.verified === false;
  const hasHardError = tls.error && !tls.valid && !isSelfSigned;
  const hasWarn = isSelfSigned || (tls.valid && tls.error);

  if (hasHardError)
    return (
      <div
        className="p-4 flex items-center gap-3 text-sm text-nw-danger"
        style={{ background: "rgba(239,68,68,0.06)" }}
      >
        <AlertTriangle size={15} className="flex-shrink-0" />
        {tls.error}
      </div>
    );

  const meta = [
    { k: t.subject, v: tls.subject },
    { k: t.issuer, v: tls.issuer },
    {
      k: t.expires,
      v: tls.expires_at
        ? new Date(tls.expires_at).toLocaleDateString("id-ID", {
            day: "2-digit",
            month: "short",
            year: "numeric",
          })
        : null,
    },
    {
      k: t.daysLeft,
      v: tls.days_remaining != null ? `${tls.days_remaining}d` : null,
      color:
        tls.days_remaining < 14
          ? "text-red-400"
          : tls.days_remaining < 30
            ? "text-amber-400"
            : "text-emerald-400",
    },
    {
      k: t.tlsVersion,
      v: tls.version,
      color: (tls.version || "").match(/1\.[01]/)
        ? "text-red-400"
        : "text-emerald-400",
    },
    { k: t.cipher, v: tls.cipher ? tls.cipher.slice(0, 26) : null },
  ].filter((r) => r.v);

  return (
    <div className="p-5 flex flex-col gap-5">
      {hasWarn && (
        <div
          className="p-4 rounded-sm border border-nw-warning/25 flex items-start gap-3"
          style={{ background: "rgba(245,158,11,0.08)" }}
        >
          <AlertTriangle
            size={15}
            className="text-nw-warning flex-shrink-0 mt-0.5"
          />
          <span className="text-sm text-nw-warning leading-relaxed">
            {tls.error}
          </span>
        </div>
      )}
      <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-3">
        {meta.map(({ k, v, color }) => (
          <div
            key={k}
            className="nw-card p-4 transition-all hover:border-nw-border-strong"
          >
            <p className="text-[10px] text-nw-text-muted uppercase tracking-wider mb-1.5">
              {k}
            </p>
            <p
              className={cn(
                "text-sm font-medium break-all",
                color || "text-nw-text",
              )}
            >
              {v}
            </p>
          </div>
        ))}
      </div>

      {tls.san?.length > 0 && (
        <div className="flex flex-wrap gap-2 items-center mt-1">
          <span className="text-[10px] text-nw-text-muted uppercase tracking-wider mr-2">
            {t.san}
          </span>
          {tls.san.slice(0, 8).map((s, i) => (
            <span
              key={i}
              className="px-2 py-0.5 rounded-sm text-[10px] font-medium"
              style={{ background: "rgba(60,80,224,0.1)", color: "#3C50E0" }}
            >
              {s}
            </span>
          ))}
          {tls.san.length > 8 && (
            <span className="text-[10px] text-nw-text-muted px-2 py-0.5 rounded-sm border border-nw-border">
              +{tls.san.length - 8} more
            </span>
          )}
        </div>
      )}
    </div>
  );
}

// ─────────────────────────────────────────────────────────────────────────────
// Headers Panel
// ─────────────────────────────────────────────────────────────────────────────
function HeadersPanel({ headers, t }) {
  if (!headers) return <EmptyRow label="No header data" />;
  const hdrs = Object.values(headers.headers || {});
  const present = hdrs.filter((h) => h.present).length;
  const total = hdrs.length;
  const barColor =
    present >= 5
      ? "bg-emerald-500"
      : present >= 3
        ? "bg-amber-500"
        : "bg-red-500";

  return (
    <div className="p-5 flex flex-col gap-4">
      {/* Score bar */}
      <div className="flex items-center gap-4">
        <div
          className="flex-1 h-1.5 rounded-full overflow-hidden"
          style={{ background: "rgba(255,255,255,0.08)" }}
        >
          <div
            className={cn(
              "h-full rounded-full transition-all duration-1000 ease-out",
              barColor,
            )}
            style={{ width: `${(present / total) * 100}%` }}
          />
        </div>
        <span className="text-sm font-medium text-nw-text-secondary tabular-nums">
          {present}/{total}
        </span>
      </div>

      {/* Info leak warning */}
      {(headers.server || headers.powered_by) && (
        <div
          className="p-3 rounded-sm border border-nw-warning/25 flex items-start gap-3"
          style={{ background: "rgba(245,158,11,0.08)" }}
        >
          <AlertTriangle
            size={14}
            className="text-nw-warning flex-shrink-0 mt-0.5"
          />
          <div className="space-y-0.5">
            <span className="block text-[10px] font-semibold text-nw-warning uppercase tracking-wider">
              {t.infoLeak}
            </span>
            <span className="block text-[10px] text-nw-text-secondary">
              {[headers.server, headers.powered_by].filter(Boolean).join(" · ")}
            </span>
          </div>
        </div>
      )}

      {/* Header list */}
      <div className="grid grid-cols-1 sm:grid-cols-2 gap-2">
        {hdrs.map((h) => (
          <div
            key={h.name}
            className="flex items-center gap-3 p-3 rounded-sm border border-nw-border hover:border-nw-border-strong transition-colors"
            style={{ background: "rgba(255,255,255,0.02)" }}
          >
            {h.present ? (
              <CheckCircle2
                size={14}
                className="text-nw-success flex-shrink-0"
              />
            ) : (
              <XCircle size={14} className="text-nw-danger flex-shrink-0" />
            )}
            <span className="flex-1 text-xs font-medium text-nw-text-secondary font-mono">
              {h.name}
            </span>
            <Chip severity={h.severity} />
          </div>
        ))}
      </div>
    </div>
  );
}

// ─────────────────────────────────────────────────────────────────────────────
// Ports Panel
// ─────────────────────────────────────────────────────────────────────────────
function PortsPanel({ ports, t }) {
  if (!ports) return <EmptyRow label="No port data" />;
  const list = ports.results || ports.open || [];

  return (
    <div className="p-5 flex flex-col gap-4">
      <div className="flex items-center justify-between px-1">
        <p className="text-[11px] font-semibold text-[#8A99AF] uppercase tracking-widest">
          {ports.scanned} {t.scanned} · {ports.open?.length || 0} {t.open}
        </p>
      </div>

      {list.length === 0 ? (
        <OkRow label={t.noIssues} />
      ) : (
        <div className="grid grid-cols-1 gap-2.5">
          {list.map((p, idx) => {
            const isHigh = p.risk === "high";
            const isOpen = p.open;

            return (
              <div
                key={idx}
                className={cn(
                  "flex items-center gap-6 px-4 py-3 rounded-sm border transition-all duration-300",
                  isOpen
                    ? isHigh
                      ? "bg-red-500/10 border-red-500/20"
                      : "bg-amber-500/10 border-amber-500/20"
                    : "bg-[#1C2434] border-[#2E3A47] opacity-60",
                )}
              >
                <div
                  className={cn(
                    "w-2.5 h-2.5 rounded-full",
                    isOpen
                      ? isHigh
                        ? "bg-red-500 shadow-[0_0_12px_rgba(239,68,68,0.4)]"
                        : "bg-amber-500 shadow-[0_0_12px_rgba(245,158,11,0.4)]"
                      : "bg-emerald-500",
                  )}
                />

                <span
                  className={cn(
                    "text-[13px] font-bold min-w-[3.5rem] font-mono",
                    isOpen
                      ? isHigh
                        ? "text-red-400"
                        : "text-amber-400"
                      : "text-emerald-400",
                  )}
                >
                  {p.port}
                </span>

                <div className="flex-1 min-w-0">
                  <p
                    className={cn(
                      "text-[13px] font-bold uppercase tracking-tight",
                      isOpen ? "text-[#DEE4EE]" : "text-[#8A99AF]",
                    )}
                  >
                    {p.service}
                  </p>
                  {isOpen && p.banner && (
                    <p className="text-[10px] text-[#3C50E0] font-mono mt-1 truncate opacity-80 uppercase tracking-widest">
                      {p.banner}
                    </p>
                  )}
                </div>

                <div className="flex gap-3">
                  <span
                    className={cn(
                      "text-[10px] font-bold px-3 py-1 rounded-sm uppercase tracking-widest border",
                      isOpen
                        ? "bg-[#24303F] border-[#2E3A47] text-[#DEE4EE]"
                        : "bg-[#1C2434] border-[#2E3A47] text-[#8A99AF]",
                    )}
                  >
                    {isOpen ? "OPEN" : "CLOSED"}
                  </span>
                  {isOpen && <Chip severity={p.risk || "low"} />}
                </div>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}

// ─────────────────────────────────────────────────────────────────────────────
// Paths Panel
// ─────────────────────────────────────────────────────────────────────────────
function PathsPanel({ paths, t }) {
  if (!paths) return <EmptyRow label="No path data" />;
  const list = paths.results || paths.all || paths.exposed || [];

  return (
    <div className="p-5 flex flex-col gap-4">
      <p className="text-[11px] font-semibold text-[#8A99AF] uppercase tracking-widest px-1">
        {paths.scanned} {t.scanned} · {paths.exposed?.length || 0}{" "}
        {t.accessible}
      </p>

      {list.length === 0 ? (
        <OkRow label={t.noIssues} />
      ) : (
        <div className="grid grid-cols-1 gap-2">
          {list.map((p, i) => {
            const isExposed = p.exposed || p.status === 200;
            return (
              <div
                key={i}
                className={cn(
                  "flex items-center gap-6 px-4 py-3 rounded-sm border transition-all duration-300",
                  isExposed
                    ? p.risk === "high"
                      ? "bg-red-500/10 border-red-500/20"
                      : "bg-amber-500/10 border-amber-500/20"
                    : "bg-[#1C2434] border-[#2E3A47] opacity-50",
                )}
              >
                {isExposed ? (
                  <Eye
                    size={18}
                    className={cn(
                      "flex-shrink-0",
                      p.risk === "high" ? "text-red-400" : "text-amber-400",
                    )}
                  />
                ) : (
                  <EyeOff size={18} className="text-[#8A99AF] flex-shrink-0" />
                )}

                <span
                  className={cn(
                    "flex-1 text-[13px] font-bold font-mono truncate uppercase tracking-tight",
                    isExposed ? "text-[#DEE4EE]" : "text-[#8A99AF]",
                  )}
                >
                  {p.path}
                </span>

                <span
                  className={cn(
                    "text-[14px] font-bold min-w-[3rem] text-right font-mono",
                    isExposed
                      ? p.status === 200
                        ? "text-emerald-400"
                        : "text-amber-400"
                      : "text-[#8A99AF]",
                  )}
                >
                  {p.status}
                </span>

                {isExposed && <Chip severity={p.risk} />}
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}

// ─────────────────────────────────────────────────────────────────────────────
// Tiny rows
// ─────────────────────────────────────────────────────────────────────────────
function OkRow({ label }) {
  return (
    <div
      className="flex items-center gap-3 p-3 rounded-sm border border-nw-success/20 text-nw-success text-sm"
      style={{ background: "rgba(16,185,129,0.06)" }}
    >
      <CheckCircle2 size={15} /> {label}
    </div>
  );
}
function EmptyRow({ label }) {
  return (
    <div className="p-10 flex flex-col items-center justify-center gap-2 text-nw-text-muted italic">
      <p className="text-sm">{label}</p>
    </div>
  );
}

// ─────────────────────────────────────────────────────────────────────────────
// Score arc (SVG)
// ─────────────────────────────────────────────────────────────────────────────
function ScoreArc({ score, grade }) {
  const r = 28,
    cx = 36,
    cy = 36,
    stroke = 6;
  const circ = 2 * Math.PI * r;
  const dash = (score / 100) * circ;
  const color = scoreColor(score);
  return (
    <div
      className="relative inline-flex items-center justify-center p-3 rounded-md border border-nw-border"
      style={{ background: "rgba(255,255,255,0.04)" }}
    >
      <svg width={80} height={80} className="flex-shrink-0 transform -rotate-1">
        <circle
          cx={cx}
          cy={cy}
          r={r}
          fill="none"
          stroke="rgba(255,255,255,0.08)"
          strokeWidth={stroke}
        />
        <circle
          cx={cx}
          cy={cy}
          r={r}
          fill="none"
          stroke={color}
          strokeWidth={stroke}
          strokeDasharray={`${dash} ${circ}`}
          strokeLinecap="round"
          transform={`rotate(-90 ${cx} ${cy})`}
          className="transition-all duration-1000 ease-out"
        />
        <text
          x={cx}
          y={cy + 1}
          textAnchor="middle"
          dominantBaseline="middle"
          fill="#DEE4EE"
          className="text-[16px] font-black font-mono"
        >
          {score}
        </text>
      </svg>
    </div>
  );
}

// ─────────────────────────────────────────────────────────────────────────────
// Main Page
// ─────────────────────────────────────────────────────────────────────────────
export function SecurityPage({ entries, lang: langProp }) {
  const { isAdmin } = useRole();

  const lang = langProp === "ID" ? "ID" : "EN";
  const _i = T[lang] ?? T.EN;
  const t = {
    title: _i.securityTitle,
    subtitle: _i.securitySubtitle,
    selectDomain: _i.securitySelect,
    scan: _i.securityScan,
    scanning: _i.securityScanning,
    scanAll: _i.securityScanAll,
    running: _i.securityRunning,
    lastScanned: _i.securityLastScan,
    loadingLast: _i.securityLoadingLast,
    noResult: _i.securityNoResult,
    noResultSub: _i.securityNoResultSub,
    overall: _i.securityOverall,
    allIssues: _i.securityAllIssues,
    high: _i.securityHigh,
    medium: _i.securityMedium,
    low: _i.securityLow,
    tls: _i.securityTLS,
    headers: _i.securityHeaders,
    ports: _i.securityPorts,
    paths: _i.securityPaths,
    scanned: _i.securityScanned,
    open: _i.securityOpen,
    accessible: _i.securityAccessible,
    noIssues: _i.securityNoIssues,
    present: _i.securityPresent,
    missing: _i.securityMissing,
    subject: _i.securitySubject,
    issuer: _i.securityIssuer,
    expires: _i.securityExpires,
    daysLeft: _i.securityDaysLeft,
    tlsVersion: _i.securityTLSVersion,
    cipher: _i.securityCipher,
    san: _i.securitySAN,
    infoLeak: _i.securityInfoLeak,
    infoTLS: _i.securityInfoTLS,
    infoHeaders: _i.securityInfoHeaders,
    infoPorts: _i.securityInfoPorts,
    infoPaths: _i.securityInfoPaths,
  };

  const [domain, setDomain] = useState("");
  const [loading, setLoading] = useState(false);
  const [loadingAll, setLoadingAll] = useState(false);
  const [loadingLatest, setLoadingLatest] = useState(false);
  const [result, setResult] = useState(null);
  const [lastScanned, setLastScanned] = useState(null);
  const [error, setError] = useState(null);
  const [infoModal, setInfoModal] = useState(null);
  const [batchStatus, setBatchStatus] = useState({
    running: false,
    current: 0,
    total: 0,
  });
  const [bulkDomains, setBulkDomains] = useState([]);
  const [showBulk, setShowBulk] = useState(false);

  const domainList = [...new Set((entries || []).map((e) => e.domain))].sort();

  useEffect(() => {
    if (!domain) {
      setResult(null);
      setLastScanned(null);
      return;
    }
    setLoadingLatest(true);
    setError(null);
    api
      .securityLatest(domain)
      .then((d) => {
        if (d?.result) {
          setResult(d.result);
          setLastScanned(d.scanned_at);
        } else {
          setResult(null);
          setLastScanned(null);
        }
      })
      .catch(() => {})
      .finally(() => setLoadingLatest(false));
  }, [domain]);

  const runScan = useCallback(async () => {
    if (!domain) return;
    setLoading(true);
    setError(null);
    try {
      const d = await api.securityScan(domain);
      setResult(d);
      setLastScanned(d.started_at);
    } catch (e) {
      setError(e?.message || "Scan failed");
    } finally {
      setLoading(false);
    }
  }, [domain]);

  useEffect(() => {
    let active = true;
    const poll = async () => {
      try {
        const next = await api.securityBatchStatus();
        if (!active) return;

        setBatchStatus((prev) => {
          if (
            next.running ||
            prev.running !== next.running ||
            next.current !== prev.current
          ) {
            return next;
          }
          return prev;
        });

        if (!next.running) {
          setLoadingAll(false);
        }
      } catch (e) {
        console.error("[Security] Status poll failed", e);
      }
    };

    poll();
    const timer = setInterval(poll, 3000);
    return () => {
      active = false;
      clearInterval(timer);
    };
  }, []);

  const runScanAll = useCallback(async () => {
    setResult(null);
    setLoadingAll(true);
    setError(null);
    try {
      await api.securityScanAll();
    } catch (e) {
      setError(e?.message || "Scan all failed");
      setLoadingAll(false);
    }
  }, []);

  return (
    <div className="h-full overflow-y-auto p-4 sm:p-6 space-y-6">
      {infoModal && (
        <InfoModal info={infoModal} onClose={() => setInfoModal(null)} />
      )}

      {/* ── Top bar ── */}
      <div className="flex flex-col sm:flex-row items-start sm:items-center justify-between gap-6 px-8 py-8 rounded-sm bg-[#24303F] border border-[#2E3A47] relative overflow-hidden group">
        <div className="absolute top-0 right-0 w-64 h-64 bg-[#3C50E0]/5 rounded-full blur-3xl -mr-32 -mt-32 pointer-events-none" />
        <div className="flex items-center gap-5 relative z-10">
          <div className="w-12 h-12 rounded-sm bg-[#3C50E0]/15 flex items-center justify-center border border-[#3C50E0]/30 shadow-sm group-hover:rotate-6 transition-transform duration-700">
            <ShieldCheck size={30} className="text-[#3C50E0]" />
          </div>
          <div className="space-y-1">
            <h1 className="text-2xl font-bold text-[#DEE4EE] tracking-tight">
              {t.title}
            </h1>
            <p className="text-[11px] font-semibold text-[#8A99AF] uppercase tracking-[0.3em]">
              {t.subtitle}
            </p>
          </div>
        </div>

        <div className="flex items-center gap-3 w-full sm:w-auto relative z-10">
          {isAdmin && (
            <button
              onClick={runScanAll}
              disabled={loadingAll}
              className={cn(
                "flex items-center gap-3 px-6 py-2.5 rounded-sm text-[11px] font-bold uppercase tracking-widest transition-all active:scale-95 border",
                loadingAll
                  ? "bg-[#1C2434] text-[#8A99AF] border-[#2E3A47] cursor-not-allowed"
                  : "bg-red-500/10 border-red-500/20 text-red-400 hover:bg-red-500/20",
              )}
            >
              <RefreshCw
                size={14}
                className={cn(
                  "transition-transform duration-300",
                  loadingAll && "animate-spin",
                )}
              />
              {loadingAll ? t.running : t.scanAll}
            </button>
          )}
        </div>
      </div>

      {/* ── Batch Progress ── */}
      {batchStatus.running && (
        <div className="bg-[#24303F] rounded-sm p-8 border border-[#2E3A47] space-y-8 animate-in slide-in-from-top-4 duration-700 relative overflow-hidden group">
          <div className="absolute top-0 right-0 w-64 h-64 bg-[#3C50E0]/5 rounded-full blur-3xl -mr-32 -mt-32 pointer-events-none group-hover:bg-[#3C50E0]/10 transition-colors duration-700" />

          <div className="flex justify-between items-end relative z-10">
            <div className="space-y-6">
              <div className="flex items-center gap-6">
                <div className="w-12 h-12 rounded-sm bg-[#1C2434] border border-[#2E3A47] flex items-center justify-center shadow-xl group-hover:rotate-12 transition-transform duration-700">
                  <RefreshCw
                    size={24}
                    className="text-[#3C50E0] animate-spin"
                  />
                </div>
                <div className="space-y-1">
                  <p className="text-[11px] font-bold text-[#3C50E0] uppercase tracking-[0.4em]">
                    {batchStatus.total > 0
                      ? `Dynamic Audit in Progress`
                      : "Synchronizing Engine..."}
                  </p>
                  <h2 className="text-3xl font-black text-[#DEE4EE] uppercase tracking-tighter">
                    {batchStatus.current}{" "}
                    <span className="text-[#2E3A47]">/</span>{" "}
                    {batchStatus.total}
                    <span className="text-[10px] text-[#8A99AF] font-bold ml-4 uppercase tracking-[0.2em] inline-block py-1.5 px-3 bg-[#1C2434] rounded-sm border border-[#2E3A47]">
                      Nodes Verification
                    </span>
                  </h2>
                </div>
              </div>
              <p className="text-[10px] font-semibold text-[#8A99AF] uppercase tracking-[0.25em] pl-1.5 flex items-center gap-3">
                <span className="w-2 h-2 rounded-full bg-emerald-500 animate-pulse shadow-[0_0_10px_rgba(16,185,129,0.5)]" />
                {batchStatus.current_domain ? (
                  <>
                    Auditing:{" "}
                    <span className="text-[#3C50E0] underline underline-offset-4 decoration-[#3C50E0]/30">
                      {batchStatus.current_domain}
                    </span>
                  </>
                ) : (
                  "Connecting to infrastructure registry..."
                )}
              </p>
            </div>

            <div className="text-right">
              <span className="text-5xl font-black text-[#DEE4EE] tabular-nums tracking-tighter block leading-none">
                {Math.round(
                  (batchStatus.current / batchStatus.total) * 100 || 0,
                )}
                <span className="text-xl text-[#8A99AF] ml-1">%</span>
              </span>
              <p className="text-[9px] font-bold text-[#8A99AF] uppercase tracking-[0.3em] mt-2 mr-1">
                Completion
              </p>
            </div>
          </div>

          <div className="h-3 bg-[#1C2434] rounded-sm overflow-hidden border border-[#2E3A47] relative z-10 p-0.5">
            <div
              className="h-full bg-[#3C50E0] rounded-sm transition-all duration-1000 ease-out"
              style={{
                width: `${(batchStatus.current / batchStatus.total) * 100}%`,
              }}
            />
          </div>
        </div>
      )}

      {/* ── Summary Cards (Live results) ── */}
      {(batchStatus.running || batchStatus.results?.length > 0) && (
        <div className="mb-12">
          <div className="flex flex-col sm:flex-row justify-between items-start sm:items-center gap-6 mb-10 px-4">
            <div className="flex items-center gap-4">
              <div className="w-1 h-6 bg-[#3C50E0] rounded-full shadow-[0_0_15px_rgba(60,80,224,0.5)]" />
              <div>
                <h2 className="text-lg font-bold text-[#DEE4EE] uppercase tracking-[0.1em]">
                  Network Audit
                </h2>
                <p className="text-[10px] font-bold text-[#8A99AF] uppercase tracking-[0.3em]">
                  Batch Scan Activity · {batchStatus.results?.length || 0}{" "}
                  Domain Analyzed
                </p>
              </div>
            </div>
            <button
              onClick={async () => {
                try {
                  await api.securityClearBatch();
                  setBatchStatus({
                    running: false,
                    current: 0,
                    total: 0,
                    results: [],
                  });
                } catch (e) {
                  console.error("Failed to clear batch", e);
                }
              }}
              className="flex items-center gap-3 px-5 py-2.5 rounded-sm text-[10px] font-bold uppercase tracking-[0.2em] text-red-400 bg-red-500/10 border border-red-500/20 hover:bg-red-500/20 transition-all active:scale-95 group/clear"
            >
              <XCircle
                size={14}
                className="group-hover/clear:rotate-90 transition-transform"
              />
              Clear Audit History
            </button>
          </div>

          <div className="grid grid-cols-1 lg:grid-cols-2 2xl:grid-cols-3 gap-6">
            {batchStatus.results?.map((r, i) => (
              <div
                key={i}
                onClick={() => {
                  setDomain(r.domain);
                  setResult(r.result);
                }}
                className="relative bg-[#24303F] border border-[#2E3A47] rounded-sm p-6 cursor-pointer transition-all duration-300 hover:border-[#3C50E0] group/batch overflow-hidden"
              >
                {/* Abstract background glow */}
                <div className="absolute -top-12 -right-12 w-48 h-48 bg-[#3C50E0]/5 rounded-full blur-3xl pointer-events-none group-hover/batch:bg-[#3C50E0]/10 transition-colors" />

                <div className="relative z-10 space-y-6">
                  <div className="flex justify-between items-start gap-4">
                    <div className="min-w-0 space-y-3 flex-1">
                      <h3 className="text-xl font-bold text-[#DEE4EE] truncate uppercase tracking-tight group-hover/batch:text-[#3C50E0] transition-colors">
                        {r.domain}
                      </h3>
                      <div className="flex items-center gap-4 pr-6">
                        <div className="h-1.5 flex-1 bg-[#1C2434] rounded-sm overflow-hidden border border-[#2E3A47]">
                          <div
                            className="h-full rounded-sm transition-all duration-1000 ease-out"
                            style={{
                              width: `${r.score}%`,
                              backgroundColor: scoreColor(r.score),
                            }}
                          />
                        </div>
                        <span className="text-xs font-semibold text-[#8A99AF] uppercase tracking-[0.2em] tabular-nums">
                          {r.score}%{" "}
                          <span className="text-[10px] text-[#8A99AF] ml-1">
                            Score
                          </span>
                        </span>
                      </div>
                    </div>
                    <GradeBadge grade={r.grade} size={48} />
                  </div>

                  <div className="grid grid-cols-3 gap-3">
                    {[
                      {
                        icon: Wifi,
                        label: t.ports,
                        val: r.result?.ports?.issues?.length || 0,
                        isExposed: (r.result?.ports?.issues?.length || 0) > 0,
                        suffix: "ISS",
                      },
                      {
                        icon: Lock,
                        label: t.tls,
                        val: r.result?.tls?.grade || "F",
                        isTLS: true,
                      },
                      {
                        icon: FileSearch,
                        label: t.paths,
                        val: r.result?.paths?.exposed?.length || 0,
                        isExposed: (r.result?.paths?.exposed?.length || 0) > 0,
                        suffix: "EXP",
                      },
                    ].map((item, idx) => (
                      <div
                        key={idx}
                        className="bg-[#1C2434] border border-[#2E3A47] rounded-sm p-4 text-center space-y-2 transition-all shadow-sm"
                      >
                        <item.icon
                          size={16}
                          className={cn(
                            "mx-auto transition-transform duration-300 group-hover/batch:scale-110",
                            item.isExposed
                              ? "text-red-500"
                              : item.isTLS
                                ? "text-[#3C50E0]"
                                : "text-emerald-500",
                          )}
                        />
                        <span className="block text-[9px] font-semibold text-[#8A99AF] uppercase tracking-[0.2em] leading-none">
                          {item.label}
                        </span>
                        <span
                          className={cn(
                            "text-xs font-bold uppercase tabular-nums tracking-tight",
                            item.isExposed
                              ? "text-red-400"
                              : item.isTLS
                                ? ""
                                : "text-emerald-400",
                          )}
                          style={
                            item.isTLS ? { color: gradeColor(item.val) } : {}
                          }
                        >
                          {item.isTLS
                            ? item.val
                            : item.val > 0
                              ? `${item.val} ${item.suffix}`
                              : "CLEAN"}
                        </span>
                      </div>
                    ))}
                  </div>
                </div>
              </div>
            ))}
          </div>
        </div>
      )}

      {/* ── Bulk Scan Section ── */}
      {showBulk && (
        <div className="bg-[#24303F] rounded-sm p-8 border border-[#2E3A47] space-y-6 animate-in slide-in-from-top-4 duration-300 relative overflow-hidden group">
          <div className="absolute top-0 right-0 w-64 h-64 bg-emerald-500/5 rounded-full blur-3xl -mr-32 -mt-32 pointer-events-none" />
          <div className="flex items-center justify-between relative z-10">
            <div className="flex items-center gap-4">
              <div className="w-10 h-10 rounded-sm bg-emerald-500/10 flex items-center justify-center border border-emerald-500/20 shadow-sm transition-transform duration-700 group-hover:rotate-12">
                <Globe size={20} className="text-emerald-400" />
              </div>
              <div className="space-y-1">
                <h2 className="text-xl font-bold text-[#DEE4EE] tracking-tight">
                  Bulk Scan Array
                </h2>
                <p className="text-[11px] font-semibold text-[#8A99AF] uppercase tracking-[0.3em] leading-none">
                  Global Coverage Selection
                </p>
              </div>
            </div>
            <button
              onClick={() => setShowBulk(false)}
              className="w-10 h-10 flex items-center justify-center rounded-sm bg-[#1C2434] border border-[#2E3A47] hover:bg-white/5 transition-colors text-[#8A99AF] hover:text-[#DEE4EE]"
            >
              <X size={18} />
            </button>
          </div>

          <div className="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 lg:grid-cols-5 xl:grid-cols-6 gap-3 max-h-[30rem] overflow-y-auto p-1 custom-scrollbar relative z-10">
            {domainList.map((d) => (
              <label
                key={d}
                className={cn(
                  "flex items-center gap-4 px-4 py-3 rounded-sm cursor-pointer transition-all border outline-none group/item",
                  bulkDomains.includes(d)
                    ? "bg-emerald-500/10 border-emerald-500/20 text-emerald-400 shadow-sm"
                    : "bg-[#1C2434] border-[#2E3A47] text-[#8A99AF] hover:border-[#344054] hover:text-[#DEE4EE]",
                )}
              >
                <div
                  className={cn(
                    "w-4 h-4 rounded-sm border flex items-center justify-center transition-all",
                    bulkDomains.includes(d)
                      ? "bg-emerald-500 border-emerald-500"
                      : "bg-[#24303F] border-[#2E3A47]",
                  )}
                >
                  {bulkDomains.includes(d) && (
                    <CheckCircle2 size={10} className="text-white" />
                  )}
                </div>
                <input
                  type="checkbox"
                  className="hidden"
                  checked={bulkDomains.includes(d)}
                  onChange={() => {
                    if (bulkDomains.includes(d))
                      setBulkDomains(bulkDomains.filter((x) => x !== d));
                    else setBulkDomains([...bulkDomains, d]);
                  }}
                />
                <span className="text-[13px] font-semibold truncate tracking-tight uppercase">
                  {d}
                </span>
              </label>
            ))}
          </div>

          <div className="flex flex-col sm:flex-row gap-4 pt-6 border-t border-[#2E3A47] relative z-10">
            <div className="flex gap-3 flex-1">
              <button
                onClick={() => setBulkDomains(domainList)}
                className="flex-1 px-6 py-3 rounded-sm bg-transparent border border-[#2E3A47] text-[11px] font-bold uppercase tracking-[0.2em] text-[#DEE4EE] hover:bg-white/5 transition-all active:scale-95"
              >
                Sync All
              </button>
              <button
                onClick={() => setBulkDomains([])}
                className="flex-1 px-6 py-3 rounded-sm bg-transparent border border-[#2E3A47] text-[11px] font-bold uppercase tracking-[0.2em] text-red-400 hover:bg-red-500/10 hover:border-red-500/20 transition-all active:scale-95"
              >
                Deactivate
              </button>
            </div>
            <button
              onClick={() => {
                if (bulkDomains.length > 0) {
                  setResult(null);
                  setLoading(true);
                  api
                    .securityBulkScan(bulkDomains)
                    .catch((e) => setError(e?.message))
                    .finally(() => {
                      setLoading(false);
                      setShowBulk(false);
                    });
                }
              }}
              disabled={bulkDomains.length === 0}
              className={cn(
                "flex-[1.5] flex items-center justify-center gap-3 px-8 py-3 rounded-sm text-[12px] font-bold uppercase tracking-[0.3em] transition-all active:scale-95",
                bulkDomains.length === 0
                  ? "bg-[#1C2434] text-[#8A99AF] border-[#2E3A47] cursor-not-allowed"
                  : "bg-[#3C50E0] text-white hover:bg-[#3C50E0]/90",
              )}
            >
              <RefreshCw size={16} className={loading ? "animate-spin" : ""} />
              INITIATE ARRAY SCAN ({bulkDomains.length})
            </button>
          </div>
        </div>
      )}

      {/* ── Domain Selector & Primary Actions ── */}
      <div className="flex items-center gap-4 pt-2">
        <div className="flex-1 min-w-0">
          <DomainDropdown
            value={domain}
            onChange={setDomain}
            options={domainList}
            placeholder={t.selectDomain}
          />
        </div>
        <button
          onClick={() => setShowBulk(!showBulk)}
          className={cn(
            "w-10 h-10 flex items-center justify-center rounded-sm border transition-all active:scale-95 bg-transparent",
            showBulk
              ? "border-emerald-500/30 text-emerald-400 bg-emerald-500/10"
              : "border-[#2E3A47] text-[#8A99AF] hover:text-[#DEE4EE] hover:bg-white/5",
          )}
          title="Toggle Bulk Array"
        >
          <Globe size={18} />
        </button>
        <button
          onClick={runScan}
          disabled={!domain || loading}
          className={cn(
            "h-10 flex items-center justify-center gap-3 px-6 rounded-sm text-[11px] font-bold uppercase tracking-widest transition-all active:scale-95 flex-shrink-0 min-w-[160px]",
            !domain || loading
              ? "bg-[#1C2434] text-[#8A99AF] border-[#2E3A47] cursor-not-allowed"
              : "bg-[#3C50E0] text-white hover:bg-[#3C50E0]/90 group",
          )}
        >
          <RefreshCw
            size={14}
            className={cn(
              loading
                ? "animate-spin"
                : "group-hover:rotate-180 transition-transform duration-500",
            )}
          />
          {loading ? t.scanning : t.scan}
        </button>
      </div>

      {/* ── Status Messages ── */}
      <div className="space-y-4">
        {(lastScanned || loadingLatest) && (
          <div className="flex items-center gap-3 px-2">
            <div className="w-1.5 h-1.5 rounded-full bg-[#3C50E0] shadow-[0_0_8px_rgba(60,80,224,1)] animate-pulse" />
            <p className="text-[10px] font-semibold text-[#8A99AF] uppercase tracking-[0.25em]">
              {loadingLatest
                ? t.loadingLast
                : `${t.lastScanned}: ${new Date(lastScanned).toLocaleString("id-ID", { timeZone: "Asia/Jakarta" })} WIB`}
            </p>
          </div>
        )}

        {error && (
          <div className="flex items-center gap-4 px-6 py-4 rounded-sm bg-red-500/10 border border-red-500/20 text-red-400 text-[11px] font-bold uppercase tracking-widest animate-in fade-in slide-in-from-left-4 duration-500">
            <AlertTriangle size={18} className="flex-shrink-0 text-red-500" />
            <span className="flex-1">{error}</span>
          </div>
        )}
      </div>

      {/* ── Results ── */}
      {result && !loading && (
        <div className="space-y-6 animate-in fade-in duration-700">
          {/* Main Score Card */}
          <div className="bg-[#24303F] rounded-sm p-6 sm:p-8 border border-[#2E3A47] relative overflow-hidden group">
            <div className="absolute top-0 right-0 w-96 h-96 bg-[#3C50E0]/5 rounded-full blur-3xl -mr-32 -mt-32 pointer-events-none" />

            <div className="flex flex-col lg:flex-row items-center gap-12 relative z-10">
              <ScoreArc
                score={result.overall_score}
                grade={result.overall_grade}
              />

              <div className="flex-1 space-y-6 w-full">
                <div className="flex flex-wrap items-end gap-5">
                  <GradeBadge grade={result.overall_grade} size={48} />
                  <div className="pb-1 space-y-1">
                    <h2 className="text-3xl font-black text-[#DEE4EE] tracking-tighter leading-none">
                      {result.overall_score}
                      <span className="text-sm text-[#8A99AF] ml-2">/</span>
                      <span className="text-sm text-[#8A99AF] ml-2">100</span>
                    </h2>
                    <p className="text-[11px] font-bold text-[#8A99AF] uppercase tracking-[0.3em]">
                      SCAN COMPLETED · {result.elapsed_s}S
                    </p>
                  </div>
                </div>

                {/* Score Breakdown Bars */}
                {(() => {
                  const gradeNum = {
                    A: 100,
                    B: 80,
                    C: 60,
                    D: 40,
                    F: 10,
                    "?": 0,
                  };
                  const tlsS = gradeNum[result.tls?.grade ?? "?"] ?? 0;
                  const hdrS = result.headers?.score ?? 0;
                  const portOpen = (result.ports?.open ?? []).filter(
                    (p) => p.risk === "high",
                  ).length;
                  const portS = Math.max(0, 100 - portOpen * 25);
                  let pathS = 100;
                  for (const p of result.paths?.exposed ?? []) {
                    if (p.risk === "high") pathS -= 30;
                    else if (p.risk === "medium") pathS -= 15;
                    else if (p.risk === "low") pathS -= 5;
                  }
                  pathS = Math.max(0, pathS);

                  const sections = [
                    {
                      label: "TLS / SSL Infrastructure",
                      score: tlsS,
                      weight: "30%",
                    },
                    {
                      label: "WAF Security Headers",
                      score: hdrS,
                      weight: "35%",
                    },
                    {
                      label: "Active Network Ports",
                      score: portS,
                      weight: "20%",
                    },
                    {
                      label: "Public Access Paths",
                      score: pathS,
                      weight: "15%",
                    },
                  ];

                  return (
                    <div className="grid grid-cols-1 sm:grid-cols-2 gap-x-12 gap-y-6 pt-4 border-t border-[#2E3A47]">
                      {sections.map(({ label, score, weight }) => (
                        <div key={label} className="space-y-3">
                          <div className="flex justify-between items-center px-1">
                            <span className="text-[11px] font-semibold text-[#8A99AF] uppercase tracking-widest">
                              {label}
                            </span>
                            <span
                              className={cn(
                                "text-sm font-bold tabular-nums",
                                score >= 85
                                  ? "text-emerald-400"
                                  : score >= 70
                                    ? "text-lime-400"
                                    : score >= 50
                                      ? "text-amber-400"
                                      : "text-red-400",
                              )}
                            >
                              {score}%{" "}
                              <span className="text-[10px] text-[#8A99AF] ml-1">
                                ({weight})
                              </span>
                            </span>
                          </div>
                          <div className="h-1.5 bg-[#1C2434] rounded-sm overflow-hidden border border-[#2E3A47]">
                            <div
                              className={cn(
                                "h-full rounded-sm transition-all duration-1000 ease-out",
                                score >= 85
                                  ? "bg-emerald-500"
                                  : score >= 70
                                    ? "bg-lime-500"
                                    : score >= 50
                                      ? "bg-amber-500"
                                      : "bg-red-500",
                              )}
                              style={{ width: `${score}%` }}
                            />
                          </div>
                        </div>
                      ))}
                    </div>
                  );
                })()}
              </div>

              {/* Quick Summary Pill Container */}
              <div className="flex flex-row lg:flex-col gap-4 flex-shrink-0 w-full lg:w-auto lg:min-w-[180px]">
                {[
                  {
                    sev: "high",
                    count:
                      result.issues?.filter((i) => i.severity === "high")
                        .length ?? 0,
                    style: "bg-red-500/10 border-red-500/20 text-red-400",
                  },
                  {
                    sev: "medium",
                    count:
                      result.issues?.filter((i) => i.severity === "medium")
                        .length ?? 0,
                    style: "bg-amber-500/10 border-amber-500/20 text-amber-400",
                  },
                  {
                    sev: "low",
                    count:
                      result.issues?.filter((i) => i.severity === "low")
                        .length ?? 0,
                    style: "bg-[#1C2434] border-[#2E3A47] text-[#8A99AF]",
                  },
                ].map(({ sev, count, style }) => (
                  <div
                    key={sev}
                    className={cn(
                      "flex-1 flex items-center justify-between gap-4 px-6 py-4 rounded-sm border font-bold shadow-sm",
                      style,
                    )}
                  >
                    <span className="text-[11px] uppercase tracking-widest">
                      {t[sev]}
                    </span>
                    <span className="text-2xl tabular-nums tracking-tighter">
                      {count}
                    </span>
                  </div>
                ))}
              </div>
            </div>

            {/* Issue Listing */}
            {result.issues?.length > 0 && (
              <div className="mt-16 pt-10 border-t border-[#2E3A47] relative z-10">
                <div className="flex items-center gap-4 mb-8 px-2">
                  <div className="w-1.5 h-6 bg-red-500 rounded-full" />
                  <h3 className="text-[15px] font-semibold text-[#DEE4EE] uppercase tracking-[0.25em]">
                    {t.allIssues} ({result.issues.length})
                  </h3>
                </div>
                <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-4">
                  {result.issues.map((iss, i) => (
                    <div
                      key={i}
                      className="flex items-center gap-4 p-4 rounded-sm bg-[#1C2434] border border-[#2E3A47] transition-all group/issue cursor-default"
                    >
                      <Chip severity={iss.severity} />
                      <div className="flex-1 min-w-0">
                        <p className="text-[10px] font-bold text-[#8A99AF] uppercase tracking-widest leading-none mb-2">
                          {iss.category}
                        </p>
                        <p
                          className="text-[13px] font-semibold text-[#DEE4EE] truncate uppercase tracking-tight"
                          title={iss.message}
                        >
                          {iss.message}
                        </p>
                      </div>
                    </div>
                  ))}
                </div>
              </div>
            )}
          </div>

          {/* Details Grid */}
          <div className="grid grid-cols-1 xl:grid-cols-2 gap-6">
            <Section
              icon={Lock}
              title={t.tls}
              grade={result.tls?.grade}
              issueCount={_tls_issues_count(result.tls)}
              infoKey="infoTLS"
              onInfo={(k) => setInfoModal(t[k])}
            >
              <TLSPanel tls={result.tls} t={t} />
            </Section>

            <Section
              icon={Shield}
              title={t.headers}
              grade={result.headers?.grade}
              issueCount={result.headers?.issues?.length ?? 0}
              infoKey="infoHeaders"
              onInfo={(k) => setInfoModal(t[k])}
            >
              <HeadersPanel headers={result.headers} t={t} />
            </Section>

            <Section
              icon={Wifi}
              title={t.ports}
              issueCount={result.ports?.issues?.length ?? 0}
              infoKey="infoPorts"
              onInfo={(k) => setInfoModal(t[k])}
            >
              <PortsPanel ports={result.ports} t={t} />
            </Section>

            <Section
              icon={FileSearch}
              title={t.paths}
              issueCount={result.paths?.exposed?.length ?? 0}
              infoKey="infoPaths"
              onInfo={(k) => setInfoModal(t[k])}
            >
              <PathsPanel paths={result.paths} t={t} />
            </Section>
          </div>

          {/* Footer */}
          <div className="py-8 border-t border-nw-border flex flex-col items-center gap-3">
            <div className="flex gap-2">
              {["bg-nw-primary/30", "bg-nw-success/30", "bg-purple-500/30"].map(
                (c, i) => (
                  <div key={i} className={`w-1 h-3 rounded-full ${c}`} />
                ),
              )}
            </div>
            <div className="text-center space-y-1">
              <p className="text-[10px] text-nw-text-muted uppercase tracking-widest">
                Badan Nasional Penanggulangan Bencana
              </p>
              <div className="flex items-center justify-center gap-2 mt-1">
              <span
                className="text-[10px] px-2 py-0.5 rounded-sm"
                style={{ background: "rgba(16,185,129,0.1)", color: "#10b981" }}
              >
                NetWatch v2.4.0
              </span>
            </div>
            </div>
          </div>
        </div>
      )}

      {/* Empty State */}
      {!result && !loading && !loadingLatest && !error && (
        <div className="flex flex-col items-center justify-center p-24 bg-[#24303F] rounded-sm border border-[#2E3A47] relative overflow-hidden group">
          <div className="absolute inset-x-0 top-0 h-40 bg-gradient-to-b from-[#3C50E0]/5 to-transparent pointer-events-none" />
          <div className="w-16 h-16 rounded-sm bg-[#3C50E0]/15 border border-[#3C50E0]/30 flex items-center justify-center shadow-sm relative z-10 transition-transform duration-700 group-hover:rotate-[360deg]">
            <ShieldCheck size={30} className="text-[#3C50E0]" />
          </div>
          <div className="text-center space-y-4 mt-10 relative z-10">
            <h3 className="text-[20px] font-bold text-[#DEE4EE] tracking-tight uppercase">
              {t.noResult}
            </h3>
            <p className="text-[11px] font-semibold text-[#8A99AF] max-w-sm mx-auto uppercase tracking-[0.25em] leading-loose">
              {t.noResultSub}
            </p>
          </div>
        </div>
      )}
    </div>
  );
}
