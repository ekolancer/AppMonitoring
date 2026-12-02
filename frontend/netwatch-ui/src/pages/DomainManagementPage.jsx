import { useState, useEffect, useCallback, useMemo, useRef } from "react";
import {
  Globe,
  RefreshCw,
  Search,
  Edit2,
  Check,
  X,
  Plus,
  Trash2,
  Satellite,
  ChevronLeft,
  ChevronRight,
  ChevronUp,
  ChevronDown,
  ArrowLeft,
  Building2,
  User,
  Tag,
  FileText,
  Shield,
  Clock,
  Activity,
  AlertCircle,
  SlidersHorizontal,
  Server,
} from "lucide-react";
import { cn } from "@/lib/utils";
import { api } from "../lib/api";
import { useRole } from "../context/AuthContext";
import { T } from "../lib/i18n";
import { ScrollArea } from "@/components/ui/scroll-area";
import { AddModal } from "../components/modals/AddModal";

// ── Constants ─────────────────────────────────────────────────────────────────

const PAGE_SIZE = 20;

const INTERVAL_OPTIONS = [
  { value: null,  label: "Global" },
  { value: 60,    label: "1 min"  },
  { value: 300,   label: "5 min"  },
  { value: 600,   label: "10 min" },
  { value: 900,   label: "15 min" },
  { value: 1800,  label: "30 min" },
  { value: 3600,  label: "1 hr"   },
];

// Design tokens
const DT = {
  surface:       "var(--nw-surface)",
  surfaceDark:   "var(--nw-bg)",
  border:        "var(--nw-border)",
  textPrimary:   "var(--nw-text)",
  textSecondary: "var(--nw-text-secondary)",
  textMuted:     "var(--nw-text-muted)",
  textTertiary:  "var(--nw-text-tertiary)",
  accent:        "#3C50E0",
  accentInk:     "rgb(var(--nw-primary-ink-rgb))",
  success:       "var(--nw-success)",
  warning:       "var(--nw-warning)",
  danger:        "var(--nw-danger)",
  shadow:        "rgba(60,80,224,0.3) 0px 2px 12px 0px",
};
const tint = (color, opacity) => `color-mix(in srgb, ${color} ${Math.round(parseInt(opacity, 16) / 255 * 100)}%, transparent)`;

// ── Small helpers ─────────────────────────────────────────────────────────────

function Muted({ children }) {
  return <span style={{ color: DT.textTertiary }}>{children}</span>;
}

function FieldRow(props) {
  const { icon: Icon, label, children } = props;
  return (
    <div className="space-y-1.5">
      <div className="flex items-center gap-1.5">
        <Icon size={11} style={{ color: DT.textTertiary }} />
        <span className="text-[10px] font-bold uppercase tracking-wider" style={{ color: DT.textMuted }}>
          {label}
        </span>
      </div>
      {children}
    </div>
  );
}

// ── Toggle ────────────────────────────────────────────────────────────────────

function Toggle({ value, onChange, disabled = false, label = "Ubah status", colorOn = DT.success }) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={value}
      aria-label={label}
      disabled={disabled}
      onClick={() => onChange(!value)}
      className="relative inline-flex h-5 w-9 flex-shrink-0 cursor-pointer rounded-full border-2 border-transparent transition-colors duration-200 ease-in-out focus-visible:ring-2 focus-visible:ring-nw-primary disabled:opacity-40"
      style={{ background: value ? colorOn : "rgba(255,255,255,0.15)" }}
    >
      <span
        className="pointer-events-none inline-flex h-4 w-4 items-center justify-center transform rounded-full bg-white shadow ring-0 transition duration-200 ease-in-out"
        style={{ transform: value ? "translateX(16px)" : "translateX(0px)" }}
      >
        {value
          ? <Check size={9} strokeWidth={3} style={{ color: colorOn }} />
          : <X size={9} strokeWidth={3} style={{ color: "rgba(0,0,0,0.3)" }} />
        }
      </span>
    </button>
  );
}

// ── HTTP status color helper ──────────────────────────────────────────────────

function sslDaysColor(days) {
  if (days == null) return DT.textTertiary;
  if (days > 60) return DT.success;
  if (days > 30) return DT.warning;
  return DT.danger;
}

// ── FilterDropdown ────────────────────────────────────────────────────────────

function FilterDropdown({ label, options, selected, onChange, colorMap }) {
  const [open, setOpen] = useState(false);
  const ref = useRef(null);

  useEffect(() => {
    if (!open) return;
    const h = (e) => {
      if (ref.current && !ref.current.contains(e.target)) setOpen(false);
    };
    document.addEventListener("mousedown", h);
    return () => document.removeEventListener("mousedown", h);
  }, [open]);

  const activeCount = selected.length;

  const toggle = (val) => {
    if (selected.includes(val)) {
      onChange(selected.filter(v => v !== val));
    } else {
      onChange([...selected, val]);
    }
  };

  return (
    <div ref={ref} className="relative">
      <button
        className="flex items-center gap-1.5 h-8 px-3 text-xs rounded-sm border transition-colors"
        style={{
          borderColor: activeCount > 0 ? DT.accent : DT.border,
          color:       activeCount > 0 ? DT.accent : DT.textMuted,
          background:  activeCount > 0 ? `${DT.accent}10` : "transparent",
        }}
        onClick={() => setOpen(v => !v)}
      >
        {label}
        {activeCount > 0 && (
          <span
            className="w-4 h-4 rounded-full text-[9px] font-bold flex items-center justify-center text-white"
            style={{ background: DT.accent }}
          >
            {activeCount}
          </span>
        )}
        <ChevronDown
          size={11}
          style={{
            transform:  open ? "rotate(180deg)" : "rotate(0)",
            transition: "transform 0.15s",
          }}
        />
      </button>

      {open && (
        <div
          className="absolute top-full left-0 mt-1 z-50 min-w-[160px] rounded-sm border shadow-lg"
          style={{ background: DT.surface, borderColor: DT.border }}
        >
          {options.map(opt => (
            <label
              key={String(opt.value)}
              className="flex items-center gap-2.5 px-3 py-2 hover:bg-white/5 cursor-pointer select-none"
            >
              <div
                className="w-3.5 h-3.5 rounded-sm border flex items-center justify-center flex-shrink-0"
                style={{
                  borderColor: selected.includes(opt.value) ? DT.accent : DT.border,
                  background:  selected.includes(opt.value) ? DT.accent : "transparent",
                }}
              >
                {selected.includes(opt.value) && (
                  <Check size={9} className="text-white" strokeWidth={3} />
                )}
              </div>
              {colorMap?.[opt.value] && (
                <span
                  className="w-2 h-2 rounded-full flex-shrink-0"
                  style={{ background: colorMap[opt.value] }}
                />
              )}
              <span className="text-xs" style={{ color: DT.textSecondary }}>
                {opt.label}
              </span>
              <input
                type="checkbox"
                className="sr-only"
                checked={selected.includes(opt.value)}
                onChange={() => toggle(opt.value)}
              />
            </label>
          ))}
          {selected.length > 0 && (
            <div className="px-3 py-2 border-t" style={{ borderColor: DT.border }}>
              <button
                className="text-[10px]"
                style={{ color: DT.danger }}
                onClick={() => onChange([])}
              >
                Clear
              </button>
            </div>
          )}
        </div>
      )}
    </div>
  );
}

// ── DeleteConfirmModal ────────────────────────────────────────────────────────

function DeleteConfirmModal({ domain, onConfirm, onCancel, lang, busy, error }) {
  const t = T[lang] || T.EN;
  const dialog = useRef(null);
  useEffect(() => {
    const previous = document.activeElement;
    dialog.current?.querySelector("button")?.focus();
    const keydown = event => {
      if (event.key === "Escape" && !busy) onCancel();
      if (event.key === "Tab") {
        const controls = [...(dialog.current?.querySelectorAll("button:not(:disabled),input:not(:disabled)") || [])];
        if (!controls.length) return;
        const first = controls[0], last = controls[controls.length - 1];
        if (event.shiftKey && document.activeElement === first) { event.preventDefault(); last.focus(); }
        if (!event.shiftKey && document.activeElement === last) { event.preventDefault(); first.focus(); }
      }
    };
    document.addEventListener("keydown", keydown);
    return () => { document.removeEventListener("keydown", keydown); previous?.focus?.(); };
  }, [busy, onCancel]);
  const domainName = typeof domain === "string" ? domain : domain?.domain || "";

  return (
    <>
      <div
        className="fixed inset-0 z-[90] animate-in fade-in duration-150"
        style={{ background: "rgba(0,0,0,0.6)" }}
        onClick={() => { if (!busy) onCancel(); }}
      />
      <div
        ref={dialog} role="dialog" aria-modal="true" aria-label="Hapus domain"
        className="fixed left-1/2 top-1/2 -translate-x-1/2 -translate-y-1/2 z-[100] w-full max-w-sm animate-in fade-in zoom-in-95 duration-150 rounded-sm shadow-2xl"
        style={{ background: DT.surface, border: `1px solid ${DT.border}` }}
      >
        {/* Header */}
        <div
          className="flex items-start justify-between px-5 py-4"
          style={{ borderBottom: `1px solid ${DT.border}` }}
        >
          <div className="flex items-center gap-3">
            <div
              className="w-9 h-9 rounded-sm flex items-center justify-center flex-shrink-0"
              style={{ background: "rgba(239,68,68,0.12)", border: "1px solid rgba(239,68,68,0.25)" }}
            >
              <Trash2 size={16} style={{ color: DT.danger }} />
            </div>
            <div>
              <h3 className="text-sm font-semibold" style={{ color: DT.textPrimary }}>
                {t.dmDeleteConfirm || "Remove Domain"}
              </h3>
              <p className="text-[11px] mt-0.5 font-mono truncate max-w-[200px]" style={{ color: DT.textMuted }}>
                {domainName}
              </p>
            </div>
          </div>
          <button
            disabled={busy}
            onClick={() => { if (!busy) onCancel(); }}
            className="p-1 rounded transition-colors"
            style={{ color: DT.textMuted }}
            onMouseEnter={e => { e.currentTarget.style.color = DT.textPrimary; e.currentTarget.style.background = "rgba(255,255,255,0.05)"; }}
            onMouseLeave={e => { e.currentTarget.style.color = DT.textMuted; e.currentTarget.style.background = "transparent"; }}
          >
            <X size={15} />
          </button>
        </div>

        {/* Body */}
        <div className="px-5 py-4 space-y-4">
          <p className="text-sm" style={{ color: DT.textSecondary }}>
            Domain dikeluarkan dari daftar monitoring. Histori tetap tersimpan; tambah domain kembali untuk mengaktifkannya.
          </p>
          <p className="text-xs" style={{ color: DT.textMuted }}>Histori dipertahankan. Purge data belum tersedia pada pilot ini.</p>
          {error && <p role="alert" className="text-sm" style={{ color: DT.danger }}>{error}</p>}
        </div>

        {/* Footer */}
        <div className="px-5 py-4 flex items-center justify-end gap-2" style={{ borderTop: `1px solid ${DT.border}` }}>
          <button
            disabled={busy}
            onClick={() => { if (!busy) onCancel(); }}
            className="px-4 py-2 text-xs font-medium rounded-sm border transition-colors"
            style={{ borderColor: DT.border, color: DT.textMuted }}
            onMouseEnter={e => { e.currentTarget.style.color = DT.textPrimary; e.currentTarget.style.borderColor = `${DT.accent}66`; }}
            onMouseLeave={e => { e.currentTarget.style.color = DT.textMuted; e.currentTarget.style.borderColor = DT.border; }}
          >
            {t.cancel || "Cancel"}
          </button>
          <button
            disabled={busy}
            onClick={() => onConfirm(false)}
            className="px-4 py-2 text-xs font-semibold rounded-sm text-white flex items-center gap-1.5 transition-all active:scale-[0.98]"
            style={{ background: DT.danger }}
            onMouseEnter={e => { e.currentTarget.style.opacity = "0.9"; }}
            onMouseLeave={e => { e.currentTarget.style.opacity = "1"; }}
          >
            <Trash2 size={12} />
            {busy ? "Menghapus…" : t.deleteBtn || "Delete Domain"}
          </button>
        </div>
      </div>
    </>
  );
}

// ── ServiceTypeCombobox ───────────────────────────────────────────────────────

function ServiceTypeCombobox({ value, onChange, options, inputStyle, focusGlow, blurGlow }) {
  const [open, setOpen] = useState(false);
  const ref = useRef(null);
  useEffect(() => {
    if (!open) return;
    const h = e => { if (ref.current && !ref.current.contains(e.target)) setOpen(false); };
    document.addEventListener('mousedown', h);
    return () => document.removeEventListener('mousedown', h);
  }, [open]);
  const filtered = options.filter(o => !value || o.toLowerCase().includes(value.toLowerCase()));
  return (
    <div ref={ref} className="relative">
      <input
        value={value}
        onChange={e => { onChange(e.target.value); setOpen(true); }}
        onFocus={e => { setOpen(true); focusGlow(e); }}
        onBlur={blurGlow}
        placeholder="e.g. Website, API, Database…" aria-label="Service type"
        className="w-full px-3 py-2 text-sm rounded-sm border focus:outline-none transition-colors"
        style={inputStyle}
      />
      {open && filtered.length > 0 && (
        <div className="absolute top-full left-0 right-0 mt-0.5 z-50 rounded-sm border shadow-lg max-h-40 overflow-y-auto"
          style={{ background: DT.surface, borderColor: DT.border }}>
          {filtered.map(opt => (
            <button key={opt}
              className="w-full text-left px-3 py-2 text-xs hover:bg-white/5 transition-colors"
              style={{ color: DT.textSecondary }}
              onMouseDown={e => { e.preventDefault(); onChange(opt); setOpen(false); }}>
              {opt}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

// ── DomainDetailPanel ─────────────────────────────────────────────────────────

function DomainDetailPanel({ domain, entry, onBack, onSaved, isAdmin, lang, serviceTypeOptions = [] }) {
  const t = T[lang] || T.EN;
  const [editing, setEditing]   = useState(false);
  const [form, setForm]         = useState({
    unit_owner:             domain.unit_owner || "",
    pic_name:               domain.pic_name || "",
    pic_contact:            domain.pic_contact || "",
    description:            domain.description || "",
    environment:            domain.environment || "",  // kept for API compat, hidden from UI
    is_public:              domain.is_public ?? true,
    public_label:           domain.public_label || "",
    is_active:              domain.is_active ?? true,
    in_use:                 domain.in_use ?? true,
    tags:                   domain.tags || "",
    scan_interval_override: domain.scan_interval_override ?? null,
    service_type:           domain.service_type || "",
  });
  const [saving,  setSaving]    = useState(false);
  const [error,   setError]     = useState(null);
  const [success, setSuccess]   = useState(false);

  const set = (k, v) => setForm(f => ({ ...f, [k]: v }));

  const save = async () => {
    setSaving(true);
    setError(null);
    try {
      const body = Object.fromEntries(Object.entries({ ...form, environment: form.environment || null }).filter(([key,value]) => !(value === domain[key] || (value === "" && domain[key] == null))));
      const maximum = { tags: 500, unit_owner: 255, pic_name: 255, pic_contact: 255, description: 10000, environment: 50, public_label: 100, service_type: 100 };
      for (const [field, limit] of Object.entries(maximum)) {
        const value = body[field];
        if (value != null && (new TextEncoder().encode(value).length > limit || value.includes("\0"))) throw new Error(`${field}: maksimal ${limit} byte dan tidak boleh mengandung karakter NUL.`);
      }
      if (body.environment !== undefined && body.environment !== null && !["production", "staging", "development"].includes(body.environment)) throw new Error("Environment harus production, staging, development atau kosong.");
      if (body.scan_interval_override !== undefined && body.scan_interval_override !== null && (!Number.isInteger(body.scan_interval_override) || body.scan_interval_override < 60 || body.scan_interval_override > 86400)) throw new Error("Interval harus bilangan bulat 60–86400 detik.");
      const updated = await api.updateDomainMeta(domain.domain, body);
      onSaved(updated);
      setEditing(false);
      setSuccess(true);
      setTimeout(() => setSuccess(false), 3000);
    } catch (e) {
      setError(e.message);
    } finally {
      setSaving(false);
    }
  };

  const cancelEdit = () => {
    setEditing(false);
    setForm({
      unit_owner:             domain.unit_owner || "",
      pic_name:               domain.pic_name || "",
      pic_contact:            domain.pic_contact || "",
      description:            domain.description || "",
      environment:            domain.environment || "",
      is_public:              domain.is_public ?? true,
      public_label:           domain.public_label || "",
      is_active:              domain.is_active ?? true,
      in_use:                 domain.in_use ?? true,
      tags:                   domain.tags || "",
      scan_interval_override: domain.scan_interval_override ?? null,
      service_type:           domain.service_type || "",
    });
    setError(null);
  };

  const currentActive  = editing ? form.is_active  : domain.is_active;
  const currentInUse   = editing ? form.in_use      : (domain.in_use ?? true);


  const intervalLabel =
    INTERVAL_OPTIONS.find(o =>
      o.value === (editing ? form.scan_interval_override : domain.scan_interval_override)
    )?.label || "Interval global";

  // Resolved IP from entry
  const resolvedIP = entry?.http?.resolved_ip || domain.last_ip || null;

  const inputStyle = {
    background:  "rgba(255,255,255,0.04)",
    borderColor: DT.border,
    color:       DT.textPrimary,
  };
  const focusGlow = e => {
    e.currentTarget.style.borderColor = `${DT.accent}99`;
    e.currentTarget.style.boxShadow   = "0 0 0 2px rgba(60,80,224,0.2)";
  };
  const blurGlow = e => {
    e.currentTarget.style.borderColor = DT.border;
    e.currentTarget.style.boxShadow   = "none";
  };

  return (
    <div className="animate-in fade-in slide-in-from-right-3 duration-300">

      {/* ── Hero band ─────────────────────────────────────────────────────── */}
      <div className="rounded-sm overflow-hidden mb-5" style={{ border: `1px solid ${DT.border}` }}>
        {/* Gradient header */}
        <div
          className="px-5 py-5"
          style={{
            background:   `linear-gradient(to right, ${DT.surfaceDark}, ${DT.surface})`,
            borderBottom: `1px solid ${DT.border}`,
          }}
        >
          {/* Breadcrumb */}
          <div className="flex items-center gap-1.5 mb-3">
            <button
              onClick={onBack}
              className="flex items-center gap-1 text-[11px] transition-colors"
              style={{ color: DT.textTertiary }}
              onMouseEnter={e => { e.currentTarget.style.color = DT.textSecondary; }}
              onMouseLeave={e => { e.currentTarget.style.color = DT.textTertiary; }}
            >
              <ArrowLeft size={11} />
              {t.dmDomains || "Domains"}
            </button>
            <ChevronRight size={10} style={{ color: DT.textTertiary }} />
            <span className="text-[11px]" style={{ color: DT.textMuted }}>Detail</span>
          </div>

          {/* Domain name + badges row */}
          <div className="flex flex-col sm:flex-row sm:items-center sm:justify-between gap-3">
            <h2 className="text-xl font-bold font-mono truncate" style={{ color: DT.textPrimary }}>
              {domain.domain}
            </h2>
            <div className="flex items-center gap-2 flex-wrap">
              {/* Active badge */}
              <span
                className="text-[10px] font-semibold px-2.5 py-1 rounded-sm uppercase tracking-wide"
                style={{
                  color:      currentActive ? DT.success : DT.textMuted,
                  background: currentActive ? tint(DT.success, "18") : "rgba(255,255,255,0.06)",
                  border:     `1px solid ${currentActive ? tint(DT.success, "44") : DT.border}`,
                }}
              >
                {currentActive ? "Active" : "Paused"}
              </span>
              {/* Service Type badge */}
              <span
                className="text-[10px] font-semibold px-2.5 py-1 rounded-sm uppercase tracking-wide"
                style={{
                  color: DT.accentInk,
                  background: `${DT.accent}18`,
                  border:     `1px solid ${DT.accent}44`,
                }}
              >
                {editing ? (form.service_type || "No Service Type") : (domain.service_type || "No Service Type")}
              </span>
              {/* In Use badge */}
              <span
                className="text-[10px] font-semibold px-2.5 py-1 rounded-sm uppercase tracking-wide"
                style={{
                  color:      currentInUse ? DT.warning : DT.textTertiary,
                  background: currentInUse ? tint(DT.warning, "18") : "rgba(255,255,255,0.05)",
                  border:     `1px solid ${currentInUse ? tint(DT.warning, "33") : DT.border}`,
                }}
              >
                {currentInUse ? (t.dmStatInUse || "In Use") : (t.dmStatUnused || "Unused")}
              </span>
              {/* Edit button */}
              {isAdmin && !editing && (
                <button
                  onClick={() => setEditing(true)}
                  className="flex items-center gap-1.5 px-3 py-1.5 text-[11px] font-semibold uppercase tracking-widest rounded-sm border transition-colors"
                  style={{ borderColor: DT.border, color: DT.textMuted }}
                  onMouseEnter={e => { e.currentTarget.style.color = DT.textPrimary; e.currentTarget.style.borderColor = `${DT.accent}66`; }}
                  onMouseLeave={e => { e.currentTarget.style.color = DT.textMuted; e.currentTarget.style.borderColor = DT.border; }}
                >
                  <Edit2 size={12} />
                  {t.edit || "Edit"}
                </button>
              )}
            </div>
          </div>
        </div>

        {/* ── Hero stat cards ── */}
        <div className="grid grid-cols-1 sm:grid-cols-3" style={{ background: DT.surface }}>
          {/* Monitor status */}
          <div className="p-4 flex items-center gap-3" style={{ borderRight: `1px solid ${DT.border}` }}>
            <div
              className="w-10 h-10 rounded-sm flex items-center justify-center flex-shrink-0"
              style={{
                background: currentActive ? tint(DT.success, "18") : "rgba(255,255,255,0.06)",
                border:     `1px solid ${currentActive ? tint(DT.success, "33") : DT.border}`,
              }}
            >
              <Activity size={18} style={{ color: currentActive ? DT.success : DT.textTertiary }} />
            </div>
            <div>
              <p className="text-[10px] font-bold uppercase tracking-wider mb-1" style={{ color: DT.textMuted }}>
                {t.dmMonitorStatus || "Monitor"}
              </p>
              {editing ? (
                <div className="flex items-center gap-2">
                  <Toggle label="Domain active" value={form.is_active} onChange={v => set("is_active", v)} colorOn={DT.success} />
                  <span className="text-xs font-semibold" style={{ color: form.is_active ? DT.success : DT.textMuted }}>
                    {form.is_active ? "Active" : "Paused"}
                  </span>
                </div>
              ) : (
                <p className="text-sm font-semibold" style={{ color: currentActive ? DT.success : DT.textMuted }}>
                  {currentActive ? "Active" : "Paused"}
                </p>
              )}
            </div>
          </div>


          {/* Scan interval */}
          <div className="p-4 flex items-center gap-3" style={{ borderRight: `1px solid ${DT.border}` }}>
            <div
              className="w-10 h-10 rounded-sm flex items-center justify-center flex-shrink-0"
              style={{ background: tint(DT.warning, "18"), border: `1px solid ${tint(DT.warning, "33")}` }}
            >
              <Clock size={18} style={{ color: DT.warning }} />
            </div>
            <div className="min-w-0 flex-1">
              <p className="text-[10px] font-bold uppercase tracking-wider mb-1" style={{ color: DT.textMuted }}>
                {t.dmScanInterval || "Scan Interval"}
              </p>
              {editing ? (
                <select
                  aria-label="Interval check"
                  value={form.scan_interval_override ?? ""}
                  onChange={e => set("scan_interval_override", e.target.value === "" ? null : Number(e.target.value))}
                  className="w-full text-xs rounded-sm border px-2 py-1 focus:outline-none"
                  style={inputStyle}
                >
                  {INTERVAL_OPTIONS.map(o => (
                    <option key={String(o.value)} value={o.value ?? ""}>{o.label}</option>
                  ))}
                </select>
              ) : (
                <p className="text-sm font-semibold truncate" style={{ color: DT.warning }}>
                  {intervalLabel}
                </p>
              )}
            </div>
          </div>

          {/* In Use */}
          <div className="p-4 flex items-center gap-3">
            <div
              className="w-10 h-10 rounded-sm flex items-center justify-center flex-shrink-0"
              style={{
                background: currentInUse ? `${DT.accent}18` : "rgba(255,255,255,0.06)",
                border:     `1px solid ${currentInUse ? `${DT.accent}33` : DT.border}`,
              }}
            >
              <Globe size={18} style={{ color: currentInUse ? DT.accentInk : DT.textTertiary }} />
            </div>
            <div>
              <p className="text-[10px] font-bold uppercase tracking-wider mb-1" style={{ color: DT.textMuted }}>
                {t.dmInUse || "Usage"}
              </p>
              {editing ? (
                <div className="flex items-center gap-2">
                  <Toggle label="Domain in use" value={form.in_use} onChange={v => set("in_use", v)} colorOn={DT.accent} />
                  <span className="text-xs font-semibold" style={{ color: form.in_use ? DT.accentInk : DT.textMuted }}>
                    {form.in_use ? (t.dmStatInUse || "In Use") : (t.dmStatUnused || "Unused")}
                  </span>
                </div>
              ) : (
                <p className="text-sm font-semibold" style={{ color: currentInUse ? DT.accentInk : DT.textTertiary }}>
                  {currentInUse ? (t.dmStatInUse || "In Use") : (t.dmStatUnused || "Unused")}
                </p>
              )}
            </div>
          </div>
        </div>
      </div>

      {/* ── Success toast ── */}
      {success && (
        <div
          className="flex items-center gap-2 px-4 py-2.5 rounded-sm mb-4 animate-in fade-in slide-in-from-top-2 duration-200"
          style={{ background: tint(DT.success, "18"), border: `1px solid ${tint(DT.success, "44")}` }}
        >
          <Check size={14} className="flex-shrink-0" style={{ color: DT.success }} />
          <span className="text-xs font-medium" style={{ color: DT.success }}>
            {t.dmSaveSuccess || "Metadata saved successfully"}
          </span>
        </div>
      )}

      {/* ── Metadata card ── */}
      <div className="rounded-sm overflow-hidden" style={{ background: DT.surface, border: `1px solid ${DT.border}` }}>
        {/* Card header */}
        <div
          className="px-5 py-2.5"
          style={{ background: DT.surfaceDark, borderBottom: `1px solid ${DT.border}` }}
        >
          <p className="text-[10px] font-bold uppercase tracking-widest" style={{ color: DT.textMuted }}>
            Domain Metadata
          </p>
        </div>

        <div className="p-5 grid grid-cols-1 sm:grid-cols-2 gap-5">
          {/* Unit Owner */}
          <FieldRow icon={Building2} label={t.dmUnitOwner || "Unit Owner"}>
            {editing ? (
              <input
                value={form.unit_owner}
                onChange={e => set("unit_owner", e.target.value)}
                placeholder="e.g. IT Division" aria-label="Unit owner"
                className="w-full px-3 py-2 text-sm rounded-sm border focus:outline-none transition-colors"
                style={inputStyle}
                onFocus={focusGlow}
                onBlur={blurGlow}
              />
            ) : (
              <span className="text-sm" style={{ color: DT.textPrimary }}>
                {domain.unit_owner || <Muted>—</Muted>}
              </span>
            )}
          </FieldRow>

          {/* PIC Name */}
          <FieldRow icon={User} label={t.dmPicName || "PIC Name"}>
            {editing ? (
              <input
                value={form.pic_name}
                onChange={e => set("pic_name", e.target.value)}
                placeholder="Person in charge" aria-label="PIC name"
                className="w-full px-3 py-2 text-sm rounded-sm border focus:outline-none transition-colors"
                style={inputStyle}
                onFocus={focusGlow}
                onBlur={blurGlow}
              />
            ) : (
              <span className="text-sm" style={{ color: DT.textPrimary }}>
                {domain.pic_name || <Muted>—</Muted>}
              </span>
            )}
          </FieldRow>

          {/* PIC Contact */}
          <FieldRow icon={Globe} label={t.dmPicContact || "PIC Contact"}>
            {editing ? (
              <input
                value={form.pic_contact}
                onChange={e => set("pic_contact", e.target.value)}
                placeholder="Email / phone" aria-label="PIC contact"
                className="w-full px-3 py-2 text-sm rounded-sm border focus:outline-none transition-colors"
                style={inputStyle}
                onFocus={focusGlow}
                onBlur={blurGlow}
              />
            ) : (
              <span className="text-sm" style={{ color: DT.textPrimary }}>
                {domain.pic_contact || <Muted>—</Muted>}
              </span>
            )}
          </FieldRow>

          {/* IP Address (read-only, from monitoring entry) */}
          <FieldRow icon={Server} label="IP Address">
            <span className="text-sm font-mono" style={{ color: resolvedIP ? DT.textPrimary : DT.textTertiary }}>
              {resolvedIP || <Muted>—</Muted>}
            </span>
          </FieldRow>

          {/* Tags */}
          <FieldRow icon={Tag} label={t.dmTags || "Tags"}>
            {editing ? (
              <input
                value={form.tags}
                onChange={e => set("tags", e.target.value)}
                placeholder="Comma-separated: portal, api, gov" aria-label="Tags"
                className="w-full px-3 py-2 text-sm rounded-sm border focus:outline-none transition-colors"
                style={inputStyle}
                onFocus={focusGlow}
                onBlur={blurGlow}
              />
            ) : (
              <div className="flex gap-1.5 flex-wrap">
                {domain.tags
                  ? domain.tags.split(",").filter(Boolean).map(tag => (
                      <span
                        key={tag.trim()}
                        className="text-[11px] px-2 py-0.5 rounded-sm"
                        style={{ color: DT.textSecondary, background: "rgba(255,255,255,0.06)", border: "1px solid rgba(255,255,255,0.08)" }}
                      >
                        {tag.trim()}
                      </span>
                    ))
                  : <Muted>—</Muted>
                }
              </div>
            )}
          </FieldRow>

          {/* Service Type */}
          <FieldRow icon={Server} label="Service Type">
            {editing ? (
              <ServiceTypeCombobox
                value={form.service_type}
                onChange={v => set("service_type", v)}
                options={serviceTypeOptions}
                inputStyle={inputStyle}
                focusGlow={focusGlow}
                blurGlow={blurGlow}
              />
            ) : (
              <span className="text-sm" style={{ color: DT.textPrimary }}>
                {domain.service_type || <Muted>—</Muted>}
              </span>
            )}
          </FieldRow>

          {/* Description — full width */}
          <div className="sm:col-span-2">
            <FieldRow icon={FileText} label={t.dmDescription || "Description"}>
              {editing ? (
                <textarea
                  value={form.description}
                  onChange={e => set("description", e.target.value)}
                  rows={3}
                  placeholder="Brief description of this domain…" aria-label="Description"
                  className="w-full px-3 py-2 text-sm rounded-sm border focus:outline-none transition-colors resize-none"
                  style={inputStyle}
                  onFocus={focusGlow}
                  onBlur={blurGlow}
                />
              ) : (
                <span className="text-sm leading-relaxed" style={{ color: DT.textPrimary }}>
                  {domain.description || <Muted>No description</Muted>}
                </span>
              )}
            </FieldRow>
          </div>
        </div>

        {/* Error banner */}
        {error && (
          <div
            className="mx-5 mb-4 px-3 py-2 rounded-sm text-xs flex items-center gap-2"
            style={{ background: "rgba(239,68,68,0.08)", border: "1px solid rgba(239,68,68,0.2)", color: DT.danger }}
          >
            <AlertCircle size={12} />
            {error}
          </div>
        )}

        {/* Edit action bar */}
        {editing && (
          <div
            className="px-5 py-4 flex items-center gap-3 sticky bottom-0 z-10"
            style={{ borderTop: `1px solid ${DT.border}`, background: DT.surface }}
          >
            <button
              onClick={cancelEdit}
              disabled={saving}
              className="px-4 py-2 text-xs font-medium rounded-sm border transition-colors disabled:opacity-50"
              style={{ borderColor: DT.border, color: DT.textMuted }}
              onMouseEnter={e => { e.currentTarget.style.color = DT.textPrimary; e.currentTarget.style.borderColor = `${DT.accent}66`; }}
              onMouseLeave={e => { e.currentTarget.style.color = DT.textMuted; e.currentTarget.style.borderColor = DT.border; }}
            >
              {t.cancel || "Cancel"}
            </button>
            <button
              onClick={save}
              disabled={saving}
              className="px-5 py-2 text-xs font-semibold rounded-sm text-white flex items-center gap-2 transition-all active:scale-[0.98] disabled:opacity-50"
              style={{ background: DT.accent, boxShadow: saving ? "none" : DT.shadow }}
              onMouseEnter={e => { if (!saving) e.currentTarget.style.opacity = "0.9"; }}
              onMouseLeave={e => { e.currentTarget.style.opacity = "1"; }}
            >
              {saving ? <RefreshCw size={12} className="animate-spin" /> : <Check size={12} />}
              {saving ? t.dmSaving || "Saving…" : t.save || "Save Changes"}
            </button>
          </div>
        )}
      </div>
    </div>
  );
}

// ── FilterPanel ───────────────────────────────────────────────────────────────

function FilterPanel({
  search, setSearch,
  filterStatuses, setFilterStatuses,
  filterUsage, setFilterUsage,
  filterPublics, setFilterPublics,
  filterServiceTypes, setFilterServiceTypes, serviceTypeOptions,
  totalCount, lang,
  publicOptions,
}) {
  const t = T[lang] || T.EN;
  const [mobileOpen, setMobileOpen] = useState(false);

  const totalActiveFilters =
    filterStatuses.length + filterUsage.length + filterPublics.length + filterServiceTypes.length;

  const hasActiveFilters = search.trim() !== "" || totalActiveFilters > 0;

  function clearAll() {
    setSearch("");
    setFilterStatuses([]);
    setFilterUsage([]);
    setFilterPublics([]);
    setFilterServiceTypes([]);
  }

  const statusOptions = [
    { value: "active", label: "Active" },
    { value: "paused", label: "Paused" },
  ];
  const statusColorMap = {
    active: DT.success,
    paused: DT.textMuted,
  };

  const usageOptions = [
    { value: "in_use",  label: t.dmStatInUse  || "In Use"  },
    { value: "unused",  label: t.dmStatUnused || "Unused"  },
  ];
  const usageColorMap = {
    in_use: DT.warning,
    unused: DT.textTertiary,
  };

  const serviceTypeFilterOptions = serviceTypeOptions.map(v => ({ value: v, label: v }));

  const filterControls = (
    <div className="flex flex-wrap gap-2 items-center">
      {/* Monitor Status dropdown */}
      <FilterDropdown
        label={t.dmMonitorStatus || "Monitor Status"}
        options={statusOptions}
        selected={filterStatuses}
        onChange={setFilterStatuses}
        colorMap={statusColorMap}
      />

      {/* Usage dropdown */}
      <FilterDropdown
        label={t.dmInUse || "Usage"}
        options={usageOptions}
        selected={filterUsage}
        onChange={setFilterUsage}
        colorMap={usageColorMap}
      />

      {/* Public dropdown */}
      {publicOptions.length > 0 && (
        <FilterDropdown
          label={t.dmPublic || "Public"}
          options={publicOptions}
          selected={filterPublics}
          onChange={setFilterPublics}
        />
      )}

      {/* Service Type dropdown */}
      {serviceTypeFilterOptions.length > 0 && (
        <FilterDropdown
          label="Service Type"
          options={serviceTypeFilterOptions}
          selected={filterServiceTypes}
          onChange={setFilterServiceTypes}
        />
      )}

      {/* Clear all */}
      {totalActiveFilters > 0 && (
        <button
          className="px-3 py-1.5 text-xs font-medium rounded-sm border transition-colors flex items-center gap-1"
          style={{ borderColor: tint(DT.danger, "40"), color: DT.danger }}
          onMouseEnter={e => { e.currentTarget.style.background = tint(DT.danger, "10"); }}
          onMouseLeave={e => { e.currentTarget.style.background = "transparent"; }}
          onClick={clearAll}
        >
          <X size={10} />
          Clear all
        </button>
      )}
    </div>
  );

  return (
    <div className="space-y-2">
      {/* Search row + mobile toggle */}
      <div className="flex gap-2 items-center">
        {/* Search input */}
        <div className="relative flex-1">
          <Search size={14} className="absolute left-2.5 top-1/2 -translate-y-1/2 pointer-events-none" style={{ color: DT.textMuted }} />
          <input
            type="text"
            value={search}
            onChange={e => setSearch(e.target.value)}
            placeholder={t.dmSearchPlaceholder || "Search domains…"}
            className="w-full h-9 pl-9 pr-8 text-xs rounded-sm outline-none transition-colors"
            style={{ background: DT.surface, border: `1px solid ${DT.border}`, color: DT.textPrimary }}
            onFocus={e => { e.currentTarget.style.borderColor = `${DT.accent}80`; }}
            onBlur={e  => { e.currentTarget.style.borderColor = DT.border; }}
          />
          {search && (
            <button className="absolute right-2 top-1/2 -translate-y-1/2" onClick={() => setSearch("")}>
              <X size={12} style={{ color: DT.textMuted }} />
            </button>
          )}
        </div>

        {/* Mobile filter toggle */}
        <button
          className="sm:hidden relative flex items-center gap-1.5 h-9 px-3 text-xs font-medium rounded-sm border transition-colors"
          style={{
            borderColor: mobileOpen || totalActiveFilters > 0 ? DT.accent : DT.border,
            color:       mobileOpen || totalActiveFilters > 0 ? DT.accent : DT.textMuted,
            background:  mobileOpen ? `${DT.accent}15` : "transparent",
          }}
          onClick={() => setMobileOpen(v => !v)}
        >
          <SlidersHorizontal size={13} />
          <span>Filter</span>
          {totalActiveFilters > 0 && (
            <span
              className="absolute -top-1.5 -right-1.5 w-4 h-4 rounded-full text-[9px] font-bold flex items-center justify-center text-white"
              style={{ background: DT.accent }}
            >
              {totalActiveFilters}
            </span>
          )}
          <ChevronDown size={12} style={{ transform: mobileOpen ? "rotate(180deg)" : "rotate(0deg)", transition: "transform 0.2s" }} />
        </button>

        {/* Desktop filter controls inline */}
        <div className="hidden sm:flex">
          {filterControls}
        </div>
      </div>

      {/* Mobile expanded panel */}
      {mobileOpen && (
        <div className="sm:hidden rounded-sm border p-3" style={{ background: DT.surface, borderColor: DT.border }}>
          {filterControls}
        </div>
      )}

      {/* Result count */}
      {hasActiveFilters && (
        <div className="hidden sm:flex items-center gap-2">
          <span className="text-[10px]" style={{ color: DT.textTertiary }}>
            {totalCount} result{totalCount !== 1 ? "s" : ""}
          </span>
        </div>
      )}
    </div>
  );
}

// ── DomainTableRowFull ────────────────────────────────────────────────────────
// Desktop grid: 28px 28px 1.5fr 110px 160px 120px 90px 150px 80px 80px 60px
// ☐ | # | Domain | IP | SSL Issuer | SSL Expiry | Public | Unit Owner | Usage | Monitor | Actions

function DomainTableRowFull({ domain, entry, rowNum, onEdit, onDelete, isAdmin, lang, isSelected, onToggleSelect, onToggleField }) {
  const t = T[lang] || T.EN;
  const isActive  = domain.is_active !== false;
  const inUse     = domain.in_use !== false;
  const tags      = domain.tags ? domain.tags.split(",").map(s => s.trim()).filter(Boolean) : [];

  const resolvedIP   = entry?.http?.resolved_ip || domain.last_ip || null;
  const sslIssuer    = entry?.ssl?.issuer         ?? null;
  const sslDays      = entry?.ssl?.days_remaining ?? null;
  const sslColor     = sslDaysColor(sslDays);

  // Truncate SSL issuer — wider column, allow ~28 chars
  const issuerShort = sslIssuer
    ? (sslIssuer.length > 28 ? sslIssuer.slice(0, 26) + "…" : sslIssuer)
    : null;

  const actionBtns = isAdmin ? (
    <>
      <button
        className="p-1 rounded-sm transition-colors"
        style={{ color: DT.textMuted }}
        onMouseEnter={e => { e.currentTarget.style.color = DT.accentInk;  e.currentTarget.style.background = `${DT.accent}15`; }}
        onMouseLeave={e => { e.currentTarget.style.color = DT.textMuted; e.currentTarget.style.background = "transparent"; }}
        onClick={() => onEdit(domain)}
        title={t.dmEditTitle || "Edit"}
      >
        <Edit2 size={12} />
      </button>
      <button
        className="p-1 rounded-sm transition-colors"
        style={{ color: DT.textMuted }}
        onMouseEnter={e => { e.currentTarget.style.color = DT.danger;  e.currentTarget.style.background = tint(DT.danger, "15"); }}
        onMouseLeave={e => { e.currentTarget.style.color = DT.textMuted; e.currentTarget.style.background = "transparent"; }}
        onClick={() => onDelete(domain)}
        title={t.deleteBtn || "Delete"}
      >
        <Trash2 size={12} />
      </button>
    </>
  ) : null;

  return (
    <>
      {/* ── Mobile row ── */}
      <div
        className="sm:hidden group flex items-start gap-3 px-4 py-3 border-b transition-colors hover:bg-white/[0.02]"
        style={{ borderColor: DT.border }}
      >
        {/* Checkbox on mobile */}
        <div className="pt-1 flex-shrink-0">
          <label className="flex items-center justify-center cursor-pointer">
            <input type="checkbox" className="sr-only peer" aria-label={`Pilih domain ${domain.domain}`} checked={isSelected} onChange={() => onToggleSelect(domain.domain)} />
            <div
              className="w-3.5 h-3.5 rounded-sm border-2 flex items-center justify-center transition-all peer-focus-visible:outline peer-focus-visible:outline-2 peer-focus-visible:outline-offset-2 peer-focus-visible:outline-nw-primary-ink"
              style={{
                borderColor: isSelected ? DT.accent : DT.border,
                background:  isSelected ? DT.accent : "transparent",
              }}
            >
              {isSelected && <Check size={9} className="text-white" strokeWidth={3} />}
            </div>
          </label>
        </div>
        <div className="flex-1 min-w-0">
          <button
            className="font-mono font-medium text-left hover:underline truncate w-full"
            style={{ color: DT.textPrimary, fontSize: "11px" }}
            onClick={() => onEdit(domain)}
          >
            {domain.domain}
          </button>
          {tags.length > 0 && (
            <div className="flex flex-wrap gap-1 mt-1">
              {tags.slice(0, 4).map(tag => (
                <span
                  key={tag}
                  className="px-1.5 py-0.5 rounded-sm font-medium"
                  style={{ fontSize: "9px", color: DT.textSecondary, background: "rgba(255,255,255,0.07)", border: "1px solid rgba(255,255,255,0.1)" }}
                >
                  {tag}
                </span>
              ))}
              {tags.length > 4 && <span style={{ fontSize: "9px", color: DT.textTertiary }}>+{tags.length - 4}</span>}
            </div>
          )}
          <div className="flex flex-wrap items-center gap-2 mt-1.5">
            {domain.unit_owner && (
              <span style={{ fontSize: "9px", color: DT.textMuted }}>{domain.unit_owner}</span>
            )}
            {sslDays != null && (
              <span
                className="px-1.5 py-0.5 rounded-sm font-medium"
                style={{ fontSize: "9px", color: sslColor, background: `${sslColor}15`, border: `1px solid ${sslColor}33` }}
              >
                {sslDays}d
              </span>
            )}
            <span
              className="px-1.5 py-0.5 rounded-sm font-medium"
              style={{
                fontSize:   "9px",
                color:      isActive ? DT.success : DT.textMuted,
                background: isActive ? tint(DT.success, "15") : "rgba(255,255,255,0.06)",
                border:     `1px solid ${isActive ? tint(DT.success, "33") : DT.border}`,
              }}
            >
              {isActive ? "Active" : "Paused"}
            </span>
          </div>
        </div>
        <div className="flex items-center gap-0.5 flex-shrink-0">{actionBtns}</div>
      </div>

      {/* ── Desktop row ── */}
      <div
        className="hidden sm:grid group items-center gap-x-3 px-4 py-2.5 border-b transition-colors hover:bg-white/[0.025]"
        style={{
          gridTemplateColumns: "28px 28px 1.5fr 100px 160px 100px 90px 140px 72px 72px 52px",
          borderColor: DT.border,
        }}
      >
        {/* Checkbox */}
        <div className="flex items-center justify-center">
          <label className="flex items-center justify-center cursor-pointer">
            <input type="checkbox" className="sr-only peer" aria-label={`Pilih domain ${domain.domain}`} checked={isSelected} onChange={() => onToggleSelect(domain.domain)} />
            <div
              className="w-3.5 h-3.5 rounded-sm border-2 flex items-center justify-center transition-all peer-focus-visible:outline peer-focus-visible:outline-2 peer-focus-visible:outline-offset-2 peer-focus-visible:outline-nw-primary-ink"
              style={{
                borderColor: isSelected ? DT.accent : DT.border,
                background:  isSelected ? DT.accent : "transparent",
              }}
            >
              {isSelected && <Check size={9} className="text-white" strokeWidth={3} />}
            </div>
          </label>
        </div>

        {/* # */}
        <div className="flex items-center justify-center">
          <span style={{ fontSize: "11px", color: DT.textTertiary }}>{rowNum}</span>
        </div>

        {/* Domain + tags */}
        <div className="min-w-0">
          <button
            className="font-mono font-semibold truncate text-left hover:underline block w-full"
            style={{ fontSize: "11px", color: DT.textPrimary }}
            onClick={() => onEdit(domain)}
            title={domain.domain}
          >
            {domain.domain}
          </button>
          {tags.length > 0 && (
            <div className="flex flex-wrap gap-1 mt-0.5">
              {tags.slice(0, 3).map(tag => (
                <span
                  key={tag}
                  className="px-1.5 py-0.5 rounded-sm font-medium"
                  style={{ fontSize: "9px", color: DT.textSecondary, background: "rgba(255,255,255,0.07)", border: "1px solid rgba(255,255,255,0.1)" }}
                >
                  {tag}
                </span>
              ))}
              {tags.length > 3 && <span style={{ fontSize: "9px", color: DT.textTertiary }}>+{tags.length - 3}</span>}
            </div>
          )}
        </div>

        {/* IP */}
        <div className="flex items-center justify-center min-w-0">
          <span className="font-mono truncate text-center" style={{ fontSize: "11px", color: resolvedIP ? DT.textSecondary : DT.textTertiary }}>
            {resolvedIP || "—"}
          </span>
        </div>

        {/* SSL Issuer */}
        <div className="flex items-center justify-center min-w-0">
          <span className="truncate text-center" style={{ fontSize: "11px", color: DT.textSecondary }} title={sslIssuer || ""}>
            {issuerShort || <span style={{ color: DT.textTertiary }}>—</span>}
          </span>
        </div>

        {/* SSL Expiry */}
        <div className="flex items-center justify-center">
          {sslDays != null ? (
            <span
              className="font-semibold px-2 py-1 rounded-sm"
              style={{ fontSize: "11px", color: sslColor, background: `${sslColor}15`, border: `1px solid ${sslColor}33` }}
            >
              {sslDays} days
            </span>
          ) : (
            <span style={{ fontSize: "11px", color: DT.textTertiary }}>—</span>
          )}
        </div>

        {/* Service Type */}
        <div className="flex items-center justify-center min-w-0">
          <span
            className="font-semibold px-2 py-1 rounded-sm truncate max-w-full text-center"
            style={{ fontSize: "11px", color: DT.accentInk, background: `${DT.accent}12`, border: `1px solid ${DT.accent}30` }}
            title={domain.service_type || ""}
          >
            {domain.service_type || "—"}
          </span>
        </div>

        {/* Unit Owner */}
        <div className="flex items-center justify-center min-w-0">
          <span className="truncate text-center" style={{ fontSize: "11px", color: DT.textSecondary }}>
            {domain.unit_owner || <Muted>—</Muted>}
          </span>
        </div>

        {/* Usage — inline toggle */}
        <div className="flex items-center justify-center">
          <Toggle
            value={inUse}
            disabled={!isAdmin}
            label={`Jeda/pakai monitoring ${domain.domain}`}
            onChange={v => onToggleField(domain, "in_use", v)}
            colorOn={DT.warning}
          />
        </div>

        {/* Monitor — inline toggle */}
        <div className="flex items-center justify-center">
          <Toggle
            value={isActive}
            disabled={!isAdmin}
            label={`Aktif/nonaktif domain ${domain.domain}`}
            onChange={v => onToggleField(domain, "is_active", v)}
            colorOn={DT.success}
          />
        </div>

        {/* Actions — reveal on hover */}
        <div className="flex items-center justify-end gap-0 opacity-100 transition-opacity">
          {actionBtns}
        </div>
      </div>
    </>
  );
}

// ── SortableTableHeader ───────────────────────────────────────────────────────

function SortBtn({ col, label, sort, onSort, align = "center" }) {
    const active = sort.column === col;
    const Icon = active && sort.direction === "asc" ? ChevronUp : ChevronDown;
    return (
      <button
        className={cn(
          "flex items-center gap-0.5 text-[10px] font-bold uppercase tracking-widest transition-colors w-full",
          align === "center" && "justify-center",
          align === "left"   && "justify-start",
          align === "right"  && "justify-end",
        )}
        style={{ color: active ? DT.accentInk : DT.textMuted }}
        onClick={() => {
          if (!active) return onSort({ column: col, direction: "asc" });
          if (sort.direction === "asc") return onSort({ column: col, direction: "desc" });
          onSort({ column: null, direction: "asc" });
        }}
      >
        {label}
        <Icon
          size={10}
          style={{ opacity: active ? 1 : 0.3 }}
        />
      </button>
    );
  }

function StaticTh({ label, align = "center" }) {
    return (
      <span
        className={cn(
          "text-[10px] font-bold uppercase tracking-widest block",
          align === "center" && "text-center",
          align === "left"   && "text-left",
          align === "right"  && "text-right",
        )}
        style={{ color: DT.textMuted }}
      >
        {label}
      </span>
    );
  }

function SortableTableHeader({ sort, onSort, lang, allSelected, someSelected, onSelectAll }) {
  const t = T[lang] || T.EN;


  return (
    <>
      {/* Mobile */}
      <div
        className="sm:hidden flex items-center justify-between px-4 py-2"
        style={{ background: DT.surfaceDark, borderBottom: `1px solid ${DT.border}` }}
      >
        <StaticTh label={t.domain || "Domain"} />
        <StaticTh label={t.dmActions || "Actions"} />
      </div>

      {/* Desktop */}
      <div
        className="hidden sm:grid items-center gap-x-3 px-4 py-2"
        style={{
          gridTemplateColumns: "28px 28px 1.5fr 100px 160px 100px 90px 140px 72px 72px 52px",
          background:   DT.surfaceDark,
          borderBottom: `1px solid ${DT.border}`,
        }}
      >
        {/* Bulk select-all */}
        <div className="flex items-center justify-center">
          <label className="flex items-center justify-center cursor-pointer">
            <input type="checkbox" className="sr-only peer" aria-label="Pilih semua domain pada halaman ini" aria-checked={someSelected && !allSelected ? "mixed" : allSelected} ref={node => { if (node) node.indeterminate = someSelected && !allSelected; }} checked={allSelected} onChange={onSelectAll} />
            <div
              className="w-3.5 h-3.5 rounded-sm border-2 flex items-center justify-center transition-all peer-focus-visible:outline peer-focus-visible:outline-2 peer-focus-visible:outline-offset-2 peer-focus-visible:outline-nw-primary-ink"
              style={{
                borderColor: allSelected ? DT.accent : (someSelected ? DT.accent : DT.border),
                background:  allSelected ? DT.accent : (someSelected ? `${DT.accent}30` : "transparent"),
              }}
            >
              {allSelected && <Check size={9} className="text-white" strokeWidth={3} />}
              {!allSelected && someSelected && <span className="w-1.5 h-0.5 rounded-sm" style={{ background: DT.accent }} />}
            </div>
          </label>
        </div>
        <StaticTh label="#" />
        <SortBtn sort={sort} onSort={onSort} col="domain"       label={t.domain || "Domain"} align="left" />
        <StaticTh label="IP" />
        <SortBtn sort={sort} onSort={onSort} col="ssl_issuer"   label="SSL Issuer" />
        <SortBtn sort={sort} onSort={onSort} col="ssl_days"     label="Expiry" />
        <SortBtn sort={sort} onSort={onSort} col="service_type" label="Service Type" />
        <SortBtn sort={sort} onSort={onSort} col="unit_owner"   label={t.dmUnitOwner || "Unit Owner"} />
        <StaticTh label={t.dmInUse || "Usage"} />
        <SortBtn sort={sort} onSort={onSort} col="monitor"      label="Monitor" />
        <StaticTh label={t.dmActions || "Actions"} align="right" />
      </div>
    </>
  );
}

// ── DomainManagementPage ──────────────────────────────────────────────────────

export function DomainManagementPage({ lang = "EN", entries = [], onAdd, onRemove }) {
  const t = T[lang] || T.EN;
  const { role } = useRole();
  const isAdmin = role === "admin";

  // ── Build entryMap from entries prop ───────────────────────────────────────
  const entryMap = useMemo(() => {
    const m = new Map();
    for (const e of entries) {
      if (e?.domain) m.set(e.domain, e);
    }
    return m;
  }, [entries]);

  // ── Data state ─────────────────────────────────────────────────────────────
  const [domains,    setDomains]    = useState([]);
  const [loading,    setLoading]    = useState(true);
  const [error,      setError]      = useState(null);
  const [refreshKey, setRefreshKey] = useState(0);

  // ── UI state ───────────────────────────────────────────────────────────────
  const [selectedDomain, setSelectedDomain] = useState(null);
  const [deleteTarget,   setDeleteTarget]   = useState(null);
  const [showAdd,        setShowAdd]        = useState(false);
  const [page,           setPage]           = useState(1);
  const [mutationError, setMutationError] = useState(null);
  const [deleteBusy, setDeleteBusy] = useState(false);
  const pendingMutations = useRef(new Set());
  const [selectedDomains, setSelectedDomains] = useState(new Set()); // bulk select

  // ── Filter state ───────────────────────────────────────────────────────────
  const [search,             setSearch]             = useState("");
  const [filterStatuses,     setFilterStatuses]     = useState([]);  // "active" | "paused"
  const [filterUsage,        setFilterUsage]        = useState([]);  // "in_use" | "unused"
  const [filterPublics,      setFilterPublics]      = useState([]);  // any public_label value
  const [filterServiceTypes, setFilterServiceTypes] = useState([]);  // any service_type value

  // ── Sort state ─────────────────────────────────────────────────────────────
  const [sort, setSort] = useState({ column: "domain", direction: "asc" });

  // ── Fetch ──────────────────────────────────────────────────────────────────
  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setError(null);
    api.getDomains()
      .then(data => {
        if (!cancelled) {
          setDomains(Array.isArray(data) ? data : data?.domains ?? []);
          setLoading(false);
        }
      })
      .catch(err => {
        if (!cancelled) {
          setError(err?.message || "Failed to load domains");
          setLoading(false);
        }
      });
    return () => { cancelled = true; };
  }, [refreshKey]);

  // ── Dynamic public label options from domain list ──────────────────────────
  const publicOptions = useMemo(() => {
    const seen = new Set();
    for (const d of domains) {
      const label = d.public_label || (d.is_public ? "Public" : "Internal");
      seen.add(label);
    }
    return Array.from(seen).sort().map(v => ({ value: v, label: v }));
  }, [domains]);

  // ── Dynamic service type options from domain list ──────────────────────────
  const serviceTypeOptions = useMemo(
    () => [...new Set(domains.map(d => d.service_type).filter(Boolean))].sort(),
    [domains]
  );

  // ── Filtered + sorted list ─────────────────────────────────────────────────
  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
    let list = domains.filter(d => {
      if (q) {
        const hay = [d.domain, d.unit_owner, d.tags].filter(Boolean).join(" ").toLowerCase();
        if (!hay.includes(q)) return false;
      }
      if (filterStatuses.length > 0) {
        const active = d.is_active !== false;
        const match = filterStatuses.some(s => (s === "active" ? active : !active));
        if (!match) return false;
      }
      if (filterUsage.length > 0) {
        const inUse = d.in_use !== false;
        const match = filterUsage.some(s => (s === "in_use" ? inUse : !inUse));
        if (!match) return false;
      }
      if (filterPublics.length > 0) {
        const label = d.public_label || (d.is_public ? "Public" : "Internal");
        if (!filterPublics.includes(label)) return false;
      }
      if (filterServiceTypes.length > 0) {
        if (!filterServiceTypes.includes(d.service_type)) return false;
      }
      return true;
    });

    // Sort
    if (sort.column) {
      list = [...list].sort((a, b) => {
        let aVal, bVal;
        if (sort.column === "domain") {
          aVal = a.domain || "";
          bVal = b.domain || "";
        } else if (sort.column === "unit_owner") {
          aVal = a.unit_owner || "";
          bVal = b.unit_owner || "";
        } else if (sort.column === "service_type") {
          aVal = a.service_type || "";
          bVal = b.service_type || "";
        } else if (sort.column === "ssl_issuer") {
          aVal = entryMap.get(a.domain)?.ssl?.issuer || "";
          bVal = entryMap.get(b.domain)?.ssl?.issuer || "";
        } else if (sort.column === "http_status") {
          aVal = entryMap.get(a.domain)?.http?.status_code ?? 0;
          bVal = entryMap.get(b.domain)?.http?.status_code ?? 0;
        } else if (sort.column === "ssl_days") {
          aVal = entryMap.get(a.domain)?.ssl?.days_remaining ?? -1;
          bVal = entryMap.get(b.domain)?.ssl?.days_remaining ?? -1;
        } else if (sort.column === "monitor") {
          aVal = a.is_active !== false ? 1 : 0;
          bVal = b.is_active !== false ? 1 : 0;
        } else {
          aVal = "";
          bVal = "";
        }
        if (typeof aVal === "string") {
          const cmp = aVal.localeCompare(bVal);
          return sort.direction === "asc" ? cmp : -cmp;
        }
        return sort.direction === "asc" ? aVal - bVal : bVal - aVal;
      });
    }

    return list;
  }, [domains, search, filterStatuses, filterUsage, filterPublics, filterServiceTypes, sort, entryMap]);

  useEffect(() => { setPage(1); }, [search, filterStatuses, filterUsage, filterPublics, filterServiceTypes, sort]);

  const totalPages  = Math.max(1, Math.ceil(filtered.length / PAGE_SIZE));
  const pageDomains = filtered.slice((page - 1) * PAGE_SIZE, page * PAGE_SIZE);

  // ── Computed stats ─────────────────────────────────────────────────────────
  const stats = useMemo(() => ({
    total:  domains.length,
    active: domains.filter(d => d.is_active !== false).length,
    paused: domains.filter(d => d.in_use === false).length,
  }), [domains]);

  // ── Handlers ───────────────────────────────────────────────────────────────
  const refresh = useCallback(() => setRefreshKey(k => k + 1), []);

  function handleEdit(domain)   { setSelectedDomain(domain); }
  function handleDelete(domain) { setMutationError(null); setDeleteTarget(domain); }

  function handleToggleSelect(domainName) {
    setSelectedDomains(prev => {
      const next = new Set(prev);
      if (next.has(domainName)) next.delete(domainName);
      else next.add(domainName);
      return next;
    });
  }

  function handleSelectAll(currentPageDomains) {
    const pageKeys = currentPageDomains.map(d => d.domain);
    const allSel = pageKeys.every(k => selectedDomains.has(k));
    setSelectedDomains(prev => {
      const next = new Set(prev);
      if (allSel) pageKeys.forEach(k => next.delete(k));
      else pageKeys.forEach(k => next.add(k));
      return next;
    });
  }

  async function handleToggleField(domain, field, value) {
    if (!isAdmin || pendingMutations.current.has(domain.domain)) return;
    pendingMutations.current.add(domain.domain); setMutationError(null);
    try {
      const updated = await api.updateDomainMeta(domain.domain, { [field]: value });
      setDomains(prev => prev.map(d => d.domain === updated.domain ? { ...d, ...updated } : d));
      setSelectedDomain(prev => prev?.domain === updated.domain ? { ...prev, ...updated } : prev);
    } catch (error) { setMutationError(error.message); }
    finally { pendingMutations.current.delete(domain.domain); }
  }
  async function confirmDelete() {
    if (!deleteTarget || deleteBusy) return;
    setDeleteBusy(true); setMutationError(null);
    try {
      if (onRemove) await onRemove(deleteTarget.domain, false);
      else await api.removeDomain(deleteTarget.domain, false);
      setDeleteTarget(null);
      if (selectedDomain?.domain === deleteTarget.domain) setSelectedDomain(null);
      refresh();
    } catch (error) { setMutationError(error.message); }
    finally { setDeleteBusy(false); }
  }

  function handleSaved(updated) {
    setDomains(prev => prev.map(d => d.domain === updated.domain ? { ...d, ...updated } : d));
    setSelectedDomain(prev => prev?.domain === updated.domain ? { ...prev, ...updated } : prev);
  }

  async function handleAddSuccess(added) {
    if (onAdd && Array.isArray(added)) await onAdd(added);
    else await api.addDomains(added);
    setShowAdd(false);
    refresh();
  }

  // ── Render ─────────────────────────────────────────────────────────────────
  return (
    <div className="flex flex-col h-full min-h-0" style={{ color: DT.textPrimary }}>

      {mutationError && !deleteTarget && <p role="alert" className="px-6 py-3 text-sm text-nw-danger-ink">{mutationError}</p>}
      {/* ── Detail view ── */}
      {selectedDomain ? (
        <ScrollArea className="flex-1 min-h-0">
          <div className="p-4 sm:p-6 max-w-3xl mx-auto">
            <DomainDetailPanel
              domain={selectedDomain}
              entry={entryMap.get(selectedDomain.domain)}
              onBack={() => setSelectedDomain(null)}
              onSaved={handleSaved}
              onDelete={d => setDeleteTarget(d)}
              isAdmin={isAdmin}
              lang={lang}
              serviceTypeOptions={serviceTypeOptions}
            />
          </div>
        </ScrollArea>
      ) : (

      /* ── List view ── */
      <div className="flex flex-col h-full min-h-0">

        {/* ── Page header ── */}
        <div
          className="flex-shrink-0 px-4 sm:px-6 pt-5 pb-4"
          style={{ borderBottom: `1px solid ${DT.border}` }}
        >
          {/* Title row */}
          <div className="flex items-start justify-between gap-3 mb-3">
            <div>
              <h1 className="text-xl font-bold" style={{ color: DT.textPrimary }}>
                {t.domainManagement || "Domain Management"}
              </h1>
              <p className="text-sm mt-0.5" style={{ color: DT.textMuted }}>
                {t.dmSubtitle || "Manage, monitor, and configure all registered domains"}
              </p>
            </div>
            <div className="flex items-center gap-2 flex-shrink-0">
              <button
                className="p-2 rounded-sm border transition-colors"
                style={{ borderColor: DT.border, color: DT.textMuted }}
                onMouseEnter={e => { e.currentTarget.style.color = DT.textPrimary; e.currentTarget.style.borderColor = `${DT.accent}50`; }}
                onMouseLeave={e => { e.currentTarget.style.color = DT.textMuted; e.currentTarget.style.borderColor = DT.border; }}
                onClick={refresh}
                title={t.dmRefresh || "Refresh"}
              >
                <RefreshCw size={14} className={loading ? "animate-spin" : ""} />
              </button>
              {isAdmin && (
                <button
                  className="flex items-center gap-1.5 px-3 py-2 text-xs font-semibold rounded-sm text-white transition-all active:scale-[0.98]"
                  style={{ background: DT.accent, boxShadow: DT.shadow }}
                  onMouseEnter={e => { e.currentTarget.style.opacity = "0.88"; }}
                  onMouseLeave={e => { e.currentTarget.style.opacity = "1"; }}
                  onClick={() => setShowAdd(true)}
                >
                  <Plus size={13} />
                  <span className="hidden sm:inline">{t.dmAddNew || "Add Domain"}</span>
                  <span className="sm:hidden">Add</span>
                </button>
              )}
            </div>
          </div>

          {/* Stat chips */}
          <div className="flex flex-wrap gap-2 mb-4">
            <div
              className="flex items-center gap-2 px-3 py-1.5 rounded-sm border text-xs"
              style={{ background: DT.surface, borderColor: DT.border, color: DT.textSecondary }}
            >
              <span className="w-2 h-2 rounded-full" style={{ background: DT.textMuted }} />
              <span className="font-medium" style={{ color: DT.textPrimary }}>{stats.total}</span>
              <span>{t.dmStatTotal || "Total"}</span>
            </div>
            <div
              className="flex items-center gap-2 px-3 py-1.5 rounded-sm border text-xs"
              style={{ background: DT.surface, borderColor: DT.border, color: DT.textSecondary }}
            >
              <span className="w-2 h-2 rounded-full animate-pulse" style={{ background: DT.success }} />
              <span className="font-medium" style={{ color: DT.success }}>{stats.active}</span>
              <span>{t.dmStatActive || "Active"}</span>
            </div>
            <div
              className="flex items-center gap-2 px-3 py-1.5 rounded-sm border text-xs"
              style={{ background: DT.surface, borderColor: DT.border, color: DT.textSecondary }}
            >
              <span className="w-2 h-2 rounded-full" style={{ background: DT.textMuted }} />
              <span className="font-medium" style={{ color: DT.textMuted }}>{stats.paused}</span>
              <span>{t.dmStatPaused || "Paused"}</span>
            </div>
          </div>

          {/* Filter panel */}
          <FilterPanel
            search={search}
            setSearch={setSearch}
            filterStatuses={filterStatuses}
            setFilterStatuses={setFilterStatuses}
            filterUsage={filterUsage}
            setFilterUsage={setFilterUsage}
            filterPublics={filterPublics}
            setFilterPublics={setFilterPublics}
            filterServiceTypes={filterServiceTypes}
            setFilterServiceTypes={setFilterServiceTypes}
            serviceTypeOptions={serviceTypeOptions}
            totalCount={filtered.length}
            publicOptions={publicOptions}
            lang={lang}
          />
        </div>

        {/* ── Content area ── */}
        <div className="flex-1 min-h-0 flex flex-col">

          {/* Loading */}
          {loading && (
            <div className="flex-1 flex items-center justify-center gap-2 py-16" style={{ color: DT.textMuted }}>
              <RefreshCw size={16} className="animate-spin" />
              <span className="text-xs">{t.dmLoading || "Loading…"}</span>
            </div>
          )}

          {/* Error */}
          {!loading && error && (
            <div className="flex-1 flex items-center justify-center py-16">
              <div
                className="flex items-center gap-2 px-4 py-3 rounded-sm border text-xs"
                style={{ borderColor: tint(DT.danger, "40"), color: DT.danger, background: tint(DT.danger, "10") }}
              >
                <AlertCircle size={14} />
                {t.dmError || "Failed to load"}: {error}
              </div>
            </div>
          )}

          {/* Empty state */}
          {!loading && !error && filtered.length === 0 && (
            <div className="flex-1 flex flex-col items-center justify-center py-20 px-6 text-center gap-4">
              <div
                className="w-16 h-16 rounded-full flex items-center justify-center"
                style={{ background: `${DT.accent}15`, border: `1px solid ${DT.accent}30` }}
              >
                {domains.length === 0
                  ? <Satellite size={28} style={{ color: DT.accentInk }} />
                  : <Globe size={28} style={{ color: DT.accentInk }} />
                }
              </div>
              <div>
                <p className="text-sm font-semibold mb-1" style={{ color: DT.textSecondary }}>
                  {domains.length === 0 ? "No domains yet" : "No results match your filters"}
                </p>
                <p className="text-xs max-w-xs mx-auto" style={{ color: DT.textTertiary }}>
                  {domains.length === 0
                    ? (t.dmEmptyDesc || "Add your first domain to start monitoring.")
                    : "Try adjusting the search or filters above."}
                </p>
              </div>
              {domains.length === 0 && isAdmin && (
                <button
                  className="flex items-center gap-1.5 px-4 py-2 text-xs font-semibold rounded-sm text-white transition-all active:scale-[0.98]"
                  style={{ background: DT.accent, boxShadow: DT.shadow }}
                  onClick={() => setShowAdd(true)}
                >
                  <Plus size={13} />
                  {t.dmAddNew || "Add Domain"}
                </button>
              )}
              <div className="flex gap-1.5 mt-1">
                {[0, 1, 2].map(i => (
                  <span
                    key={i}
                    className="w-1.5 h-1.5 rounded-full animate-bounce"
                    style={{ background: `${DT.accent}60`, animationDelay: `${i * 150}ms` }}
                  />
                ))}
              </div>
            </div>
          )}

          {/* Table */}
          {!loading && !error && filtered.length > 0 && (
            <ScrollArea className="flex-1 min-h-0">
              <div className="px-4 sm:px-6 py-4">
                <div
                  className="overflow-hidden rounded-sm"
                  style={{ background: DT.surface, border: `1px solid ${DT.border}` }}
                >
                  <SortableTableHeader
                    sort={sort}
                    onSort={setSort}
                    lang={lang}
                    allSelected={pageDomains.length > 0 && pageDomains.every(d => selectedDomains.has(d.domain))}
                    someSelected={pageDomains.some(d => selectedDomains.has(d.domain)) && !pageDomains.every(d => selectedDomains.has(d.domain))}
                    onSelectAll={() => handleSelectAll(pageDomains)}
                  />
                  {pageDomains.map((d, idx) => (
                    <DomainTableRowFull
                      key={d.domain}
                      domain={d}
                      entry={entryMap.get(d.domain)}
                      rowNum={(page - 1) * PAGE_SIZE + idx + 1}
                      onEdit={handleEdit}
                      onDelete={handleDelete}
                      isAdmin={isAdmin}
                      lang={lang}
                      isSelected={selectedDomains.has(d.domain)}
                      onToggleSelect={handleToggleSelect}
                      onToggleField={handleToggleField}
                    />
                  ))}
                </div>
              </div>
            </ScrollArea>
          )}

          {/* Pagination */}
          {!loading && !error && filtered.length > PAGE_SIZE && (
            <div
              className="flex-shrink-0 flex items-center justify-between px-4 sm:px-6 py-3 border-t text-xs"
              style={{ borderColor: DT.border, color: DT.textMuted }}
            >
              <span style={{ color: DT.textSecondary }}>
                {(page - 1) * PAGE_SIZE + 1}–{Math.min(page * PAGE_SIZE, filtered.length)}{" "}
                <span style={{ color: DT.textTertiary }}>of {filtered.length}</span>
              </span>
              <div className="flex items-center gap-1">
                <button
                  className="p-1.5 rounded-sm border transition-colors disabled:opacity-30"
                  style={{ borderColor: DT.border, color: DT.textMuted }}
                  disabled={page <= 1}
                  onClick={() => setPage(p => Math.max(1, p - 1))}
                  onMouseEnter={e => { if (page > 1) e.currentTarget.style.borderColor = `${DT.accent}60`; }}
                  onMouseLeave={e => { e.currentTarget.style.borderColor = DT.border; }}
                >
                  <ChevronLeft size={13} />
                </button>
                {Array.from({ length: totalPages }, (_, i) => i + 1)
                  .filter(p => p === 1 || p === totalPages || Math.abs(p - page) <= 1)
                  .reduce((acc, p, i, arr) => {
                    if (i > 0 && p - arr[i - 1] > 1) acc.push("…");
                    acc.push(p);
                    return acc;
                  }, [])
                  .map((item, i) =>
                    item === "…" ? (
                      <span key={`ellipsis-${i}`} className="px-1 text-xs" style={{ color: DT.textTertiary }}>…</span>
                    ) : (
                      <button
                        key={item}
                        className="w-7 h-7 rounded-sm text-xs font-medium transition-colors"
                        style={
                          page === item
                            ? { background: DT.accent, color: "#fff" }
                            : { background: "transparent", color: DT.textMuted, border: `1px solid ${DT.border}` }
                        }
                        onClick={() => setPage(item)}
                      >
                        {item}
                      </button>
                    )
                  )
                }
                <button
                  className="p-1.5 rounded-sm border transition-colors disabled:opacity-30"
                  style={{ borderColor: DT.border, color: DT.textMuted }}
                  disabled={page >= totalPages}
                  onClick={() => setPage(p => Math.min(totalPages, p + 1))}
                  onMouseEnter={e => { if (page < totalPages) e.currentTarget.style.borderColor = `${DT.accent}60`; }}
                  onMouseLeave={e => { e.currentTarget.style.borderColor = DT.border; }}
                >
                  <ChevronRight size={13} />
                </button>
              </div>
            </div>
          )}
        </div>
      </div>
      )}

      {/* ── Modals ── */}
      {deleteTarget && (
        <DeleteConfirmModal
          domain={deleteTarget}
          busy={deleteBusy}
          error={mutationError}
          onConfirm={confirmDelete}
          onCancel={() => { if (!deleteBusy) { setDeleteTarget(null); setMutationError(null); } }}
          lang={lang}
        />
      )}
      {showAdd && (
        <AddModal
          lang={lang}
          onClose={() => setShowAdd(false)}
          onAdd={handleAddSuccess}
        />
      )}
    </div>
  );
}
