import { useEffect, useMemo, useState } from "react";
import { api } from "../lib/api";
import { defaultFilter, resolveFilter, sameFilter } from "../lib/dashboard-preferences";

export function useDashboardFilter(domains) {
  const [saved, setSaved] = useState(null);
  const [draft, setDraft] = useState(null);
  const [phase, setPhase] = useState("loading");
  const [attempt, setAttempt] = useState(0);
  const inventory = useMemo(() => (domains ?? []).filter(item => item.is_active), [domains]);

  useEffect(() => {
    const controller = new AbortController();
    api.getDashboardFilter({ signal: controller.signal }).then(value => {
      if (controller.signal.aborted) return;
      setSaved(value);
      setPhase("ready");
    }).catch(() => {
      if (!controller.signal.aborted) setPhase("load-error");
    });
    return () => controller.abort();
  }, [attempt]);

  // A late response must never replace selections made while loading.
  const { filter, missing } = useMemo(() => resolveFilter(draft ?? saved, inventory),
    [draft, saved, inventory]);
  const dirty = !sameFilter(filter, saved ?? defaultFilter);

  function change(patch) {
    setDraft(previous => ({ ...(previous ?? filter), ...patch }));
    if (phase === "save-error") setPhase("ready");
  }

  async function save() {
    if (!dirty || phase === "saving" || phase === "loading") return;
    setPhase("saving");
    try {
      const result = await api.saveDashboardFilter(filter);
      if (!result || !sameFilter(result, filter)) throw new Error("Filter tidak sesuai.");
      setSaved(result);
      setDraft(previous => previous && sameFilter(resolveFilter(previous, inventory).filter, result)
        ? null : previous);
      setPhase("ready");
    } catch {
      setPhase("save-error");
    }
  }

  return {
    filter, missing, dirty, phase, change, save, inventory, hasSaved: saved != null,
    restore() { setDraft(null); setPhase("ready"); },
    retry() { setPhase("loading"); setAttempt(value => value + 1); },
  };
}
