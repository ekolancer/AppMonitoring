import { Tag } from "lucide-react";

import { useMemo } from "react";
import { dashboardTags, tagOptions } from "../lib/domain-tags";

export function TagFilterBar({ entries, activeTag, onTagChange }) {
  const options = useMemo(() => [
    { value: null, label: "Semua", count: entries.length },
    ...tagOptions(entries, dashboardTags),
  ], [entries]);

  return (
    <div className="dashboard-tag-filter" aria-label="Filter tags">
      <span className="dashboard-tag-heading"><Tag size={14} aria-hidden="true" /> Tags</span>
      <div className="dashboard-tag-options">
      {options.length === 1 && activeTag == null ? <span className="dashboard-tag-empty">Semua tag</span> : options.map(({ value, label, count }) => {
        const active = activeTag === value;
        return (
          <button
            key={value === null ? "all-tags" : `tag:${value}`}
            aria-pressed={active}
            onClick={() => onTagChange(value)}
            className="flex items-center gap-1.5 px-3 py-1 rounded-sm text-xs font-semibold"
            style={
              active
                ? { background: "var(--nw-primary)", color: "#fff" }
                : {
                    background: "var(--nw-surface)",
                    color: "var(--nw-text-secondary)",
                    border: "1.5px solid var(--nw-border)",
                  }
            }
          >
            {label}
            <span
              className="px-1.5 py-0.5 rounded-full text-xs font-black"
              style={{
                background: active ? "rgba(0,0,0,0.15)" : "rgba(255,255,255,0.08)",
                color: "inherit",
                fontSize: 10,
              }}
            >
              {count}
            </span>
          </button>
        );
      })}
      </div>
    </div>
  );
}

