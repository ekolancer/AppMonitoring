import { useEffect, useState } from "react";
import { api } from "../lib/api";
import { fmtDt } from "../lib/helpers";

const display = (value) => Array.isArray(value) ? value.join(", ") : value == null ? "Kosong" : String(value);
const label = (field) => field.replaceAll("_", " ");

export function ConfigRevisionHistory({ domain, revision }) {
  const [open, setOpen] = useState(false);
  const [beforeId, setBeforeId] = useState(null);
  const [page, setPage] = useState(null);
  const [error, setError] = useState(null);

  useEffect(() => {
    if (!open) return;
    const controller = new AbortController();
    setPage(null);
    setError(null);
    api.configRevisions({ domain, beforeId, signal: controller.signal })
      .then((result) => { if (!controller.signal.aborted) setPage(result); })
      .catch((error) => { if (!controller.signal.aborted) setError(error.message); });
    return () => controller.abort();
  }, [domain, revision, open, beforeId]);

  return (
    <div className="space-y-2">
      <button type="button" className="nw-btn-secondary" aria-expanded={open}
        onClick={() => { setBeforeId(null); setOpen(!open); }}>
        Riwayat konfigurasi
      </button>
      {open && (
        <section aria-label="Riwayat konfigurasi" className="max-h-64 overflow-auto rounded border border-nw-border p-3 text-sm">
          {error ? <p role="alert">{error}</p> : !page ? <p role="status">Memuat revisi…</p>
            : page.revisions.length === 0 ? <p>Belum ada revisi tercatat.</p> : (
              <ul className="space-y-3">
                {page.revisions.map((item) => (
                  <li key={item.id} className="border-b border-nw-border pb-2">
                    <strong>Revisi {item.revision} · {item.actor}</strong>
                    <p className="text-nw-text-secondary">{fmtDt(item.created_at)} WIB</p>
                    {item.changes.map((change) => (
                      <div key={change.field}>
                        {label(change.field)}{" "}
                        {change.redacted ? "· diubah" : display(change.before) + " → " + display(change.after)}
                      </div>
                    ))}
                    {item.changed_secrets.length > 0 && (
                      <p>Secret diperbarui · {item.changed_secrets.map(label).join(", ")}</p>
                    )}
                  </li>
                ))}
              </ul>
            )}
          {page?.next_before_id != null && (
            <button type="button" className="nw-btn-secondary mt-2" onClick={() => setBeforeId(page.next_before_id)}>
              Revisi lebih lama
            </button>
          )}
          {beforeId != null && (
            <button type="button" className="nw-btn-secondary mt-2" onClick={() => setBeforeId(null)}>
              Revisi terbaru
            </button>
          )}
        </section>
      )}
    </div>
  );
}
