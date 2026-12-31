import { ContentState } from "@/components/ContentState";
import { TablePager } from "@/components/TablePager";
import { IncidentSelect } from "./IncidentFilters";
import { Bell, CircleCheck, CircleX, Clock, List, TriangleAlert, Send as OverlayIcon } from "lucide-react";
import { useEffect, useState } from "react";
import * as Dialog from "@radix-ui/react-dialog";
import { api } from "../lib/api";

const PAGE_SIZE = 25;
const statusLabels = {
  pending: "Menunggu", sent: "Terkirim", failed: "Gagal", cancelled: "Dibatalkan",
  grouped: "Dikelompokkan", started: "Dimulai", retry_scheduled: "Akan dicoba ulang",
  unconfirmed: "Belum terkonfirmasi",
};
function DeliveryStatus({ status }) {
  const Icon = status === "sent" ? CircleCheck
    : status === "failed" || status === "cancelled" ? CircleX
    : status === "unconfirmed" ? TriangleAlert : Clock;
  return <span className="delivery-status" data-status={status}>
    <Icon size={16} aria-hidden="true" />{statusLabels[status] ?? "Tidak diketahui"}
  </span>;
}

const reasons = {
  DELIVERY_UNCONFIRMED: "Pengiriman belum terkonfirmasi",
  INVALID_BOT_TOKEN: "Kredensial bot tidak valid",
  TRANSPORT_ERROR: "Koneksi pengiriman gagal",
  PROVIDER_TIMEOUT: "Waktu tunggu penyedia habis",
  PROVIDER_RESPONSE_LIMIT: "Respons penyedia melampaui batas",
  PROVIDER_RATE_LIMIT: "Batas laju penyedia tercapai",
  PROVIDER_UNAVAILABLE: "Penyedia sedang tidak tersedia",
  PROVIDER_REDIRECT_REJECTED: "Pengalihan penyedia ditolak",
  PROVIDER_REJECTED: "Pesan ditolak penyedia",
  PROVIDER_INVALID_RESPONSE: "Respons penyedia tidak valid",
  BOT_DESTINATION_REVOKED: "Izin tujuan sudah dicabut",
  REPORT_SCHEDULE_DISABLED: "Jadwal PDF dinonaktifkan",
  REPORT_TELEGRAM_UNAVAILABLE: "Pengiriman Telegram atau kredensial belum tersedia",
  REPORT_GENERATION_LIMIT: "Laporan melampaui batas ukuran atau jumlah data",
  REPORT_GENERATION_TIMEOUT: "Pembuatan PDF melampaui waktu tunggu",
  REPORT_GENERATION_FAILED: "Pembuatan PDF gagal",
  REPORT_DOCUMENT_UNAVAILABLE: "Layanan pengiriman dokumen tidak tersedia",
  MESSAGE_TOO_LONG: "Pesan melampaui batas panjang",
  RETRY_EXHAUSTED: "Batas percobaan tercapai",
  INCIDENT_RECOVERED: "Insiden sudah pulih",
  SSL_RENEWAL_SUPERSEDED: "Sertifikat sudah diperbarui",
};
const format = new Intl.DateTimeFormat("id-ID", {
  timeZone: "Asia/Jakarta", dateStyle: "short", timeStyle: "medium",
});
const reasonLabel = code => code ? reasons[code] ?? "Kesalahan pengiriman" : null;

function DeliveryTime({ at }) {
  return <time dateTime={at}>{format.format(new Date(at))} WIB</time>;
}

function Pagination({ offset, setOffset, data, label = "Halaman pengiriman" }) {
  return <TablePager
    label={label}
    previousDisabled={!data || offset === 0}
    onPrevious={() => setOffset(offset - PAGE_SIZE)}
    nextDisabled={!data || offset + PAGE_SIZE >= data.total || offset + PAGE_SIZE > 100000}
    onNext={() => setOffset(offset + PAGE_SIZE)}
  >
    Halaman {Math.floor(offset / PAGE_SIZE) + 1}{data ? ` · ${data.total} hasil` : ""}
  </TablePager>;
}

function AttemptHistory({ delivery }) {
  const [offset, setOffset] = useState(0);
  const [snapshot, setSnapshot] = useState(null);
  const deliveryId = delivery.id;
  useEffect(() => {
    const controller = new AbortController();
    api.getDeliveryAttempts(deliveryId, { offset, limit: PAGE_SIZE, signal: controller.signal })
      .then(data => { if (!controller.signal.aborted) setSnapshot({ deliveryId, offset, data }); })
      .catch(failure => { if (!controller.signal.aborted) setSnapshot({ deliveryId, offset, error: failure.message }); });
    return () => controller.abort();
  }, [deliveryId, offset]);
  const current = snapshot?.deliveryId === deliveryId && snapshot?.offset === offset ? snapshot : null;
  const data = current?.data;
  const error = current?.error;

  return <>
    <Dialog.Title><OverlayIcon size={19} aria-hidden="true" />Percobaan pengiriman</Dialog.Title>
    <Dialog.Description className="inc-dialog-target">#{delivery.id} · {delivery.domain}</Dialog.Description>
    {delivery.historical_attempts > 0 && <p className="inc-muted">
      {delivery.historical_attempts} percobaan historis tercatat sebagai jumlah.
    </p>}
    {error ? <ContentState compact kind="error" title={error} />
      : !data ? <ContentState compact kind="loading" title="Memuat percobaan…" />
        : data.items.length === 0 ? <ContentState compact kind="empty" title="Belum ada detail percobaan." />
          : <ol className="inc-list inc-timeline">{data.items.map(attempt => <li key={attempt.id}>
            <DeliveryStatus status={attempt.status} />
            <span>Mulai <DeliveryTime at={attempt.started_at} /></span>
            {attempt.finished_at && <span>Selesai <DeliveryTime at={attempt.finished_at} /></span>}
            {attempt.error_code && <span className="inc-muted">{reasonLabel(attempt.error_code)}</span>}
          </li>)}</ol>}
    {data?.total > PAGE_SIZE && <Pagination label="Halaman percobaan" data={data} offset={offset} setOffset={setOffset} />}
    <div className="inc-dialog-actions"><Dialog.Close className="inc-button">Tutup</Dialog.Close></div>
  </>;
}

export function DeliveryHistory({ revision, eventLabels }) {
  const [channel, setChannel] = useState("");
  const [offset, setOffset] = useState(0);
  const [snapshot, setSnapshot] = useState(null);
  useEffect(() => {
    const controller = new AbortController();
    api.getDeliveryHistory({ channel, offset, limit: PAGE_SIZE, signal: controller.signal })
      .then(data => { if (!controller.signal.aborted) setSnapshot({ channel, offset, revision, data }); })
      .catch(failure => { if (!controller.signal.aborted) setSnapshot({ channel, offset, revision, error: failure.message }); });
    return () => controller.abort();
  }, [channel, offset, revision]);
  const current = snapshot?.channel === channel && snapshot?.offset === offset && snapshot?.revision === revision
    ? snapshot : null;
  const data = current?.data;
  const error = current?.error;

  return <section className="inc-panel delivery-history" aria-labelledby="delivery-history-title">
    <div className="inc-table-top">
      <header className="inc-panel-heading"><h2 id="delivery-history-title">Riwayat pengiriman</h2><p>Insiden &amp; Alert · Waktu dalam WIB</p></header>
      <label className="inc-select-filter"><span className="sr-only">Kanal</span>
        <IncidentSelect label="Kanal" value={channel} empty="Semua kanal" options={{ telegram: "Telegram" }}
          onChange={event => { setChannel(event.target.value); setOffset(0); }} />
      </label>
    </div>
    {error ? <div role="alert" className="delivery-state inc-error">
      <TriangleAlert aria-hidden="true" />Riwayat gagal dimuat.<small>{error}</small>
    </div>
      : !data ? <div role="status" className="delivery-state">
          <div className="delivery-skeleton" aria-hidden="true" />
          <Clock aria-hidden="true" />Memuat riwayat pengiriman…
        </div>
        : data.items.length === 0 ? <div role="status" className="delivery-state">
            <Bell aria-hidden="true" />Belum ada riwayat pengiriman.
          </div>
          : <div className="inc-table-scroll" role="region" aria-label="Tabel riwayat pengiriman" tabIndex={0}>
            <table className="inc-table">
              <thead><tr><th scope="col">Notifikasi</th><th scope="col">Kanal</th><th scope="col">Percobaan</th>
                <th scope="col">Waktu (WIB)</th><th scope="col">Status</th><th scope="col">Keterangan</th></tr></thead>
              <tbody>{data.items.map(item => <tr key={item.id}>
                <th scope="row">{item.domain}
                  <small className="inc-secondary">#{item.id} · {eventLabels[item.event_type] ?? "Notifikasi"}{item.report_month && ` · ${item.report_month.slice(0, 7)} WIB`}</small>
                </th>
                <td>{item.channel === "telegram" ? "Telegram" : item.channel}</td>
                <td>
                  <Dialog.Root>
                    <Dialog.Trigger className="inc-button"><List size={16} aria-hidden="true" />{item.attempt_count} percobaan<span className="sr-only"> #{item.id}</span></Dialog.Trigger>
                    <Dialog.Portal><Dialog.Overlay className="inc-dialog-scrim" />
                      <Dialog.Content className="inc-dialog"><AttemptHistory delivery={item} /></Dialog.Content>
                    </Dialog.Portal>
                  </Dialog.Root>
                </td>
                <td>
                  <span className="inc-secondary">Dibuat <DeliveryTime at={item.created_at} /></span>
                  {item.sent_at && <span className="inc-secondary">Terkirim <DeliveryTime at={item.sent_at} /></span>}
                  {item.status === "pending" && <span className="inc-secondary">Jadwal <DeliveryTime at={item.next_attempt_at} /></span>}
                </td>
                <td><DeliveryStatus status={item.status} /></td>
                <td>{item.grouped_into_outbox_id ? `Grup #${item.grouped_into_outbox_id}` : (
                  [item.terminal_reason, item.last_error_code].filter((code, index, codes) => code && codes.indexOf(code) === index)
                    .map(reasonLabel).join(" · ") || "—"
                )}</td>
              </tr>)}</tbody>
            </table>
          </div>}
    <Pagination data={data} offset={offset} setOffset={setOffset} />
  </section>;
}
