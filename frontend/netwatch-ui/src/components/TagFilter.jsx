import { Tag } from "lucide-react";

import { domainTags, useTagFilter } from "./useTagFilter";

export function TagFilterBar({ entries, activeTag, onTagChange }) {
  const { allTags } = useTagFilter(entries, activeTag);

  const tagCount = (tag) => {
    if (tag === "All") return entries.length;
    return entries.filter((e) => {
      const tags = domainTags(e);
      return tags.includes(tag);
    }).length;
  };

  return (
    <div className="dashboard-tag-filter" aria-label="Filter tags">
      <span className="dashboard-tag-heading"><Tag size={14} aria-hidden="true" /> Tags</span>
      <div className="dashboard-tag-options">
      {allTags.length === 1 ? <span className="dashboard-tag-empty">Semua tag</span> : allTags.map((tag) => {
        const active = activeTag === tag || (!activeTag && tag === "All");
        const count = tagCount(tag);
        return (
          <button
            key={tag}
            onClick={() => onTagChange(tag === "All" ? null : tag)}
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
            {tag === "All" ? "Semua" : tag}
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

