import { ContentState } from "@/components/ContentState";
import { useToast } from "./useToast";
import { ToastProvider } from "./Notifications";
import { EndpointResults } from "./EndpointResults";
import { useState } from "react";
import * as Dialog from "@radix-ui/react-dialog";
import { Globe, Archive, ClipboardList, History, RefreshCw, Stethoscope, X } from "lucide-react";
import { api } from "../lib/api";
import { fmtDt } from "../lib/helpers";
import { checkAvailability, operationalNote } from "../lib/domain-actions";
import { useDiagnostics, useObservationPage } from "./useDomainChecks";
import "./domain-actions.css";

function HistoryList({ entry }) {
  const [offset, setOffset] = useState(0);
  const size = 5;
  const page = useObservationPage(entry.domain, entry.checked_at, offset, size);
  if (!page) return <ContentState compact kind="loading" title="Memuat riwayat…" />;
  if (page.error) return <ContentState compact kind="error" title={page.error} />;
  return <>
    {!page.data.length && <ContentState compact kind="empty" title="Belum ada riwayat pemeriksaan." />}
    <ol className="quick-history">
      {page.data.map((row, index) => (
        <li key={row.id ?? index}>
          <time dateTime={row.checked_at}>{fmtDt(row.checked_at)} WIB</time>
          <strong>{row.http?.status_code ? `HTTP ${row.http.status_code}` :
            row.http?.online === false ? "Offline" : "—"}</strong>
          <span>{Number.isFinite(row.http?.latency_ms) ? `${row.http.latency_ms} ms` : "—"}</span>
        </li>
      ))}
    </ol>
    {(offset > 0 || page.total > size) && <div className="quick-line">
      <button disabled={!offset} onClick={() => setOffset(offset - size)}>Lebih baru</button>
      <button disabled={offset + size >= page.total} onClick={() => setOffset(offset + size)}>Lebih lama</button>
    </div>}
  </>;
}

function DomainNote({ metadata, isAdmin, onSaved }) {
  const [edit, setEdit] = useState(null);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");
  const notify = useToast();
  const note = metadata.operational_note ?? "";
  const changed = edit && edit.original !== note;
  async function save() {
    if (!isAdmin || busy || changed || !edit) return;
    setBusy(true);
    try {
      const updated = await api.updateDomainMeta(metadata.domain, operationalNote(edit.value));
      onSaved(updated);
      setEdit(null);
      notify("Catatan tersimpan", metadata.domain);
    } catch (error) {
      setMessage(error.message);
    } finally {
      setBusy(false);
    }
  }

  return <div className="quick-note">
    {isAdmin && edit ? <>
      <textarea aria-label="Catatan operasional" rows={4} value={edit.value} disabled={busy}
        onChange={event => { setEdit({ ...edit, value: event.target.value }); setMessage(""); }} />
      {changed && <p role="alert">Catatan sudah berubah. Batalkan edit untuk membaca versi terbaru.</p>}
      <div className="quick-line">
        <small>{new TextEncoder().encode(edit.value).length} / 4.000 byte</small>
        <button disabled={busy} onClick={() => { setEdit(null); setMessage(""); }}>Batal</button>
        <button className="quick-save" disabled={busy || changed || edit.value.trim() === note} onClick={save}>
          {busy ? "Menyimpan…" : "Simpan"}
        </button>
      </div>
    </> : <>
      <p>{note || "Belum ada catatan operasional."}</p>
      <div className="quick-line">
        <small>{metadata.operational_note_updated_at &&
          `${metadata.operational_note_updated_by} · ${fmtDt(metadata.operational_note_updated_at)} WIB`}</small>
        {isAdmin && <button onClick={() => { setMessage(""); setEdit({ original: note, value: note }); }}>
          {note ? "Edit catatan" : "Tambah catatan"}
        </button>}
      </div>
    </>}
    {message && <p role="status">{message}</p>}
  </div>;
}

export function DomainActions({ entry, metadata, isAdmin, onSaved, onRecheck, onRemove, trigger, onClose }) {
  const [history, setHistory] = useState(false);
  const [archive, setArchive] = useState(false);
  const { diagnostic, runDiagnostics } = useDiagnostics(entry.domain);
  const blocked = checkAvailability(entry, isAdmin);
  const result = diagnostic.result;
  return <Dialog.Root open onOpenChange={open => { if (!open) onClose(); }}>
    <Dialog.Portal>
      <Dialog.Overlay className="quick-shade" />
      <Dialog.Content className="quick-domain" onCloseAutoFocus={event => {
        event.preventDefault();
        if (trigger.isConnected) trigger.focus({ preventScroll: true });
      }}>
        <header>
          <Dialog.Title><Globe size={19} aria-hidden="true" />{entry.domain}</Dialog.Title>
          <Dialog.Close aria-label="Tutup aksi cepat"><X size={18} /></Dialog.Close>
        </header>
        <Dialog.Description className="sr-only">Aksi cepat dan informasi operasional domain</Dialog.Description>
        {isAdmin && <section>
          <div className="quick-checks">
            <button disabled={!!blocked || !onRecheck || diagnostic.busy} onClick={() => { onRecheck(entry.domain); onClose(); }}>
              <RefreshCw size={16} />Periksa ulang
            </button>
            <button disabled={!!blocked || diagnostic.busy} onClick={runDiagnostics}>
              <Stethoscope size={17} />{diagnostic.resumeId ? "Muat status" : "Diagnostik"}
            </button>
          </div>
          <small>{blocked || "Diagnostik tidak memengaruhi SLA rutin."}</small>
          {diagnostic.busy && <p role="status">Menunggu hasil diagnostik…</p>}
          {diagnostic.error && <p role="alert">{diagnostic.error}</p>}
          {result && <div className="quick-result" role="status">
            <strong>Diagnostik · {fmtDt(result.checked_at)} WIB</strong>
            <p>HTTP {result.http?.status_code ?? "—"} · {Number.isFinite(result.http?.latency_ms) ? `${result.http.latency_ms} ms` : "Latensi tidak tersedia"} · SSL {result.ssl?.verified ? "terverifikasi" : "belum terverifikasi"}</p>
            {result.http?.error && <p>{result.http.error}</p>}
            <EndpointResults endpoints={result.endpoints} />
          </div>}
        </section>}
        <section>
          <h3><ClipboardList size={16} />Catatan operasional</h3>
          <ToastProvider local><DomainNote metadata={metadata} isAdmin={isAdmin} onSaved={onSaved} /></ToastProvider>
        </section>
        <section>
          <button className="quick-history-toggle" aria-expanded={history} onClick={() => setHistory(!history)}>
            <History size={17} />Riwayat pemeriksaan<span>{history ? "Tutup" : "Lihat"}</span>
          </button>
          {history && <HistoryList entry={entry} />}
        </section>
        {isAdmin && onRemove && <footer data-confirming={archive}>
          {archive && <p>Arsipkan {entry.domain}? Pemantauan akan berhenti. Riwayat tetap tersimpan.</p>}
          <div className="quick-line">
            {archive && <button onClick={() => setArchive(false)}>Batal</button>}
            <button className="quick-archive" onClick={() => {
              if (!archive) return setArchive(true);
              onRemove(entry.domain);
              onClose();
            }}><Archive size={15} />{archive ? "Ya, arsipkan" : "Arsipkan domain"}</button>
          </div>
        </footer>}
      </Dialog.Content>
    </Dialog.Portal>
  </Dialog.Root>;
}
