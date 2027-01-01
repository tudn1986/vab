import { useLayoutEffect, useState, type CSSProperties, type RefObject } from "react";

const GAP = 8;
export function popStyle(r: { left: number; right: number; top: number; bottom: number }, want: { width: number; height: number }, win: { w: number; h: number }, alignRight = false): CSSProperties {
  const width = Math.min(want.width, win.w - 2 * GAP);
  const below = win.h - r.bottom - GAP, above = r.top - GAP;
  const up = below < want.height && above > below;
  const left = Math.max(GAP, Math.min(alignRight ? r.right - width : r.left, win.w - width - GAP));
  return { left, ...(up ? { bottom: win.h - r.top } : { top: r.bottom }), maxHeight: Math.max(120, Math.min(want.height, up ? above : below)) };
}

export function usePop(open: boolean, box: RefObject<HTMLElement | null>, width: number, height: number, alignRight = false): CSSProperties {
  const [st, setSt] = useState<CSSProperties>({});
  useLayoutEffect(() => {
    if (!open) return;
    const put = () => {
      const r = box.current?.getBoundingClientRect();
      if (r) setSt(popStyle(r, { width: Math.max(width, alignRight ? 0 : r.width), height }, { w: window.innerWidth, h: window.innerHeight }, alignRight));
    };
    put();
    window.addEventListener("scroll", put, true);
    window.addEventListener("resize", put);
    return () => { window.removeEventListener("scroll", put, true); window.removeEventListener("resize", put); };
  }, [open, box, width, height, alignRight]);
  return st;
}
