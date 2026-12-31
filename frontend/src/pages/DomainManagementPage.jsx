import {
  useState,
  useEffect,
  useCallback,
  useMemo,
  useRef,
  useId,
} from "react";
import {
  Globe,
  LockKeyhole,
  RefreshCw,
  Search,
  Edit2,
  Check,
  X,
  Plus,
  Archive,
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
  Clock,
  Activity,
  AlertCircle,
  SlidersHorizontal,
  Server,
} from "lucide-react";
import {
  DropdownMenu,
  DropdownMenuTrigger,
  DropdownMenuContent,
  DropdownMenuCheckboxItem,
  DropdownMenuSeparator,
  DropdownMenuItem,
} from "@/components/ui/dropdown-menu";
import {
  Select,
  SelectTrigger,
  SelectValue,
  SelectContent,
  SelectItem,
} from "@/components/ui/select";
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
  DialogDescription,
  DialogFooter,
} from "@/components/ui/dialog";
import "./domain-management.css";
import "./noc-dashboard.css";
import "./noc-domains.css";
import { api } from "../lib/api";
import { ENVIRONMENT_LABELS, environmentLabel } from "../lib/domain-groups";
import { parseDomainTags, tagKey, tagOptions } from "../lib/domain-tags";
import { useRole } from "../context/AuthContext";
import { T } from "../lib/i18n";
import { fmtDt } from "../lib/helpers";
import { ScrollArea } from "@/components/ui/scroll-area";
import { AddModal } from "../components/modals/AddModal";
import { ConfigRevisionHistory } from "../components/ConfigRevisionHistory";

// ── Constants ─────────────────────────────────────────────────────────────────

const PAGE_SIZE = 20;

const INTERVAL_OPTIONS = [
  { value: null, label: "Bawaan profil" },
  { value: 60, label: "1 min" },
  { value: 300, label: "5 min" },
  { value: 600, label: "10 min" },
  { value: 900, label: "15 min" },
  { value: 1800, label: "30 min" },
  { value: 3600, label: "1 hr" },
];

// Design tokens
const DT = {
  textMuted: "var(--nw-text-muted)",
  textTertiary: "var(--nw-text-secondary)",
  success: "var(--nw-success)",
  warning: "var(--nw-warning)",
  danger: "var(--nw-danger)",
};

// ── Small helpers ─────────────────────────────────────────────────────────────

function Muted({ children }) {
  return <span style={{ color: DT.textTertiary }}>{children}</span>;
}

function FieldRow({ icon: Icon, label, children }) {
  return (
    <div className="dm-field">
      <div className="dm-field-label">
        <Icon size={13} aria-hidden="true" />
        <span>{label}</span>
      </div>
      {children}
    </div>
  );
}

function Toggle({
  value,
  onChange,
  disabled = false,
  label = "Ubah status",
  colorOn = DT.success,
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={value}
      aria-label={label}
      disabled={disabled}
      onClick={() => onChange(!value)}
      className="dm-switch"
      style={{ "--dm-switch-color": colorOn }}
    >
      <span className="dm-switch-track" aria-hidden="true">
        <span className="dm-switch-thumb">
          {value ? <Check size={10} strokeWidth={3} /> : <X size={10} />}
        </span>
      </span>
    </button>
  );
}

function DomainCheckbox({ checked, mixed = false, onChange, label }) {
  return (
    <label className="dm-checkbox">
      <input
        type="checkbox"
        checked={checked}
        onChange={onChange}
        aria-label={label}
        aria-checked={mixed ? "mixed" : checked}
        ref={(node) => {
          if (node) node.indeterminate = mixed;
        }}
      />
      <span aria-hidden="true">
        {checked ? (
          <Check size={12} strokeWidth={3} />
        ) : mixed ? (
          <span className="dm-checkbox-mixed" />
        ) : null}
      </span>
    </label>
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
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <button
          className="dm-button dm-filter-trigger"
          data-active={selected.length > 0}
        >
          {label}
          {selected.length > 0 && (
            <span className="dm-filter-count">{selected.length}</span>
          )}
          <ChevronDown size={13} aria-hidden="true" />
        </button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="start" sideOffset={6} className="dm-menu">
        {options.map((option) => (
          <DropdownMenuCheckboxItem
            key={String(option.value)}
            checked={selected.includes(option.value)}
            onSelect={(event) => event.preventDefault()}
            onCheckedChange={(checked) =>
              onChange(
                checked
                  ? [...selected, option.value]
                  : selected.filter((value) => value !== option.value),
              )
            }
          >
            {colorMap?.[option.value] && (
              <span
                className="dm-status-dot"
                style={{ background: colorMap[option.value] }}
              />
            )}
            {option.label}
          </DropdownMenuCheckboxItem>
        ))}
        {selected.length > 0 && (
          <>
            <DropdownMenuSeparator />
            <DropdownMenuItem onSelect={() => onChange([])}>
              Hapus pilihan
            </DropdownMenuItem>
          </>
        )}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

function DeleteConfirmModal({ domain, onConfirm, onCancel, busy, error }) {
  const domainName = typeof domain === "string" ? domain : domain?.domain || "";
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open && !busy) onCancel();
      }}
    >
      <DialogContent
        className="dm-dialog dm-delete-dialog"
        onEscapeKeyDown={(event) => {
          if (busy) event.preventDefault();
        }}
        onPointerDownOutside={(event) => {
          if (busy) event.preventDefault();
        }}
      >
        <DialogHeader>
          <div className="dm-dialog-heading">
            <span className="dm-dialog-icon">
              <Archive size={20} />
            </span>
            <DialogTitle>Arsipkan Domain</DialogTitle>
          </div>
          <DialogDescription>
            Domain <strong>{domainName}</strong> akan dikeluarkan dari
            pemantauan. Histori tetap tersimpan. Gunakan Arsip Domain untuk
            mengaktifkan kembali pemantauan.
          </DialogDescription>
        </DialogHeader>
        {error && (
          <p role="alert" className="dm-feedback dm-feedback-error">
            <AlertCircle size={16} />
            {error}
          </p>
        )}
        <DialogFooter>
          <button className="dm-button" disabled={busy} onClick={onCancel}>
            Batal
          </button>
          <button
            className="dm-button dm-button-danger"
            disabled={busy}
            onClick={onConfirm}
          >
            {busy ? (
              <RefreshCw size={16} className="animate-spin" />
            ) : (
              <Archive size={16} />
            )}
            {busy ? "Mengarsipkan…" : "Arsipkan Domain"}
          </button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

function ArchivedDomainsDialog({ onClose, onRestore }) {
  const [rows, setRows] = useState([]);
  const [cursor, setCursor] = useState(null);
  const [busy, setBusy] = useState(true);
  const [restoring, setRestoring] = useState("");
  const [error, setError] = useState("");
  const [message, setMessage] = useState("");

  useEffect(() => {
    const controller = new AbortController();
    api.getArchivedDomains({ signal: controller.signal }).then((page) => {
      if (controller.signal.aborted) return;
      setRows(page.domains);
      setCursor(page.next_cursor);
    }).catch((error) => {
      if (!controller.signal.aborted) setError(error.message);
    }).finally(() => {
      if (!controller.signal.aborted) setBusy(false);
    });
    return () => controller.abort();
  }, []);

  async function loadMore() {
    setBusy(true);
    setError("");
    try {
      const page = await api.getArchivedDomains({ after: cursor });
      setRows(current => [...current, ...page.domains]);
      setCursor(page.next_cursor);
    } catch (error) {
      setError(error.message);
    } finally {
      setBusy(false);
    }
  }

  async function restore(domain) {
    setRestoring(domain);
    setError("");
    setMessage("");
    try {
      await onRestore([domain]);
      setRows(current => current.filter(row => row.domain !== domain));
      setMessage(`${domain} diaktifkan kembali.`);
    } catch (error) {
      setError(error.message);
    } finally {
      setRestoring("");
    }
  }

  return (
    <Dialog open onOpenChange={(open) => { if (!open && !restoring) onClose(); }}>
      <DialogContent className="dm-dialog dm-bulk-dialog" onEscapeKeyDown={(event) => {
        if (restoring) event.preventDefault();
      }}>
        <DialogHeader>
          <DialogTitle>Arsip Domain</DialogTitle>
          <DialogDescription>Aktifkan kembali domain untuk memulai periode pemantauan baru.</DialogDescription>
        </DialogHeader>
        {busy && <p role="status">Memuat arsip…</p>}
        {message && <p role="status">{message}</p>}
        {error && <p role="alert" className="dm-feedback dm-feedback-error">{error}</p>}
        {!busy && !error && rows.length === 0 && !cursor && <p>Belum ada domain yang diarsipkan.</p>}
        {rows.length > 0 && (
          <ul className="dm-bulk-body" aria-label="Domain diarsipkan">
            {rows.map(row => (
              <li key={row.domain}>
                <strong>{row.domain}</strong>
                <p><time dateTime={row.retired_at}>{fmtDt(row.retired_at)} WIB</time></p>
                <button type="button" className="dm-button" disabled={busy || Boolean(restoring)}
                  aria-label={`Aktifkan kembali ${row.domain}`} onClick={() => restore(row.domain)}>
                  {restoring === row.domain ? "Mengaktifkan…" : "Aktifkan kembali"}
                </button>
              </li>
            ))}
          </ul>
        )}
        <DialogFooter>
          {cursor && <button type="button" className="dm-button" disabled={busy || Boolean(restoring)}
            onClick={loadMore}>Muat lagi</button>}
          <button type="button" className="dm-button" disabled={Boolean(restoring)} onClick={onClose}>Tutup</button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

// ── ServiceTypeCombobox ───────────────────────────────────────────────────────

function ServiceTypeCombobox({ value, onChange, options }) {
  const [open, setOpen] = useState(false);
  const [activeIndex, setActiveIndex] = useState(-1);
  const listId = useId();
  const filtered = options.filter(
    (option) => !value || option.toLowerCase().includes(value.toLowerCase()),
  );
  return (
    <div
      className="dm-combobox"
      onBlur={(event) => {
        if (!event.currentTarget.contains(event.relatedTarget)) setOpen(false);
      }}
    >
      <input
        className="dm-input"
        role="combobox"
        aria-label="Kategori layanan"
        aria-autocomplete="list"
        aria-expanded={open && filtered.length > 0}
        aria-controls={listId}
        aria-activedescendant={
          open && activeIndex >= 0 ? `${listId}-${activeIndex}` : undefined
        }
        value={value}
        onFocus={() => setOpen(true)}
        placeholder="Contoh: Website, API, Database"
        onChange={(event) => {
          onChange(event.target.value);
          setOpen(true);
          setActiveIndex(-1);
        }}
        onKeyDown={(event) => {
          if (event.key === "Escape") {
            setOpen(false);
            setActiveIndex(-1);
          }
          if (["ArrowDown", "ArrowUp"].includes(event.key) && filtered.length) {
            event.preventDefault();
            setOpen(true);
            setActiveIndex((index) =>
              event.key === "ArrowDown"
                ? (index + 1) % filtered.length
                : index < 0
                  ? filtered.length - 1
                  : (index - 1 + filtered.length) % filtered.length,
            );
          }
          if (
            event.key === "Enter" &&
            open &&
            activeIndex >= 0 &&
            filtered[activeIndex]
          ) {
            event.preventDefault();
            onChange(filtered[activeIndex]);
            setOpen(false);
            setActiveIndex(-1);
          }
        }}
      />
      {open && filtered.length > 0 && (
        <div
          id={listId}
          role="listbox"
          aria-label="Kategori layanan"
          className="dm-combobox-options"
        >
          {filtered.map((option, index) => (
            <div
              key={option}
              id={`${listId}-${index}`}
              role="option"
              aria-selected={index === activeIndex}
              onMouseDown={(event) => {
                event.preventDefault();
                onChange(option);
                setOpen(false);
                setActiveIndex(-1);
              }}
            >
              {option}
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

// ── DomainDetailPanel ─────────────────────────────────────────────────────────

const MONITORING_PROFILES = {
  standard: "Standard",
  critical: "Critical",
  api: "API",
  slow_response: "Slow Response",
  low_priority: "Low Priority",
  custom: "Custom",
};

const MONITORING_OVERRIDES = [
  { key: "check_timeout_override", effective: "timeout_seconds", label: "Timeout (detik)", min: 1, max: 20 },
  { key: "latency_threshold_ms", effective: "latency_threshold_ms", label: "Ambang latency (ms)", min: 1, max: 20000 },
  { key: "ssl_warn_days_override", effective: "ssl_warn_days", label: "Peringatan kedaluwarsa SSL (hari)", min: 0, max: 36500 },
  { key: "ssl_critical_days_override", effective: "ssl_critical_days", label: "Kritis kedaluwarsa SSL (hari)", min: 0, max: 36500 },
  { key: "failure_confirmations_override", effective: "failure_confirmations", label: "Konfirmasi kegagalan berturut-turut", min: 1, max: 10000 },
];

const CRITICALITY_LABELS = {
  critical: "Critical",
  high: "High",
  normal: "Normal",
  low: "Low",
};

const RESPONSE_SIZE_FIELDS = [
  ["min_response_size_bytes", "Ukuran minimum respons (byte)"],
  ["max_response_size_bytes", "Ukuran maksimum respons (byte)"],
];

function BulkChoice({ label, value, empty, options, onChange, disabled }) {
  // Prefix keys so a reset choice cannot collide with a domain or profile name.
  return (
    <Select disabled={disabled} value={"v:" + value} onValueChange={key => onChange(key.slice(2))}>
      <SelectTrigger className="dm-select-trigger" aria-label={label}><SelectValue /></SelectTrigger>
      <SelectContent className="dm-select-menu noc-bulk-options">
        <SelectItem value="v:">{empty}</SelectItem>
        {options.map(([key, name]) => <SelectItem key={key} value={"v:" + key}>{name}</SelectItem>)}
      </SelectContent>
    </Select>
  );
}

function MetadataChoice({ label, value, options, onChange }) {
  return (
    <Select value={value || "default"} onValueChange={key => onChange(key === "default" ? "" : key)}>
      <SelectTrigger className="dm-select-trigger" aria-label={label}><SelectValue /></SelectTrigger>
      <SelectContent className="dm-select-menu">
        {Object.entries(options).map(([key, name]) =>
          <SelectItem key={key} value={key}>{name}</SelectItem>)}
      </SelectContent>
    </Select>
  );
}

export function DomainDetailPanel({
  domain,
  entry,
  onBack,
  onSaved,
  isAdmin,
  serviceTypeOptions = [],
}) {
  const t = T.ID;
  const [editing, setEditing] = useState(false);
  const domainTags = parseDomainTags(domain.tags);
  const savedHttpCodes = domain.accepted_http_status_codes?.join(", ") ?? "";
  const [httpCodes, setHttpCodes] = useState(savedHttpCodes);
  const [trackTitle, setTrackTitle] = useState(Array.isArray(domain.http_title_tracking));
  const [titlePatterns, setTitlePatterns] = useState(domain.http_title_tracking?.join("\n") ?? "");
  const [stableSelectors, setStableSelectors] = useState((domain.stable_html_selectors ?? []).join("\n"));
  const savedEndpoints = (domain.monitoring_endpoints ?? [])
    .map(({ path, required }) => required ? `!${path}` : path).join("\n");
  const [endpointPaths, setEndpointPaths] = useState(savedEndpoints);
  const savedEndpointRules = Object.fromEntries(
    (domain.monitoring_endpoints ?? []).filter(endpoint => endpoint.json_validation)
      .map(({ path, json_validation }) => [path, {
        pointer: json_validation.pointer,
        expected: JSON.stringify(json_validation.expected),
      }]),
  );
  const [endpointRules, setEndpointRules] = useState(savedEndpointRules);
  const endpointList = endpointPaths.split("\n").map(line => line.trim()).filter(Boolean)
    .map(line => ({ path: line.replace(/^!/, ""), required: line.startsWith("!") }));
  const editEndpointRule = (path, key, value) =>
    setEndpointRules(rules => ({
      ...rules, [path]: { ...rules[path], [key]: value },
    }));
  const configuredOverrides = Object.fromEntries(
    MONITORING_OVERRIDES.map(({ key }) => [key, domain[key] ?? null]),
  );
  const [form, setForm] = useState({
    ...configuredOverrides,
    min_response_size_bytes: domain.min_response_size_bytes ?? null,
    max_response_size_bytes: domain.max_response_size_bytes ?? null,
    criticality: domain.criticality ?? "",
    monitoring_profile: domain.monitoring_profile ?? "standard",
    required_http_keyword: domain.required_http_keyword ?? "",
    forbidden_http_keyword: domain.forbidden_http_keyword ?? "",
    expected_http_title: domain.expected_http_title ?? "",
    expected_http_final_url: domain.expected_http_final_url ?? "",
    unit_owner: domain.unit_owner || "",
    pic_name: domain.pic_name || "",
    pic_contact: domain.pic_contact || "",
    description: domain.description || "",
    operational_note: domain.operational_note ?? "",
    environment: domain.environment || "",
    is_public: domain.is_public ?? true,
    public_label: domain.public_label || "",
    is_active: domain.is_active ?? true,
    in_use: domain.in_use ?? true,
    tags: domain.tags || "",
    scan_interval_override: domain.scan_interval_override ?? null,
    service_type: domain.service_type || "",
  });
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState(null);
  const [success, setSuccess] = useState(false);

  const set = (k, v) => setForm((f) => ({ ...f, [k]: v }));

  const save = async () => {
    setSaving(true);
    setError(null);
    try {
      const body = Object.fromEntries(
        Object.entries({
          ...form,
          environment: form.environment || null,
          operational_note: form.operational_note.trim() || null,
          criticality: form.criticality || null,
          required_http_keyword: form.required_http_keyword.trim() ? form.required_http_keyword : null,
          expected_http_title: form.expected_http_title.trim() ? form.expected_http_title : null,
          expected_http_final_url: form.expected_http_final_url.trim() || null,
          forbidden_http_keyword: form.forbidden_http_keyword.trim()
            ? form.forbidden_http_keyword
            : null,
        }).filter(
          ([key, value]) =>
            !(value === domain[key] || (value === "" && domain[key] == null)),
        ),
      );
      const titleRules = trackTitle
        ? titlePatterns.split(/\r?\n/u).filter(pattern => pattern.trim())
        : null;
      if (titleRules && (titleRules.length > 3
        || titleRules.some(pattern => new TextEncoder().encode(pattern).length > 128))) {
        throw new Error("Gunakan maksimal tiga pola pengecualian, masing-masing hingga 128 byte.");
      }
      if (JSON.stringify(titleRules) !== JSON.stringify(domain.http_title_tracking ?? null)) {
        body.http_title_tracking = titleRules;
      }
      const selectors = stableSelectors.split(/\r?\n/u).map(value => value.trim()).filter(Boolean);
      if (selectors.length > 3 || new Set(selectors).size !== selectors.length
        || selectors.some(value => !/^[A-Za-z0-9.#_-]{1,128}$/u.test(value))) {
        throw new Error("Gunakan maksimal tiga selektor HTML sederhana yang unik, seperti #pengumuman atau .status.");
      }
      if (JSON.stringify(selectors) !== JSON.stringify(domain.stable_html_selectors ?? [])) {
        body.stable_html_selectors = selectors;
      }
      if (endpointPaths !== savedEndpoints || JSON.stringify(endpointRules) !== JSON.stringify(savedEndpointRules)) {
        const endpoints = endpointList;
        const valid = endpoints.length <= 3
          && new Set(endpoints.map(endpoint => endpoint.path)).size === endpoints.length
          && endpoints.every(({ path }) =>
            /^\/[A-Za-z0-9/._~-]{1,159}$/.test(path) && !path.includes("//")
            && !path.split("/").some(segment => segment === "." || segment === ".."));
        if (!valid) {
          throw new Error("Masukkan maksimal tiga path unik, seperti /login atau /api/health, tanpa URL lengkap atau query.");
        }
        body.monitoring_endpoints = endpoints.map(endpoint => {
          const rule = endpointRules[endpoint.path];
          const pointer = rule?.pointer?.trim() ?? "";
          const raw = rule?.expected?.trim() ?? "";
          if (!pointer && !raw) return endpoint;
          if (!pointer.startsWith("/") || /~(?![01])/u.test(pointer) || pointer.length > 128) {
            throw new Error(`${endpoint.path} memerlukan penunjuk field JSON yang valid, seperti /status.`);
          }
          let expected;
          try {
            expected = JSON.parse(raw);
          } catch {
            throw new Error(`Nilai yang diharapkan untuk ${endpoint.path} harus berupa JSON, misalnya "ok" atau true.`);
          }
          if ((expected !== null && typeof expected === "object") || JSON.stringify(expected).length > 256) {
            throw new Error(`Gunakan nilai JSON sederhana untuk ${endpoint.path}, seperti teks, angka, true, false, atau null.`);
          }
          return { ...endpoint, json_validation: { pointer, expected } };
        });
      }
      if (httpCodes !== savedHttpCodes) {
        const codes = httpCodes.trim() ? httpCodes.split(",").map((code) => code.trim()) : [];
        if (codes.length > 500 || codes.some((code) => !/^[1-5][0-9]{2}$/.test(code)))
          throw new Error("Masukkan kode HTTP 100–599 yang dipisahkan koma.");
        body.accepted_http_status_codes = codes.length ? codes.map(Number) : null;
      }
      if (new TextEncoder().encode(form.operational_note).length > 4000) {
        throw new Error("Catatan operasional maksimal 4.000 byte.");
      }
      for (const [key, label] of RESPONSE_SIZE_FIELDS) {
        const value = form[key];
        if (value != null && (!Number.isInteger(value) || value < 0 || value > 1048576)) {
          throw new Error(`${label} harus berupa bilangan bulat 0–1.048.576.`);
        }
      }
      if (form.min_response_size_bytes != null && form.max_response_size_bytes != null
        && form.min_response_size_bytes > form.max_response_size_bytes) {
        throw new Error("Ukuran minimum respons harus lebih kecil dari atau sama dengan ukuran maksimum.");
      }
      for (const { key, label, min, max } of MONITORING_OVERRIDES) {
        const value = form[key];
        if (value != null && (!Number.isInteger(value) || value < min || value > max))
          throw new Error(`${label} harus bilangan bulat antara ${min} dan ${max}.`);
      }
      if (form.ssl_critical_days_override != null && form.ssl_warn_days_override != null &&
          form.ssl_critical_days_override > form.ssl_warn_days_override)
        throw new Error("Ambang kritis SSL harus sama dengan atau lebih kecil dari ambang peringatan.");
      if (body.tags !== undefined) {
        body.tags = parseDomainTags(body.tags).join(", ");
      }
      const maximum = {
        required_http_keyword: 256,
        forbidden_http_keyword: 256,
        expected_http_title: 512,
        expected_http_final_url: 2048,
        tags: 500,
        unit_owner: 255,
        pic_name: 255,
        pic_contact: 255,
        description: 10000,
        environment: 50,
        public_label: 100,
        service_type: 100,
      };
      for (const [field, limit] of Object.entries(maximum)) {
        const value = body[field];
        if (
          value != null &&
          (new TextEncoder().encode(value).length > limit ||
            value.includes("\0"))
        )
          throw new Error(
            `${field}: maksimal ${limit} byte dan tidak boleh mengandung karakter NUL.`,
          );
      }
      if (
        body.environment !== undefined &&
        body.environment !== null &&
        !Object.hasOwn(ENVIRONMENT_LABELS, body.environment)
      )
        throw new Error(
          "Pilih lingkungan domain yang tersedia.",
        );
      if (
        body.scan_interval_override !== undefined &&
        body.scan_interval_override !== null &&
        (!Number.isInteger(body.scan_interval_override) ||
          body.scan_interval_override < 60 ||
          body.scan_interval_override > 86400)
      )
        throw new Error("Interval harus bilangan bulat 60–86400 detik.");
      const updated = await api.updateDomainMeta(domain.domain, body);
      onSaved(updated);
      setHttpCodes(updated.accepted_http_status_codes?.join(", ") ?? "");
      setEditing(false);
      setSuccess(true);
      setTimeout(() => setSuccess(false), 3000);
    } catch (e) {
      setError(e.message);
    } finally {
      setSaving(false);
    }
  };

  const resetEditor = (editing = false) => {
    setHttpCodes(savedHttpCodes);
    setTrackTitle(Array.isArray(domain.http_title_tracking));
    setTitlePatterns(domain.http_title_tracking?.join("\n") ?? "");
    setStableSelectors((domain.stable_html_selectors ?? []).join("\n"));
    setEndpointPaths(savedEndpoints);
    setEndpointRules(savedEndpointRules);
    setEditing(editing);
    setForm({
      ...configuredOverrides,
      min_response_size_bytes: domain.min_response_size_bytes ?? null,
      max_response_size_bytes: domain.max_response_size_bytes ?? null,
      criticality: domain.criticality ?? "",
      monitoring_profile: domain.monitoring_profile ?? "standard",
      required_http_keyword: domain.required_http_keyword ?? "",
      forbidden_http_keyword: domain.forbidden_http_keyword ?? "",
      expected_http_title: domain.expected_http_title ?? "",
      expected_http_final_url: domain.expected_http_final_url ?? "",
      unit_owner: domain.unit_owner || "",
      pic_name: domain.pic_name || "",
      pic_contact: domain.pic_contact || "",
      description: domain.description || "",
      operational_note: domain.operational_note ?? "",
      environment: domain.environment || "",
      is_public: domain.is_public ?? true,
      public_label: domain.public_label || "",
      is_active: domain.is_active ?? true,
      in_use: domain.in_use ?? true,
      tags: domain.tags || "",
      scan_interval_override: domain.scan_interval_override ?? null,
      service_type: domain.service_type || "",
    });
    setError(null);
  };

  const currentActive = (editing ? form.is_active : domain.is_active) !== false;
  const currentInUse = (editing ? form.in_use : domain.in_use) !== false;
  const intervalValue = editing
    ? form.scan_interval_override
    : domain.scan_interval_override;
  const intervalLabel =
    INTERVAL_OPTIONS.find((option) => option.value === (intervalValue ?? null))
      ?.label || `${intervalValue} detik`;
  const intervalOptions =
    INTERVAL_OPTIONS.some((option) => option.value === intervalValue) ||
    intervalValue == null
      ? INTERVAL_OPTIONS
      : [...INTERVAL_OPTIONS, { value: intervalValue, label: intervalLabel }];
  const resolvedIP = entry?.http?.resolved_ip || domain.last_ip || null;
  const fields = [
    {
      key: "unit_owner",
      label: t.dmUnitOwner,
      icon: Building2,
      placeholder: t.dmUnitOwnerPlaceholder,
    },
    {
      key: "pic_name",
      label: t.dmPicName,
      icon: User,
      placeholder: t.dmPicNamePlaceholder,
    },
    {
      key: "pic_contact",
      label: t.dmPicContact,
      icon: Globe,
      placeholder: t.dmPicContactPlaceholder,
    },
  ];

  const ownerFields = (
    <>
      {fields.map(({ key, label, icon: Icon, placeholder }) => (
        <FieldRow key={key} icon={Icon} label={label}>
          {editing ? (
            <input
              className="dm-input"
              aria-label={label}
              value={form[key]}
              onChange={(event) => set(key, event.target.value)}
              placeholder={placeholder}
            />
          ) : (
            <span>{domain[key] || <Muted>—</Muted>}</span>
          )}
        </FieldRow>
      ))}
    </>
  );
  const httpFields = (
    <>
      <FieldRow icon={Globe} label="Status HTTP yang diterima">
        {editing ? (
          <input
            className="dm-input"
            aria-label="Status HTTP yang diterima"
            value={httpCodes}
            onChange={(event) => setHttpCodes(event.target.value)}
            placeholder="200, 204 (kosong untuk kebijakan bawaan)"
          />
        ) : (
          <span>{savedHttpCodes || "Kebijakan bawaan"}</span>
        )}
      </FieldRow>
      <FieldRow icon={Globe} label="Keyword wajib HTTP">
        {editing ? (
          <input
            className="dm-input"
            aria-label="Keyword wajib HTTP"
            value={form.required_http_keyword}
            onChange={(event) => set("required_http_keyword", event.target.value)}
            placeholder="Peka huruf besar dan kecil"
          />
        ) : (
          <span>{domain.required_http_keyword || <Muted>—</Muted>}</span>
        )}
      </FieldRow>
      <FieldRow icon={Globe} label="Keyword terlarang HTTP">
        {editing ? (
          <input
            className="dm-input"
            aria-label="Keyword terlarang HTTP"
            value={form.forbidden_http_keyword}
            onChange={(event) => set("forbidden_http_keyword", event.target.value)}
            placeholder="Peka huruf besar dan kecil"
          />
        ) : (
          <span>{domain.forbidden_http_keyword || <Muted>—</Muted>}</span>
        )}
      </FieldRow>
      <FieldRow icon={Globe} label="Judul halaman HTML yang diharapkan">
        {editing ? (
          <input
            className="dm-input"
            aria-label="Judul halaman HTML yang diharapkan"
            value={form.expected_http_title}
            onChange={(event) => set("expected_http_title", event.target.value)}
            placeholder="Peka huruf besar dan kecil"
          />
        ) : (
          <span>{domain.expected_http_title || <Muted>—</Muted>}</span>
        )}
      </FieldRow>
      <FieldRow icon={Globe} label="Deteksi perubahan judul">
        {editing ? (
          <div>
            <div className="flex items-center gap-2">
              <Toggle label="Pantau perubahan judul" value={trackTitle} onChange={setTrackTitle} disabled={saving} />
              Pantau perubahan judul
            </div>
            {trackTitle && (
              <label>
                Pola regex yang diabaikan, satu per baris
                <textarea className="dm-input" rows={3} value={titlePatterns}
                  onChange={event => setTitlePatterns(event.target.value)}
                  placeholder={String.raw`\b\d{4}-\d{2}-\d{2}\b`} />
              </label>
            )}
          </div>
        ) : (
          <span>{Array.isArray(domain.http_title_tracking)
            ? `Aktif · ${domain.http_title_tracking.length} pola pengecualian`
            : "Nonaktif"}</span>
        )}
      </FieldRow>
      <FieldRow icon={Globe} label="Elemen konten yang dipantau">
        {editing ? (
          <div>
            <textarea className="dm-input" rows={3} aria-label="Elemen konten yang dipantau"
              aria-describedby="stable-selector-hint"
              value={stableSelectors} onChange={event => setStableSelectors(event.target.value)}
              placeholder={"#pengumuman\nh1.status"} />
            <small id="stable-selector-hint">
              Maksimal tiga selektor tag, ID, atau kelas. Tulis satu per baris dan pilih tepat satu elemen untuk tiap selektor.
            </small>
          </div>
        ) : (
          <span>{domain.stable_html_selectors?.join(", ") || <Muted>—</Muted>}</span>
        )}
      </FieldRow>
      <FieldRow icon={Globe} label="URL akhir yang diharapkan">
        {editing ? (
          <input
            className="dm-input"
            aria-label="URL akhir yang diharapkan"
            value={form.expected_http_final_url}
            onChange={(event) => set("expected_http_final_url", event.target.value)}
            placeholder="https://example.com/health"
          />
        ) : (
          <span>{domain.expected_http_final_url || <Muted>—</Muted>}</span>
        )}
      </FieldRow>
      {RESPONSE_SIZE_FIELDS.map(([key, label]) => (
        <FieldRow key={key} icon={Globe} label={label}>
          {editing ? (
            <input className="dm-input" aria-label={label} type="number" min={0} max={1048576}
              value={form[key] ?? ""}
              onChange={event => set(key, event.target.value === "" ? null : Number(event.target.value))}
              placeholder="Tanpa batas konfigurasi" />
          ) : (
            <span>{domain[key] == null ? <Muted>—</Muted> : `${domain[key].toLocaleString("id-ID")} byte`}</span>
          )}
        </FieldRow>
      ))}
    </>
  );
  const endpointFields = (
    <>
      <FieldRow icon={Globe} label="Endpoint tambahan">
        {editing ? (
          <div>
            <textarea
              className="dm-input"
              aria-label="Endpoint tambahan"
              aria-describedby="dm-endpoint-note"
              rows={3}
              value={endpointPaths}
              onChange={(event) => setEndpointPaths(event.target.value)}
              placeholder={"/login\n!/api/health"}
            />
            <span id="dm-endpoint-note">
              Maksimal tiga path, satu per baris. Awali dengan ! jika kegagalan endpoint memengaruhi status domain.
            </span>
            {[...new Set(endpointList.map(endpoint => endpoint.path).filter(Boolean))].slice(0, 3).map(path => (
              <fieldset key={path}>
                <legend>Validasi JSON {path}</legend>
                <label>
                  Penunjuk field
                  <input className="dm-input" value={endpointRules[path]?.pointer ?? ""}
                    onChange={event => editEndpointRule(path, "pointer", event.target.value)}
                    placeholder="/status" maxLength={128} />
                </label>
                <label>
                  Nilai yang diharapkan
                  <input className="dm-input" value={endpointRules[path]?.expected ?? ""}
                    onChange={event => editEndpointRule(path, "expected", event.target.value)}
                    placeholder={'"ok"'} maxLength={256} />
                </label>
              </fieldset>
            ))}
          </div>
        ) : (
          (domain.monitoring_endpoints ?? []).length > 0
            ? <ul>{domain.monitoring_endpoints.map(({ path, required, json_validation }) => (
              <li key={path}>{path} · {required ? "Wajib" : "Opsional"}{json_validation && " · Validasi JSON"}</li>
            ))}</ul>
            : <Muted>—</Muted>
        )}
      </FieldRow>
    </>
  );
  const policyFields = (
    <>
      <FieldRow icon={Activity} label="Kritikalitas domain">
        {editing ? (
          <MetadataChoice label="Kritikalitas domain" value={form.criticality}
            options={{ default: "Bawaan", ...CRITICALITY_LABELS }} onChange={value => set("criticality", value)} />
        ) : (
          <span>{CRITICALITY_LABELS[domain.criticality] ?? "Bawaan"}</span>
        )}
      </FieldRow>
      {!editing && domain.default_incident_severity && (
        <FieldRow icon={AlertCircle} label="Severity bawaan insiden">
          <span>{domain.default_incident_severity}</span>
        </FieldRow>
      )}
      <FieldRow icon={Clock} label="Profil monitoring">
        {editing ? (
          <MetadataChoice label="Profil monitoring" value={form.monitoring_profile}
            options={MONITORING_PROFILES} onChange={value => set("monitoring_profile", value)} />
        ) : (
          <span>{MONITORING_PROFILES[domain.monitoring_profile] ?? "Standard"}</span>
        )}
      </FieldRow>
      {MONITORING_OVERRIDES.map(({ key, effective, label, min, max }) => (
        <FieldRow key={key} icon={Clock} label={label}>
          {editing ? (
            <input
              className="dm-input"
              aria-label={label}
              type="number"
              min={min}
              max={max}
              step={1}
              placeholder="Bawaan"
              value={form[key] ?? ""}
              onChange={(event) => set(key, event.target.value === "" ? null : Number(event.target.value))}
            />
          ) : (
            <span>
              {domain.effective_monitoring
                ? domain.effective_monitoring[effective] ?? "Adaptif"
                : domain[key] ?? "Bawaan"}
              {domain[key] != null && " (override)"}
            </span>
          )}
        </FieldRow>
      ))}
    </>
  );
  const metadataFields = (
    <>
      <FieldRow icon={Server} label="Alamat IP">
        <span className="dm-mono">{resolvedIP || <Muted>—</Muted>}</span>
      </FieldRow>
      <FieldRow icon={Tag} label="Tags">
        {editing ? (
          <input
            className="dm-input"
            aria-label="Tags"
            value={form.tags}
            onChange={(event) => set("tags", event.target.value)}
            placeholder={t.dmTagsPlaceholder}
          />
        ) : (
          <div className="dm-tags">
            {domainTags.map((tag) => (
              <span key={tagKey(tag)}>{tag}</span>
            ))}
            {!domainTags.length && <Muted>—</Muted>}
          </div>
        )}
      </FieldRow>
      <FieldRow icon={Globe} label="Lingkungan">
        {editing ? (
          <MetadataChoice label="Lingkungan domain" value={form.environment}
            options={{ default: "Tanpa lingkungan", ...ENVIRONMENT_LABELS }} onChange={value => set("environment", value)} />
        ) : (
          <span>{environmentLabel(domain.environment)}</span>
        )}
      </FieldRow>
      <FieldRow icon={Server} label="Kategori layanan">
        {editing ? (
          <ServiceTypeCombobox
            value={form.service_type}
            onChange={(value) => set("service_type", value)}
            options={serviceTypeOptions}
          />
        ) : (
          <span>{domain.service_type || <Muted>—</Muted>}</span>
        )}
      </FieldRow>
      <div className="dm-description">
        <FieldRow icon={FileText} label={t.dmDescription}>
          {editing ? (
            <textarea
              className="dm-input"
              aria-label={t.dmDescription}
              rows={4}
              value={form.description}
              onChange={(event) => set("description", event.target.value)}
              placeholder={t.dmDescPlaceholder}
            />
          ) : (
            <p>
              {domain.description || <Muted>Belum ada keterangan.</Muted>}
            </p>
          )}
        </FieldRow>
      </div>
      <div className="dm-description">
        <FieldRow icon={FileText} label="Catatan operasional">
          {editing ? (
            <textarea className="dm-input" aria-label="Catatan operasional" rows={4}
              maxLength={4000} value={form.operational_note}
              onChange={(event) => set("operational_note", event.target.value)} />
          ) : (
            <p>{domain.operational_note || <Muted>Belum ada catatan.</Muted>}</p>
          )}
          {domain.operational_note_updated_at && domain.operational_note_updated_by && (
            <small className="dm-note-editor">
              Terakhir diubah oleh {domain.operational_note_updated_by} ·{" "}
              <time dateTime={domain.operational_note_updated_at}>
                {fmtDt(domain.operational_note_updated_at)} WIB
              </time>
            </small>
          )}
        </FieldRow>
      </div>
    </>
  );
  return (
    <div className="dm-detail" aria-busy={saving}>
      <section className="dm-detail-hero">
        <div className="dm-detail-heading">
          {onBack && <nav aria-label="Breadcrumb" className="dm-breadcrumb">
            <button onClick={onBack} disabled={saving}>
              <ArrowLeft size={13} />
              Manajemen domain
            </button>
            <ChevronRight size={12} />
            <span>{editing ? "Edit" : "Detail"}</span>
          </nav>}
          <div className="dm-detail-title-row">
            <h2>{onBack ? domain.domain : "Konfigurasi monitoring"}</h2>
            <div className="dm-detail-badges">
              <span
                className="dm-badge"
                data-tone={currentActive ? "success" : "neutral"}
              >
                {onBack ? (currentActive ? "Aktif" : "Dijeda") : (currentActive ? "Active" : "Paused")}
              </span>
              <span className="dm-badge dm-service-badge">
                {(editing ? form.service_type : domain.service_type) ||
                  "Belum diatur"}
              </span>
              <span
                className="dm-badge"
                data-tone={currentInUse ? "warning" : "neutral"}
              >
                {currentInUse ? t.dmStatInUse : t.dmStatUnused}
              </span>
              {isAdmin && !editing && (
                <button className="dm-button" onClick={() => resetEditor(true)}>
                  <Edit2 size={15} />
                  Edit
                </button>
              )}
            </div>
          </div>
        </div>
        <div className="dm-detail-summary">
          <div className="dm-summary-item">
            <span
              className="dm-summary-icon"
              data-tone={currentActive ? "success" : "neutral"}
            >
              <Activity size={18} />
            </span>
            <div>
              <span className="dm-field-label">{t.dmMonitorStatus}</span>
              <div
                className="dm-summary-value"
                data-tone={currentActive ? "success" : "neutral"}
              >
                {editing && (
                  <Toggle
                    label={`Monitoring ${domain.domain}`}
                    value={form.is_active}
                    disabled={saving}
                    onChange={(value) => set("is_active", value)}
                  />
                )}
                <span>{onBack ? (currentActive ? "Aktif" : "Dijeda") : (currentActive ? "Active" : "Paused")}</span>
              </div>
            </div>
          </div>
          <div className="dm-summary-item">
            <span className="dm-summary-icon" data-tone="warning">
              <Clock size={18} />
            </span>
            <div className="dm-interval-field">
              <span className="dm-field-label">{t.dmScanInterval}</span>
              {editing ? (
                <Select
                  value={String(form.scan_interval_override ?? "global")}
                  disabled={saving}
                  onValueChange={(value) =>
                    set(
                      "scan_interval_override",
                      value === "global" ? null : Number(value),
                    )
                  }
                >
                  <SelectTrigger
                    className="dm-select-trigger"
                    aria-label="Interval Scan"
                  >
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent className="dm-select-menu">
                    {intervalOptions.map((option) => (
                      <SelectItem
                        key={String(option.value)}
                        value={String(option.value ?? "global")}
                      >
                        {option.label}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
              ) : (
                <p className="dm-summary-value" data-tone="warning">
                  {domain.effective_monitoring
                    ? `${domain.effective_monitoring.interval_seconds} detik`
                    : intervalLabel}
                </p>
              )}
            </div>
          </div>
          <div className="dm-summary-item">
            <span className="dm-summary-icon" data-tone="primary">
              <Globe size={18} />
            </span>
            <div>
              <span className="dm-field-label">{t.dmInUse}</span>
              <div className="dm-summary-value" data-tone="primary">
                {editing && (
                  <Toggle
                    label={`Penggunaan ${domain.domain}`}
                    value={form.in_use}
                    disabled={saving}
                    onChange={(value) => set("in_use", value)}
                    colorOn={DT.warning}
                  />
                )}
                <span>{currentInUse ? t.dmStatInUse : t.dmStatUnused}</span>
              </div>
            </div>
          </div>
        </div>
      </section>
      {success && (
        <p role="status" className="dm-feedback dm-feedback-success">
          <Check size={16} />
          Metadata domain berhasil disimpan.
        </p>
      )}
      <section className="dm-metadata">
        {!onBack && <h3>Metadata Domain</h3>}
        {isAdmin && !editing && <ConfigRevisionHistory domain={domain.domain} revision={domain.metadata_revision} />}
        <fieldset className="dm-metadata-fields" disabled={saving}>
          <legend className="sr-only">Metadata {domain.domain}</legend>
          {onBack ? (
            <>
              <section><h3>Metadata domain</h3>{ownerFields}{metadataFields}</section>
              <section><h3>Kebijakan monitoring</h3>{policyFields}</section>
              <section><h3>Validasi HTTP</h3>{httpFields}</section>
              <section><h3>Endpoint &amp; JSON</h3>{endpointFields}</section>
            </>
          ) : (
            <>{ownerFields}{httpFields}{endpointFields}{policyFields}{metadataFields}</>
          )}
        </fieldset>
        {error && (
          <p role="alert" className="dm-feedback dm-feedback-error">
            <AlertCircle size={16} />
            {error}
          </p>
        )}
        {editing && (
          <div className="dm-edit-actions">
            <button
              className="dm-button"
              disabled={saving}
              onClick={() => resetEditor()}
            >
              {t.cancel}
            </button>
            <button
              className="dm-button dm-button-primary"
              disabled={saving}
              onClick={save}
            >
              {saving ? (
                <RefreshCw size={16} className="animate-spin" />
              ) : (
                <Check size={16} />
              )}
              {saving ? t.dmSaving : "Simpan Perubahan"}
            </button>
          </div>
        )}
      </section>
    </div>
  );
}

// ── FilterPanel ───────────────────────────────────────────────────────────────

const BULK_DOMAIN_LIMIT = 50;
const BULK_FIELDS = [
  { key: "environment", label: "Lingkungan", choices: ENVIRONMENT_LABELS },
  { key: "service_type", label: "Kategori layanan" },
  { key: "tags", label: "Tag pengganti" },
  { key: "criticality", label: "Kritikalitas", choices: CRITICALITY_LABELS },
  { key: "scan_interval_override", label: "Interval (detik)", min: 60, max: 86400 },
  ...MONITORING_OVERRIDES,
];

const EFFECTIVE_PROFILE_LABELS = {
  interval_seconds: "Interval (detik)",
  timeout_seconds: "Timeout (detik)",
  latency_threshold_ms: "Ambang latency (ms)",
  ssl_warn_days: "Peringatan SSL (hari)",
  ssl_critical_days: "Kritis SSL (hari)",
  failure_confirmations: "Konfirmasi kegagalan",
};

const COPY_FIELD_LABELS = {
  monitoring_profile: "Profil monitoring",
  health_policy: "Kebijakan status HTTP",
  accepted_http_status_codes: "Kode HTTP yang diterima",
  min_response_size_bytes: "Ukuran minimum respons (byte)",
  max_response_size_bytes: "Ukuran maksimum respons (byte)",
};

function BulkDomainDialog({ domains, mode, sourceOptions, onClose, onSaved }) {
  const profileMode = mode === "profile";
  const copyMode = mode === "copy";
  const [source, setSource] = useState("");
  const [profile, setProfile] = useState("");
  const [keepOverrides, setKeepOverrides] = useState(true);
  const [draft, setDraft] = useState({});
  const [preview, setPreview] = useState(null);
  const [applied, setApplied] = useState(null);
  const [error, setError] = useState(null);
  const [busy, setBusy] = useState(false);

  async function review() {
    setBusy(true);
    setError(null);
    try {
      if (copyMode) {
        setPreview(await api.previewDomainCopy(source, domains));
        return;
      }
      const changes = {};
      if (profileMode) {
        changes.monitoring_profile = profile;
        if (!keepOverrides) {
          for (const { key } of MONITORING_OVERRIDES) changes[key] = null;
          changes.scan_interval_override = null;
        }
      }
      for (const { key, min, max, label } of BULK_FIELDS) {
        if (!(key in draft)) continue;
        const raw = draft[key].trim();
        if (key === "tags") {
          changes[key] = parseDomainTags(raw).join(", ");
        } else if (!raw || min == null) {
          changes[key] = raw || null;
        } else {
          const value = Number(raw);
          if (!Number.isInteger(value) || value < min || value > max)
            throw new Error(`${label} harus bilangan bulat antara ${min} dan ${max}.`);
          changes[key] = value;
        }
      }
      const response = await api.previewDomainBulk(domains, changes);
      setPreview({ changes, results: response.results, summary: response.summary });
    } catch (e) {
      setError(e.message);
    } finally {
      setBusy(false);
    }
  }

  async function apply() {
    setBusy(true);
    setError(null);
    try {
      const targets = preview.results.filter(({ status }) => status === "ready")
        .map(({ domain, version }) => ({ domain, version }));
      const response = await api.applyDomainBulk(targets, preview.changes);
      setApplied(new Map(response.results.map((row) => [row.domain, row])));
      for (const row of response.results) {
        if (row.status === "applied") onSaved(row.metadata);
      }
    } catch (e) {
      setError(e.message);
    } finally {
      setBusy(false);
    }
  }

  return (
    <Dialog open onOpenChange={(open) => { if (!open && !busy) onClose(); }}>
      <DialogContent className="dm-dialog dm-bulk-dialog" onEscapeKeyDown={(event) => { if (busy) event.preventDefault(); }}>
        <DialogHeader>
          <DialogTitle>{copyMode ? "Salin konfigurasi" : profileMode ? "Terapkan profil massal" : "Edit massal domain"}</DialogTitle>
          <DialogDescription>
            {domains.length} domain dipilih.
            {copyMode && preview && ` Sumber pratinjau: ${preview.source}.`}
          </DialogDescription>
        </DialogHeader>
        {error && <p role="alert" className="dm-feedback dm-feedback-error">{error}</p>}
        {preview?.summary && !applied && (
          <p role="status">
            {preview.summary.ready} siap · {preview.summary.effective_changed} domain berganti nilai efektif ·{" "}
            {preview.summary.unchanged} tanpa perubahan · {preview.summary.failed} gagal.
            {" "}Override dipertahankan: {preview.summary.overrides_kept}, dikosongkan: {preview.summary.overrides_cleared}.
          </p>
        )}
        {(profileMode || copyMode) && applied && (
          <p role="status">
            {[...applied.values()].filter(({ status }) => status === "applied").length} tersimpan ·{" "}
            {[...applied.values()].filter(({ status }) => status === "failed").length} gagal saat penerapan
          </p>
        )}
        {!preview && copyMode ? (
          <fieldset disabled={busy} className="dm-bulk-body">
            <legend className="sr-only">Sumber konfigurasi</legend>
            <label className="dm-bulk-field">
              Domain sumber
              <BulkChoice label="Domain sumber" value={source} onChange={setSource} disabled={busy}
                empty="Pilih domain sumber" options={sourceOptions.map(domain => [domain, domain])} />
            </label>
            <p>Salin profil, override, ambang ukuran dan SSL, kebijakan status HTTP, serta kritikalitas.</p>
            <p>Identitas, secret, riwayat, endpoint, dan aturan konten tetap milik domain tujuan. Nilai kosong pada sumber menghapus override terkait di tujuan.</p>
          </fieldset>
        ) : !preview && profileMode ? (
          <fieldset disabled={busy} className="dm-bulk-body">
            <legend className="sr-only">Profil dan override</legend>
            <label className="dm-bulk-field">
              Profil monitoring
              <BulkChoice label="Profil monitoring" value={profile} onChange={setProfile} disabled={busy}
                empty="Pilih profil" options={Object.entries(MONITORING_PROFILES)} />
            </label>
            <label className="dm-bulk-field">
              <span>
                <input type="checkbox" checked={keepOverrides}
                  onChange={(event) => setKeepOverrides(event.target.checked)} />{" "}
                Pertahankan override monitoring
              </span>
            </label>
            {!keepOverrides && <p>Override interval, timeout, latency, SSL, dan konfirmasi kegagalan akan dikosongkan.</p>}
          </fieldset>
        ) : !preview ? (
          <>
            <p>Centang kolom yang ingin diubah. Nilai kosong menghapus pengaturan kolom tersebut.</p>
            <fieldset disabled={busy} className="dm-bulk-body">
              <legend className="sr-only">Kolom konfigurasi</legend>
              {BULK_FIELDS.map(({ key, label, min, max, choices }) => (
                <div key={key} className="dm-bulk-field">
                  <label>
                    <input
                      type="checkbox"
                      checked={key in draft}
                      onChange={(event) => setDraft((current) => {
                        const next = { ...current };
                        if (event.target.checked) next[key] = "";
                        else delete next[key];
                        return next;
                      })}
                    />
                    {label}
                  </label>
                  {key in draft && (choices ? (
                    <BulkChoice label={`Nilai ${label}`} value={draft[key]} disabled={busy}
                      empty="Kosongkan" options={Object.entries(choices)}
                      onChange={value => setDraft({ ...draft, [key]: value })} />
                  ) : (
                    <input className="dm-input" aria-label={`Nilai ${label}`}
                      type={min == null ? "text" : "number"} min={min} max={max} value={draft[key]}
                      onChange={(event) => setDraft({ ...draft, [key]: event.target.value })} />
                  ))}
                </div>
              ))}
            </fieldset>
          </>
        ) : (
          <ul className="dm-bulk-body" aria-label={applied ? "Hasil per domain" : "Pratinjau per domain"}>
            {preview.results.map((row) => {
              const outcome = applied?.get(row.domain) ?? row;
              const label = {
                ready: "Siap", unchanged: "Tidak ada perubahan", failed: "Gagal", applied: "Tersimpan",
              }[outcome.status];
              return (
                <li key={row.domain}>
                  <strong>{row.domain}</strong> · {label}
                  {outcome.detail && <p>{outcome.detail}</p>}
                  {row.changes && Object.entries(row.changes).map(([key, { before, after }]) => (
                    <div key={key}>
                      {COPY_FIELD_LABELS[key] ?? BULK_FIELDS.find((field) => field.key === key)?.label ?? key}
                      {" "}{before == null || before === "" ? "Kosong" : String(before)} → {after == null || after === "" ? "Kosong" : String(after)}
                    </div>
                  ))}
                  {row.effective_changes && Object.entries(row.effective_changes).map(([key, { before, after }]) => (
                    <div key={key}>
                      {EFFECTIVE_PROFILE_LABELS[key]} efektif: {before ?? "Adaptif"} → {after ?? "Adaptif"}
                    </div>
                  ))}
                </li>
              );
            })}
          </ul>
        )}
        <DialogFooter>
          {!applied && preview && <button className="dm-button" disabled={busy} onClick={() => setPreview(null)}>Ubah pilihan</button>}
          <button className="dm-button" disabled={busy} onClick={onClose}>{applied ? "Tutup" : "Batal"}</button>
          {!preview && <button className="dm-button dm-button-primary"
            disabled={busy || (copyMode ? !source : profileMode ? !profile : Object.keys(draft).length === 0)} onClick={review}>Pratinjau</button>}
          {preview && !applied && <button className="dm-button dm-button-primary"
            disabled={busy || !preview.results.some(({ status }) => status === "ready")}
            onClick={apply}>Terapkan perubahan</button>}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

function MonitoringSummary({ stats, unavailable }) {
  const percent = !unavailable && stats.total ? Math.round(100 * stats.active / stats.total) : null;
  return (
    <section className="dm-overview" aria-label="Ringkasan status monitoring">
      <dl>
        <div><dt>Total domain</dt><dd>{unavailable ? "—" : stats.total}</dd></div>
        <div><dt>Monitor aktif</dt><dd>{unavailable ? "—" : stats.active}</dd></div>
        <div><dt>Dijeda</dt><dd>{unavailable ? "—" : stats.paused}</dd></div>
      </dl>
      <div className="dm-schedule">
        <div>Jadwal monitoring aktif <strong>{percent == null ? "—" : percent + "%"}</strong></div>
        <div aria-hidden="true" className="dm-meter" style={{
          "--segments": Math.min(stats.total || 1, 24),
          "--active": percent == null ? "0%" : (100 * stats.active / stats.total) + "%",
        }} data-empty={percent == null} />
        <p>Status online dan offline tersedia di Dashboard.</p>
      </div>
    </section>
  );
}

function FilterPanel({
  search,
  setSearch,
  filterStatuses,
  setFilterStatuses,
  filterUsage,
  setFilterUsage,
  filterPublics,
  setFilterPublics,
  filterServiceTypes,
  setFilterServiceTypes,
  serviceTypeOptions,
  filterEnvironments,
  setFilterEnvironments,
  filterTags,
  setFilterTags,
  tagChoices,
  totalCount,
  publicOptions,
}) {
  const [filtersOpen, setFiltersOpen] = useState(false);
  const filterId = useId();
  const count =
    filterStatuses.length +
    filterUsage.length +
    filterPublics.length +
    filterServiceTypes.length + filterTags.length + filterEnvironments.length;
  function clearAll() {
    setSearch("");
    setFilterStatuses([]);
    setFilterUsage([]);
    setFilterPublics([]);
    setFilterServiceTypes([]);
    setFilterTags([]);
    setFilterEnvironments([]);
  }
  return (
    <div className="dm-filters">
      <div className="dm-search-row">
        <div className="dm-search">
          <Search size={16} aria-hidden="true" />
          <input
            type="search"
            value={search}
            onChange={(event) => setSearch(event.target.value)}
            aria-label="Cari domain, unit, tag, lingkungan, atau kategori"
            placeholder={T.ID.dmSearchPlaceholder}
          />
          {search && (
            <button aria-label="Hapus pencarian" onClick={() => setSearch("")}>
              <X size={15} />
            </button>
          )}
        </div>
        <button
          className="dm-button dm-mobile-filter dm-filter-toggle"
          aria-expanded={filtersOpen}
          aria-controls={filterId}
          onClick={() => setFiltersOpen((open) => !open)}
        >
          <SlidersHorizontal size={15} />
          Filter{count > 0 && <span className="dm-filter-count">{count}</span>}
          <ChevronDown size={13} />
        </button>
        <span className="dm-page-size">{PAGE_SIZE} domain per halaman</span>
      </div>
      <div
        id={filterId}
        className="dm-filter-controls"
        data-expanded={filtersOpen}
      >
        <FilterDropdown
          label="Status Monitor"
          options={[
            { value: "active", label: "Active" },
            { value: "paused", label: "Paused" },
          ]}
          selected={filterStatuses}
          onChange={setFilterStatuses}
          colorMap={{ active: DT.success, paused: DT.textMuted }}
        />
        <FilterDropdown
          label="Penggunaan"
          options={[
            { value: "in_use", label: T.ID.dmStatInUse },
            { value: "unused", label: T.ID.dmStatUnused },
          ]}
          selected={filterUsage}
          onChange={setFilterUsage}
          colorMap={{ in_use: DT.warning, unused: DT.textMuted }}
        />
        {publicOptions.length > 0 && (
          <FilterDropdown
            label="Visibilitas"
            options={publicOptions}
            selected={filterPublics}
            onChange={setFilterPublics}
          />
        )}
        {serviceTypeOptions.length > 0 && (
          <FilterDropdown
            label="Kategori layanan"
            options={serviceTypeOptions.map((value) => ({
              value,
              label: value,
            }))}
            selected={filterServiceTypes}
            onChange={setFilterServiceTypes}
          />
        )}
        <FilterDropdown
          label="Lingkungan"
          options={[
            ...Object.entries(ENVIRONMENT_LABELS).map(([value, label]) => ({ value, label })),
            { value: "", label: "Tanpa lingkungan" },
          ]}
          selected={filterEnvironments}
          onChange={setFilterEnvironments}
        />
        {(tagChoices.length > 0 || filterTags.length > 0) && (
          <FilterDropdown label="Tag" options={tagChoices} selected={filterTags} onChange={setFilterTags} />
        )}
        {(count > 0 || search.trim()) && (
          <button className="dm-button dm-reset-filters" onClick={clearAll}>
            <X size={14} />
            Reset filter
          </button>
        )}
      </div>
      {(count > 0 || search.trim()) && (
        <p className="dm-result-count" role="status">
          {totalCount} domain sesuai pencarian dan filter
        </p>
      )}
    </div>
  );
}

function DomainTableRowFull({
  domain,
  entry,
  rowNum,
  onEdit,
  onDelete,
  isAdmin,
  isSelected,
  onToggleSelect,
  onToggleField,
  pending,
}) {
  const isActive = domain.is_active !== false;
  const inUse = domain.in_use !== false;
  const tags = parseDomainTags(domain.tags);
  const resolvedIP = entry?.http?.resolved_ip || domain.last_ip || null;
  const sslChange = entry?.ssl_certificate_change;
  const changedFields = sslChange && [
    sslChange.identity && "identitas",
    sslChange.issuer && "penerbit",
    sslChange.validity && "masa berlaku",
  ].filter(Boolean).join(", ");
  const visibility = domain.public_label || (domain.is_public ? "Public" : "Internal");
  const issuer = entry?.ssl?.issuer;
  const days = entry?.ssl?.days_remaining;
  return (
    <article
      className="dm-domain-row"
      data-selected={isSelected}
      aria-label={domain.domain}
      aria-busy={pending}
    >
      <div className="dm-row-selection">
        <DomainCheckbox
          checked={isSelected}
          onChange={() => onToggleSelect(domain.domain)}
          label={`Pilih domain ${domain.domain}`}
        />
      </div>
      <span className="dm-row-number">{rowNum}</span>
      <div className="dm-domain-identity">
        <button className="dm-domain-name" onClick={() => onEdit(domain)}>
          {domain.domain}
        </button>
        <div className="dm-identity-meta">
          <span className="dm-mono">{resolvedIP || "—"}</span>
          {domain.environment && <span>{environmentLabel(domain.environment)}</span>}
        </div>
        <div className="dm-tags">
          {tags.slice(0, 3).map((tag, index) => <span key={index}>{tag}</span>)}
          {tags.length > 3 && <span title={tags.slice(3).join(", ")}>+{tags.length - 3}</span>}
          <span className="dm-visibility">{visibility}</span>
        </div>
      </div>
      <div className="dm-ssl-cell">
        <div className="dm-ssl-expiry dm-cell">
          <span className="dm-cell-label">Masa berlaku SSL</span>
          <span className="dm-ssl-days" style={{ color: sslDaysColor(days) }}>
            <LockKeyhole aria-hidden="true" size={15} />
            {days == null
              ? "—"
              : days < 0
                ? `Kedaluwarsa ${Math.abs(days)} hari`
                : `${days} hari`}
          </span>
        </div>
        <div className="dm-ssl-issuer dm-cell">
          <span className="dm-cell-label">Penerbit SSL</span>
          <span title={issuer || undefined}>{issuer || "—"}</span>
          {changedFields && (
            <span className="dm-ssl-change">
              Perubahan SSL (443) · {changedFields}
              <time dateTime={sslChange.observed_at}>
                {new Date(sslChange.observed_at).toLocaleString("id-ID", {
                  dateStyle: "medium",
                  timeStyle: "short",
                  timeZone: "Asia/Jakarta",
                })} WIB
              </time>
            </span>
          )}
        </div>
      </div>
      <div className="dm-row-service dm-cell">
        <span className="dm-cell-label">Kategori layanan</span>
        {domain.service_type ? (
          <span className="dm-badge dm-service-badge">
            {domain.service_type}
          </span>
        ) : (
          <Muted>—</Muted>
        )}
      </div>
      <div className="dm-row-owner dm-cell">
        <span className="dm-cell-label">Unit Pemilik</span>
        <span>{domain.unit_owner || "—"}</span>
      </div>
      <div className="dm-row-toggles">
        <div className="dm-row-usage dm-cell">
          <span className="dm-cell-label">Penggunaan</span>
          <Toggle
            value={inUse}
            disabled={!isAdmin || pending}
            label={`Penggunaan ${domain.domain}`}
            colorOn={DT.warning}
            onChange={(value) => onToggleField(domain, "in_use", value)}
          />
          <span className="dm-switch-label">
            {inUse ? "Digunakan" : "Tidak dipakai"}
          </span>
        </div>
        <div className="dm-row-monitor dm-cell">
          <span className="dm-cell-label">Monitoring</span>
          <Toggle
            value={isActive}
            disabled={!isAdmin || pending}
            label={`Monitoring ${domain.domain}`}
            onChange={(value) => onToggleField(domain, "is_active", value)}
          />
          <span className="dm-switch-label">
            {isActive ? "Aktif" : "Dijeda"}
          </span>
        </div>
      </div>
      <div className="dm-row-actions">
        {isAdmin && (
          <>
            <button
              className="dm-icon-button"
              onClick={() => onEdit(domain)}
              aria-label={`Detail dan edit ${domain.domain}`}
              title="Detail dan edit"
            >
              <Edit2 size={17} />
            </button>
            <button
              className="dm-icon-button dm-delete-action"
              disabled={pending}
              onClick={() => onDelete(domain)}
              aria-label={`Arsipkan ${domain.domain}`}
              title="Arsipkan Domain"
            >
              <Archive size={17} />
            </button>
          </>
        )}
      </div>
    </article>
  );
}

function SortBtn({ col, label, sort, onSort, align = "center" }) {
  const active = sort.column === col;
  const Icon = active && sort.direction === "asc" ? ChevronUp : ChevronDown;
  return (
    <button
      className="dm-sort-button"
      data-active={active}
      data-align={align}
      aria-label={`${label}, ${active ? (sort.direction === "asc" ? "urutan naik" : "urutan turun") : "belum diurutkan"}`}
      onClick={() =>
        onSort({
          column: active && sort.direction === "desc" ? null : col,
          direction: active && sort.direction === "asc" ? "desc" : "asc",
        })
      }
    >
      {label}
      <Icon size={12} aria-hidden="true" />
    </button>
  );
}

function SortableTableHeader({
  sort,
  onSort,
  allSelected,
  someSelected,
  onSelectAll,
}) {
  return (
    <div className="dm-table-header">
      <DomainCheckbox
        checked={allSelected}
        mixed={someSelected}
        onChange={onSelectAll}
        label="Pilih semua domain pada halaman ini"
      />
      <span>#</span>
      <SortBtn
        col="domain"
        label="Domain"
        align="left"
        sort={sort}
        onSort={onSort}
      />
      <DropdownMenu>
        <DropdownMenuTrigger asChild>
          <button
            className="dm-sort-button"
            data-active={["ssl_days", "ssl_issuer"].includes(sort.column)}
          >
            Sertifikat SSL
            <ChevronDown size={12} />
          </button>
        </DropdownMenuTrigger>
        <DropdownMenuContent className="dm-menu" align="center">
          <DropdownMenuItem
            onSelect={() => onSort({ column: "ssl_days", direction: "asc" })}
          >
            Masa berlaku terdekat
          </DropdownMenuItem>
          <DropdownMenuItem
            onSelect={() => onSort({ column: "ssl_days", direction: "desc" })}
          >
            Masa berlaku terlama
          </DropdownMenuItem>
          <DropdownMenuSeparator />
          <DropdownMenuItem
            onSelect={() => onSort({ column: "ssl_issuer", direction: "asc" })}
          >
            Penerbit A–Z
          </DropdownMenuItem>
          <DropdownMenuItem
            onSelect={() => onSort({ column: "ssl_issuer", direction: "desc" })}
          >
            Penerbit Z–A
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
      <SortBtn
        col="service_type"
        label="Kategori layanan"
        sort={sort}
        onSort={onSort}
      />
      <SortBtn
        col="unit_owner"
        label="Unit Pemilik"
        sort={sort}
        onSort={onSort}
      />
      <span>Penggunaan</span>
      <SortBtn col="monitor" label="Monitor" sort={sort} onSort={onSort} />
      <span>Aksi</span>
    </div>
  );
}

// ── DomainManagementPage ──────────────────────────────────────────────────────

export function DomainManagementPage({
  entries = [],
  onAdd,
  onRemove,
  onMetadataSaved,
  initialAddOpen = false,
}) {
  const t = T.ID;
  const { isAdmin } = useRole();

  // ── Build entryMap from entries prop ───────────────────────────────────────
  const entryMap = useMemo(() => {
    const m = new Map();
    for (const e of entries) {
      if (e?.domain) m.set(e.domain, e);
    }
    return m;
  }, [entries]);

  // ── Data state ─────────────────────────────────────────────────────────────
  const [domains, setDomains] = useState([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState(null);
  const [refreshKey, setRefreshKey] = useState(0);

  // ── UI state ───────────────────────────────────────────────────────────────
  const [selectedDomain, setSelectedDomain] = useState(null);
  const [deleteTarget, setDeleteTarget] = useState(null);
  const [showArchive, setShowArchive] = useState(false);
  const [showAdd, setShowAdd] = useState(() => initialAddOpen && isAdmin);
  const [page, setPage] = useState(1);
  const [mutationError, setMutationError] = useState(null);
  const [deleteBusy, setDeleteBusy] = useState(false);
  const pendingMutations = useRef(new Set());
  const [pendingDomains, setPendingDomains] = useState(new Set());
  const [selectedDomains, setSelectedDomains] = useState(new Set()); // bulk select
  const [bulkTargets, setBulkTargets] = useState(null);

  // ── Filter state ───────────────────────────────────────────────────────────
  const [search, setSearch] = useState("");
  const [filterStatuses, setFilterStatuses] = useState([]); // "active" | "paused"
  const [filterUsage, setFilterUsage] = useState([]); // "in_use" | "unused"
  const [filterPublics, setFilterPublics] = useState([]); // any public_label value
  const [filterServiceTypes, setFilterServiceTypes] = useState([]); // any service_type value
  const [filterTags, setFilterTags] = useState([]);
  const [filterEnvironments, setFilterEnvironments] = useState([]);

  // ── Sort state ─────────────────────────────────────────────────────────────
  const [sort, setSort] = useState({ column: "domain", direction: "asc" });

  // ── Fetch ──────────────────────────────────────────────────────────────────
  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setError(null);
    api
      .getDomains()
      .then((data) => {
        if (!cancelled) {
          setDomains(Array.isArray(data) ? data : (data?.domains ?? []));
          setLoading(false);
        }
      })
      .catch((err) => {
        if (!cancelled) {
          setError(err?.message || "Failed to load domains");
          setLoading(false);
        }
      });
    return () => {
      cancelled = true;
    };
  }, [refreshKey]);

  // ── Dynamic public label options from domain list ──────────────────────────
  const publicOptions = useMemo(() => {
    const seen = new Set();
    for (const d of domains) {
      const label = d.public_label || (d.is_public ? "Public" : "Internal");
      seen.add(label);
    }
    return Array.from(seen)
      .sort()
      .map((v) => ({ value: v, label: v }));
  }, [domains]);

  // ── Dynamic service type options from domain list ──────────────────────────
  const serviceTypeOptions = useMemo(
    () =>
      [...new Set(domains.map((d) => d.service_type).filter(Boolean))].sort(),
    [domains],
  );

  const tagChoices = useMemo(() => tagOptions(domains), [domains]);
  const tagsByDomain = useMemo(
    () => new Map(domains.map((domain) => [domain.domain, parseDomainTags(domain.tags).map(tagKey)])),
    [domains],
  );

  // ── Filtered + sorted list ─────────────────────────────────────────────────
  const filtered = useMemo(() => {
    const q = tagKey(search.trim());
    let list = domains.filter((d) => {
      const tags = tagsByDomain.get(d.domain);
      if (q && ![d.domain, d.unit_owner, d.environment, d.service_type].filter(Boolean).some((field) => tagKey(field).includes(q))
        && !tags.some((tag) => tag.includes(q))) return false;
      if (filterEnvironments.length > 0 && !filterEnvironments.includes(d.environment || "")) return false;
      if (filterTags.length > 0 && !filterTags.some((tag) => tags.includes(tag))) return false;
      if (filterStatuses.length > 0) {
        const active = d.is_active !== false;
        const match = filterStatuses.some((s) =>
          s === "active" ? active : !active,
        );
        if (!match) return false;
      }
      if (filterUsage.length > 0) {
        const inUse = d.in_use !== false;
        const match = filterUsage.some((s) =>
          s === "in_use" ? inUse : !inUse,
        );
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
  }, [
    domains,
    search,
    filterStatuses,
    filterUsage,
    filterPublics,
    filterServiceTypes,
    filterTags,
    filterEnvironments,
    tagsByDomain,
    sort,
    entryMap,
  ]);

  useEffect(() => {
    setPage(1);
  }, [
    search,
    filterStatuses,
    filterUsage,
    filterPublics,
    filterServiceTypes,
    filterTags,
    filterEnvironments,
    sort,
  ]);

  const totalPages = Math.max(1, Math.ceil(filtered.length / PAGE_SIZE));
  const currentPage = Math.min(page, totalPages);
  const pageDomains = filtered.slice(
    (currentPage - 1) * PAGE_SIZE,
    currentPage * PAGE_SIZE,
  );

  // ── Computed stats ─────────────────────────────────────────────────────────
  const stats = useMemo(
    () => ({
      total: domains.length,
      active: domains.filter((d) => d.is_active !== false).length,
      paused: domains.filter((d) => d.is_active === false).length,
    }),
    [domains],
  );

  // ── Handlers ───────────────────────────────────────────────────────────────
  const refresh = useCallback(() => setRefreshKey((k) => k + 1), []);

  function handleEdit(domain) {
    setSelectedDomain(domain);
  }
  function handleDelete(domain) {
    setMutationError(null);
    setDeleteTarget(domain);
  }

  function handleToggleSelect(domainName) {
    setSelectedDomains((prev) => {
      const next = new Set(prev);
      if (next.has(domainName)) next.delete(domainName);
      else next.add(domainName);
      return next;
    });
  }

  function handleSelectAll(currentPageDomains) {
    const pageKeys = currentPageDomains.map((d) => d.domain);
    const allSel = pageKeys.every((k) => selectedDomains.has(k));
    setSelectedDomains((prev) => {
      const next = new Set(prev);
      if (allSel) pageKeys.forEach((k) => next.delete(k));
      else pageKeys.forEach((k) => next.add(k));
      return next;
    });
  }

  async function handleToggleField(domain, field, value) {
    if (!isAdmin || pendingMutations.current.has(domain.domain)) return;
    pendingMutations.current.add(domain.domain);
    setPendingDomains(new Set(pendingMutations.current));
    setMutationError(null);
    try {
      const updated = await api.updateDomainMeta(domain.domain, {
        [field]: value,
      });
      setDomains((prev) =>
        prev.map((d) =>
          d.domain === updated.domain ? { ...d, ...updated } : d,
        ),
      );
      setSelectedDomain((prev) =>
        prev?.domain === updated.domain ? { ...prev, ...updated } : prev,
      );
    } catch (error) {
      setMutationError(error.message);
    } finally {
      pendingMutations.current.delete(domain.domain);
      setPendingDomains(new Set(pendingMutations.current));
    }
  }
  async function confirmDelete() {
    if (!deleteTarget || deleteBusy) return;
    setDeleteBusy(true);
    setMutationError(null);
    try {
      if (onRemove) await onRemove(deleteTarget.domain, false);
      else await api.removeDomain(deleteTarget.domain, false);
      setDeleteTarget(null);
      if (selectedDomain?.domain === deleteTarget.domain)
        setSelectedDomain(null);
      setSelectedDomains((previous) => {
        const next = new Set(previous);
        next.delete(deleteTarget.domain);
        return next;
      });
      refresh();
    } catch (error) {
      setMutationError(error.message);
    } finally {
      setDeleteBusy(false);
    }
  }

  function handleSaved(updated) {
    onMetadataSaved?.(updated);
    setDomains((prev) =>
      prev.map((d) => (d.domain === updated.domain ? { ...d, ...updated } : d)),
    );
    setSelectedDomain((prev) =>
      prev?.domain === updated.domain ? { ...prev, ...updated } : prev,
    );
  }

  async function handleAddSuccess(added) {
    if (onAdd && Array.isArray(added)) await onAdd(added);
    else await api.addDomains(added);
    setShowAdd(false);
    refresh();
  }

  const firstResult = filtered.length ? (currentPage - 1) * PAGE_SIZE + 1 : 0;
  const allSelected =
    pageDomains.length > 0 &&
    pageDomains.every((domain) => selectedDomains.has(domain.domain));
  const someSelected =
    pageDomains.some((domain) => selectedDomains.has(domain.domain)) &&
    !allSelected;
  const pageNumbers = Array.from(
    { length: totalPages },
    (_, index) => index + 1,
  ).filter(
    (number) =>
      number === 1 ||
      number === totalPages ||
      Math.abs(number - currentPage) <= 1,
  );
  const sortValue = `${sort.column || "default"}:${sort.direction}`;

  return (
    <div className="dm-page noc-domains">
      <ScrollArea
        key={selectedDomain?.domain || "domain-list"}
        className="flex-1 min-h-0"
      >
        {mutationError && !deleteTarget && (
          <p role="alert" className="dm-feedback dm-feedback-error">
            <AlertCircle size={16} />
            {mutationError}
          </p>
        )}
        {selectedDomain ? (
          <div className="dm-detail-wrap">
            <DomainDetailPanel
              key={selectedDomain.domain}
              domain={selectedDomain}
              entry={entryMap.get(selectedDomain.domain)}
              onBack={() => setSelectedDomain(null)}
              onSaved={handleSaved}
              isAdmin={isAdmin}
              serviceTypeOptions={serviceTypeOptions}
            />
          </div>
        ) : (
          <>
            <header className="dm-page-header">
              <div className="dm-page-heading">
                <div>
                  <h1>Manajemen domain</h1>
                  <p>Kelola inventaris, pemantauan, dan kebijakan tiap domain.</p>
                </div>
                <div className="dm-page-actions">
                  <button
                    className="dm-button dm-refresh"
                    onClick={refresh}
                    disabled={loading}
                    aria-label={t.dmRefresh}
                    title={t.dmRefresh}
                  >
                    <RefreshCw
                      size={17}
                      className={loading ? "animate-spin" : ""}
                    />
                  </button>
                  {isAdmin && (
                    <button className="dm-button" onClick={() => setShowArchive(true)}>
                      <Archive size={17} aria-hidden="true" /> Arsip Domain
                    </button>
                  )}
                  {isAdmin && (
                    <button
                      className="dm-button dm-button-primary"
                      onClick={() => setShowAdd(true)}
                    >
                      <Plus size={17} />
                      <span className="dm-add-desktop">Tambah domain</span>
                      <span className="dm-add-mobile">Tambah domain</span>
                    </button>
                  )}
                </div>
              </div>
              <MonitoringSummary stats={stats} unavailable={loading || Boolean(error)} />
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
                filterEnvironments={filterEnvironments}
                setFilterEnvironments={setFilterEnvironments}
                filterTags={filterTags}
                setFilterTags={setFilterTags}
                tagChoices={tagChoices}
                totalCount={filtered.length}
                publicOptions={publicOptions}
              />
            </header>
            <section
              className="dm-content"
              aria-label="Daftar domain"
              aria-busy={loading}
            >
              {loading && (
                <div className="dm-state" role="status">
                  <RefreshCw size={24} className="animate-spin" />
                  <h2>{t.dmLoading}</h2>
                  <p>Menyiapkan daftar dan konfigurasi domain.</p>
                </div>
              )}
              {!loading && error && (
                <div className="dm-state" role="alert">
                  <AlertCircle size={28} />
                  <h2>Daftar domain belum dapat dimuat</h2>
                  <p>{error}</p>
                  <button className="dm-button" onClick={refresh}>
                    <RefreshCw size={16} />
                    Coba Lagi
                  </button>
                </div>
              )}
              {!loading && !error && filtered.length === 0 && (
                <div className="dm-state">
                  {domains.length === 0 ? (
                    <Satellite size={32} />
                  ) : (
                    <Search size={32} />
                  )}
                  <h2>
                    {domains.length === 0
                      ? "Belum ada domain"
                      : "Domain tidak ditemukan"}
                  </h2>
                  <p>
                    {domains.length === 0
                      ? t.dmEmptyDesc
                      : "Sesuaikan kata pencarian atau reset filter untuk melihat domain lainnya."}
                  </p>
                  {domains.length === 0 && isAdmin && (
                    <button
                      className="dm-button dm-button-primary"
                      onClick={() => setShowAdd(true)}
                    >
                      <Plus size={16} />
                      Tambah domain
                    </button>
                  )}
                </div>
              )}
              {!loading && !error && filtered.length > 0 && (
                <>
                  <div className="dm-list-toolbar">
                    <div className="dm-bulk-select">
                      <DomainCheckbox
                        checked={allSelected}
                        mixed={someSelected}
                        onChange={() => handleSelectAll(pageDomains)}
                        label="Pilih semua domain pada halaman ini"
                      />
                      <span>Pilih halaman ini</span>
                    </div>
                    <Select
                      value={sortValue}
                      onValueChange={(value) => {
                        const [column, direction] = value.split(":");
                        setSort({
                          column: column === "default" ? null : column,
                          direction,
                        });
                      }}
                    >
                      <SelectTrigger
                        className="dm-select-trigger"
                        aria-label="Urutkan domain"
                      >
                        <SelectValue />
                      </SelectTrigger>
                      <SelectContent className="dm-select-menu">
                        <SelectItem value="default:asc">
                          Urutan bawaan
                        </SelectItem>
                        <SelectItem value="domain:asc">Domain A–Z</SelectItem>
                        <SelectItem value="domain:desc">Domain Z–A</SelectItem>
                        <SelectItem value="ssl_days:asc">
                          SSL terdekat
                        </SelectItem>
                        <SelectItem value="ssl_days:desc">
                          SSL terlama
                        </SelectItem>
                        <SelectItem value="ssl_issuer:asc">
                          Penerbit SSL A–Z
                        </SelectItem>
                        <SelectItem value="ssl_issuer:desc">
                          Penerbit SSL Z–A
                        </SelectItem>
                        <SelectItem value="service_type:asc">
                          Kategori layanan A–Z
                        </SelectItem>
                        <SelectItem value="service_type:desc">
                          Kategori layanan Z–A
                        </SelectItem>
                        <SelectItem value="unit_owner:asc">
                          Unit Pemilik A–Z
                        </SelectItem>
                        <SelectItem value="unit_owner:desc">
                          Unit Pemilik Z–A
                        </SelectItem>
                        <SelectItem value="monitor:asc">
                          Paused dahulu
                        </SelectItem>
                        <SelectItem value="monitor:desc">
                          Active dahulu
                        </SelectItem>
                      </SelectContent>
                    </Select>
                  </div>
                  {selectedDomains.size > 0 && (
                    <div className="dm-selection-bar" role="status">
                      <Check size={15} />
                      <span>{selectedDomains.size} domain dipilih</span>
                      {isAdmin && (
                        <button
                          disabled={selectedDomains.size > BULK_DOMAIN_LIMIT}
                          onClick={() => setBulkTargets({ domains: [...selectedDomains], mode: "edit" })}
                        >
                          Edit massal
                        </button>
                      )}
                      {isAdmin && (
                        <button
                          disabled={selectedDomains.size > BULK_DOMAIN_LIMIT}
                          onClick={() => setBulkTargets({ domains: [...selectedDomains], mode: "profile" })}
                        >
                          Terapkan profil
                        </button>
                      )}
                      {isAdmin && (
                        <button
                          disabled={selectedDomains.size > BULK_DOMAIN_LIMIT || selectedDomains.size === domains.length}
                          onClick={() => setBulkTargets({ domains: [...selectedDomains], mode: "copy" })}
                        >
                          Salin konfigurasi
                        </button>
                      )}
                      {isAdmin && selectedDomains.size > BULK_DOMAIN_LIMIT && <span>Maksimal 50 domain per edit</span>}
                      <button onClick={() => setSelectedDomains(new Set())}>
                        Batalkan pilihan
                      </button>
                    </div>
                  )}
                  <div className="dm-table">
                    <SortableTableHeader
                      sort={sort}
                      onSort={setSort}
                      allSelected={allSelected}
                      someSelected={someSelected}
                      onSelectAll={() => handleSelectAll(pageDomains)}
                    />
                    {pageDomains.map((domain, index) => (
                      <DomainTableRowFull
                        key={domain.domain}
                        domain={domain}
                        entry={entryMap.get(domain.domain)}
                        rowNum={(currentPage - 1) * PAGE_SIZE + index + 1}
                        onEdit={handleEdit}
                        onDelete={handleDelete}
                        isAdmin={isAdmin}
                        isSelected={selectedDomains.has(domain.domain)}
                        onToggleSelect={handleToggleSelect}
                        onToggleField={handleToggleField}
                        pending={pendingDomains.has(domain.domain)}
                      />
                    ))}
                  </div>
                  <footer className="dm-pagination">
                    <span>
                      {firstResult}–
                      {Math.min(currentPage * PAGE_SIZE, filtered.length)} dari{" "}
                      {filtered.length} domain
                    </span>
                    {totalPages > 1 && (
                      <nav aria-label="Halaman daftar domain">
                        <button
                          className="dm-icon-button"
                          disabled={currentPage <= 1}
                          onClick={() => setPage(currentPage - 1)}
                          aria-label="Halaman sebelumnya"
                        >
                          <ChevronLeft size={17} />
                        </button>
                        {pageNumbers.map((number, index) => (
                          <span key={number} className="dm-page-number-group">
                            {index > 0 &&
                              number - pageNumbers[index - 1] > 1 && (
                                <span className="dm-page-ellipsis">…</span>
                              )}
                            <button
                              className="dm-page-number"
                              aria-label={`Halaman ${number}`}
                              aria-current={
                                currentPage === number ? "page" : undefined
                              }
                              onClick={() => setPage(number)}
                            >
                              {number}
                            </button>
                          </span>
                        ))}
                        <button
                          className="dm-icon-button"
                          disabled={currentPage >= totalPages}
                          onClick={() => setPage(currentPage + 1)}
                          aria-label="Halaman berikutnya"
                        >
                          <ChevronRight size={17} />
                        </button>
                      </nav>
                    )}
                  </footer>
                </>
              )}
            </section>
          </>
        )}
      </ScrollArea>
      {showArchive && <ArchivedDomainsDialog onClose={() => setShowArchive(false)} onRestore={handleAddSuccess} />}
      {deleteTarget && (
        <DeleteConfirmModal
          domain={deleteTarget}
          busy={deleteBusy}
          error={mutationError}
          onConfirm={confirmDelete}
          onCancel={() => {
            if (!deleteBusy) {
              setDeleteTarget(null);
              setMutationError(null);
            }
          }}
        />
      )}
      {bulkTargets && (
        <BulkDomainDialog
          domains={bulkTargets.domains}
          mode={bulkTargets.mode}
          sourceOptions={domains.map(({ domain }) => domain).filter(domain => !bulkTargets.domains.includes(domain))}
          onClose={() => setBulkTargets(null)}
          onSaved={handleSaved}
        />
      )}
      {showAdd && (
        <AddModal
          className="dm-dialog dm-add-dialog"
          onClose={() => setShowAdd(false)}
          onAdd={handleAddSuccess}
        />
      )}
    </div>
  );
}
