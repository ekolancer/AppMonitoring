import { useEffect, useRef, useState } from "react";
import { Minimize2, Radio, RefreshCw, WifiOff } from "lucide-react";
import { monitoringNow } from "../lib/observation-freshness";
import "./wallboard.css";

const clock = new Intl.DateTimeFormat("id-ID", {
  timeZone: "Asia/Jakarta", hourCycle: "h23", hour: "2-digit", minute: "2-digit", second: "2-digit",
});
const date = new Intl.DateTimeFormat("id-ID", {
  timeZone: "Asia/Jakarta", day: "numeric", month: "short", year: "numeric",
});

function WallClock({ reference, initial }) {
  const [now, setNow] = useState(initial);
  useEffect(() => {
    const tick = () => {
      if (!document.hidden) setNow(monitoringNow(reference.current, performance.now(), Date.now()));
    };
    tick();
    const timer = setInterval(tick, 1000);
    document.addEventListener("visibilitychange", tick);
    return () => {
      clearInterval(timer);
      document.removeEventListener("visibilitychange", tick);
    };
  }, [reference]);
  return <time className="wall-clock" dateTime={new Date(now).toISOString()}>
    <strong>{clock.format(now)} WIB</strong><span>{date.format(now)}</span>
  </time>;
}

export function WallboardHeader({ reference, now, updatedAt, live, error, leave }) {
  const exit = useRef(null);
  const [offline, setOffline] = useState(!navigator.onLine);
  useEffect(() => {
    exit.current.focus({ preventScroll: true });
    const update = () => setOffline(!navigator.onLine);
    window.addEventListener("online", update);
    window.addEventListener("offline", update);
    return () => {
      window.removeEventListener("online", update);
      window.removeEventListener("offline", update);
    };
  }, []);
  const issue = Boolean(error || offline);
  const Icon = issue ? WifiOff : live ? Radio : RefreshCw;
  return <header className="wall-header" aria-label="Monitor layar penuh">
    <WallClock reference={reference} initial={now} />
    <div role="status" className="wall-link" data-failed={issue}>
      <Icon size={18} aria-hidden="true" />
      {offline ? "Luring" : error ? "Pembaruan gagal" : live ? "Terhubung langsung" : "Pembaruan berkala"}
    </div>
    <div className="wall-update">
      <span>Pembaruan terakhir</span>
      {Number.isFinite(updatedAt) ? <time dateTime={new Date(updatedAt).toISOString()}>
        {date.format(updatedAt)} · {clock.format(updatedAt)} WIB
      </time> : "Belum tersedia"}
    </div>
    <button className="wall-button" onClick={leave} aria-label="Keluar layar penuh" ref={exit}>
      <Minimize2 size={18} aria-hidden="true" /><span>Keluar</span>
    </button>
  </header>;
}
