import { useCallback, useEffect, useLayoutEffect, useMemo, useReducer, useRef, useState, type FocusEvent, type FormEvent, type KeyboardEvent as ReactKeyboardEvent } from "react";
import { createPortal } from "react-dom";
import { useEscape, useLeaveGuard, useNavGuard } from "../../a11y";
import { askChoice, askConfirm } from "../../components/Ask";
import { Icon } from "../../components/Icons";
import { toast } from "../../components/Toast";
import { NO_MARK, type Issue, type Mark } from "../../formcheck";
import type { FormField, FormVM } from "../types";

export async function leaveForm({ what, leave, saveDraft, dirty }: Pick<FormVM, "what" | "leave" | "saveDraft"> & { dirty: boolean }): Promise<void> {
  if (!dirty) { leave(); return; }
  const r = await askChoice(`${what} chưa cất`, saveDraft ? "Cất nháp trước khi rời form, hay bỏ phần vừa nhập?" : "Loại chứng từ này không có nháp. Rời form thì phần vừa nhập sẽ mất.",
    { ok: "Bỏ, rời form", alt: saveDraft ? "Cất nháp" : undefined, cancel: "Ở lại", danger: true });
  if (r === null) return;
  if (r === "alt" && !(await saveDraft!())) return;
  leave();
}

const INPUT = "input:not([readonly]):not([tabindex='-1']):not([type='hidden']), select, textarea";
const visible = (e: HTMLElement | null | undefined) => (e && e.isConnected ? e : null);
type Put = Issue & { at: HTMLElement | null };

function locate(root: HTMLElement | null, i: Issue): Put {
  if (!root) return { ...i, at: null };
  const at = visible(i.el) ?? (i.sel ? root.querySelector<HTMLElement>(i.sel) : null) ?? (i.f ? root.querySelector<HTMLElement>(`[data-f="${i.f}"]`)?.querySelector<HTMLElement>(INPUT) : null);
  if (at) {
    const tr = at.closest<HTMLElement>("tr[data-k]");
    return { ...i, at, f: i.f ?? at.closest<HTMLElement>("[data-f]")?.dataset.f, k: i.k ?? tr?.dataset.k, c: i.c ?? at.closest<HTMLElement>("td[data-c]")?.dataset.c, n: i.n ?? (tr ? [...tr.parentElement!.querySelectorAll(":scope > tr[data-k]")].indexOf(tr) + 1 : undefined) };
  }
  if (!i.k) return { ...i, at: i.f ? null : root.querySelector<HTMLElement>(".vgrid:not([style*='none']):not(.m-hide) tbody")?.querySelector<HTMLElement>(INPUT) ?? null };
  const rows = [...root.querySelectorAll<HTMLElement>("tr[data-k]")].filter((r) => r.dataset.k === i.k);
  const row = rows.find((r) => i.c && r.querySelector(`td[data-c="${i.c}"]`)) ?? rows[0];
  return { ...i, at: (i.c ? row?.querySelector<HTMLElement>(`td[data-c="${i.c}"]`)?.querySelector<HTMLElement>(INPUT) : null) ?? row?.querySelector<HTMLElement>(INPUT) ?? null };
}
const noDot = (t: string) => t.replace(/\.$/, "");
const keyOf = (i: Issue) => (i.k ? `l:${i.k}` : i.f ? `f:${i.f}` : "");

function Compare({ rows, close }: NonNullable<FormVM["compare"]>) {
  return (
    <div className="alert info m-compare">
      <b>Đã tải bản mới nhất.</b> {rows.length ? "Phần bạn đang gõ khác bản này ở các chỗ dưới đây; gõ lại chỗ nào còn cần." : "Phần bạn đang gõ giống hệt bản này."}
      {rows.length > 0 && <table className="grid compact"><thead><tr><th>Mục</th><th>Bạn đang gõ</th><th>Bản mới nhất</th></tr></thead><tbody>{rows.map((r) => <tr key={r.label}><td>{r.label}</td><td>{r.mine || "(trống)"}</td><td>{r.now || "(trống)"}</td></tr>)}</tbody></table>}
      <button type="button" className="btn small" onClick={close}>Đã xem</button>
    </div>
  );
}

function Field({ x, issue }: { x: FormField; issue?: Issue }) {
  return (
    <div className={`frow m-fr${x.cls ? ` ${x.cls}` : ""}${issue ? " bad" : ""}`} data-f={x.f}>
      <label className={x.req ? "req" : undefined} title={x.title}>{x.label}</label>
      {x.node}
      {issue && <div className="m-ferr" id={`loi-${x.f}`}>{issue.msg}{issue.el && x.add && <> <a className="link" href={x.add.hash}>{x.add.text}</a></>}</div>}
    </div>
  );
}

export function Form({ vm }: { vm: FormVM }) {
  return vm.over ? <Over vm={vm} /> : <div className={"overlay full" + (vm.side ? " with-recon" : "")}><Body vm={vm} dirty={!!vm.dirty} close={vm.close ?? vm.leave} />{vm.side}</div>;
}

function Over({ vm }: { vm: FormVM }) {
  const [host, setHost] = useState<HTMLElement | null>(null);
  const anchor = useRef<HTMLSpanElement>(null);
  const box = useRef<HTMLDivElement>(null);
  const [dirty, setDirty] = useState(false);
  const live = useRef(false);
  const unsaved = ((dirty && !vm.over?.own) || !!vm.dirty) && vm.editing;
  live.current = unsaved;
  useLayoutEffect(() => { setHost(anchor.current?.closest<HTMLElement>(".pane") ?? document.body); }, []);
  useEffect(() => {
    const el = box.current;
    if (!host?.classList.contains("pane") || !el) return;
    const prev = document.activeElement as HTMLElement | null;
    const under = ([...host.children] as HTMLElement[]).filter((c) => c !== el && !c.inert);
    under.forEach((c) => { c.inert = true; });
    if (!el.contains(document.activeElement)) (el.querySelector<HTMLElement>("[autofocus], .m-first select, .m-first input") ?? el).focus();
    return () => { under.forEach((c) => { c.inert = false; }); if (prev?.isConnected && !el.contains(prev)) prev.focus?.(); };
  }, [host]);
  useEffect(() => {
    const el = box.current;
    const mark = () => setDirty(true);
    el?.addEventListener("vab-edit", mark);
    return () => el?.removeEventListener("vab-edit", mark);
  }, [host]);
  const now = useRef(vm);
  now.current = vm;
  const close = () => void leaveForm({ ...now.current, dirty: live.current });
  const isTop = useEscape(close);
  useNavGuard(() => live.current, `${vm.what} chưa cất. Rời trang thì phần vừa nhập sẽ mất.`);
  useLeaveGuard(unsaved);
  useEffect(() => {
    const k = (e: KeyboardEvent) => {
      const o = now.current.over!;
      if (!e.ctrlKey || e.shiftKey || e.altKey || !now.current.editing || !isTop() || document.querySelector(".modal:not(.m-form)")) return;
      if (e.key.toLowerCase() === "s") {
        e.preventDefault();
        if (!o.save) { toast(o.noSave ?? "Ctrl+S chỉ để Cất. Loại chứng từ này không có nháp: muốn ghi sổ thì bấm nút Cất và ghi sổ.", "info"); return; }
        const f = document.activeElement as HTMLElement | null;
        f?.blur?.();
        setTimeout(() => { if (f?.isConnected) f.focus(); if (!now.current.busy) now.current.over?.save?.(); }, 0);
      } else if (e.key === "Insert" && o.addLine) { e.preventDefault(); o.addLine(); }
    };
    window.addEventListener("keydown", k);
    return () => window.removeEventListener("keydown", k);
  }, [isTop]);
  const touch = (e: FormEvent) => { if (!(e.target as HTMLElement).closest(".modal, [data-noguard]")) setDirty(true); };
  const alone = host === document.body;
  const trap = (e: ReactKeyboardEvent<HTMLDivElement>) => {
    if (!alone || e.key !== "Tab" || !box.current) return;
    const l = [...box.current.querySelectorAll<HTMLElement>("button:not([disabled]), input:not([disabled]):not([tabindex='-1']), select:not([disabled]), textarea, a[href]")].filter((x) => x.offsetParent !== null);
    const to = e.shiftKey ? l[l.length - 1] : l[0], from = e.shiftKey ? l[0] : l[l.length - 1];
    if (to && (document.activeElement === from || document.activeElement === box.current)) { e.preventDefault(); to.focus(); }
  };
  return (
    <>
      <span ref={anchor} hidden />
      {host && createPortal(
        <div ref={box} className="overlay full m-over" role="dialog" aria-modal={alone || undefined} aria-label={`${vm.name} ${vm.no}`.trim()} tabIndex={-1} onKeyDown={trap} onInput={touch} onChange={touch}>
          <Body vm={vm} dirty={unsaved} close={close} />
        </div>, host)}
    </>
  );
}

function Body({ vm, dirty, close }: { vm: FormVM; dirty: boolean; close: () => void }) {
  const root = useRef<HTMLDivElement>(null);
  const [, redraw] = useReducer((x: number) => x + 1, 0);
  const [seen, setSeen] = useState<Set<string>>(new Set());
  const tried = vm.tried ?? 0;
  const live = vm.editing && vm.check ? vm.check() : [];
  const sign = (l: Issue[]) => l.map((i) => `${i.k ?? ""}|${i.f ?? ""}|${i.c ?? ""}|${i.msg}`).join("\n");
  const drawn = sign(live);
  useEffect(() => { if (vm.editing && vm.check && sign(vm.check()) !== drawn) redraw(); });
  const all = live.map((i) => locate(root.current, i));
  const shown = all.filter((i) => tried > 0 || seen.has(keyOf(i)));
  const byField = new Map<string, Issue>(), byLine = new Map<string, Issue[]>();
  for (const i of shown) { if (i.k) byLine.set(i.k, [...(byLine.get(i.k) ?? []), i]); else if (i.f && !byField.has(i.f)) byField.set(i.f, i); }
  const left = (e: FocusEvent<HTMLElement>) => {
    const t = e.target as HTMLElement, to = e.relatedTarget as Node | null;
    const f = t.closest<HTMLElement>("[data-f]"), r = t.closest<HTMLElement>("tr[data-k]");
    const add = [f && !f.contains(to) ? `f:${f.dataset.f}` : "", r && !r.contains(to) ? `l:${r.dataset.k}` : ""].filter(Boolean);
    if (add.length) setTimeout(() => setSeen((s) => (add.every((x) => s.has(x)) ? s : new Set([...s, ...add]))), 0);
    setTimeout(redraw, 0);
  };
  const go = useCallback((i: Issue) => {
    if (i.tab && i.tab !== vm.tab) vm.setTab(i.tab);
    setTimeout(() => { const p = locate(root.current, i); p.at?.focus(); (p.at as HTMLInputElement | null)?.select?.(); p.at?.scrollIntoView?.({ block: "nearest" }); }, 0);
  }, [vm]);
  const last = useRef(tried);
  useEffect(() => {
    if (tried === last.current) return;
    last.current = tried;
    if (tried > 0 && live[0]) go(live[0]);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [tried]);
  const badAt = shown.filter((i) => i.at && (i.k || i.f));
  useEffect(() => {
    const done = badAt.map((i) => {
      const el = i.at!, own = el.getAttribute("aria-invalid"), id = i.k ? `loi-${i.k}` : `loi-${i.f}`;
      el.setAttribute("aria-invalid", "true");
      const ref = !el.hasAttribute("aria-describedby");
      if (ref) el.setAttribute("aria-describedby", id);
      return () => { if (own === null) el.removeAttribute("aria-invalid"); if (ref) el.removeAttribute("aria-describedby"); };
    });
    return () => done.forEach((f) => f());
  });
  const mark: Mark = useMemo(() => ({
    td: (k, c, cls) => {
      const bad = byLine.get(k);
      const mine = bad?.find((i) => i.c === c);
      const own = [cls, c === "#" && bad ? "m-badno" : "", mine ? "m-badcell" : ""].filter(Boolean).join(" ");
      return { ...(own ? { className: own } : {}), ...(mine || (c === "#" && bad) ? { title: (mine ?? bad![0]).msg } : {}), "data-c": c };
    },
    under: (k, span) => {
      const bad = tried > 0 ? byLine.get(k) : undefined;
      return bad ? <tr className="m-errline"><td /><td colSpan={span - 1} id={`loi-${k}`}>{bad.map((i) => <span key={i.msg}>{i.msg}</span>)}</td></tr> : null;
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }), [shown.map((i) => keyOf(i) + i.c + i.msg).join("|"), tried]);

  const colOrder = [...new Set(vm.fields.map((x) => x.col))];
  const nameOf = (i: Issue) => {
    if (i.name) return i.name;
    if (i.k) return `dòng ${i.n ?? "?"}`;
    const x = [...vm.fields, ...(vm.groups ?? []).flatMap((g) => g.fields)].find((y) => y.f === i.f);
    return x ? x.name ?? (typeof x.label === "string" ? x.label : noDot(i.msg)) : noDot(i.msg);
  };
  const places = [...new Map(shown.map((i) => [keyOf(i) || i.msg, i])).values()];
  const more = places.length - 4;
  const errShown = !!vm.err && !shown.some((i) => i.msg === vm.err);
  const drop = async () => {
    if (dirty && !(await askConfirm("Bỏ phần vừa nhập?", `${vm.what}: phần vừa gõ chưa được cất sẽ mất, form vẫn mở.`, { ok: "Bỏ thay đổi", danger: true }))) return;
    vm.discard!.run();
  };
  return (
    <div className={"vform m-form" + (vm.cls ? ` ${vm.cls}` : "")} ref={root} onBlur={left}>
      {vm.dialogs}
      <header className="vhead m-fh">
        <h2 className="vtype">{vm.name}</h2>
        {vm.no && <span className="vno">{vm.no}</span>}
        {vm.badge}
        {vm.state && <span className="m-dim">{vm.state}</span>}
        <div className="spacer" />
        {vm.tools}
        <button type="button" className="m-ib" aria-label="Đóng (Esc)" title="Đóng (Esc)" onClick={close}><Icon name="close" size={15} /></button>
      </header>
      <div className="vbody m-fb">
        {vm.compare && <Compare {...vm.compare} />}
        {vm.notices}
        {vm.top && <div className="tradebar m-ftop">{vm.top}</div>}
        {vm.fields.length > 0 && <div className={"m-za" + (vm.over ? " m-first" : "")}>
          {colOrder.map((c) => <div key={c} className={`m-col c${c}`}>{vm.fields.filter((x) => x.col === c).map((x) => <Field key={x.f} x={x} issue={byField.get(x.f)} />)}</div>)}
          <div className="vtotal m-ze">
            {vm.sum.rows?.map(([l, v]) => <div key={l} className="m-zrow"><span>{l}</span><span>{v}</span></div>)}
            <div className="vtotal-label">{vm.sum.label}</div>
            <div className="vtotal-num">{vm.sum.value}</div>
            {vm.sum.words && <div className="vtotal-sub m-words">{vm.sum.words}</div>}
            {vm.sum.sub && <div className="vtotal-sub">{vm.sum.sub}</div>}
          </div>
        </div>}
        {vm.above}
        {vm.groups && (
          <div className="m-groups">
            {vm.groups.map((g) => (
              <fieldset key={g.title} className="m-group m-za">
                <legend>{g.title}</legend>
                <div className="m-col c1">{g.fields.map((x) => <Field key={x.f} x={x} issue={byField.get(x.f)} />)}</div>
                {g.note && <p className="muted small">{g.note}</p>}
              </fieldset>
            ))}
          </div>
        )}
        {vm.tabs.length > 0 && <div className="vgridbox m-zb" onFocusCapture={vm.onGridFocus}>
          {vm.panes(vm.editing ? mark : NO_MARK)}
          {}
          <div className="vtabs m-stab">
            {vm.tabs.map((t) => <button key={t.id} type="button" className={"tab" + (t.id === vm.tab ? " active" : "")} aria-current={t.id === vm.tab ? "true" : undefined} title={t.title} onClick={() => vm.setTab(t.id)}>{t.label}{t.warn}{shown.some((i) => i.tab === t.id) && <span className="m-tabbad" title="Có ô cần sửa" aria-label="có ô cần sửa" />}</button>)}
          </div>
        </div>}
        {(vm.actions || vm.hint) && <div className="gridbtns">{vm.actions}{vm.hint && <span className="muted small m-hint">{vm.hint}</span>}</div>}
        {vm.below}
      </div>
      {errShown && <div className="vmsg" role="alert"><div className="alert err">{vm.err}{vm.errMore}</div></div>}
      <footer className="vfoot m-ff">
        <div className="vfoot-left">
          <button type="button" className="btn" onClick={close}>Đóng</button>
          {vm.editing && vm.discard && (dirty || vm.discard.idle) && <button type="button" className="btn ghost danger" disabled={vm.busy} onClick={() => void drop()}>{dirty ? "Bỏ thay đổi" : vm.discard.idle}</button>}
          {!vm.editing && vm.undo}
        </div>
        <div className="vfoot-right">
          {places.length > 0 && (
            <div className="m-bad">
              {tried > 0 && <span className="m-sr" role="alert" key={tried}>{(shown[0] as Issue).msg}</span>}
              <span>{places.length} chỗ cần sửa:</span>
              {places.slice(0, 4).map((i, n) => <span key={keyOf(i) + i.msg}><button type="button" title={i.msg} onClick={() => go(i)}>{nameOf(i)}</button>{n < Math.min(places.length, 4) - 1 ? "," : ""}</span>)}
              {more > 0 && <span>và {more} chỗ khác</span>}
            </div>
          )}
          {!places.length && vm.note && <span className="muted small">{vm.note}</span>}
          {vm.foot}
        </div>
      </footer>
    </div>
  );
}
