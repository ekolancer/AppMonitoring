import { useLayoutEffect, useRef } from "react";
import { autoUpdate, computePosition, flip, offset, shift } from "@floating-ui/dom";

export function useAnchoredPanel(trigger, active, placement) {
  const panel = useRef(null);
  useLayoutEffect(() => {
    const origin = trigger.current;
    const box = panel.current;
    if (!active || !origin || !box) return;
    let revision = 0;
    const stop = autoUpdate(origin, box, async () => {
      const token = ++revision;
      const { x, y } = await computePosition(origin, box, {
        placement, middleware: [offset(8), flip({ padding: 12 }), shift({ padding: 12, crossAxis: true })],
      });
      if (token !== revision) return;
      Object.assign(box.style, { left: x + "px", top: y + "px", right: "auto", visibility: "visible" });
    });
    return () => { revision++; stop(); };
  }, [active, placement, trigger]);
  return panel;
}
