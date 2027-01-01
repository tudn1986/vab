import { useLayoutEffect, type RefObject } from "react";

export function useFloat(open: boolean, box: RefObject<HTMLElement | null>, right?: boolean) {
  useLayoutEffect(() => {
    const p = open ? box.current?.querySelector<HTMLElement>(".m-pop") : null;
    if (!p) return;
    if (typeof p.showPopover === "function") { p.setAttribute("popover", "manual"); if (!p.matches(":popover-open")) p.showPopover(); }
    const place = () => {
      const b = box.current?.getBoundingClientRect();
      if (!b) return;
      const gap = 4, edge = 8, below = window.innerHeight - b.bottom - gap - edge, above = b.top - gap - edge;
      p.style.setProperty("max-height", "");
      const h = p.offsetHeight, up = h > below && above > below;
      p.style.setProperty("max-height", `${Math.max(120, Math.min(h, up ? above : below))}px`);
      const x = right ? b.right - p.offsetWidth : b.left;
      p.style.setProperty("left", `${Math.max(edge, Math.min(x, window.innerWidth - p.offsetWidth - edge))}px`);
      p.style.setProperty("top", `${up ? Math.max(edge, b.top - gap - Math.min(h, above)) : b.bottom + gap}px`);
    };
    place();
    const moved = (e: Event) => { if (!(e.target instanceof Node && p.contains(e.target))) place(); };
    window.addEventListener("scroll", moved, true);
    window.addEventListener("resize", place);
    return () => { window.removeEventListener("scroll", moved, true); window.removeEventListener("resize", place); };
  }, [open, box, right]);
}
