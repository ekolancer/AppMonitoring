import "./endpoint-results.css";

const endpointErrors = {
  HTTP_STATUS_UNEXPECTED: "Status HTTP di luar 2xx",
  JSON_CONTENT_TYPE: "Tipe konten bukan JSON",
  JSON_INVALID: "JSON rusak",
  JSON_FIELD_MISSING: "Field JSON tidak ditemukan",
  JSON_VALUE_MISMATCH: "Nilai field JSON tidak sesuai",
  JSON_BODY_INCOMPLETE: "Respons JSON terpotong atau gagal dibaca",
  JSON_BODY_LIMIT: "Respons JSON melebihi 64 KiB",
  JSON_UNSUPPORTED_ENCODING: "Server mengirim kompresi meski diminta respons tanpa kompresi",
  ENDPOINT_TIMEOUT: "Batas waktu endpoint habis",
  ENDPOINT_BUDGET_EXHAUSTED: "Sisa waktu pemeriksaan tidak cukup",
  PRIMARY_CHECK_INCOMPLETE: "Pemeriksaan utama belum selesai",
};

const labels = { passed: "Lulus", failed: "Gagal", skipped: "Tidak diperiksa" };
const milliseconds = new Intl.NumberFormat("id-ID", { maximumFractionDigits: 0 });

export function EndpointResults({ endpoints }) {
  if (!Array.isArray(endpoints) || !endpoints.length) return null;
  return (
    <div className="endpoint-results">
      <h3>Endpoint tambahan</h3>
      <ul>
        {endpoints.map(({ path, required, status, status_code, duration_ms, json_checked, error }) => (
          <li key={path}>
            <code>{path}</code>
            <b data-outcome={status}>{labels[status] ?? "Tidak diketahui"}</b>
            <span>
              {required ? "Wajib" : "Opsional"}
              {status_code != null && ` · HTTP ${status_code}`}
              {Number.isFinite(duration_ms) && ` · ${milliseconds.format(duration_ms)} ms`}
              {status === "passed" && json_checked && " · JSON sesuai"}
            </span>
            {error && <span>{endpointErrors[error] ?? error}</span>}
          </li>
        ))}
      </ul>
    </div>
  );
}
