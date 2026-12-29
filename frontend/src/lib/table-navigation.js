export const PAGE_SIZE = 50;

export function tableTarget(key, index, total, column, control) {
  const last = total - 1;
  const firstOnPage = Math.floor(index / PAGE_SIZE) * PAGE_SIZE;
  switch (key) {
    case "ArrowUp": index--; break;
    case "ArrowDown": index++; break;
    case "ArrowLeft": column--; break;
    case "ArrowRight": column++; break;
    case "Home": index = control ? 0 : firstOnPage; break;
    case "End": index = control ? last : firstOnPage + PAGE_SIZE - 1; break;
    case "PageUp": index -= PAGE_SIZE; break;
    case "PageDown": index += PAGE_SIZE; break;
    default: return null;
  }
  return { index: Math.max(0, Math.min(index, last)), column: Math.max(0, Math.min(column, 2)) };
}
