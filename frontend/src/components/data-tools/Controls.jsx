import { useId, useRef } from "react";
import { Check, Upload } from "lucide-react";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "../ui/select";
import "./controls.css";

export function DataSelect({ label, options, inlineIcon: Icon, ...props }) {
  const id = useId();
  return <div className="data-field">
    {!Icon && <label htmlFor={id}>{label}</label>}
    <Select {...props}>
      <SelectTrigger id={id} className={Icon ? "data-control report-filter" : "data-control"}
        aria-labelledby={Icon ? id + "-label " + id + "-value" : undefined}>
        {Icon && <span id={id + "-label"} className="report-filter-label"><Icon size={17} aria-hidden="true" />{label}</span>}
        {Icon ? <span id={id + "-value"} className="report-filter-value"><SelectValue /></span> : <SelectValue />}
      </SelectTrigger>
      <SelectContent className="data-menu" align="start">
        {options.map(option => <SelectItem key={option.value} value={option.value}>{option.label}</SelectItem>)}
      </SelectContent>
    </Select>
  </div>;
}

export function FilePicker({ label, accept, file, onChange, disabled, inputRef }) {
  const localRef = useRef(null);
  const ref = inputRef || localRef;
  return <>
    <input hidden ref={ref} type="file" aria-label={label} accept={accept} disabled={disabled}
      onChange={event => onChange(event.target.files?.[0] || null)} />
    <button type="button" className="data-action data-file" disabled={disabled}
      aria-label={file ? label + " (" + file.name + ")" : label} data-noc-tip={file?.name}
      onClick={() => ref.current?.click()}>
      <Upload size={16} aria-hidden="true" /><span>{file?.name || label}</span>
    </button>
  </>;
}

export function DataCheck({ children, ...props }) {
  return <label className="data-check">
    <input type="checkbox" {...props} />
    <span className="data-check-mark"><Check size={13} aria-hidden="true" /></span>
    <span>{children}</span>
  </label>;
}

export function PanelIcon({ icon: Icon }) {
  return <span className="data-icon"><Icon size={21} aria-hidden="true" /></span>;
}
