import { useMemo } from "react";
import { Bookmark, RotateCcw } from "lucide-react";
import { FilterChoice } from "./DashboardFilters";
import { useTagFilter } from "./useTagFilter";

export function DashboardPreferenceBar({ preferences }) {
  const { inventory, filter, missing, dirty, phase, change, restore, save, retry } = preferences;
  const { filtered } = useTagFilter(inventory, filter.tag);
  const options = useMemo(() => Object.fromEntries([
    ["*", "Semua nama domain"],
    ...filtered.filter(item => item.domain_id).map(item => [item.domain_id, item.domain]),
  ]), [filtered]);
  const loading = phase === "loading";
  const saving = phase === "saving";
  return <>
    <FilterChoice label="Pilih domain" value={filter.domain_id ?? "*"} options={options}
      onChange={value => change({ domain_id: value === "*" ? null : value })} />
    <div className="dashboard-save">
      {phase === "load-error" ? <button type="button" onClick={retry}>Muat ulang filter</button> : <>
        <button type="button" disabled={!dirty || saving || loading} onClick={save}>
          <Bookmark size={16} aria-hidden="true" fill={!dirty && !loading ? "currentColor" : "none"} />
          {loading ? "Memuat filter…" : saving ? "Menyimpan…" : dirty ? "Simpan filter" : preferences.hasSaved ? "Filter tersimpan" : "Filter standar"}
        </button>
        {dirty && !loading && !saving && <button type="button" onClick={restore}>
          <RotateCcw size={15} aria-hidden="true" />Pulihkan
        </button>}
      </>}
    </div>
    {phase === "load-error" && <span role="alert">Filter tersimpan gagal dimuat. Pilihan sementara tetap bisa digunakan.</span>}
    {phase === "save-error" && <span role="alert">Filter gagal disimpan. Coba simpan lagi.</span>}
    {missing.length > 0 && <span className="dashboard-missing" role="status">
      {missing.join(" dan ")} tidak tersedia. Pilihan tersebut diabaikan. Simpan filter untuk memperbarui.
    </span>}
  </>;
}
