import { RowMenu, type RowAction } from "./RowMenu";
import { VOUCHER_TYPES } from "../store";
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { api, ApiError, errText } from "../api";
import { useDismiss, linkKey, useShortScreen } from "../a11y";
import { useReportParams } from "../drill";
import { moneyZ, RANGE_LABEL } from "../format";
import type { GridColDef, GridRow } from "../gridcols";
import {
  condLabel, foldVi, listStateOf, NO_VALUE, OPS, parseContent, sameRange, setWorkingRange, sortParam, viewDiffers, workingRange,
  type GridCond, type GridPage, type SortKey, type SysTemplate, type ViewContent, type ViewTemplate,
} from "../listing";
import { useApp, useLoad } from "../store";
import { modern } from "../skin";
import { askConfirm } from "./Ask";
import { DataTable, type Col } from "./DataTable";
import { exportTable } from "./Export";
import { Icon } from "./Icons";
import { Modal } from "./Modal";
import { Pager } from "./Pager";
import { RangeBar, type Range } from "./RangeBar";
import { toast } from "./Toast";

export type LegacyLoad = (q: { from: string; to: string; status: string; q: string }, page: number, size: number) => Promise<{ rows: GridRow[]; total: number }>;

export interface ListFrameProps {
  screen: string;
  endpoint: string;
  base: Record<string, string>;
  catalog: GridColDef[];
  systems: SysTemplate[];
  tabs: [string, string][];
  defaultTab?: string;
  onOpen: (r: GridRow) => void;
  actions?: ReactNode;
  bulk?: (picked: GridRow[], done: () => void) => ReactNode;
  totals: "cash" | "sums";
  search: string;
  empty: string;
  notice?: ReactNode;
  children?: ReactNode;
  legacy?: LegacyLoad;
  rowMenu?: (r: GridRow, done: () => void) => RowAction[];
}

const canShare = (me: { is_admin: boolean; grants?: { function: string; actions: number }[] }) =>
  me.is_admin || !!me.grants?.some((g) => g.function === "view_templates" && (g.actions & 4) !== 0);

const SESSION = (screen: string) => `vab.view.${screen}`;
function sessionView(screen: string): { tpl: string; view: ViewContent } | null {
  try { return JSON.parse(sessionStorage.getItem(SESSION(screen)) || "null"); } catch { return null; }
}
function keepView(screen: string, tpl: string, view: ViewContent) {
  try { sessionStorage.setItem(SESSION(screen), JSON.stringify({ tpl, view })); } catch {  }
}

export interface ListGrid {  hide?: string[]; onSelect?: (r: GridRow) => void; grid?: { hideFilter?: boolean; onPeek?: (r: GridRow) => void } }

type Picked = { key: string; name: string; content: ViewContent; saved?: ViewTemplate };

export function ListFrame(p: ListFrameProps) {
  const { me } = useApp();
  const [params, setParams] = useReportParams(p.screen);
  const ls = listStateOf(params);
  const st = params.st === undefined ? p.defaultTab ?? "" : params.st === "all" ? "" : params.st;
  const share = canShare(me);

  const tpls = useLoad(() => api.get<ViewTemplate[]>("/view-templates", { screen: p.screen }).catch(() => [] as ViewTemplate[]), [p.screen]);
  const [defKey, setDefKey] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    api.get<{ key: string }>("/view-templates/default", { screen: p.screen }).then((d) => live && setDefKey(d.key || ""), () => live && setDefKey(""));
    return () => { live = false; };
  }, [p.screen]);
  const all: Picked[] = useMemo(() => [
    ...p.systems.map((s) => ({ key: `sys:${s.key}`, name: s.name, content: s.content })),
    ...(tpls.data ?? []).map((t) => ({ key: `id:${t.id}`, name: t.name, content: parseContent(t.content) ?? p.systems[0].content, saved: t })),
  ], [p.systems, tpls.data]);
  const wantKey = ls.tpl || sessionView(p.screen)?.tpl || defKey || `sys:${p.systems[0].key}`;
  const cur: Picked = all.find((x) => x.key === wantKey) ?? all[0];
  const [view, setViewState] = useState<ViewContent>(() => {
    const s = sessionView(p.screen);
    return s && s.tpl === wantKey ? s.view : cur.content;
  });
  const [viewOf, setViewOf] = useState(cur.key);
  useEffect(() => {
    if (viewOf === cur.key) return;
    const s = sessionView(p.screen);
    setViewState(s && s.tpl === cur.key ? s.view : cur.content);
    setViewOf(cur.key);
  }, [cur.key, cur.content, viewOf, p.screen]);
  const setView = (v: ViewContent) => { setViewState(v); keepView(p.screen, cur.key, v); };
  const grain = view.grain ?? "voucher";

  const applyTemplate = (x: Picked) => {
    setViewState(x.content);
    setViewOf(x.key);
    keepView(p.screen, x.key, x.content);
    setParams({ tpl: x.key, sort: sortParam(x.content.sort ?? []), f: x.content.f?.length ? JSON.stringify(x.content.f) : "", st: x.content.st ?? "", page: "" });
  };

  const [wr, setWr] = useState<Range>(() => workingRange());
  const own: Range | null = params.from && params.to ? { key: (params.rk as Range["key"]) || "custom", from: params.from, to: params.to } : null;
  const range = own ?? wr;
  const setRange = (r: Range) => { setWorkingRange(r); setWr(r); setParams({ from: "", to: "", rk: "", page: "" }); };

  const [q, setQ] = useState(ls.q);
  const [qa, setQa] = useState(ls.q.trim());
  useEffect(() => {
    const t = setTimeout(() => { setQa(q.trim()); if (q.trim() !== ls.q) setParams({ q: q.trim(), page: "" }); }, 300);
    return () => clearTimeout(t);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [q]);
  const conds = ls.f;
  const setConds = (f: GridCond[]) => setParams({ f: f.length ? JSON.stringify(f) : "", page: "" });
  const setSort = (s: SortKey[]) => setParams({ sort: sortParam(s), page: "" });
  const setTab = (k: string) => setParams({ st: k === (p.defaultTab ?? "") ? "" : k || "all", page: "" });
  const page = ls.page, size = ls.size;
  const query = {
    ...p.base, from: range.from, to: range.to, status: st, q: qa,
    sort: ls.sort.length ? sortParam(ls.sort) : undefined,
    filter: conds.length ? JSON.stringify(conds) : undefined,
    grain: grain === "line" ? "line" : undefined,
  };
  const key = JSON.stringify(query);
  const [legacyMode, setLegacyMode] = useState(false);
  const load = async (pg: number, n: number): Promise<GridPage<GridRow> & { partial?: boolean }> => {
    if (!legacyMode || !p.legacy) {
      try {
        return await api.get<GridPage<GridRow>>(p.endpoint, { ...query, limit: n, offset: pg * n });
      } catch (e) {
        if (!(e instanceof ApiError && (e.status === 404 || e.status === 400) && p.legacy)) throw e;
        const old = await api.get("/view-templates/default", { screen: p.screen }).then(() => false, (x: unknown) => x instanceof ApiError && x.status === 404);
        if (!old) throw e;
        setLegacyMode(true);
      }
    }
    const r = await p.legacy!({ from: range.from, to: range.to, status: st, q: qa }, pg, n);
    return { rows: r.rows, total: r.total, vouchers: r.total, lines: 0, totals: pageSums(r.rows), status_counts: {}, partial: true };
  };
  const { data, error, loading, reload } = useLoad(() => load(page, size), [key, page, size, legacyMode]);
  const rows = data?.rows ?? [];
  const rowKey = (r: GridRow) => (grain === "line" ? `${r.id}:${String(r.line_no ?? "")}` : r.id);

  const [checked, setChecked] = useState<Set<string>>(new Set());
  const [allPicked, setAllPicked] = useState<GridRow[] | null>(null);
  useEffect(() => { setChecked(new Set()); setAllPicked(null); }, [key, page, size]);
  const picked: GridRow[] = allPicked ?? uniq(rows.filter((r) => checked.has(rowKey(r))));
  const picking = checked.size > 0 || !!allPicked;
  const pageAll = rows.length > 0 && rows.every((r) => checked.has(rowKey(r)));
  const pickAll = async () => {
    try {
      const out: GridRow[] = [];
      for (let pg = 0; pg < 40; pg++) {
        const d = await api.get<GridPage<GridRow>>(p.endpoint, { ...query, grain: undefined, limit: 1000, offset: pg * 1000 });
        out.push(...d.rows);
        if (out.length >= d.total || d.rows.length === 0) break;
      }
      setAllPicked(out);
    } catch (e) { toast(errText(e), "err"); }
  };
  const done = () => { setChecked(new Set()); setAllPicked(null); reload(); };
  const { remoteRev } = useApp();
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useEffect(() => { if (remoteRev) reload(); }, [remoteRev]);

  const byField = useMemo(() => new Map(p.catalog.map((c) => [c.field, c])), [p.catalog]);
  const shown = view.cols.map((f) => byField.get(f)).filter((c): c is GridColDef => !!c);
  const hrefOf = (r: GridRow) => (!p.endpoint.includes("/trade/") && VOUCHER_TYPES[r.voucher_type] ? `#/v/${r.voucher_type}/${encodeURIComponent(r.id)}` : undefined);
  const linkOf = (r: GridRow) => {
    const href = hrefOf(r);
    return (
      <a className="link" href={href} role={href ? undefined : "button"} tabIndex={0} onKeyDown={href ? undefined : linkKey}
        onClick={(e) => { if (href && (e.ctrlKey || e.metaKey || e.shiftKey || e.button !== 0)) return; e.preventDefault(); p.onOpen(r); }}>{r.voucher_no}</a>
    );
  };
  const cols: Col<GridRow>[] = shown.map((c) => ({
    key: c.field,
    field: c.field,
    kind: c.kind,
    line: c.line,
    title: view.titles?.[c.field] || c.title,
    width: view.widths?.[c.field] ?? c.width,
    align: c.align,
    render: c.field === "voucher_no" ? linkOf : c.render ?? ((r: GridRow) => (r[c.field] === null || r[c.field] === undefined ? "" : String(r[c.field]))),
  }));
  const [filterCol, setFilterCol] = useState<GridColDef | null>(null);
  const [quick, setQuickState] = useState(() => { try { return localStorage.getItem("vab.qv") === "1"; } catch { return false; } });
  const setQuick = (on: boolean) => { setQuickState(on); try { localStorage.setItem("vab.qv", on ? "1" : "0"); } catch {  } };
  const [focus, setFocus] = useState<GridRow | null>(null);
  const filtered = new Set(conds.map((c) => c.field));

  const live: ViewContent = { ...view, sort: ls.sort, f: conds, st: params.st === undefined ? cur.content.st : st };
  const dirty = viewDiffers(live, { ...cur.content, st: cur.content.st });
  const [panel, setPanel] = useState(false);
  const [menu, setMenu] = useState(false);
  const short = useShortScreen();
  const [pick, setPick] = useState(false);
  const [saveBox, setSaveBox] = useState<null | "new" | "rename">(null);
  const [history, setHistory] = useState(false);
  const menuRef = useRef<HTMLDivElement>(null);
  const pickRef = useRef<HTMLDivElement>(null);
  useDismiss(menu, () => setMenu(false), menuRef);
  useDismiss(pick, () => setPick(false), pickRef);
  const canEdit = !!cur.saved && (cur.saved.mine || (cur.saved.scope === "shared" && share));

  async function saveOver() {
    const t = cur.saved!;
    try {
      const v = await api.put<ViewTemplate>(`/view-templates/${t.id}`, { screen: p.screen, name: t.name, scope: t.scope, content: JSON.stringify(live), book_form: t.book_form, version: t.version });
      toast(`Đã lưu mẫu ${v.name}`, "ok");
      tpls.reload();
    } catch (e) {
      if (e instanceof ApiError && e.code === "template_changed") {
        if (await askConfirm("Mẫu vừa được người khác sửa", "Bản bạn đang xem cũ hơn bản đã lưu. Lưu cách xem này thành một mẫu mới để không ghi đè lên thay đổi của họ?", { ok: "Lưu thành mẫu mới" })) setSaveBox("new");
        tpls.reload();
      } else toast(errText(e), "err");
    }
  }
  async function removeTemplate() {
    const t = cur.saved!;
    if (!(await askConfirm("Xóa mẫu hiển thị", `Xóa mẫu ${t.name}${t.scope === "shared" ? " (mẫu dùng chung, mọi người sẽ không thấy nữa)" : ""}?`, { ok: "Xóa mẫu", danger: true }))) return;
    try { await api.del(`/view-templates/${t.id}`); toast("Đã xóa mẫu", "ok"); applyTemplate(all[0]); tpls.reload(); } catch (e) { toast(errText(e), "err"); }
  }
  async function makeDefault() {
    try { await api.put("/view-templates/default", { screen: p.screen, key: cur.key }); setDefKey(cur.key); toast(`Danh sách này sẽ mở bằng mẫu ${cur.name}`, "ok"); } catch (e) { toast(errText(e), "err"); }
  }

  const [xl, setXl] = useState(false);
  async function exportXl() {
    setXl(true);
    try {
      const out: GridRow[] = [];
      for (let pg = 0; pg < 40; pg++) {
        const d = await load(pg, 1000);
        out.push(...d.rows);
        if (out.length >= d.total || d.rows.length === 0) break;
      }
      const text = (c: Col<GridRow>, r: GridRow) => nodeTextOf(c.render ? c.render(r) : r[c.key]);
      const notes = [
        `Kỳ: ${dmyOf(range.from)} đến ${dmyOf(range.to)}`,
        ...(st ? [`Trạng thái: ${p.tabs.find(([k]) => k === st)?.[1] ?? st}`] : []),
        ...(qa ? [`Tìm: ${qa}`] : []),
        ...(conds.length ? [`Bản lọc: ${conds.map((c) => condFor(c, byField)).join("; ")}`] : []),
        `Mẫu: ${cur.name}${dirty ? " (đã chỉnh)" : ""}${grain === "line" ? ", xem theo dòng hạch toán" : ""}`,
      ];
      const title = document.querySelector(".pagehead h1")?.textContent?.trim() || "Danh sách";
      const file = foldVi(title).replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "") || "danh-sach";
      await exportTable({ title, form: "Danh sách", columns: cols.map((c) => ({ label: c.title, numeric: c.align === "right" })), rows: out.map((r) => ({ cells: cols.map((c) => text(c, r)) })), notes }, `${file}.xlsx`);
    } catch (e) { toast(errText(e), "err"); } finally { setXl(false); }
  }

  const t = data?.totals;
  const counts = data?.status_counts ?? {};
  const allCount = Object.values(counts).reduce((s, n) => s + n, 0);
  const foot = t && rows.length > 0 ? <Totals t={t} kind={p.totals} partial={!!data?.partial} n={data!.vouchers} grain={grain} lines={data!.lines} /> : undefined;
  const groups = { sys: all.filter((x) => !x.saved), shared: all.filter((x) => x.saved?.scope === "shared"), mine: all.filter((x) => x.saved?.scope === "personal") };
  const [pickQ, setPickQ] = useState("");
  const match = (x: Picked) => !pickQ || foldVi(x.name).includes(foldVi(pickQ));

  const templateList = (
    <>
              {all.length > 7 && <div style={{ padding: "4px 8px" }}><input autoFocus placeholder="Tìm mẫu" value={pickQ} onChange={(e) => setPickQ(e.target.value)} className="u-w-100pc" /></div>}
              {([["Có sẵn", groups.sys], ["Dùng chung", groups.shared], ["Của tôi", groups.mine]] as [string, Picked[]][]).map(([h, xs]) => xs.filter(match).length > 0 && (
                <div key={h}>
                  <div className="mhead">{h}</div>
                  {xs.filter(match).map((x) => (
                    <button key={x.key} role="menuitemradio" aria-checked={x.key === cur.key} onClick={() => { setPick(false); applyTemplate(x); }}
                      title={p.systems.find((s) => `sys:${s.key}` === x.key)?.note ?? (x.saved ? `Sửa lần cuối: ${x.saved.updated_by}` : "")}>
                      <span style={{ width: 14 }}>{x.key === cur.key ? "✓" : ""}</span>{x.name}{x.key === defKey && <span className="muted small"> (mở đầu tiên)</span>}
                    </button>
                  ))}
                </div>
              ))}
    </>
  );
  const viewMenu = (
    <>
              <button role="menuitemradio" aria-checked={view.density ? view.density !== "compact" : !short} onClick={() => setView({ ...view, density: "normal" })}>Dòng thường</button>
              <button role="menuitemradio" aria-checked={view.density ? view.density === "compact" : short} onClick={() => setView({ ...view, density: "compact" })}>Dòng gọn (thấy nhiều dòng hơn)</button>
              <div className="sep" />
              {cur.key !== defKey && <button role="menuitem" onClick={() => { setMenu(false); void makeDefault(); }}>Mở danh sách này bằng mẫu {cur.name}</button>}
              {canEdit && <button role="menuitem" onClick={() => { setMenu(false); setSaveBox("rename"); }}>Đổi tên mẫu</button>}
              {cur.saved && <button role="menuitem" onClick={() => { setMenu(false); setHistory(true); }}>Các bản trước của mẫu</button>}
              {canEdit && <button role="menuitem" onClick={() => { setMenu(false); void removeTemplate(); }}>Xóa mẫu</button>}
              {cur.saved && <button role="menuitem" onClick={() => { setMenu(false); applyTemplate(all[0]); }}>Về mẫu hệ thống</button>}
    </>
  );
  const table = (x?: ListGrid) => {
    const seen = x?.hide?.length ? cols.filter((c) => !x.hide!.includes(c.key)) : cols;
    return (
    <DataTable cols={p.rowMenu ? [...seen, { key: "_act", title: "Thao tác", width: 70, align: "center", noExport: true, noSort: true, render: (r: GridRow) => <RowMenu label={r.voucher_no} items={p.rowMenu!(r, done)} /> }] : seen} rows={rows} rowKey={rowKey} checkable={!!p.bulk} checked={checked} onCheck={(s) => { setChecked(s); setAllPicked(null); }}
        onOpen={p.onOpen} onSelect={x?.onSelect ?? (quick ? setFocus : undefined)} grid={x?.grid} loading={loading} error={error} footer={x?.grid ? undefined : foot} noExport
        sortKeys={legacyMode ? undefined : ls.sort.length ? ls.sort : undefined} onSort={legacyMode ? undefined : setSort}
        filtered={filtered} onFilterCol={legacyMode ? undefined : (c) => { const d = byField.get(c.key); if (d) setFilterCol(d); }}
        rowConds={conds} onRowCond={legacyMode ? undefined : (field, c) => setConds([...conds.filter((x) => x.field !== field), ...(c ? [c] : [])])}
        pinCols={view.pin} pinRight={view.cols.includes("total") ? "total" : undefined} density={view.density}
        empty={conds.length || qa || st ? "Không có chứng từ khớp bộ lọc. Bấm Xóa lọc hoặc chọn thẻ Tất cả." : p.empty} />
    );
  };
  const dialogs = (
    <>
      {filterCol && (
        <ColFilter col={filterCol} title={view.titles?.[filterCol.field] || filterCol.title} line={!!filterCol.line && grain === "voucher"} value={conds.find((c) => c.field === filterCol.field)}
          onClose={() => setFilterCol(null)}
          onApply={(c) => { setFilterCol(null); setConds([...conds.filter((x) => x.field !== filterCol.field), ...(c ? [c] : [])]); }} />
      )}
      {panel && <Customize catalog={p.catalog} view={view} onChange={setView} onClose={() => setPanel(false)} />}
      {saveBox && (
        <SaveTemplate mode={saveBox} share={share} current={cur} onClose={() => setSaveBox(null)}
          onSave={async (name, scope) => {
            try {
              if (saveBox === "rename") {
                const s = cur.saved!;
                await api.put(`/view-templates/${s.id}`, { screen: p.screen, name, scope: s.scope, content: s.content, book_form: s.book_form, version: s.version });
                tpls.reload();
              } else {
                const v = await api.post<ViewTemplate>("/view-templates", { screen: p.screen, name, scope, content: JSON.stringify(live), book_form: false });
                tpls.reload();
                keepView(p.screen, `id:${v.id}`, live);
                setViewOf(`id:${v.id}`);
                setParams({ tpl: `id:${v.id}` });
              }
              setSaveBox(null);
              toast(`Đã lưu mẫu ${name}`, "ok");
            } catch (e) { toast(errText(e), "err"); }
          }} />
      )}
      {p.children}
      {history && cur.saved && <History t={cur.saved} onClose={() => setHistory(false)} onRestored={() => { setHistory(false); try { sessionStorage.removeItem(SESSION(p.screen)); } catch {  } tpls.reload(); setViewOf(""); }} />}
    </>
  );
  const M = modern();
  if (M) {
    return (
      <M.List p={p} table={table} dialogs={dialogs} rows={rows} data={data ?? undefined} loading={loading}
        template={{ name: cur.name, dirty, canEdit, list: templateList, menu: viewMenu, save: () => void saveOver(), saveAs: () => setSaveBox("new"), revert: () => applyTemplate(cur), customize: () => setPanel(true) }}
        range={{ value: range, set: setRange, own: own && !sameRange(own, wr) ? () => setParams({ from: "", to: "", rk: "", page: "" }) : undefined }}
        find={{ q, set: setQ, applied: qa }} status={{ value: st, set: setTab, counts, all: allCount }}
        conds={conds.map((c) => { const d = byField.get(c.field); return { label: d ? condLabel(c, view.titles?.[c.field] || d.title, d.kind, !!d.line && grain === "voucher") : c.field, edit: () => d && setFilterCol(d), drop: () => setConds(conds.filter((y) => y !== c)) }; })}
        clear={() => { setQ(""); setParams({ f: "", q: "", page: "" }); }}
        pick={{ rows: picked, all: !!allPicked, more: !allPicked && pageAll && !!data && data.vouchers > picked.length ? () => void pickAll() : undefined, clear: () => { setChecked(new Set()); setAllPicked(null); }, done }}
        excel={{ busy: xl, run: () => void exportXl() }} sums={t && rows.length ? t : undefined} canFilter={!legacyMode}
        page={{ page, size, total: data?.total ?? 0, count: rows.length, go: (n) => setParams({ page: n ? String(n) : "" }), setSize: (n) => setParams({ n: n === 50 ? "" : String(n), page: "" }) }}
        fields={byField} shown={view.cols} lines={(r) => <QuickLines row={r} endpoint={p.endpoint} query={{ ...p.base, from: range.from, to: range.to }} catalog={byField} />} />
    );
  }

  return (
    <div className="listpage">
      <div className="toolbar">
        <div className="tplpick" ref={pickRef}>
          <button className="btn" aria-haspopup="true" aria-expanded={pick} onClick={() => setPick((x) => !x)} title="Mẫu hiển thị: cột, cách xem, bộ lọc đã lưu">
            <Icon name="menu" size={15} /> {cur.name}{dirty && <span className="dot" title="Đã chỉnh so với mẫu, chưa lưu" aria-label="đã chỉnh" />} <Icon name="down" size={13} />
          </button>
          {pick && (
            <div className="menu" style={{ left: 0, right: "auto", minWidth: 260 }} role="menu">
              {templateList}
            </div>
          )}
        </div>
        {dirty && (
          <>
            {canEdit && <button className="btn" onClick={() => void saveOver()} title="Ghi đè mẫu đang chọn bằng cách xem hiện tại">Lưu</button>}
            <button className="btn" onClick={() => setSaveBox("new")}>Lưu thành mẫu mới</button>
            <button className="btn" onClick={() => applyTemplate(cur)} title="Về đúng cách xem của mẫu">Bỏ thay đổi</button>
          </>
        )}
        <RangeBar value={range} onChange={setRange} />
        {own && !sameRange(own, wr) && (
          <button className="btn" onClick={() => setParams({ from: "", to: "", rk: "", page: "" })} title={`Kỳ làm việc chung: ${RANGE_LABEL[wr.key]}`}>Theo kỳ chung</button>
        )}
        <div className="searchbox">
          <Icon name="search" size={15} />
          <input value={q} onChange={(e) => setQ(e.target.value)} placeholder={p.search} aria-label="Tìm trong danh sách" />
        </div>
        <button className="btn" aria-label="Tùy chỉnh" onClick={() => setPanel(true)} title="Chọn cột, đổi tên, thứ tự, ghim, xem theo dòng hạch toán"><Icon name="catalog" size={15} /> <span className="btntext">Tùy chỉnh</span></button>
        <div className="spacer" />
        <div className="tplpick" ref={menuRef}>
          <button className="iconbtn" aria-label="Thêm lệnh" aria-haspopup="true" aria-expanded={menu} title="In, độ cao dòng, quản lý mẫu" onClick={() => setMenu((m) => !m)}>⋯</button>
          {menu && (
            <div className="menu" role="menu">
              <button role="menuitem" onClick={() => { setMenu(false); window.print(); }}>In danh sách</button>
              <button role="menuitemcheckbox" aria-checked={quick} onClick={() => { setMenu(false); setQuick(!quick); }}>Xem nhanh dòng đang chọn</button>
              <div className="sep" />
              {viewMenu}
            </div>
          )}
        </div>
        <button className="btn listxl" disabled={xl || !rows.length} title="Xuất Excel mọi dòng theo bộ lọc" onClick={() => void exportXl()}>{xl ? "Đang xuất…" : "Excel"}</button>
        {p.actions}
      </div>
      {p.notice}
      {}
      <div className="statrow">
      {p.tabs.length > 0 && (
        <div className={"stattabs" + (picking ? " covered" : "")} role="tablist" aria-label="Trạng thái">
          {p.tabs.map(([k, label]) => {
            const n = k === "waiting" ? allCount - (counts.posted ?? 0) - (counts.cancelled ?? 0) : k ? counts[k] ?? 0 : allCount;
            return (
              <button key={k || "all"} role="tab" aria-selected={st === k} onClick={() => setTab(k)}>
                {label}{data && !data.partial && <span className="n">{n.toLocaleString("vi-VN")}</span>}
              </button>
            );
          })}
        </div>
      )}
      {picking && (
        <div className="bulkbar">
          <span>Đã chọn <b>{picked.length.toLocaleString("vi-VN")}</b> chứng từ{allPicked ? " (cả bộ lọc)" : ""}</span>
          {!allPicked && pageAll && data && data.vouchers > picked.length && (
            <a className="link" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => void pickAll()}>Chọn cả {data.vouchers.toLocaleString("vi-VN")} chứng từ theo bộ lọc</a>
          )}
          {p.bulk?.(picked, done)}
          <a className="link" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => { setChecked(new Set()); setAllPicked(null); }}>Bỏ chọn</a>
        </div>
      )}
      </div>
      {(conds.length > 0 || qa) && (
        <div className="fchips" aria-label="Đang lọc">
          {conds.map((c, i) => {
            const d = byField.get(c.field);
            const label = d ? condLabel(c, view.titles?.[c.field] || d.title, d.kind, !!d.line && grain === "voucher") : c.field;
            return (
              <span key={i} className="fchip">
                <button onClick={() => d && setFilterCol(d)} title="Sửa điều kiện">{label}</button>
                <button aria-label={`Bỏ lọc ${label}`} title="Bỏ điều kiện này" onClick={() => setConds(conds.filter((_, j) => j !== i))}>×</button>
              </span>
            );
          })}
          {qa && <span className="fchip"><button onClick={() => setQ(qa)}>Tìm: {qa}</button><button aria-label="Bỏ tìm" onClick={() => setQ("")}>×</button></span>}
          <button className="btn small" onClick={() => { setQ(""); setConds([]); }}>Xóa lọc</button>
          {data && <span className="count">{data.vouchers.toLocaleString("vi-VN")} chứng từ khớp bộ lọc</span>}
        </div>
      )}
      {table()}
      {quick && <QuickView row={focus} endpoint={p.endpoint} query={{ ...p.base, from: range.from, to: range.to }} catalog={byField} onOpen={p.onOpen} onClose={() => setQuick(false)} />}
      {data && <Pager page={page} size={size} total={data.total} count={rows.length} onPage={(n) => setParams({ page: n ? String(n) : "" })} onSize={(n) => setParams({ n: n === 50 ? "" : String(n), page: "" })} />}
      {dialogs}
    </div>
  );
}

const uniq = (rs: GridRow[]) => { const s = new Set<string>(); return rs.filter((r) => (s.has(r.id) ? false : (s.add(r.id), true))); };
const dmyOf = (s: string) => s.split("-").reverse().join("/");
const condFor = (c: GridCond, by: Map<string, GridColDef>) => { const d = by.get(c.field); return d ? condLabel(c, d.title, d.kind, !!d.line) : c.field; };
function nodeTextOf(n: unknown): string {
  if (n === null || n === undefined || typeof n === "boolean") return "";
  if (typeof n === "string" || typeof n === "number") return String(n);
  if (Array.isArray(n)) return n.map(nodeTextOf).join("");
  const p = (n as { props?: { children?: unknown } }).props;
  return p ? nodeTextOf(p.children) : "";
}

function pageSums(rows: GridRow[]) {
  const t = { posted_receipt: 0, posted_payment: 0, posted_other: 0, unposted_receipt: 0, unposted_payment: 0, unposted_other: 0, unposted_count: 0, cancelled_count: 0, sums: {} as Record<string, number> };
  for (const r of rows) {
    if (r.status === "cancelled") { t.cancelled_count++; continue; }
    const v = Number(r.total) || 0;
    const posted = r.status === "posted";
    if (!posted) t.unposted_count++;
    const side = ["PT", "BC"].includes(r.voucher_type) ? "receipt" : ["PC", "BN"].includes(r.voucher_type) ? "payment" : "other";
    (t as unknown as Record<string, number>)[`${posted ? "posted" : "unposted"}_${side}`] += v;
    for (const k of ["total", "goods_amount", "tax_amount"]) if (k in r) t.sums[k] = (t.sums[k] ?? 0) + (Number(r[k]) || 0);
  }
  return t;
}

function Totals({ t, kind, partial, n, grain, lines }: { t: GridPage<GridRow>["totals"]; kind: "cash" | "sums"; partial: boolean; n: number; grain: string; lines: number }) {
  const scope = partial ? `Tổng trang này (${n} chứng từ)` : grain === "line" ? `Tổng theo bộ lọc (${lines.toLocaleString("vi-VN")} dòng, ${n.toLocaleString("vi-VN")} chứng từ)` : `Tổng theo bộ lọc (${n.toLocaleString("vi-VN")} chứng từ)`;
  const extra = [t.cancelled_count ? `không gồm ${t.cancelled_count} đã hủy` : "", t.unposted_count ? `${t.unposted_count} chưa ghi sổ tính riêng` : ""].filter(Boolean).join(", ");
  if (kind === "sums") {
    const s = t.sums ?? {};
    return (
      <div className="pagetotals listtotals">
        <span>{scope}{extra ? ` (${extra})` : ""}:</span>
        <span>Tiền hàng <b>{moneyZ(s.goods_amount ?? 0)}</b></span>
        <span>Thuế GTGT <b>{moneyZ(s.tax_amount ?? 0)}</b></span>
        <span>Tổng tiền <b>{moneyZ(s.total ?? 0)}</b></span>
      </div>
    );
  }
  const part = (label: string, a: number, b: number, c: number) => (
    <span>{label}: Thu <b>{moneyZ(a)}</b>, Chi <b>{moneyZ(b)}</b>{c ? <>, Khác <b>{moneyZ(c)}</b></> : null}</span>
  );
  return (
    <div className="pagetotals listtotals">
      <span>{scope}{extra ? ` (${extra})` : ""}</span>
      {part("Đã ghi sổ", t.posted_receipt, t.posted_payment, t.posted_other)}
      {t.unposted_count > 0 && part("Chưa ghi sổ", t.unposted_receipt, t.unposted_payment, t.unposted_other)}
    </div>
  );
}

function ColFilter({ col, title, line, value, onClose, onApply }: { col: GridColDef; title: string; line: boolean; value?: GridCond; onClose: () => void; onApply: (c: GridCond | null) => void }) {
  const ops = OPS[col.kind];
  const [op, setOp] = useState(value?.op ?? ops[0][0]);
  const arr = Array.isArray(value?.value) ? value!.value.map(String) : value?.value !== undefined ? [String(value.value)] : [];
  const [a, setA] = useState(arr[0] ?? "");
  const [b, setB] = useState(arr[1] ?? "");
  const many = op === "in" || op === "not_in";
  const two = op === "between";
  const none = NO_VALUE.has(op);
  const type = col.kind === "date" ? "date" : col.kind === "amount" ? "text" : "text";
  const numOf = (s: string) => Number(s.replace(/[.\s]/g, "").replace(",", ".")) || 0;
  const build = (): GridCond | null => {
    if (none) return { field: col.field, op };
    if (two) return a || b ? { field: col.field, op, value: col.kind === "amount" ? [numOf(a), numOf(b)] : [a, b] } : null;
    if (many) { const xs = a.split(/[,;]/).map((x) => x.trim()).filter(Boolean); return xs.length ? { field: col.field, op, value: xs } : null; }
    if (!a.trim()) return null;
    return { field: col.field, op, value: col.kind === "amount" ? numOf(a) : a.trim() };
  };
  return (
    <Modal guard={false} title={`Lọc cột ${title}`} onClose={onClose} footer={<>
      {value && <button className="btn" onClick={() => onApply(null)}>Bỏ lọc cột này</button>}
      <div className="spacer" />
      <button className="btn" onClick={onClose}>Đóng</button>
      <button className="btn primary" onClick={() => onApply(build())}>Lọc</button>
    </>}>
      {line && <p className="muted small">Cột của dòng hạch toán: giữ những chứng từ có ít nhất một dòng thỏa điều kiện.</p>}
      <div className="formgrid" style={{ display: "grid", gridTemplateColumns: "110px 1fr", gap: 8, alignItems: "center" }}>
        <label htmlFor="lf-op">Điều kiện</label>
        <select id="lf-op" value={op} onChange={(e) => setOp(e.target.value)}>{ops.map(([k, l]) => <option key={k} value={k}>{l}</option>)}</select>
        {!none && <>
          <label htmlFor="lf-a">{two ? "Từ" : many ? "Các giá trị" : "Giá trị"}</label>
          <input id="lf-a" autoFocus type={type} value={a} onChange={(e) => setA(e.target.value)} placeholder={many ? "Cách nhau bằng dấu phẩy, ví dụ 111, 112" : col.kind === "account" ? "Ví dụ 642" : ""}
            onKeyDown={(e) => { if (e.key === "Enter") onApply(build()); }} />
        </>}
        {two && <>
          <label htmlFor="lf-b">Đến</label>
          <input id="lf-b" type={type} value={b} onChange={(e) => setB(e.target.value)} onKeyDown={(e) => { if (e.key === "Enter") onApply(build()); }} />
        </>}
      </div>
    </Modal>
  );
}

function Customize({ catalog, view, onChange, onClose }: { catalog: GridColDef[]; view: ViewContent; onChange: (v: ViewContent) => void; onClose: () => void }) {
  const by = new Map(catalog.map((c) => [c.field, c]));
  const on = view.cols.filter((f) => by.has(f));
  const off = catalog.filter((c) => !on.includes(c.field));
  const [fq, setFq] = useState("");
  const move = (i: number, d: number) => { const xs = [...on]; const j = i + d; if (j < 0 || j >= xs.length) return; [xs[i], xs[j]] = [xs[j], xs[i]]; onChange({ ...view, cols: xs }); };
  const pin = new Set(view.pin ?? []);
  const groups = [...new Set(off.map((c) => c.group))];
  const ref = useRef<HTMLDivElement>(null);
  useDismiss(true, onClose, ref);
  return (
    <div className="custpanel" ref={ref} role="dialog" aria-label="Tùy chỉnh danh sách">
      <header>Tùy chỉnh danh sách<div className="spacer u-fx-1" /><button className="iconbtn" aria-label="Đóng" title="Đóng (Esc)" onClick={onClose}><Icon name="close" /></button></header>
      <div className="body">
        <div className="grp">Cách xem</div>
        <label className="chk"><input type="radio" name="lf-grain" checked={(view.grain ?? "voucher") === "voucher"} onChange={() => onChange({ ...view, grain: "voucher" })} /> Mỗi chứng từ một dòng</label>
        <label className="chk"><input type="radio" name="lf-grain" checked={view.grain === "line"} onChange={() => onChange({ ...view, grain: "line" })} /> Mỗi dòng hạch toán một dòng</label>
        <div className="grp">Cột đang hiện ({on.length})</div>
        {on.map((f, i) => {
          const c = by.get(f)!;
          return (
            <div className="colrow" key={f}>
              <input type="checkbox" aria-label={`Hiện cột ${c.title}`} checked disabled={c.fixed} title={c.fixed ? "Cột bắt buộc" : "Ẩn cột"} onChange={() => onChange({ ...view, cols: on.filter((x) => x !== f), pin: (view.pin ?? []).filter((x) => x !== f) })} />
              <input type="text" aria-label={`Tên cột ${c.title}`} value={view.titles?.[f] ?? c.title} onChange={(e) => onChange({ ...view, titles: { ...(view.titles ?? {}), [f]: e.target.value === c.title ? "" : e.target.value } })} />
              <button className="iconbtn" aria-label={`Đưa cột ${c.title} lên`} title="Lên" disabled={i === 0} onClick={() => move(i, -1)}>↑</button>
              <button className="iconbtn" aria-label={`Đưa cột ${c.title} xuống`} title="Xuống" disabled={i === on.length - 1} onClick={() => move(i, 1)}>↓</button>
              <button className={"iconbtn" + (pin.has(f) ? " on" : "")} aria-pressed={pin.has(f)} aria-label={`Ghim cột ${c.title}`} title={pin.has(f) ? "Bỏ ghim" : "Ghim bên trái khi cuộn ngang"}
                onClick={() => onChange({ ...view, pin: pin.has(f) ? [...pin].filter((x) => x !== f) : on.filter((x) => x === f || pin.has(x)) })}>📌</button>
            </div>
          );
        })}
        <div className="grp">Thêm cột</div>
        <input type="text" placeholder="Tìm cột" aria-label="Tìm cột" value={fq} onChange={(e) => setFq(e.target.value)} className="u-w-100pc" />
        {groups.map((g) => {
          const xs = off.filter((c) => c.group === g && (!fq || foldVi(c.title).includes(foldVi(fq))));
          return xs.length > 0 && (
            <div key={g}>
              <div className="grp">{g}</div>
              {xs.map((c) => (
                <label className="colrow chk" key={c.field}>
                  <input type="checkbox" checked={false} onChange={() => onChange({ ...view, cols: [...on, c.field] })} /> {c.title}{c.line && view.grain !== "line" ? <span className="muted small"> (gộp các dòng)</span> : null}
                </label>
              ))}
            </div>
          );
        })}
      </div>
      <footer><span className="muted small">Thay đổi có hiệu lực ngay. Muốn giữ lâu dài thì bấm Lưu thành mẫu mới.</span></footer>
    </div>
  );
}

function SaveTemplate({ mode, share, current, onClose, onSave }: { mode: "new" | "rename"; share: boolean; current: Picked; onClose: () => void; onSave: (name: string, scope: "shared" | "personal") => Promise<void> }) {
  const [name, setName] = useState(mode === "rename" ? current.name : "");
  const [scope, setScope] = useState<"shared" | "personal">("personal");
  const [busy, setBusy] = useState(false);
  const go = async () => { if (!name.trim()) return; setBusy(true); await onSave(name.trim(), scope); setBusy(false); };
  return (
    <Modal title={mode === "rename" ? "Đổi tên mẫu" : "Lưu thành mẫu mới"} onClose={onClose} footer={<>
      <button className="btn" onClick={onClose}>Đóng</button>
      <button className="btn primary" disabled={busy || !name.trim()} onClick={() => void go()}>Lưu</button>
    </>}>
      <div style={{ display: "grid", gridTemplateColumns: "110px 1fr", gap: 8, alignItems: "center" }}>
        <label htmlFor="lf-name">Tên mẫu</label>
        <input id="lf-name" autoFocus value={name} maxLength={60} onChange={(e) => setName(e.target.value)} onKeyDown={(e) => { if (e.key === "Enter") void go(); }} />
        {mode === "new" && <>
          <span>Ai dùng</span>
          <div>
            <label className="chk"><input type="radio" name="lf-scope" checked={scope === "personal"} onChange={() => setScope("personal")} /> Chỉ mình tôi</label>
            <label className="chk" title={share ? "" : "Cần quyền Mẫu hiển thị (Sửa) do kế toán trưởng cấp"}><input type="radio" name="lf-scope" disabled={!share} checked={scope === "shared"} onChange={() => setScope("shared")} /> Dùng chung cho cả đơn vị</label>
          </div>
        </>}
      </div>
    </Modal>
  );
}

function History({ t, onClose, onRestored }: { t: ViewTemplate; onClose: () => void; onRestored: () => void }) {
  const h = useLoad(() => api.get<{ version: number; name: string; changed_by: string; changed_at: string }[]>(`/view-templates/${t.id}/history`), [t.id]);
  return (
    <Modal title={`Các bản trước của mẫu ${t.name}`} onClose={onClose} footer={<button className="btn" onClick={onClose}>Đóng</button>}>
      {h.error && <div className="alert warn">{h.error}</div>}
      {h.data && h.data.length === 0 && <p className="muted">Mẫu chưa sửa lần nào.</p>}
      {h.data?.map((v) => (
        <div key={v.version} className="colrow u-d-flex u-g-8 u-ai-center u-p-4-0">
          <span className="u-fx-1">Bản {v.version}: {v.name} <span className="muted small">({v.changed_by}, {v.changed_at.slice(0, 16).replace("T", " ")})</span></span>
          <button className="btn small" onClick={async () => { try { await api.post(`/view-templates/${t.id}/restore/${v.version}`); toast("Đã lấy lại bản cũ", "ok"); onRestored(); } catch (e) { toast(errText(e), "err"); } }}>Lấy lại</button>
        </div>
      ))}
    </Modal>
  );
}

function QuickLines({ row, endpoint, query, catalog }: { row: GridRow | null; endpoint: string; query: Record<string, string>; catalog: Map<string, GridColDef> }) {
  const [lines, setLines] = useState<GridRow[] | null>(null);
  const [err, setErr] = useState("");
  useEffect(() => {
    if (!row) { setLines(null); return; }
    let live = true;
    setErr("");
    api.get<GridPage<GridRow>>(endpoint, { ...query, grain: "line", q: row.voucher_no, limit: 200 })
      .then((d) => live && setLines(d.rows.filter((x) => x.id === row.id)), (e) => live && setErr(errText(e)));
    return () => { live = false; };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [row?.id]);
  const fields = ["debit_account", "credit_account", "amount", "line_memo", "debit_object", "credit_object"].filter((f) => catalog.has(f));
  return (
    <>
      {err && <div className="alert warn">{err}</div>}
      {row && lines && (
        <table className="grid dense">
          <thead><tr>{fields.map((f) => <th key={f} style={{ textAlign: catalog.get(f)!.align ?? "left" }}>{catalog.get(f)!.title}</th>)}</tr></thead>
          <tbody>
            {lines.map((l, i) => <tr key={i}>{fields.map((f) => { const c = catalog.get(f)!; return <td key={f} style={{ textAlign: c.align ?? "left" }}>{c.render ? c.render(l) : String(l[f] ?? "")}</td>; })}</tr>)}
            {lines.length === 0 && <tr className="emptyrow"><td colSpan={fields.length}>Chứng từ không có dòng hạch toán.</td></tr>}
          </tbody>
        </table>
      )}
    </>
  );
}

function QuickView({ row, endpoint, query, catalog, onOpen, onClose }: { row: GridRow | null; endpoint: string; query: Record<string, string>; catalog: Map<string, GridColDef>; onOpen: (r: GridRow) => void; onClose: () => void }) {
  return (
    <div className="quickview" role="region" aria-label="Xem nhanh">
      <h4>
        {row ? <>Xem nhanh {row.voucher_no} <span className="muted small">{String(row.memo ?? "")}</span></> : <span className="muted">Bấm một dòng để xem nhanh các dòng hạch toán</span>}
        <span className="u-fx-1" />
        {row && <button className="btn small" onClick={() => onOpen(row)}>Mở chứng từ</button>}
        <button className="iconbtn" aria-label="Tắt xem nhanh" title="Tắt xem nhanh" onClick={onClose}><Icon name="close" /></button>
      </h4>
      <QuickLines row={row} endpoint={endpoint} query={query} catalog={catalog} />
    </div>
  );
}
