import { useEffect, useMemo, useRef, useState, type ReactNode, type RefObject } from "react";
import { ColumnPick, type PickApi } from "../columnpick";
import { ColumnDialog, useColumnPick } from "../components/ColumnPick";
import { linkKey, useDismiss } from "../a11y";
import { Icon } from "../components/Icons";
import { RefreshButton } from "../components/Refresh";
import { Modal, SidePanel } from "../components/Modal";
import { toast } from "../components/Toast";
import { ClosingRulesEditor } from "../components/ClosingRules";
import { useStockCatalog } from "../components/TradeForm";
import { useApp } from "../store";
import { modern, useModern } from "../skin";
import { AccountsView, BankAccountsView, DimensionsView, ObjectsView } from "./Catalog";
import { ItemsCatalogView, SideListsView, WarehousesCatalogView } from "./CatalogMore";
import { BranchesView } from "./Branches";
import { CashItemsView } from "./CashItems";
import { CurrenciesView, ExchangeRatesScreen } from "./Periodic";
import { ImportCenter } from "./SystemTools";
import { AccountPairsView } from "./AccountPairs";
import { DefaultAccountsView } from "./DefaultAccounts";
import { effectiveGrant } from "./Admin";
import { CATALOG_ALIASES, CATALOG_GROUPS, CATALOG_META, findCatalogs, fold, type CatalogMeta } from "../places";

export interface CatalogEntry extends CatalogMeta { render: () => ReactNode }

const RENDER: Record<string, () => ReactNode> = {
  customer: () => <ObjectsView kind="customer" />,
  supplier: () => <ObjectsView kind="supplier" />,
  employee: () => <ObjectsView kind="employee" />,
  other: () => <ObjectsView kind="other" />,
  object_group: () => <SideListsView list="object_group" />,
  items: () => <ItemsCatalogView />,
  item_group: () => <SideListsView list="item_group" />,
  unit: () => <SideListsView list="unit" />,
  warehouses: () => <WarehousesCatalogView />,
  accounts: () => <AccountsView />,
  closing_pairs: () => <div className="listpage"><ClosingRulesEditor startOpen /></div>,
  account_pairs: () => <AccountPairsView />,
  default_accounts: () => <DefaultAccountsView />,
  banks: () => <BankAccountsView />,
  bank: () => <SideListsView list="bank" />,
  currencies: () => <CurrenciesView />,
  rates: () => <ExchangeRatesScreen />,
  cashitems: () => <CashItemsView />,
  expense_item: () => <DimensionsView kind="expense_item" />,
  cost_object: () => <DimensionsView kind="cost_object" />,
  project: () => <DimensionsView kind="project" />,
  contract: () => <DimensionsView kind="contract" />,
  statistic: () => <DimensionsView kind="statistic" />,
  branches: () => <BranchesView />,
  department: () => <DimensionsView kind="department" />,
  employee_group: () => <SideListsView list="employee_group" />,
  internal: () => <ObjectsView kind="internal_unit" />,
  asset_category: () => <SideListsView list="asset_category" />,
  tool_category: () => <SideListsView list="tool_category" />,
  payment_term: () => <SideListsView list="payment_term" />,
  shipping_method: () => <SideListsView list="shipping_method" />,
};

export const CATALOG_ENTRIES: CatalogEntry[] = CATALOG_META.map((m) => ({ ...m, render: RENDER[m.id] }));

export function catalogEntry(id: string): CatalogEntry | undefined {
  return CATALOG_ENTRIES.find((e) => e.id === (CATALOG_ALIASES[id] ?? id));
}

const FN_NAME: Record<string, string> = { objects: "Danh mục: đối tượng, ngân hàng, chiều phân tích, danh mục phụ", stock: "Kho", accounts: "Hệ thống tài khoản", account_override: "Đổi tài khoản trên chứng từ, quy tắc cặp tài khoản", currencies: "Loại tiền", settings: "Thiết lập: tùy chọn, chi nhánh, mục thu chi", period_closing: "Kết chuyển cuối kỳ" };

export function catalogRight(me: { is_admin: boolean; grants?: { function: string; actions: number }[] }, e: CatalogMeta): { canView: boolean; canWrite: boolean; reason: string } {
  if (me.is_admin || !me.grants) return { canView: true, canWrite: true, reason: "" };
  const m = Object.fromEntries(me.grants.map((g) => [g.function, g.actions])) as Record<string, number>;
  const a = effectiveGrant(m, e.perm);
  const need = e.need ?? 6;
  const canView = (a & 1) !== 0;
  const canWrite = (a & need) !== 0;
  const fn = FN_NAME[e.perm] ?? e.perm;
  const reason = !canView
    ? `Bạn chưa có quyền xem danh mục này (quyền "${fn}"). Người quản trị dữ liệu cấp quyền ở Thiết lập, Vai trò và quyền.`
    : !canWrite ? `Bạn chỉ được xem. Thêm, sửa cần quyền "${fn}"; người quản trị dữ liệu cấp quyền ở Thiết lập, Vai trò và quyền.` : "";
  return { canView, canWrite, reason };
}

const recentKey = (u: string) => `vab.catalog.recent.${u}`;
export function readRecent(user: string): Record<string, number> {
  try { return JSON.parse(localStorage.getItem(recentKey(user)) ?? "{}") as Record<string, number>; } catch { return {}; }
}
export function noteRecent(user: string, id: string) {
  try { const r = readRecent(user); r[id] = (r[id] ?? 0) + 1; localStorage.setItem(recentKey(user), JSON.stringify(r)); } catch {  }
}
export function topRecent(r: Record<string, number>, n = 6): string[] {
  return Object.entries(r).filter(([id]) => catalogEntry(id)).sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0])).slice(0, n).map(([id]) => id);
}

const go = (id: string, params?: Record<string, string>) => {
  const q = params ? "?" + new URLSearchParams(params).toString() : "";
  location.hash = `/catalog/${id}${q}`;
};

function HomeSearch() {
  const { objects, accounts } = useApp();
  const cat = useStockCatalog();
  const [q, setQ] = useState("");
  const k = fold(q);
  const cats = findCatalogs(q).slice(0, 8);
  const objs = k.length < 2 ? [] : objects.filter((o) => fold(o.code).includes(k) || fold(o.name).includes(k) || o.tax_code.includes(q.trim())).slice(0, 8);
  const items = k.length < 2 ? [] : cat.items.filter((i) => fold(i.code).includes(k) || fold(i.name).includes(k)).slice(0, 6);
  const accs = k.length < 2 ? [] : accounts.filter((a) => a.code.startsWith(q.trim()) || fold(a.name).includes(k)).slice(0, 6);
  const kindId = (o: { kind: string }) => (o.kind === "internal_unit" ? "internal" : o.kind);
  return (
    <div className="cathome-search">
      <div className="searchbox big"><Icon name="search" size={16} />
        <input autoFocus aria-label="Tìm danh mục, mã, tên, mã số thuế" value={q} onChange={(e) => setQ(e.target.value)} placeholder="Tìm danh mục, hoặc mã, tên, mã số thuế" />
      </div>
      {q.trim() && (
        <div className="cathits">
          {cats.map((e) => <a key={e.id} className="cathit" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => go(e.id)}><b>{e.label}</b><span className="muted small">{e.group}</span></a>)}
          {objs.map((o) => <a key={"o" + o.id} className="cathit" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => go(kindId(o), { q: o.code })}><b>{o.code}</b> {o.name}<span className="muted small">{o.tax_code ? `MST ${o.tax_code}` : ""}</span></a>)}
          {items.map((i) => <a key={"i" + i.code} className="cathit" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => go("items", { q: i.code })}><b>{i.code}</b> {i.name}<span className="muted small">Vật tư, hàng hóa</span></a>)}
          {accs.map((a) => <a key={"a" + a.id} className="cathit" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => go("accounts", { q: a.code })}><b>{a.code}</b> {a.name}<span className="muted small">Tài khoản</span></a>)}
          {!cats.length && !objs.length && !items.length && !accs.length && <div className="muted">Không thấy danh mục hay mã nào khớp. Thử tìm không dấu hoặc gõ ít chữ hơn.</div>}
        </div>
      )}
    </div>
  );
}

export function CatalogHomeView() {
  const { me } = useApp();
  const M = modern();
  const recent = topRecent(readRecent(me.username));
  return (
    <div className="cathome">
      <HomeSearch />
      {recent.length > 0 && <>
        <div className="formsection">Hay dùng</div>
        <div className="catchips">{recent.map((id) => { const e = catalogEntry(id)!; return <button key={id} className="btn" onClick={() => go(id)}>{e.label}</button>; })}</div>
      </>}
      <div className="catgroups">
        {CATALOG_GROUPS.map((g) => (
          <div key={g} className="panel catgroup">
            <div className="panelhead">{g}</div>
            <div className="catlinks">{CATALOG_ENTRIES.filter((e) => e.group === g).map((e) => { const lock = M ? M.lockView(me, "catalog", e.id) : ""; return <a key={e.id} className={"link" + (lock ? " no" : "")} title={lock || undefined} role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => go(e.id)}>{e.label}{lock && <Icon name="lock" size={12} />}</a>; })}</div>
          </div>
        ))}
      </div>
      <p className="muted small">Mở bất kỳ danh mục nào trong hai lần bấm, hoặc gõ tên danh mục vào ô tìm trên cùng (Ctrl+K).</p>
    </div>
  );
}

function Utilities({ e, box, canWrite, columns }: { e: CatalogEntry; box: RefObject<HTMLDivElement | null>; canWrite: boolean; columns: PickApi | null }) {
  const [pick, setPick] = useState(false);
  const [open, setOpen] = useState(false);
  const [imp, setImp] = useState(false);
  const util = useRef<HTMLDivElement>(null);
  useDismiss(open, () => setOpen(false), util);
  const xl = () => {
    setOpen(false);
    const b = box.current?.querySelector<HTMLButtonElement>(".gridxl");
    if (b) b.click(); else toast("Danh sách đang trống, chưa có gì để xuất.", "info");
  };
  return (
    <div className="utilbox" ref={util}>
      <button className="btn" aria-haspopup="true" aria-expanded={open} onClick={() => setOpen((o) => !o)}>Tiện ích <Icon name="down" size={13} /></button>
      {open && (
        <div className="dropdown right">
          {e.importKind && <button disabled={!canWrite} onClick={() => { setOpen(false); setImp(true); }}>Nhập từ Excel</button>}
          <button onClick={xl}>Xuất Excel</button>
          {columns && <button onClick={() => { setOpen(false); setPick(true); }}>Cột hiển thị</button>}
          {e.merge && <button onClick={() => { setOpen(false); toast("Gộp mã: mở dòng cần gộp (nhấp đúp), rồi bấm Gộp vào mã khác.", "info"); }}>Gộp mã</button>}
        </div>
      )}
      {pick && columns && <ColumnDialog api={columns} onClose={() => setPick(false)} />}
      {imp && <Modal wide title={`Nhập ${e.label.toLowerCase()} từ Excel`} onClose={() => setImp(false)} footer={<button className="btn" onClick={() => setImp(false)}>Đóng</button>}><ImportCenter preset={e.importKind} /></Modal>}
    </div>
  );
}

export function CatalogFrame({ e }: { e: CatalogEntry }) {
  const { me } = useApp();
  const r = catalogRight(me, e);
  const M = useModern();
  const columns = useColumnPick();
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => { noteRecent(me.username, e.id); }, [me.username, e.id]);
  useEffect(() => {
    const el = box.current;
    if (!el || r.canWrite) return;
    const mark = () => el.querySelectorAll<HTMLButtonElement>(".btn.primary").forEach((b) => { b.setAttribute("aria-disabled", "true"); b.title = r.reason; });
    mark();
    const mo = new MutationObserver(mark);
    mo.observe(el, { childList: true, subtree: true });
    const block = (ev: Event) => {
      const t = (ev.target as HTMLElement | null)?.closest?.(".btn.primary");
      if (t && el.contains(t)) { ev.preventDefault(); ev.stopPropagation(); toast(r.reason, "err"); }
    };
    el.addEventListener("click", block, true);
    return () => { mo.disconnect(); el.removeEventListener("click", block, true); };
  }, [r.canWrite, r.reason, e.id]);
  return (
    <div className={"catframe" + (r.canWrite ? "" : " readonly")} ref={box}>
      <div className="cathead">
        <h2>{e.label}</h2><span className="muted small">{e.group}</span>
        <div className="spacer" />
        <Utilities e={e} box={box} canWrite={r.canWrite} columns={columns.api} />
      </div>
      {r.reason && <div className="alert warn" role="note">{r.reason}</div>}
      <ColumnPick.Provider value={M ? null : columns.host}><SidePanel.Provider value={true}>{r.canView && e.render()}</SidePanel.Provider></ColumnPick.Provider>
    </div>
  );
}

export function CatalogPage({ tab }: { tab: string }) {
  const id = CATALOG_ALIASES[tab] ?? tab;
  const e = catalogEntry(id);
  const { me } = useApp();
  const M = modern();
  const lock = (x: string) => (M ? M.lockView(me, "catalog", x) : "");
  const [filter, setFilter] = useState("");
  const shown = useMemo(() => { if (!filter.trim()) return CATALOG_ENTRIES; const ids = new Set(findCatalogs(filter).map((x) => x.id)); return CATALOG_ENTRIES.filter((x) => ids.has(x.id)); }, [filter]);
  return (
    <div className="page">
      {M ? <M.PageHead title="Danh mục" scope={id}><M.PlaceTabs tabs={CATALOG_ENTRIES.map((x) => ({ id: x.id, label: x.label, group: x.group, lock: lock(x.id) }))} value={e?.id ?? "home"} go={go} /></M.PageHead> : <div className="pagehead"><h1>Danh mục</h1><RefreshButton scope={id} /></div>}
      <div className="pagebody catlayout">
        {!M && <nav className="cattree" aria-label="Nhóm danh mục">
          <button className={"cattop" + (!e ? " on" : "")} aria-current={!e ? "page" : undefined} onClick={() => go("home")}><Icon name="home" size={15} /> Trang chính</button>
          <input className="cattreefind" aria-label="Lọc danh mục" value={filter} onChange={(x) => setFilter(x.target.value)} placeholder="Lọc danh mục" />
          {CATALOG_GROUPS.map((g) => {
            const list = shown.filter((x) => x.group === g);
            if (!list.length) return null;
            return (
              <div key={g} className="catgroupnav">
                <div className="navgroup">{g}</div>
                {list.map((x) => <button key={x.id} className={(x.id === e?.id ? "on" : "") + (lock(x.id) ? " no" : "")} title={lock(x.id) || undefined} aria-current={x.id === e?.id ? "page" : undefined} onClick={() => go(x.id)}>{x.label}</button>)}
              </div>
            );
          })}
        </nav>}
        <div className="catmain">{e && M && lock(e.id) ? <M.Denied text={lock(e.id)} /> : e ? <CatalogFrame key={e.id} e={e} /> : <CatalogHomeView />}</div>
      </div>
      {M && <footer className="m-act" />}
    </div>
  );
}

