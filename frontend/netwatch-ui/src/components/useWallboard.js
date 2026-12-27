import { useCallback, useEffect, useRef, useState } from "react";

function releaseScreen() {
  if (document.fullscreenElement === document.documentElement) {
    document.exitFullscreen().catch(() => {});
  }
}

export function useWallboard(dashboard) {
  const [active, setActive] = useState(false);
  const trigger = useRef(null);
  const owner = useRef(null);

  const leave = useCallback(() => {
    if (owner.current) releaseScreen();
    owner.current = null;
    setActive(false);
    const button = trigger.current;
    requestAnimationFrame(() => button?.focus());
  }, []);

  function enter(event) {
    trigger.current = event.currentTarget;
    setActive(true);
    // Use the document so portalled dialogs remain accessible on the wallboard.
    if (!document.fullscreenEnabled || document.fullscreenElement) return;
    const request = {};
    owner.current = request;
    document.documentElement.requestFullscreen().then(() => {
      if (!owner.current) releaseScreen();
    }).catch(() => {
      // Embedded browsers may only support filling the tab.
      if (owner.current === request) owner.current = null;
    });
  }

  useEffect(() => {
    if (!active) return;
    const changed = () => {
      if (owner.current && !document.fullscreenElement) leave();
    };
    const keydown = event => {
      if (event.key === "Escape" && !event.defaultPrevented &&
        !document.querySelector('[role="dialog"], [role="listbox"]')) leave();
    };
    document.addEventListener("fullscreenchange", changed);
    window.addEventListener("keydown", keydown);
    return () => {
      document.removeEventListener("fullscreenchange", changed);
      window.removeEventListener("keydown", keydown);
      if (owner.current) releaseScreen();
      owner.current = null;
    };
  }, [active, leave]);

  if (active && !dashboard) setActive(false);
  return { active, enter, leave };
}
