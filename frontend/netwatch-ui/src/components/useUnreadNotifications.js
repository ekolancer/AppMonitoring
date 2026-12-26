import { useCallback, useEffect, useRef, useState } from "react";
import { api } from "../lib/api";

// AppInner is keyed by session. Never persist a user's count across logins.
export function useUnreadNotifications() {
  const [summary, setSummary] = useState({ count: null, stale: false });
  const request = useRef(null);
  const reload = useCallback(async () => {
    if (!request.current) return;
    request.current.abort();
    const controller = new AbortController();
    request.current = controller;
    try {
      const count = await api.getUnreadCount({ signal: controller.signal });
      if (!controller.signal.aborted) setSummary({ count, stale: false });
    } catch {
      if (!controller.signal.aborted) setSummary(previous => ({ ...previous, stale: true }));
    }
  }, []);

  useEffect(() => {
    request.current = new AbortController();
    const refreshVisible = () => {
      if (!document.hidden) reload();
    };
    refreshVisible();
    const timer = setInterval(refreshVisible, 60000);
    document.addEventListener("visibilitychange", refreshVisible);
    return () => {
      clearInterval(timer);
      document.removeEventListener("visibilitychange", refreshVisible);
      request.current.abort();
      request.current = null;
    };
  }, [reload]);

  const { count, stale } = summary;
  const label = count == null
    ? stale ? "Jumlah belum tersedia" : "Menghitung notifikasi…"
    : count + " belum dibaca" + (stale ? " · Data terakhir" : "");
  return { count, stale, label, reload };
}
