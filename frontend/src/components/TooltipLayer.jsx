import { useEffect, useId } from "react";
import { autoUpdate, computePosition, flip, offset, shift } from "@floating-ui/dom";

// One layer for the whole shell, including lazy routes and Radix portals.
export function TooltipLayer() {
  const id = useId();
  useEffect(() => {
    const tip = document.createElement("div");
    tip.id = id;
    tip.className = "noc-tooltip";
    tip.setAttribute("role", "tooltip");
    const events = new AbortController();
    const listen = (type, fn) => document.addEventListener(type, fn, {
      capture: true, signal: events.signal,
    });
    let anchor, timer, stop, revision = 0;
    const observer = new MutationObserver(() => {
      if (!anchor?.isConnected || anchor.dataset.nocTip !== tip.textContent) hide();
    });

    function hide() {
      clearTimeout(timer);
      revision++;
      observer.disconnect();
      stop?.();
      stop = null;
      if (anchor) {
        const ids = anchor.getAttribute("aria-describedby")?.split(/\s+/).filter(key => key !== id);
        if (ids?.length) anchor.setAttribute("aria-describedby", ids.join(" "));
        else anchor.removeAttribute("aria-describedby");
      }
      anchor = null;
      tip.remove();
    }

    function show(el, delay = 0) {
      clearTimeout(timer);
      if (el === anchor || !el.dataset.nocTip) return;
      hide();
      timer = setTimeout(() => {
        if (!el.isConnected || !el.dataset.nocTip || el.matches(":disabled")) return;
        anchor = el;
        tip.textContent = el.dataset.nocTip;
        tip.style.visibility = "hidden";
        document.body.append(tip);
        el.setAttribute("aria-describedby", [el.getAttribute("aria-describedby"), id].filter(Boolean).join(" "));
        observer.observe(el, { attributes: true, attributeFilter: ["data-noc-tip"] });
        observer.observe(document.body, { childList: true, subtree: true });
        stop = autoUpdate(el, tip, async () => {
          const token = ++revision;
          const { x, y, placement } = await computePosition(el, tip, {
            strategy: "fixed", placement: "top",
            middleware: [offset(9), flip({ padding: 10 }), shift({ padding: 10 })],
          });
          if (token !== revision) return;
          tip.dataset.side = placement;
          tip.style.setProperty("--pointer", (el.getBoundingClientRect().left + el.offsetWidth / 2 - x) + "px");
          Object.assign(tip.style, { left: x + "px", top: y + "px", visibility: "visible" });
        });
      }, delay);
    }

    const trigger = e => e.target.closest?.("[data-noc-tip]");
    listen("pointerover", e => {
      if (e.pointerType === "touch") return;
      if (tip.contains(e.target)) clearTimeout(timer);
      else if (trigger(e)) show(trigger(e), 320);
    });
    listen("pointerout", e => {
      const el = trigger(e);
      if (e.pointerType === "touch" || (!el && !tip.contains(e.target))) return;
      if (el?.contains(e.relatedTarget) || tip.contains(e.relatedTarget)) return;
      clearTimeout(timer);
      timer = setTimeout(hide, 180);
    });
    listen("focusin", e => {
      const el = trigger(e);
      if (el && (el.matches(":focus-visible") || el.hasAttribute("data-tip-detail"))) show(el);
      else hide();
    });
    listen("focusout", e => { if (trigger(e)) hide(); });
    listen("pointerdown", e => {
      if (tip.contains(e.target)) return;
      const el = trigger(e);
      if (el?.hasAttribute("data-tip-detail")) show(el);
      else hide();
    });
    listen("keydown", e => {
      if (e.key !== "Escape") return;
      if (anchor) {
        e.preventDefault();
        e.stopImmediatePropagation();
      }
      hide();
    });
    window.addEventListener("blur", hide, { signal: events.signal });
    return () => { events.abort(); hide(); };
  }, [id]);
  return null;
}
