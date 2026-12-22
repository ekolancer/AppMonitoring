import { useMemo } from "react";
import { dashboardTags, tagKey } from "../lib/domain-tags";

export function useTagFilter(entries, activeTag) {
  const filtered = useMemo(
    () => activeTag == null
      ? entries
      : entries.filter((entry) => dashboardTags(entry).some((tag) => tagKey(tag) === activeTag)),
    [entries, activeTag],
  );
  return { filtered };
}
