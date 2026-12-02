import { Tag } from "lucide-react";

import { domainTags, useTagFilter } from "./useTagFilter";

export function TagFilterBar({ entries, activeTag, onTagChange }) {
  const { allTags } = useTagFilter(entries, activeTag);

  if (allTags.length <= 2) return null; 

  const tagCount = (tag) => {
    if (tag === "All") return entries.length;
    return entries.filter((e) => {
      const tags = domainTags(e);
      return tags.includes(tag);
    }).length;
  };

  return (
    <div className="flex items-center gap-2 flex-wrap">
      <Tag size={14} className="text-slate-600 flex-shrink-0" />
      {allTags.map((tag) => {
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
            {tag}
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
  );
}

