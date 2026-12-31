import { useCallback, useEffect, useRef, useState } from "react";
import {
  CircleCheck,
  CircleX,
  FileText,
  RefreshCw,
  TriangleAlert,
  X,
} from "lucide-react";
import { ToastContext } from "./useToast";
import "./notifications.css";

function Toast({ item, dismiss }) {
  const [hover, setHover] = useState(false);
  const [focus, setFocus] = useState(false);
  const [hidden, setHidden] = useState(document.hidden);
  const remaining = useRef(item.duration);
  const paused = hover || focus || hidden;
  useEffect(() => {
    const change = () => setHidden(document.hidden);
    document.addEventListener("visibilitychange", change);
    return () => document.removeEventListener("visibilitychange", change);
  }, []);
  useEffect(() => {
    if (paused) return;
    const start = performance.now();
    const timer = setTimeout(() => dismiss(item.id), remaining.current);
    return () => {
      clearTimeout(timer);
      remaining.current -= performance.now() - start;
    };
  }, [paused, item.id, dismiss]);
  const Icon = item.pdf ? FileText : CircleCheck;
  return (
    <div
      className="nt-toast"
      data-pdf={item.pdf}
      data-paused={paused}
      onMouseEnter={() => setHover(true)}
      onMouseLeave={() => setHover(false)}
      onFocus={() => setFocus(true)}
      onBlur={() => setFocus(false)}
    >
      <Icon aria-hidden="true" />
      <div>
        <strong>{item.title}</strong>
        <small>{item.detail}</small>
      </div>
      <button
        type="button"
        aria-label={"Tutup pesan " + item.title}
        onClick={() => dismiss(item.id)}
      >
        <X size={17} />
      </button>
      <div className="nt-life" aria-hidden="true">
        <span style={{ animationDuration: item.duration + "ms" }} />
      </div>
    </div>
  );
}

export function ToastProvider({ children, local = false }) {
  const [items, setItems] = useState([]);
  const [compact, setCompact] = useState(
    () => window.matchMedia("(max-width: 640px)").matches,
  );
  const sequence = useRef(0);
  useEffect(() => {
    const query = window.matchMedia("(max-width: 640px)");
    const resize = () => setCompact(query.matches);
    query.addEventListener("change", resize);
    return () => query.removeEventListener("change", resize);
  }, []);
  const notify = useCallback(
    (title, detail, { duration = 5000, pdf = false } = {}) => {
      const item = { id: ++sequence.current, title, detail, duration, pdf };
      setItems((old) =>
        old.some((t) => t.title === title && t.detail === detail)
          ? old
          : [...old, item],
      );
    },
    [],
  );
  const dismiss = useCallback(
    (id) => setItems((old) => old.filter((t) => t.id !== id)),
    [],
  );
  return (
    <ToastContext.Provider value={notify}>
      {children}
      <div
        className="nt-stack"
        data-local={local}
        aria-live="polite"
        aria-relevant="additions"
      >
        {items.slice(0, compact || local ? 1 : 3).map((item) => (
          <Toast key={item.id} item={item} dismiss={dismiss} />
        ))}
      </div>
    </ToastContext.Provider>
  );
}

const jobLabels = {
  pending: "Menunggu pemeriksaan",
  queued: "Pemeriksaan dalam antrean",
  running: "Pemeriksaan berjalan",
  completed: "Pemeriksaan selesai",
  failed: "Pemeriksaan gagal",
  cancelled: "Pemeriksaan dibatalkan",
  unavailable: "Status tidak tersedia",
};

export function SystemNotice({ tone, title, children, action, onAction }) {
  const Icon =
    tone === "error" ? CircleX : tone === "warning" ? TriangleAlert : RefreshCw;
  return (
    <div
      className="nt-notice"
      data-tone={tone}
      role={tone === "info" ? "status" : "alert"}
    >
      <Icon size={19} aria-hidden="true" />
      <div>
        <strong>{title}</strong>
        {children}
      </div>
      {action && (
        <button type="button" onClick={onAction}>
          {action}
        </button>
      )}
    </div>
  );
}

export function JobNotices({ jobs, terminal, onDismiss }) {
  if (!jobs.length) return null;
  return (
    <div className="nt-jobs" aria-live="polite">
      {jobs.map((job) => {
        const done = terminal(job.status);
        const tone = !done
          ? "info"
          : job.status === "completed"
            ? "success"
            : job.status === "cancelled"
              ? "warning"
              : "error";
        const Icon = !done
          ? RefreshCw
          : tone === "success"
            ? CircleCheck
            : CircleX;
        const progress = job.progress;
        return (
          <div key={job.id} className="nt-notice" data-tone={tone}>
            <Icon size={18} aria-hidden="true" />
            <div>
              <strong>{jobLabels[job.status] || job.status}</strong>
              {job.domains.join(", ")} · {job.id}
              {progress && (
                <>
                  {" "}
                  · {progress.completed}/{progress.total}
                </>
              )}
              {job.error && <p>{job.error}</p>}
              {progress?.total > 0 && (
                <progress
                  value={progress.completed}
                  max={progress.total}
                  aria-label="Progres pemeriksaan"
                />
              )}
            </div>
            {done && (
              <button type="button" onClick={() => onDismiss(job.id)}>
                Tutup
              </button>
            )}
          </div>
        );
      })}
    </div>
  );
}
