import { useMemo } from "react";
export function domainTags(entry){return Array.isArray(entry.tags)&&entry.tags.length?entry.tags:[entry.environment || "Unspecified"];}
export function useTagFilter(entries,activeTag){
 const allTags=useMemo(()=>["All",...new Set(entries.flatMap(domainTags))],[entries]);
 const filtered=useMemo(()=>!activeTag||activeTag==="All"?entries:entries.filter((entry)=>domainTags(entry).includes(activeTag)),[entries,activeTag]);
 return {allTags,filtered};
}
