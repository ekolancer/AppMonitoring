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
            className="flex items-center gap-1.5 px-3 py-1 rounded-xl text-xs font-bold transition-all"
            style={
              active
                ? { background: "linear-gradient(180deg, #A5F3E0, #2EE5B5)", color: "#08201D", boxShadow: "0 2px 8px rgba(46,229,181,0.30)" }
                : {
                    background: "rgba(255,255,255,0.05)",
                    color: "#B0B3B8",
                    border: "1.5px solid rgba(255,255,255,0.08)",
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

