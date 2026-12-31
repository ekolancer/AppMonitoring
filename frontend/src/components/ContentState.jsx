import { Clock, Globe, RefreshCw, Search, SlidersHorizontal, TriangleAlert } from "lucide-react";

const icons = { loading: RefreshCw, empty: Globe, filtered: Search, error: TriangleAlert, partial: Clock };

export function ContentState({ kind, title, children, action, onAction, disabled, compact = false, className = "" }) {
  const Icon = icons[kind];
  const ActionIcon = kind === "error" ? RefreshCw : kind === "filtered" ? SlidersHorizontal : Icon;
  return (
    <div className={`noc-content-state ${compact ? "is-compact" : ""} ${className}`} data-kind={kind}>
      {!compact && kind === "loading" && (
        <div className="noc-placeholder-rows" aria-hidden="true">
          <span /><span /><span /><span />
        </div>
      )}
      <div className="noc-state-copy" role={kind === "error" ? "alert" : "status"}>
        <span className="noc-state-symbol"><Icon aria-hidden="true" /></span>
        <div>
          <strong>{title}</strong>
          {children && <div className="noc-state-description">{children}</div>}
        </div>
      </div>
      {onAction && action && <button className="noc-state-action" type="button" disabled={disabled} onClick={onAction}>
        <ActionIcon size={16} aria-hidden="true" />{action}
      </button>}
    </div>
  );
}

export function DomainEmpty({ filtered, onAdd, onReset }) {
  if (filtered) return (
    <ContentState kind="filtered" title="Domain tidak ditemukan" action="Reset filter" onAction={onReset}>
      Tidak ada hasil untuk pencarian ini. Ubah kata kunci atau reset filter.
    </ContentState>
  );
  return (
    <ContentState kind="empty" title="Belum ada domain" action="Tambah domain" onAction={onAdd}>
      {onAdd ? "Tambahkan domain pertama untuk mulai memantau layanan."
        : "Domain akan muncul setelah ditambahkan oleh administrator."}
    </ContentState>
  );
}
