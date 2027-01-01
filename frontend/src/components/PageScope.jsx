// Keep the section label outside h1 so page titles retain their accessible names.
export function PageScope({ icon: Icon, children }) {
  return <div className="page-scope"><Icon size={18} aria-hidden="true" />{children}</div>;
}
