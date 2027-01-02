import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent as ReactKeyboardEvent, type ReactNode } from "react";
import { tabLabel } from "../../App";
import { Icon } from "../../components/Icons";
import { RefreshButton } from "../../components/Refresh";
import { MODULES } from "../../components/Shell";
import { fitTabs, type TabDef } from "../../components/TabBar";
import { toast } from "../../components/Toast";
import { openSeparate } from "../../session";
import { useApp, usePane } from "../../store";
import { canView, lockText } from "../access";
import { modernTabs } from "../nav";
import { fold } from "../../places";
import type { PageProps, PlaceTab } from "../types";
import { LoadedCtx } from "../../components/ReportHead";
import { PeekArea } from "./Peek";
import { Pop } from "./Pop";
import { nowText, StampCtx } from "./Report";

type T = TabDef & { group?: string; lock?: string; off?: boolean };

function Tabs({ tabs, value, onChange, find }: { tabs: T[]; value: string; onChange: (id: string) => void;  find?: string }) {
  const [q, setQ] = useState("");
  const bar = useRef<HTMLDivElement>(null);
  const [on, setOn] = useState<Set<number> | null>(null);
  const sizes = useRef(new Map<string, number>());
  const open = tabs.filter((t) => (!t.lock && !t.off) || t.id === value);
  const locked = tabs.filter((t) => (t.lock || t.off) && t.id !== value);
  const key = open.map((t) => t.id).join("|");
  const measure = useCallback(() => {
    const el = bar.current;
    if (!el || !el.clientWidth) return;
    el.querySelectorAll<HTMLElement>("[data-tab]").forEach((b) => sizes.current.set(b.dataset.tab!, b.offsetWidth));
    if (open.some((t) => !sizes.current.has(t.id))) { setOn(null); return; }
    const next = fitTabs(open.map((t) => sizes.current.get(t.id)!), open.findIndex((t) => t.id === value), el.clientWidth - (locked.length ? 96 : 0), locked.length ? 0 : 96);
    setOn((o) => (o && o.size === next.size && [...next].every((i) => o.has(i)) ? o : next));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, value, locked.length]);
  useLayoutEffect(measure, [measure]);
  useLayoutEffect(() => { if (on === null) measure(); }, [on, measure]);
  useEffect(() => {
    if (typeof ResizeObserver === "undefined" || !bar.current) return;
    const r = new ResizeObserver(() => measure());
    r.observe(bar.current);
    return () => r.disconnect();
  }, [measure]);
  const hidden = on ? open.filter((_, i) => !on.has(i)) : [];
  const rest = [...hidden, ...locked];
  const hit = q.trim() ? rest.filter((t) => fold(`${t.label} ${t.group ?? ""}`).includes(fold(q))) : rest;
  const groups = [...new Set(hit.map((t) => t.group ?? ""))];
  const keys = (e: ReactKeyboardEvent<HTMLDivElement>) => {
    const l = [...(bar.current?.querySelectorAll<HTMLElement>(":scope > button.tab, :scope > .m-popbox > button.tab") ?? [])], i = l.indexOf(document.activeElement as HTMLElement);
    if (i < 0) return;
    const to = e.key === "ArrowRight" ? (i + 1) % l.length : e.key === "ArrowLeft" ? (i - 1 + l.length) % l.length : e.key === "Home" ? 0 : e.key === "End" ? l.length - 1 : -1;
    if (to >= 0) { e.preventDefault(); l[to].focus(); }
  };
  return (
    <div className="tabbar m-tabs" ref={bar} role="tablist" aria-label="Các trang của phân hệ" onKeyDown={keys}>
      {open.map((t, i) => (!on || on.has(i)) && (
        <button key={t.id} type="button" role="tab" aria-selected={t.id === value} tabIndex={t.id === value || !open.some((x) => x.id === value) ? 0 : -1} data-tab={t.id} className={"tab" + (t.id === value ? " active" : "")} aria-current={t.id === value ? "page" : undefined} title={t.group} onClick={() => onChange(t.id)}>{t.label}</button>
      ))}
      {rest.length > 0 && (
        <Pop cls="tab" title={`Còn ${rest.length} trang: ${rest.map((t) => t.label).join(", ")}`} button={<>Thêm ({rest.length}) <Icon name="down" size={12} /></>}>
          {find && <input className="m-popfind" ref={focusIn} aria-label={find} placeholder={find} value={q} onChange={(e) => setQ(e.target.value)} />}
          {find && !hit.length && <p className="m-popnote">Không có trang nào khớp.</p>}
          {groups.map((g) => (
            <div key={g}>
              {g && <h6>{g}</h6>}
              {hit.filter((t) => (t.group ?? "") === g).map((t) => (
                <button key={t.id} role="menuitem" className={t.lock ? "no" : undefined} aria-disabled={t.lock ? true : undefined} title={t.lock} onClick={() => { setQ(""); if (t.lock) toast(`${t.label}: ${t.lock}`, "info"); else onChange(t.id); }}>
                  {t.label}{t.lock && <Icon name="lock" size={13} className="m-lock" />}
                </button>
              ))}
            </div>
          ))}
        </Pop>
      )}
    </div>
  );
}

const focusIn = (el: HTMLInputElement | null) => el?.focus();

export function PlaceTabs({ tabs, value, go }: { tabs: PlaceTab[]; value: string; go: (id: string) => void }) {
  const g = tabs.find((t) => t.id === value)?.group ?? "";
  const list: T[] = [{ id: "home", label: "Trang chính" }, ...tabs.map((t) => ({ ...t, off: t.group !== g }))];
  return <Tabs key={g} tabs={list} value={tabs.some((t) => t.id === value) ? value : "home"} onChange={go} find="Tìm trang" />;
}

export function SeparateButton() {
  const { work, me } = useApp();
  const pane = usePane();
  const t = work.tabs.find((x) => x.uid === pane?.uid);
  if (!t) return null;
  return (
    <button type="button" className="m-ib" aria-label={`Mở ${tabLabel(t)} ở cửa sổ riêng`} title="Mở ở cửa sổ riêng (màn hình thứ hai)" onClick={() => {
      if (t.dirty) { toast("Chứng từ còn phần chưa cất. Cất hoặc cất nháp rồi mới mở ở cửa sổ riêng.", "info"); return; }
      const e = openSeparate(t.hash, t.key, me.data);
      if (e) { toast(e, "err"); return; }
      if (work.tabs.length > 1) void work.close(t.uid, true);
    }}><Icon name="external" size={15} /></button>
  );
}

export function PageHead({ title, note, children, scope }: { title: string; note?: ReactNode; children?: ReactNode; scope?: string }) {
  return (
    <div className="pagehead m-mod">
      <h1>{title}</h1>
      {children}
      {note && <span className="m-dim">{note}</span>}
      <div className="m-modright">
        {scope !== undefined && <RefreshButton scope={scope} />}
        <SeparateButton />
      </div>
    </div>
  );
}

export function Denied({ text }: { text: string }) {
  return <div className="m-denied" role="status"><Icon name="lock" size={28} /><h2>Bạn chưa có quyền xem màn này</h2><p>{text}</p></div>;
}

export function Page({ title, tabs, tab, setTab, children }: PageProps) {
  const { me } = useApp();
  const mod = MODULES.find((m) => m.label === title)?.id ?? "";
  const list: T[] = modernTabs(mod, tabs.filter((t) => !t.dup || t.id === tab)).map((t) => (canView(me, mod, t.id) ? t : { ...t, lock: lockText(mod, t.id) }));
  const known = tabs.some((t) => t.id === tab);
  const ok = !known || canView(me, mod, tab);
  const [at, setAt] = useState("");
  const mark = useCallback(() => setAt(nowText()), []);
  const stamp = useMemo(() => ({ at, mark }), [at, mark]);
  useEffect(() => { setAt(""); }, [tab]);
  return (
    <div className="page">
      <PageHead title={title} scope={tab !== "flow" && !(mod === "reports" && tab === "home") ? tab : undefined}><Tabs tabs={list} value={tab} onChange={setTab} /></PageHead>
      <StampCtx.Provider value={stamp}><LoadedCtx.Provider value={mark}><PeekArea resetKey={tab} cls={"pagebody" + (tab === "flow" || (mod === "reports" && tab === "home") ? " m-soft" : "")}>{ok ? children : <Denied text={lockText(mod, tab)} />}</PeekArea></LoadedCtx.Provider></StampCtx.Provider>
      <footer className="m-act" />
    </div>
  );
}
