export function SectionLabel({ children, className = "" }) {
  return (
    <p className={`text-[11px] font-semibold uppercase tracking-[0.1em] text-nw-text-muted px-3 mb-2 mt-4 ${className}`}>
      {children}
    </p>
  );
}
