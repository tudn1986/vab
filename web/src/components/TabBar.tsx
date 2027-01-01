import { useCallback, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { useDismiss } from "../a11y";
import { Icon } from "./Icons";

export interface TabDef { id: string; label: string; group?: string; dup?: boolean }

export function fitTabs(widths: number[], active: number, room: number, more: number): Set<number> {
  const all = widths.reduce((s, w) => s + w, 0);
  if (all <= room) return new Set(widths.keys());
  const on = new Set<number>();
  let left = room - more;
  if (active >= 0) { on.add(active); left -= widths[active]; }
  for (let i = 0; i < widths.length; i++) {
    if (on.has(i)) continue;
    if (widths[i] > left) break;
    on.add(i); left -= widths[i];
  }
  return on;
}

export function TabBar({ tabs: given, value, onChange, right }: { tabs: TabDef[]; value: string; onChange: (id: string) => void; right?: ReactNode }) {
  const tabs = given.filter((t) => !t.dup || t.id === value);
  const bar = useRef<HTMLDivElement>(null);
  const menuBox = useRef<HTMLDivElement>(null);
  const [open, setOpen] = useState(false);
  const [on, setOn] = useState<Set<number> | null>(null);
  const sizes = useRef(new Map<string, number>());
  useDismiss(open, () => setOpen(false), menuBox);
  const key = tabs.map((t) => t.id).join("|");
  const measure = useCallback(() => {
    const el = bar.current;
    if (!el || !el.clientWidth) return;
    el.querySelectorAll<HTMLElement>("[data-tab]").forEach((b) => sizes.current.set(b.dataset.tab!, b.offsetWidth + 6));
    if (tabs.some((t) => !sizes.current.has(t.id))) { setOn(null); return; }
    const next = fitTabs(tabs.map((t) => sizes.current.get(t.id)!), tabs.findIndex((t) => t.id === value), el.clientWidth - (right ? 8 : 0), 86);
    setOn((o) => (o && o.size === next.size && [...next].every((i) => o.has(i)) ? o : next));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, value, !!right]);
  useLayoutEffect(measure, [measure]);
  useLayoutEffect(() => { if (on === null) measure(); }, [on, measure]);
  useEffect(() => {
    if (typeof ResizeObserver === "undefined" || !bar.current) return;
    const r = new ResizeObserver(() => measure());
    r.observe(bar.current);
    return () => r.disconnect();
  }, [measure]);
  const hidden = on ? tabs.filter((_, i) => !on.has(i)) : [];
  const groups = [...new Set(hidden.map((t) => t.group ?? ""))];
  return (
    <div className="tabbar" ref={bar}>
      {tabs.map((t, i) => (!on || on.has(i)) && (
        <button key={t.id} data-tab={t.id} className={"tab" + (t.id === value ? " active" : "")} aria-current={t.id === value ? "page" : undefined} onClick={() => onChange(t.id)}>
          {t.label}
        </button>
      ))}
      {hidden.length > 0 && (
        <div className="tabmore" ref={menuBox}>
          <button type="button" className="tab" aria-haspopup="true" aria-expanded={open} title={`Còn ${hidden.length} trang: ${hidden.map((t) => t.label).join(", ")}`} onClick={() => setOpen((o) => !o)}>Thêm <Icon name="down" size={13} /></button>
          {open && (
            <div className="menu tabmenu" role="menu">
              {groups.map((g) => (
                <div key={g}>
                  {g && <div className="mhead">{g}</div>}
                  {hidden.filter((t) => (t.group ?? "") === g).map((t) => <button key={t.id} role="menuitem" onClick={() => { setOpen(false); onChange(t.id); }}>{t.label}</button>)}
                </div>
              ))}
            </div>
          )}
        </div>
      )}
      {right && <div className="tabright">{right}</div>}
    </div>
  );
}
