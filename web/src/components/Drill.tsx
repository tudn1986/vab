import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { linkKey } from "../a11y";
import { canScreen, drillTo, goBack, parseHash, type Params } from "../drill";
import { moneyZ } from "../format";
import { useApp } from "../store";

const here = () => parseHash(typeof location === "undefined" ? "" : location.hash);

function useBackLabel(): string {
  const own = useRef(here());
  const [back, setBack] = useState(own.current.params.back ?? "");
  useEffect(() => {
    const f = () => { const h = here(); if (h.mod === own.current.mod && h.tab === own.current.tab) setBack(h.params.back ?? ""); };
    window.addEventListener("hashchange", f);
    return () => window.removeEventListener("hashchange", f);
  }, []);
  return back;
}

export function BackBar() {
  const back = useBackLabel();
  if (!back) return null;
  return <div className="backbar noprint"><button className="btn small" onClick={goBack}>← Quay lại {back}</button><span className="muted small">Bấm số chứng từ để mở chứng từ; đóng chứng từ là về đúng chỗ đang xem.</span></div>;
}

export function DrillCheck({ p, value, unit = "" }: { p: Params; value: number | null | undefined; unit?: string }) {
  if (!p.so || value === null || value === undefined) return null;
  const want = Number(p.so);
  if (!Number.isFinite(want)) return null;
  const diff = Math.round((want - value) * 10_000) / 10_000;
  const show = (n: number) => (unit ? `${n.toLocaleString("vi-VN", { maximumFractionDigits: 4 })} ${unit}` : moneyZ(n));
  const name = p.sl || "Số ở báo cáo trước";
  return diff === 0
    ? <div className="drillcheck ok noprint" role="status">{name}: <b>{show(want)}</b>, khớp với báo cáo này.</div>
    : <div className="drillcheck warn noprint" role="status">{name}: <b>{show(want)}</b>. Báo cáo này: <b>{show(value)}</b>. Chênh lệch: <b>{show(diff)}</b>.</div>;
}

export type OpenDetail = (params: Params, total?: { name: string; value: number }) => void;

export function useDrillTo(label: string): (mod: string, tab: string, screen?: string) => OpenDetail | undefined {
  const { me } = useApp();
  return useCallback((mod, tab, screen) => (canScreen(me, mod, screen ?? tab)
    ? (params, total) => drillTo(mod, tab, { ...params, ...(total ? { so: String(total.value), sl: total.name } : {}) }, label)
    : undefined), [me, label]);
}

export function CellLink({ open, title, children }: { open?: (() => void) | false; title?: string; children: ReactNode }) {
  return open ? <a className="link" role="button" tabIndex={0} onKeyDown={linkKey} title={title ?? "Xem chi tiết"} onClick={(e) => { e.preventDefault(); open(); }}>{children}</a> : <>{children}</>;
}
