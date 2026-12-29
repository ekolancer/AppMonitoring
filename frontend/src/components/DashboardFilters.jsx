import { Check, ChevronRight } from "lucide-react";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "./ui/select";
import { domainHealthLabels, domainHealthTones } from "../lib/helpers.js";

export function FilterChoice({ label, options, value, onChange }) {
  return (
    <Select value={value} onValueChange={onChange}>
      <SelectTrigger aria-label={label} className="dashboard-choice">
        <SelectValue />
      </SelectTrigger>
      <SelectContent className="dashboard-options">
        {Object.entries(options).map(([key, name]) =>
          <SelectItem key={key} value={key}>{name}</SelectItem>)}
      </SelectContent>
    </Select>
  );
}

export function HealthFilters({ counts, filter, onFilter }) {
  return (
    <section className="dashboard-panel health-filters" aria-label="Kesehatan aplikasi">
      <header className="dashboard-panel-heading">
        <h2>Kesehatan aplikasi</h2>
        <button type="button" aria-pressed={filter === "all"} onClick={() => onFilter("all")}>
          Semua <strong>{counts.all}</strong>
        </button>
      </header>
      <div className="health-options">
        {Object.entries(domainHealthLabels).map(([key, name]) => {
          const Icon = filter === key ? Check : ChevronRight;
          return (
            <button key={key} type="button" data-health-filter={key} data-tone={domainHealthTones[key]}
              aria-pressed={filter === key} onClick={() => onFilter(key)}>
              {name}<strong>{counts[key]}</strong><Icon size={15} aria-hidden="true" />
            </button>
          );
        })}
      </div>
    </section>
  );
}
