import { ChevronLeft, ChevronRight } from "lucide-react";

// The owner decides how to page its data, including unknown totals and API limits.
export function TablePager({ label, children, onPrevious, onNext, previousDisabled, nextDisabled }) {
  return (
    <nav className="table-pager" aria-label={label}>
      <span aria-live="polite" aria-atomic="true">{children}</span>
      <div>
        <button type="button" disabled={previousDisabled} onClick={onPrevious} aria-label="Sebelumnya">
          <ChevronLeft size={17} aria-hidden="true" /><span>Sebelumnya</span>
        </button>
        <button type="button" disabled={nextDisabled} onClick={onNext} aria-label="Berikutnya">
          <span>Berikutnya</span><ChevronRight size={17} aria-hidden="true" />
        </button>
      </div>
    </nav>
  );
}
