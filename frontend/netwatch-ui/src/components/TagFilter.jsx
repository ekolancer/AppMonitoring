import { useMemo } from "react";
import { Tag } from "lucide-react";
import { T } from "../lib/i18n";

/**
 * Derives tags from domain names using common patterns:
 * - Subdomain prefix: staging.*, dev.*, api.*, etc.
 * - TLD group: .id, .com, .io, etc.
 * - Manual tags if entry.tags array exists
 */
function deriveTag(domain) {
  const sub = domain.split(".")[0].toLowerCase();
  const tagMap = {
    staging: "Staging", dev: "Dev", api: "API", admin: "Admin",
    dashboard: "Dashboard", app: "App", mail: "Mail", cdn: "CDN",
    static: "Static", media: "Media", test: "Test", beta: "Beta",
  };
  return tagMap[sub] || "Production";
}

export function useTagFilter(entries, activeTag) {
  const allTags = useMemo(() => {
    const tagSet = new Set(["All"]);
    for (const e of entries) {
      const tags = e.tags?.length ? e.tags : [deriveTag(e.domain)];
      tags.forEach((t) => tagSet.add(t));
    }
    return [...tagSet];
  }, [entries]);

  const filtered = useMemo(() => {
    if (!activeTag || activeTag === "All") return entries;
    return entries.filter((e) => {
      const tags = e.tags?.length ? e.tags : [deriveTag(e.domain)];
      return tags.includes(activeTag);
    });
  }, [entries, activeTag]);

  return { allTags, filtered };
}

export function TagFilterBar({ entries, activeTag, onTagChange, lang }) {
  const t = T[lang] || T.EN || {};
  const { allTags } = useTagFilter(entries, activeTag);

  if (allTags.length <= 2) return null; 

  const tagCount = (tag) => {
    if (tag === "All") return entries.length;
    return entries.filter((e) => {
      const tags = e.tags?.length ? e.tags : [deriveTag(e.domain)];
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

