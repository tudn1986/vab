import * as gridPrefs from "../gridPrefs";
import { ColumnPick } from "../columnpick";
import { createPortal } from "react-dom";
import { createContext, isValidElement, useContext, useEffect, useId, useLayoutEffect, useRef, useState, type CSSProperties, type KeyboardEvent, type ReactNode, type RefObject } from "react";
import { moneyZ, parseAmountText } from "../format";
import { errText } from "../api";
import { exportTable } from "./Export";
import { nextSort, type ColKind, type GridCond, type SortKey } from "../listing";
import { condText, FILTER_HELP, FILTER_HINT, matchCell, parseFilter, toCond, type RowTest } from "../rowfilter";
import { linkKey, PaneCtx, useShortScreen } from "../a11y";
import { toast } from "./Toast";
import { LoadedCtx } from "./ReportHead";
import { FormulaDialog, FormulaScope, loadFormulas, saveFormulas } from "./FormulaCols";
import { AppCtx } from "../store";
import { useModern } from "../skin";
import { colLetter, evalFormula, parseFormula, type FormulaCol } from "../formula";

export function nodeText(n: unknown): string {
  if (n === null || n === undefined || typeof n === "boolean") return "";
  if (typeof n === "string" || typeof n === "number") return String(n);
  if (Array.isArray(n)) return n.map(nodeText).join("");
  if (isValidElement(n)) {
    const p = n.props as { children?: unknown; value?: unknown; title?: unknown };
    if (p.children !== undefined) return nodeText(p.children);
    if (typeof p.value === "string" || typeof p.value === "number") return String(p.value);
    return "";
  }
  return "";
}

function pageTitle() {
  if (typeof document === "undefined") return "Danh sách";
  const h = document.querySelector(".pagehead h1")?.textContent?.trim();
  const t = document.querySelector(".tabbar .tab.active")?.textContent?.trim();
  return [h, t].filter(Boolean).join(" - ") || "Danh sách";
}

export async function exportRows<T>(cols: Col<T>[], rows: T[], title: string, sumLabel?: string) {
  const text = (c: Col<T>, r: T) => (c.text ? c.text(r) : nodeText(c.render ? c.render(r) : (r as Record<string, unknown>)[c.key]));
  const body = rows.map((r) => ({ cells: cols.map((c) => text(c, r)) }));
  const sums = cols.some((c) => c.sum) ? [{ cells: cols.map((c, i) => (c.sum ? String(rows.reduce((s, r) => s + c.sum!(r), 0)) : i === 0 ? sumLabel ?? `Tổng (${rows.length} dòng)` : "")), strong: true }] : [];
  const file = title.toLowerCase().normalize("NFD").replace(/[\u0300-\u036f]/g, "").replace(/đ/g, "d").replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "") || "danh-sach";
  await exportTable({ title, form: "Danh sách", columns: cols.map((c) => ({ label: c.title, numeric: c.align === "right" || !!c.sum })), rows: [...body, ...sums] }, `${file}.xlsx`);
}

export const ReportExcel = createContext(false);

const XL_BOX = ".panel, .modalbody, .listpage, .page";
const xlOwner = new WeakMap<Element, object>();
function useXlHome(tbl: RefObject<HTMLTableElement | null>, on: boolean): Element | null {
  const me = useRef<object>({});
  const [home, setHome] = useState<Element | null>(null);
  useLayoutEffect(() => {
    if (!on || home?.isConnected) return;
    const box = tbl.current?.closest(XL_BOX);
    const free = (e: Element) => e.closest(XL_BOX) === box && !!(e.compareDocumentPosition(tbl.current!) & Node.DOCUMENT_POSITION_FOLLOWING) && (!xlOwner.get(e) || xlOwner.get(e) === me.current);
    const at = box ? [...box.querySelectorAll(".toolbar"), ...box.querySelectorAll(".panelhead")].find(free) ?? null : null;
    if (at) xlOwner.set(at, me.current);
    if (at !== home) setHome(at);
  });
  useEffect(() => { const k = me.current; return () => { if (home && xlOwner.get(home) === k) xlOwner.delete(home); }; }, [home]);
  return home;
}

const ROWS = "vab.rowopen";
const readRows = (): Record<string, string> => { try { return JSON.parse(sessionStorage.getItem(ROWS) || "{}") as Record<string, string>; } catch { return {}; } };
function rememberRow(key: string) {
  try {
    const rest = Object.entries(readRows()).filter(([h]) => h !== location.hash).slice(-29);
    sessionStorage.setItem(ROWS, JSON.stringify(Object.fromEntries([...rest, [location.hash, key]])));
  } catch {  }
}

export interface Col<T> {
  key: string;
  title: string;
  width?: number | string;
  align?: "left" | "right" | "center";
  render?: (r: T) => ReactNode;
  sum?: (r: T) => number;
  text?: (r: T) => string;
  noExport?: boolean;
  noSort?: boolean;
  running?: boolean;
  bookOrder?: boolean;
  field?: string;
  kind?: ColKind;
  line?: boolean;
  foot?: (rows: T[]) => ReactNode;
}

export function DataTable<T>({ cols: baseCols, rows, rowKey, onOpen: openRow, openCol, canOpen, openTitle, onSelect, loading, error, empty = "Không có dữ liệu", rowClass, checkable, sumLabel, checked: checkedIn, onCheck, exportTitle, exportAll, noExport, sortable, pinLast, footer, sortKeys, onSort, filtered, onFilterCol, pinCols, pinRight, density, filterRow, rowConds, onRowCond, grid }: {
  cols: Col<T>[];
  rows: T[];
  rowKey: (r: T, i: number) => string;
  onOpen?: (r: T) => void;
  openCol?: string;
  canOpen?: (r: T) => boolean;
  openTitle?: string | ((r: T) => string);
  onSelect?: (r: T) => void;
  loading?: boolean;
  error?: string;
  empty?: string;
  rowClass?: (r: T) => string;
  checkable?: boolean;
  sumLabel?: string;
  checked?: Set<string>;
  onCheck?: (s: Set<string>) => void;
  exportTitle?: string;
  exportAll?: () => Promise<T[]>;
  noExport?: boolean;
  sortable?: boolean;
  pinLast?: (r: T) => boolean;
  footer?: ReactNode;
  sortKeys?: SortKey[];
  onSort?: (s: SortKey[]) => void;
  filtered?: Set<string>;
  onFilterCol?: (c: Col<T>) => void;
  pinCols?: string[];
  pinRight?: string;
  density?: "compact" | "normal";
  filterRow?: boolean;
  rowConds?: GridCond[];
  onRowCond?: (field: string, c: GridCond | null) => void;
  grid?: { hideFilter?: boolean; onPeek?: (r: T) => void };
}) {
  const inReport = useContext(ReportExcel);
  const M = useModern();
  const user = useContext(AppCtx)?.me?.username ?? "";
  const loaded = useContext(LoadedCtx);
  useEffect(() => { if (!loading && !error) loaded?.(); }, [loaded, loading, error]);
  const short = useShortScreen();
  const pane = useContext(PaneCtx);
  const opens = (r: T) => !!openRow && (canOpen?.(r) ?? true);
  const onOpen = openRow && ((r: T, k: string) => { if (!opens(r)) return; rememberRow(k); openRow(r); });
  const fxScope = useContext(FormulaScope);
  const numeric = fxScope ? baseCols.filter((c) => c.sum || c.align === "right") : [];
  const fxKey = fxScope && numeric.length ? `${fxScope}:${numeric.map((c) => c.title).join("|")}` : "";
  const [fxDefs, setFxDefs] = useState<FormulaCol[]>(() => (fxKey ? loadFormulas(fxKey) : []));
  const [fxOf, setFxOf] = useState(fxKey);
  if (fxOf !== fxKey) { setFxOf(fxKey); setFxDefs(fxKey ? loadFormulas(fxKey) : []); }
  const [fxOpen, setFxOpen] = useState(false);
  const numOf = (c: Col<T>, r: T) => (c.sum ? c.sum(r) : parseAmountText(c.text ? c.text(r) : nodeText(c.render ? c.render(r) : (r as Record<string, unknown>)[c.key])).n);
  const fxFmt = (v: number | null, pct?: boolean) => (v === null ? "" : pct ? `${v.toLocaleString("vi-VN", { maximumFractionDigits: 1, minimumFractionDigits: 1 })}%` : moneyZ(Math.round(v)));
  const fxCols: Col<T>[] = fxKey ? fxDefs.flatMap((d, i) => {
    const pr = parseFormula(d.expr);
    if ("error" in pr) return [];
    const vals = (r: T) => Object.fromEntries(numeric.map((c, j) => [colLetter(j), numOf(c, r)]));
    const one = (r: T) => fxFmt(evalFormula(pr.ast, vals(r)), d.percent);
    return [{
      key: `fx:${i}`, title: d.name, align: "right" as const, width: 120, render: one, text: one,
      foot: (rs: T[]) => (numeric.every((c) => c.sum) ? fxFmt(evalFormula(pr.ast, Object.fromEntries(numeric.map((c, j) => [colLetter(j), rs.reduce((t, r) => t + c.sum!(r), 0)]))), d.percent) : ""),
    }];
  }) : [];
  const allCols = fxCols.length ? [...baseCols, ...fxCols] : baseCols;
  const [xl, setXl] = useState(false);
  const doExport = async () => {
    setXl(true);
    try {
      const all = exportAll ? await exportAll() : fActive ? shown : rows;
      await exportRows(allCols.filter((c) => !c.noExport), all, exportTitle ?? pageTitle(), exportAll ? undefined : sumLabel);
    } catch (e) {
      toast(errText(e), "err");
    } finally {
      setXl(false);
    }
  };
  const [sel, setSel] = useState<string | null>(null);
  const [inner, setInner] = useState<Set<string>>(new Set());
  const [sort, setSort] = useState<{ key: string; dir: 1 | -1 } | null>(null);
  const tbl = useRef<HTMLTableElement>(null);
  const headRow = useRef<HTMLTableRowElement>(null);
  const [headH, setHeadH] = useState(0);
  useLayoutEffect(() => { const h = headRow.current?.offsetHeight ?? 0; if (h && h !== headH) setHeadH(h); });
  const [draft, setDraft] = useState<Record<string, string>>({});
  const [bad, setBad] = useState<Record<string, boolean>>({});
  const timers = useRef<Record<string, ReturnType<typeof setTimeout>>>({});
  useEffect(() => () => { Object.values(timers.current).forEach(clearTimeout); }, []);
  const applySrv = (c: Col<T>, text: string) => {
    clearTimeout(timers.current[c.key]);
    if (!c.field || !c.kind || !onRowCond) return;
    const cond = toCond(c.field, c.kind, text);
    if (cond === "bad") { setBad((b) => ({ ...b, [c.key]: true })); return; }
    setBad((b) => ({ ...b, [c.key]: false }));
    setDraft((d) => { const n = { ...d }; delete n[c.key]; return n; });
    const cur = (rowConds ?? []).find((x) => x.field === c.field);
    if (JSON.stringify(cur ?? null) !== JSON.stringify(cond)) onRowCond(c.field, cond);
  };
  const checked = checkedIn ?? inner;
  const setChecked = onCheck ?? setInner;
  const server = !!onSort;
  const canSort = !server && (sortable ?? (!exportAll && !rowClass)) && rows.length > 1;
  const srvFilter = !!onRowCond;
  const [flt, setFlt] = useState<Record<string, string>>({});
  const local = !srvFilter && !exportAll && (filterRow ?? (!noExport || inReport));
  const cellText = (c: Col<T>, r: T) => (c.text ? c.text(r) : nodeText(c.render ? c.render(r) : (r as Record<string, unknown>)[c.key]));
  const kindOf = (c: Col<T>): ColKind => {
    if (c.kind) return c.kind === "category" && !srvFilter ? "text" : c.kind;
    if (c.sum || c.align === "right") return "amount";
    const sample = rows.slice(0, 20).map((r) => cellText(c, r).trim()).filter(Boolean);
    return sample.length > 0 && sample.every((t) => /^\d{2}\/\d{2}\/\d{4}/.test(t)) ? "date" : "text";
  };
  const tests: [Col<T>, RowTest][] = local ? allCols.flatMap((c) => {
    const t = flt[c.key] ? parseFilter(kindOf(c), flt[c.key]) : null;
    return t && t !== "bad" ? [[c, t] as [Col<T>, RowTest]] : [];
  }) : [];
  const fActive = tests.length > 0;
  const pass = (r: T) => tests.every(([c, t]) => matchCell(t, cellText(c, r), c.sum ? c.sum(r) : undefined));
  const seen = new Map<string, number>();
  const all0 = rows.map((r, i) => {
    const k0 = rowKey(r, i);
    const n = seen.get(k0) ?? 0;
    seen.set(k0, n + 1);
    return { r, k: n ? `${k0}#${n}` : k0 };
  });
  const items0 = fActive ? all0.filter((x) => pass(x.r)) : all0;
  const shown = fActive ? items0.map((x) => x.r) : rows;
  const pickCols = useContext(ColumnPick);
  const listy = (!!M || !!pickCols) && (!noExport || inReport || !!grid);
  const pk = listy ? gridPrefs.prefKey(user, allCols.map((c) => c.title)) : "";
  const [pref, setPref] = useState(() => (pk ? gridPrefs.loadPref(pk) : { hide: [], w: {} } as gridPrefs.GridPref));
  const [prefOf, setPrefOf] = useState(pk);
  if (prefOf !== pk) { setPrefOf(pk); setPref(pk ? gridPrefs.loadPref(pk) : { hide: [], w: {} }); }
  const keepPref = (p: typeof pref) => { setPref(p); if (pk) gridPrefs.savePref(pk, p); };
  const [mFilter, setMFilter] = useState(() => !!M && gridPrefs.filterOn());
  const chooseCols = () => ({
    cols: allCols.filter((c) => c.title).map((c) => ({ key: c.key, title: c.title, on: !tucked.has(c.key), must: mustCol(c, allCols.indexOf(c)) })),
    toggle: (k: string) => keepPref({ ...pref, hide: pref.hide.includes(k) ? pref.hide.filter((x) => x !== k) : [...pref.hide, k] }),
    reset: () => keepPref({ ...pref, hide: [], w: {} }),
  });
  useEffect(() => { if (!pickCols || !listy || grid) return; pickCols.set(chooseCols()); return () => pickCols.set(null); }, [pickCols, listy, pk, pref]); // eslint-disable-line react-hooks/exhaustive-deps
  const mustCol = (c: Col<T>, i: number) => i === 0 || c.key === openCol || !c.title;
  const tucked = new Set(listy && !grid ? allCols.filter((c, i) => !mustCol(c, i) && pref.hide.includes(c.key)).map((c) => c.key) : []);
  const wide = (c: Col<T>): CSSProperties => (listy && pref.w[c.key] ? { width: pref.w[c.key], minWidth: pref.w[c.key], maxWidth: pref.w[c.key] } : {});
  const mcls = (c: Col<T>) => (tucked.has(c.key) ? " m-colhide" : "") + (listy && pref.w[c.key] ? " m-cut" : "");
  const showRow = grid?.hideFilter || (M && local && !mFilter && !Object.values(flt).some(Boolean)) ? false : srvFilter || (local && (rows.length > 1 || Object.values(flt).some(Boolean)));
  const sortedCol = canSort && sort ? allCols.find((c) => c.key === sort.key) : undefined;
  const offBook = !!sortedCol && !(sortedCol.bookOrder && sort?.dir === 1);
  const hidden = offBook || fActive ? allCols.filter((c) => c.running) : [];
  const cols = hidden.length ? allCols.filter((c) => !c.running) : allCols;
  const hasSum = cols.some((c) => c.sum);
  const cellNode = (c: Col<T>, r: T): ReactNode => (c.render ? c.render(r) : String((r as Record<string, unknown>)[c.key] ?? ""));

  let items = items0;
  const sc = sortedCol;
  if (sc && sort) {
    const val = (r: T): number | string => {
      if (sc.sum) return sc.sum(r);
      const t = (sc.text ? sc.text(r) : nodeText(cellNode(sc, r))).trim();
      const d = /^(\d{2})\/(\d{2})\/(\d{4})$/.exec(t);
      if (d) return `${d[3]}${d[2]}${d[1]}`;
      if (sc.align === "right") return parseAmountText(t).n;
      return t.toLocaleLowerCase("vi");
    };
    const vs = new Map(items.map((x) => [x.k, val(x.r)]));
    items = [...items].sort((a, b) => {
      const x = vs.get(a.k)!, y = vs.get(b.k)!;
      return (typeof x === "number" && typeof y === "number" ? x - y : String(x).localeCompare(String(y), "vi", { numeric: true })) * sort.dir;
    });
  }
  if (pinLast) items = [...items.filter((x) => !pinLast(x.r)), ...items.filter((x) => pinLast(x.r))];
  const toggle = (k: string) => {
    const n = new Set(checked);
    if (n.has(k)) n.delete(k); else n.add(k);
    setChecked(n);
  };
  const move = (d: number, span = false) => {
    if (!items.length) return;
    const i = items.findIndex((x) => x.k === sel);
    const n = Math.max(0, Math.min(items.length - 1, i < 0 ? (d > 0 ? 0 : items.length - 1) : i + d));
    if (span && checkable) { const c = new Set(checked); if (i >= 0) c.add(items[i].k); c.add(items[n].k); setChecked(c); }
    setSel(items[n].k);
    onSelect?.(items[n].r);
    tbl.current?.tBodies[0]?.rows[n]?.scrollIntoView?.({ block: "nearest" });
  };
  const keyNav = !!onOpen || !!checkable;
  const gridId = useId();
  const rowId = (k: string) => `${gridId}-${k}`;
  const restored = useRef("");
  useEffect(() => {
    if (!openRow || !items.length || pane?.active === false || restored.current === location.hash) return;
    restored.current = location.hash;
    const k = readRows()[location.hash];
    const i = k === undefined ? -1 : items.findIndex((x) => x.k === k);
    if (sel !== null || i < 0) return;
    setSel(items[i].k);
    tbl.current?.tBodies[0]?.rows[i]?.scrollIntoView?.({ block: "nearest" });
    if (document.activeElement === document.body) tbl.current?.focus({ preventScroll: true });
  });
  const onKey = (e: KeyboardEvent<HTMLTableElement>) => {
    if (e.target !== e.currentTarget) return;
    if (grid) {
      if (e.shiftKey && (e.key === "ArrowDown" || e.key === "ArrowUp")) { e.preventDefault(); move(e.key === "ArrowDown" ? 1 : -1, true); return; }
      if (e.key === "PageDown" || e.key === "PageUp") { e.preventDefault(); move(e.key === "PageDown" ? 10 : -10); return; }
      if (e.shiftKey && e.key === "Enter" && grid.onPeek) { const it = items.find((x) => x.k === sel); if (it) { e.preventDefault(); grid.onPeek(it.r); } return; }
      if ((e.shiftKey && e.key === "F10") || e.key === "ContextMenu") { const b = tbl.current?.querySelector<HTMLElement>("tbody tr.sel .rowmenu > button"); if (b) { e.preventDefault(); b.click(); } return; }
    }
    if (e.key === "ArrowDown") { e.preventDefault(); move(1); }
    else if (e.key === "ArrowUp") { e.preventDefault(); move(-1); }
    else if (e.key === "Home") { e.preventDefault(); move(-items.length); }
    else if (e.key === "End") { e.preventDefault(); move(items.length); }
    else if (e.key === "Enter" && onOpen) { const it = items.find((x) => x.k === sel); if (it) { e.preventDefault(); onOpen(it.r, it.k); } }
    else if (e.key === " " && checkable && sel) { e.preventDefault(); toggle(sel); }
  };
  const clickSort = (c: Col<T>) =>
    setSort((s) => (s && s.key === c.key ? (s.dir === 1 ? { key: c.key, dir: -1 } : null) : { key: c.key, dir: 1 }));
  const [pinW, setPinW] = useState<number[]>([]);
  useLayoutEffect(() => {
    if (!pinCols?.length) return;
    const read = () => { const w = [...(headRow.current?.cells ?? [])].map((x) => x.getBoundingClientRect().width); setPinW((o) => (o.length === w.length && o.every((v, i) => Math.abs(v - w[i]) < 0.5) ? o : w)); };
    read();
    window.addEventListener("resize", read);
    return () => window.removeEventListener("resize", read);
  });
  const pinBox: CSSProperties | undefined = checkable && pinCols?.length ? { position: "sticky", left: 0, zIndex: 1 } : undefined;
  const pinned = (k: string) => (pinCols ?? []).includes(k) || pinRight === k;
  const pinStyle = (k: string, head = false): CSSProperties => {
    if (pinRight === k) return { position: "sticky", right: 0, zIndex: head ? 3 : 1 };
    if (!(pinCols ?? []).includes(k)) return {};
    let left = checkable ? pinW[0] || 34 : 0, i = checkable ? 1 : 0;
    for (const c of cols) {
      if (c.key === k) break;
      if ((pinCols ?? []).includes(c.key)) left += pinW[i] || (typeof c.width === "number" ? c.width : 120);
      i++;
    }
    return { position: "sticky", left, zIndex: head ? 3 : 1 };
  };
  const wantXl = !noExport && !inReport;
  const tools = !!M && listy && !grid;
  const [tagged, setTagged] = useState(false);
  useEffect(() => { if (tools) { const t = !!tbl.current?.querySelector("tbody a[data-vno]") && !tbl.current.closest(".modal, .m-over") && !!tbl.current.closest(".m-peekarea"); if (t !== tagged) setTagged(t); } });
  const home = useXlHome(tbl, wantXl || tools);
  const xlButtons = (wantXl || tools) && (
    <span className="xlhome noprint">
      {tools && M && <M.GridTools filter={local && (rows.length > 1 || fActive) ? { on: mFilter, active: fActive, flip: () => { setMFilter(!mFilter); gridPrefs.setFilterOn(!mFilter); if (mFilter) setFlt({}); } } : undefined}
        {...chooseCols()}
        views={{
          names: (pref.views ?? []).map((v) => v.name),
          apply: (n) => { const v = pref.views?.find((x) => x.name === n); if (!v) return; keepPref({ ...pref, hide: v.hide, w: v.w }); setFlt(v.flt ?? {}); if (Object.keys(v.flt ?? {}).length) setMFilter(true); },
          save: (n) => keepPref({ ...pref, views: [...(pref.views ?? []).filter((v) => v.name !== n), { name: n, hide: pref.hide, w: pref.w, ...(Object.values(flt).some(Boolean) ? { flt } : {}) }].slice(-10) }),
          remove: (n) => keepPref({ ...pref, views: (pref.views ?? []).filter((v) => v.name !== n) }),
        }} peek={tagged ? () => tbl.current?.dispatchEvent(new CustomEvent("vab-peek", { bubbles: true })) : undefined} changed={pref.hide.length > 0 || Object.keys(pref.w).length > 0} />}
      {local && fActive && <button type="button" className="btn small" title="Bỏ mọi điều kiện ở hàng lọc" onClick={() => setFlt({})}>Bỏ lọc</button>}
      {wantXl && <button type="button" className="btn small gridxl" disabled={xl || loading || !rows.length} title="Xuất Excel danh sách đang xem" onClick={() => void doExport()}>{xl ? "Đang xuất…" : "Excel"}</button>}
    </span>
  );
  const span = cols.length + (checkable ? 1 : 0);
  return (
    <div className={"gridwrap" + (loading ? " loading" : "") + (cols.length >= 8 ? " wide" : "")} aria-busy={loading || undefined}>
      {xlButtons && (home ? createPortal(xlButtons, home) : <div className="xlbar">{xlButtons}</div>)}
      {fxKey && (
        <div className="fxbar noprint">
          <button type="button" className="btn small" onClick={() => setFxOpen(true)} title="Thêm cột tính từ các cột số của bảng">Cột công thức{fxDefs.length ? ` (${fxDefs.length})` : ""}</button>
          {fxOpen && <FormulaDialog numeric={numeric.map((c) => c.title)} defs={fxDefs} onClose={() => setFxOpen(false)} onChange={(d) => { setFxDefs(d); saveFormulas(fxKey, d); }} />}
        </div>
      )}
      {hidden.length > 0 && offBook && (
        <div className="sortnote noprint" role="status">
          Đang sắp theo {sortedCol?.title}: ẩn cột {hidden.map((c) => c.title).join(", ")} vì số dư lũy kế chỉ đúng theo thứ tự sổ.
          <button type="button" className="btn small" onClick={() => setSort(null)}>Về thứ tự sổ</button>
        </div>
      )}
      {hidden.length > 0 && !offBook && fActive && (
        <div className="sortnote noprint" role="status">
          Đang lọc: ẩn cột {hidden.map((c) => c.title).join(", ")} vì số dư lũy kế chỉ đúng khi xem đủ các dòng.
          <button type="button" className="btn small" onClick={() => setFlt({})}>Bỏ lọc</button>
        </div>
      )}
      <table className={"grid" + ((density ?? (short ? "compact" : "normal")) === "compact" ? " dense" : "")} ref={tbl} tabIndex={keyNav ? 0 : undefined} onKeyDown={keyNav ? onKey : undefined}
        role={grid || (listy && keyNav) ? "grid" : undefined} aria-activedescendant={(grid || (listy && keyNav)) && sel !== null ? rowId(sel) : undefined}
        aria-label={keyNav ? "Danh sách: mũi tên để chọn dòng, Enter để mở" : undefined}>
        <thead>
          <tr ref={headRow}>
            {checkable && <th style={{ width: 34, ...(pinBox && { ...pinBox, zIndex: 3 }) }} className={"center" + (pinBox ? " pinned" : "")}><input type="checkbox" aria-label="Chọn tất cả" checked={rows.length > 0 && items.every((x) => checked.has(x.k))} onChange={(e) => setChecked(e.target.checked ? new Set(items.map((x) => x.k)) : new Set())} /></th>}
            {cols.map((c) => {
              const sk = server && c.field ? (sortKeys ?? []).findIndex(([k]) => k === c.field) : -1;
              const can = server ? !!c.field && !c.noSort : canSort && !c.noSort && !!c.title;
              const dir = server ? (sk >= 0 ? ((sortKeys ?? [])[sk][1] ? 1 : -1) : 0) : sort && sort.key === c.key ? sort.dir : 0;
              const multi = server && (sortKeys?.length ?? 0) > 1 && sk >= 0;
              const click = (e: { shiftKey: boolean }) => (server ? onSort!(nextSort(sortKeys ?? [], c.field!, e.shiftKey)) : clickSort(c));
              const mark = <span className="sortmark" aria-hidden="true">{dir === 1 ? "▲" : dir === -1 ? "▼" : ""}{multi ? sk + 1 : ""}</span>;
              return (
                <th key={c.key} style={{ width: c.width, textAlign: c.align ?? "left", ...wide(c), ...pinStyle(c.key, true) }} className={(can ? "sortable" : "") + (c.align === "right" ? " numhd" : "") + (pinned(c.key) ? " pinned" : "") + mcls(c)}
                  aria-sort={(!server || sk === 0) && dir === 1 ? "ascending" : (!server || sk === 0) && dir === -1 ? "descending" : undefined}>
                  {can ? (
                    <button type="button" className="sorthd" onClick={click}
                      title={(dir === 0 ? "Sắp tăng dần" : dir === 1 ? "Sắp giảm dần" : "Về thứ tự mặc định") + (server ? ". Giữ Shift để thêm cấp sắp xếp" : "")}>
                      {c.align === "right" && mark}{c.title}{c.align !== "right" && mark}
                    </button>
                  ) : c.title}
                  {onFilterCol && c.field && c.kind && (
                    <button type="button" className={"funnel" + (filtered?.has(c.field) ? " on" : "")} aria-label={`Lọc cột ${c.title}`} title={`Lọc cột ${c.title}`} onClick={() => onFilterCol(c)}>
                      <svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true"><path d="M1 2h10L7 6.5V10L5 11V6.5z" fill="currentColor" /></svg>
                    </button>
                  )}
                  {listy && M && c.title && <M.Grip title={c.title} set={(w) => { const n = { ...pref.w }; if (w) n[c.key] = w; else delete n[c.key]; keepPref({ ...pref, w: n }); }} />}
                </th>
              );
            })}
          </tr>
          {showRow && (
            <tr className="filterrow noprint" data-noguard>
              {checkable && <th style={{ top: headH, ...(pinBox && { ...pinBox, zIndex: 3 }) }} className={pinBox && "pinned"} />}
              {cols.map((c) => {
                const st: CSSProperties = { ...pinStyle(c.key, true), top: headH };
                const kind = srvFilter ? c.kind : kindOf(c);
                const ok = srvFilter ? !!c.field && !!c.kind : !!c.title && !c.noExport;
                if (!ok || !kind) return <th key={c.key} style={st} className={((pinned(c.key) ? "pinned" : "") + mcls(c)).trim() || undefined} />;
                const sk = server && c.field ? (sortKeys ?? []).findIndex(([k]) => k === c.field) : -1;
                const can = server ? !!c.field && !c.noSort : canSort && !c.noSort;
                const dir = server ? (sk >= 0 ? ((sortKeys ?? [])[sk][1] ? 1 : -1) : 0) : sort && sort.key === c.key ? sort.dir : 0;
                const sortBtn = can && (
                  <button type="button" className={"fsort" + (dir ? " on" : "")} aria-label={`Sắp xếp: ${dir === 0 ? "tăng dần" : dir === 1 ? "giảm dần" : "bỏ sắp xếp"}`}
                    title={`${dir === 0 ? "Sắp tăng dần" : dir === 1 ? "Sắp giảm dần" : "Về thứ tự mặc định"} theo ${c.title}`}
                    onClick={(e) => (server ? onSort!(nextSort(sortKeys ?? [], c.field!, e.shiftKey)) : clickSort(c))}>{dir === 1 ? "▲" : dir === -1 ? "▼" : "⇅"}</button>
                );
                const cond = srvFilter ? (rowConds ?? []).find((x) => x.field === c.field) : undefined;
                if (srvFilter && kind === "category") {
                  const opts = new Map<string, string>();
                  for (const r of rows) {
                    const raw = (r as Record<string, unknown>)[c.field!];
                    if (raw !== null && raw !== undefined && raw !== "") opts.set(String(raw), cellText(c, r) || String(raw));
                  }
                  const vals = Array.isArray(cond?.value) ? cond!.value.map(String) : cond?.value !== undefined ? [String(cond.value)] : [];
                  const one = cond?.op === "in" && vals.length === 1 ? vals[0] : "";
                  if (one && !opts.has(one)) opts.set(one, one);
                  const many = !!cond && !one;
                  return (
                    <th key={c.key} style={st} className={((pinned(c.key) ? "pinned" : "") + mcls(c)).trim() || undefined}>
                      <div className="fcellwrap">
                        <select className="fcell" aria-label={`Lọc theo ${c.title}`} value={many ? "*" : one}
                          onChange={(e) => onRowCond!(c.field!, e.target.value ? { field: c.field!, op: "in", value: [e.target.value] } : null)}>
                          <option value="">{FILTER_HINT.category}</option>
                          {many && <option value="*" disabled>{condText(cond)}</option>}
                          {[...opts].sort((a, b) => a[1].localeCompare(b[1], "vi")).map(([v, l]) => <option key={v} value={v}>{l}</option>)}
                        </select>
                        {sortBtn}
                      </div>
                    </th>
                  );
                }
                const value = srvFilter ? (draft[c.key] ?? condText(cond)) : (flt[c.key] ?? "");
                const invalid = srvFilter ? !!bad[c.key] : !!flt[c.key] && parseFilter(kind, flt[c.key]) === "bad";
                const set = (v: string) => {
                  if (!srvFilter) { setFlt((f) => ({ ...f, [c.key]: v })); return; }
                  setDraft((d) => ({ ...d, [c.key]: v }));
                  clearTimeout(timers.current[c.key]);
                  timers.current[c.key] = setTimeout(() => applySrv(c, v), 800);
                };
                return (
                  <th key={c.key} style={st} className={((pinned(c.key) ? "pinned" : "") + mcls(c)).trim() || undefined}>
                    <div className="fcellwrap">
                      <input type="text" className={"fcell" + (value ? " on" : "")} aria-label={`Lọc theo ${c.title}`} aria-invalid={invalid || undefined}
                        placeholder={FILTER_HINT[kind]} title={FILTER_HELP[kind]} value={value} inputMode={kind === "amount" ? "decimal" : undefined}
                        onChange={(e) => set(e.target.value)}
                        onBlur={srvFilter && draft[c.key] !== undefined ? () => applySrv(c, draft[c.key]) : undefined}
                        onKeyDown={(e) => {
                          if (e.key === "Enter" && srvFilter) { e.preventDefault(); applySrv(c, value); }
                          else if (e.key === "Escape" && value) { e.preventDefault(); e.stopPropagation(); if (srvFilter) applySrv(c, ""); else set(""); }
                        }} />
                      {sortBtn}
                    </div>
                  </th>
                );
              })}
            </tr>
          )}
        </thead>
        <tbody>
          {items.map(({ r, k }) => (
            <tr
              key={k}
              className={(sel === k ? "sel " : "") + ((openCol || canOpen) && opens(r) ? "openable " : "") + (rowClass?.(r) ?? "") + (pinLast?.(r) ? " pinned" : "")}
              aria-selected={keyNav ? sel === k : undefined}
              id={grid || (listy && keyNav) ? rowId(k) : undefined}
              onClick={() => { setSel(k); onSelect?.(r); }}
              onContextMenu={grid ? (e) => { const b = e.currentTarget.querySelector<HTMLElement>(".rowmenu > button"); if (b) { e.preventDefault(); setSel(k); onSelect?.(r); b.click(); } } : undefined}
              onDoubleClick={(e) => { if (!(e.target as HTMLElement).closest?.("a,button,input,select")) onOpen?.(r, k); }}
            >
              {checkable && (
                <td className={"center" + (pinBox ? " pinned" : "")} style={pinBox} onClick={(e) => e.stopPropagation()}>
                  <input type="checkbox" aria-label="Chọn dòng" checked={checked.has(k)} onChange={() => toggle(k)} />
                </td>
              )}
              {cols.map((c) => {
                const raw = cellNode(c, r);
                const node = c.key === openCol && onOpen && opens(r)
                  ? <a className="link opencell" role="button" tabIndex={0} onKeyDown={linkKey} title={typeof openTitle === "function" ? openTitle(r) : openTitle ?? "Xem chi tiết"} onClick={(e) => { e.preventDefault(); onOpen(r, k); }}>{raw || "Xem"}</a>
                  : raw;
                const t = typeof node === "string" ? node : c.align === "right" ? "" : nodeText(node);
                return <td key={c.key} style={{ textAlign: c.align ?? "left", ...wide(c), ...pinStyle(c.key) }} className={((pinned(c.key) ? "pinned" : "") + mcls(c)).trim() || undefined} title={t.length > 30 ? t : undefined}>{node}</td>;
              })}
            </tr>
          ))}
          {!loading && !error && rows.length === 0 && (
            <tr className="emptyrow"><td colSpan={span}>{empty}</td></tr>
          )}
          {!loading && !error && rows.length > 0 && fActive && shown.length === 0 && (
            <tr className="emptyrow"><td colSpan={span}>Không có dòng khớp hàng lọc. <button type="button" className="btn small" onClick={() => setFlt({})}>Bỏ lọc</button></td></tr>
          )}
        </tbody>
        {footer !== undefined && !fActive && rows.length > 0 ? (
          <tfoot>
            <tr><td colSpan={span}>{footer}</td></tr>
          </tfoot>
        ) : (hasSum || (fActive && footer !== undefined)) && shown.length > 0 && (
          <tfoot>
            <tr>
              {checkable && <td />}
              {cols.map((c, i) => (
                <td key={c.key} style={{ textAlign: c.align ?? "left" }} className={mcls(c).trim() || undefined}>
                  {c.sum ? moneyZ(shown.filter((r) => !pinLast?.(r)).reduce((s, r) => s + c.sum!(r), 0)) : c.foot ? c.foot(shown.filter((r) => !pinLast?.(r))) : i === 0 ? (fActive ? `Cộng phần đang lọc (${shown.length}/${rows.length} dòng)` : sumLabel ?? `Tổng (${rows.length} dòng)`) : ""}
                </td>
              ))}
            </tr>
          </tfoot>
        )}
      </table>
      {loading && rows.length === 0 && <div className="gridnote">Đang tải…</div>}
      {error && <div className="gridnote err">{error}</div>}
    </div>
  );
}
