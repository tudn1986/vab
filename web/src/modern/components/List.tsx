import { useEffect, useRef, useState, type ReactNode } from "react";
import { useEscape } from "../../a11y";
import { Icon } from "../../components/Icons";
import { PAGE_SIZES } from "../../components/Pager";
import { moneyZ } from "../../format";
import type { GridRow } from "../../gridcols";
import type { ListVM, PlainListProps } from "../types";
import { Pop } from "./Pop";
import { RangePick } from "./Range";

const FILTER_KEY = "vab.m.filterrow";

export function Chips({ tabs, value, set }: { tabs: [string, string, number?][]; value: string; set: (k: string) => void }) {
  return (
    <div className="m-seg" role="group" aria-label="Trạng thái">
      {tabs.map(([k, label, n]) => (
        <button key={k || "all"} type="button" aria-pressed={value === k} className={value === k ? "on" : ""} onClick={() => set(k)}>{label}{n !== undefined && <b>{n.toLocaleString("vi-VN")}</b>}</button>
      ))}
    </div>
  );
}

function Find({ q, set, hint }: { q: string; set: (q: string) => void; hint: string }) {
  return (
    <div className="searchbox m-find">
      <input value={q} onChange={(e) => set(e.target.value)} onKeyDown={(e) => { if (e.key === "Escape" && q) { e.preventDefault(); e.stopPropagation(); set(""); } }} placeholder={hint} aria-label="Tìm trong danh sách" />
      {q && <button type="button" className="m-ib" aria-label="Bỏ tìm" title="Bỏ tìm" onClick={() => set("")}><Icon name="close" size={12} /></button>}
    </div>
  );
}

const PEEK = ["posting_date", "date", "voucher_type", "doc_type", "object_name", "object_code", "invoice_no", "memo", "total", "status"];

function Drawer({ vm, row, onClose }: { vm: ListVM; row: GridRow; onClose: () => void }) {
  const show = PEEK.filter((f) => vm.fields.has(f)).map((f) => vm.fields.get(f)!);
  return (
    <aside className="m-drawer" aria-label={`Xem nhanh ${row.voucher_no}`}>
      <header><h2>{row.voucher_no}</h2><button type="button" className="btn small" onClick={() => vm.p.onOpen(row)}>Mở chứng từ</button><button type="button" className="m-ib" aria-label="Đóng xem nhanh" title="Đóng (Esc)" onClick={onClose}><Icon name="close" size={14} /></button></header>
      <div className="m-drawbody">
        <dl>{show.map((c) => { const v = c.render ? c.render(row) : String(row[c.field] ?? ""); return v ? [<dt key={c.field}>{c.title}</dt>, <dd key={c.field + "v"}>{v}</dd>] : null; })}</dl>
        {vm.lines(row)}
      </div>
    </aside>
  );
}

function Paging({ page, size, total, count, go, setSize }: ListVM["page"]) {
  const pages = Math.max(1, Math.ceil(total / size)), a = count === 0 ? 0 : page * size + 1;
  return (
    <div className="m-paging">
      <select aria-label="Số dòng mỗi trang" title="Số dòng mỗi trang" value={size} onChange={(e) => setSize(Number(e.target.value))}>{PAGE_SIZES.map((s) => <option key={s} value={s}>{s} dòng</option>)}</select>
      <span className="m-count">{a.toLocaleString("vi-VN")}–{(page * size + count).toLocaleString("vi-VN")} / {total.toLocaleString("vi-VN")}</span>
      <button type="button" className="m-ib" aria-label="Trang đầu" title="Trang đầu" disabled={page === 0} onClick={() => go(0)}>«</button>
      <button type="button" className="m-ib" aria-label="Trang trước" title="Trang trước" disabled={page === 0} onClick={() => go(page - 1)}>‹</button>
      <button type="button" className="m-ib" aria-label="Trang sau" title="Trang sau" disabled={page + 1 >= pages} onClick={() => go(page + 1)}>›</button>
      <button type="button" className="m-ib" aria-label="Trang cuối" title="Trang cuối" disabled={page + 1 >= pages} onClick={() => go(pages - 1)}>»</button>
    </div>
  );
}

const HIDE = ["voucher_type", "doc_type", "credit_account", "debit_account"];
const TIGHT = "screen and (max-width: 1099px)";
function useTight(): boolean {
  const get = () => typeof window !== "undefined" && typeof window.matchMedia === "function" && window.matchMedia(TIGHT).matches;
  const [on, setOn] = useState(get);
  useEffect(() => {
    if (typeof window.matchMedia !== "function") return;
    const m = window.matchMedia(TIGHT), f = () => setOn(m.matches);
    m.addEventListener?.("change", f);
    return () => m.removeEventListener?.("change", f);
  }, []);
  return on;
}

function Sums({ vm }: { vm: ListVM }) {
  const t = vm.sums, d = vm.data!;
  if (!t) return null;
  const note = `${d.partial ? "Tổng của trang này" : "Tổng theo bộ lọc, mọi trang"}${t.cancelled_count ? `; không gồm ${t.cancelled_count} chứng từ đã hủy` : ""}`;
  const count = <span><b>{d.vouchers.toLocaleString("vi-VN")}</b> chứng từ{d.partial ? " (trang này)" : ""}</span>;
  if (vm.p.totals === "sums") {
    const s = t.sums ?? {};
    return <div className="pagetotals" title={note}>{count}<span>Tiền hàng <b>{moneyZ(s.goods_amount ?? 0)}</b></span><span>Thuế GTGT <b>{moneyZ(s.tax_amount ?? 0)}</b></span><span>Tổng tiền <b>{moneyZ(s.total ?? 0)}</b></span>{t.unposted_count > 0 && <span>{t.unposted_count} chưa ghi sổ</span>}</div>;
  }
  const part = (label: string, a: number, b: number, c: number) => <span>{label}: {a || b || !c ? <>thu <b>{moneyZ(a)}</b>, chi <b>{moneyZ(b)}</b></> : null}{c ? <>{a || b ? ", khác " : ""}<b>{moneyZ(c)}</b></> : null}</span>;
  return <div className="pagetotals" title={note}>{count}{part("Đã ghi sổ", t.posted_receipt, t.posted_payment, t.posted_other)}{t.unposted_count > 0 && part("Chưa ghi sổ", t.unposted_receipt, t.unposted_payment, t.unposted_other)}</div>;
}

export function List(vm: ListVM) {
  const { p, template: t, pick, conds } = vm;
  const [filters, setFilters] = useState(() => { try { return localStorage.getItem(FILTER_KEY) !== "0"; } catch { return true; } });
  const [peek, setPeek] = useState<GridRow | null>(null);
  const focus = useRef<GridRow | null>(null);
  const body = useRef<HTMLDivElement>(null);
  const tight = useTight();
  const [all3, setAll3] = useState(false);
  const tucked = tight && !all3 ? HIDE.filter((f) => vm.shown.includes(f)) : [];
  const flip = () => setFilters((x) => { try { localStorage.setItem(FILTER_KEY, x ? "0" : "1"); } catch {  } return !x; });
  useEffect(() => { if (peek && !vm.rows.some((r) => r.id === peek.id)) setPeek(null); }, [vm.rows, peek]);
  const closePeek = () => { setPeek(null); body.current?.querySelector<HTMLElement>("table.grid")?.focus({ preventScroll: true }); };
  useEscape(closePeek, !!peek);
  const { counts, all } = vm.status, known = !!vm.data && !vm.data.partial;
  const tabs = p.tabs.map(([k, l]): [string, string, number?] => [k, l, known ? (k === "waiting" ? all - (counts.posted ?? 0) - (counts.cancelled ?? 0) : k ? counts[k] ?? 0 : all) : undefined]);
  const n = pick.rows.length;
  const edit = () => { const r = n === 1 ? pick.rows[0] : focus.current; if (r) p.onOpen(r); };
  const [, redraw] = useState(0);
  const canEdit = n === 1 || (n === 0 && !!focus.current);
  return (
    <div className="listpage m-list">
      <div className="m-bar toolbar">
        {p.actions}
        <button type="button" className="btn" disabled={!canEdit} title={canEdit ? "Mở chứng từ đang chọn" : "Chọn một chứng từ trước"} onClick={edit}>Sửa</button>
        <div className="m-bulk" title={n ? undefined : "Chọn chứng từ trước"}>{p.bulk?.(pick.rows, pick.done)}</div>
        <button type="button" className="btn listxl" disabled={vm.excel.busy || !vm.rows.length} title="Xuất Excel mọi dòng theo bộ lọc" onClick={vm.excel.run}>{vm.excel.busy ? "Đang xuất…" : "Excel"}</button>
        <Pop cls="m-ib" label="Thêm lệnh" title="Thêm lệnh" button="⋯">
          <button role="menuitem" onClick={() => window.print()}>In danh sách</button>
          <button role="menuitemcheckbox" aria-checked={filters} onClick={flip}>{filters ? "Ẩn hàng lọc cột" : "Hiện hàng lọc cột"}</button>
          <button role="menuitem" disabled={!focus.current} title={focus.current ? undefined : "Bấm một dòng trước"} onClick={() => setPeek(focus.current)}>Xem nhanh dòng đang chọn (Shift+Enter)</button>
        </Pop>
        <div className="spacer" />
        <Find q={vm.find.q} set={vm.find.set} hint={p.search} />
        <Pop right cls="btn m-tpl" title="Mẫu hiển thị: cột, cách xem, bộ lọc đã lưu" button={<><span>Mẫu: {t.name}</span>{t.dirty && <i className="m-dirty" role="img" aria-label="đã chỉnh, chưa lưu" />}<Icon name="down" size={12} /></>}>
          {t.dirty && <>
            {t.canEdit && <button role="menuitem" onClick={t.save}>Lưu vào mẫu {t.name}</button>}
            <button role="menuitem" onClick={t.saveAs}>Lưu thành mẫu mới</button>
            <button role="menuitem" onClick={t.revert}>Bỏ thay đổi so với mẫu</button><hr /></>}
          {t.list}
          <hr />
          {tight && <button role="menuitemcheckbox" aria-checked={!tucked.length} onClick={() => setAll3((x) => !x)}>{tucked.length ? `${tucked.length} cột đang ẩn vì màn hẹp: hiện lại` : "Ẩn bớt cột cho vừa màn hẹp"}</button>}
          <button role="menuitem" onClick={t.customize}>Tùy chỉnh cột, thứ tự, ghim</button>
          {t.menu}
        </Pop>
      </div>
      <div className="m-bar m-filter toolbar">
        <RangePick value={vm.range.value} onChange={vm.range.set} />
        {vm.range.own && <button type="button" className="btn small" onClick={vm.range.own} title="Danh sách đang theo kỳ riêng của liên kết vừa mở">Theo kỳ chung</button>}
        {tabs.length > 0 && <Chips tabs={tabs} value={vm.status.value} set={vm.status.set} />}
        <div className="spacer" />
        {(conds.length > 0 || vm.find.applied) && (
          <span className="m-conds">
            <Pop right cls="btn t on" title="Xem, sửa từng điều kiện lọc" button={<><Icon name="filter" size={13} />{conds.length + (vm.find.applied ? 1 : 0)} điều kiện</>}>
              {conds.map((c, i) => <div key={i} className="m-cond"><button role="menuitem" onClick={c.edit} title="Sửa điều kiện">{c.label}</button><button role="menuitem" aria-label={`Bỏ lọc ${c.label}`} title="Bỏ điều kiện này" onClick={c.drop}>×</button></div>)}
              {vm.find.applied && <div className="m-cond"><span>Tìm: {vm.find.applied}</span><button role="menuitem" aria-label="Bỏ tìm" onClick={() => vm.find.set("")}>×</button></div>}
            </Pop>
            <button type="button" className="btn t" onClick={vm.clear}>Xóa lọc</button>
          </span>
        )}
        {vm.canFilter && <button type="button" className={"btn t" + (filters ? " on" : "")} aria-pressed={filters} title={filters ? "Ẩn hàng lọc dưới tiêu đề cột" : "Hiện hàng lọc dưới tiêu đề cột"} onClick={flip}><Icon name="filter" size={13} />Lọc cột</button>}
      </div>
      {p.notice}
      <div className="m-gridarea" ref={body}>
        {vm.table({ hide: tucked, onSelect: (r) => { const first = !focus.current; focus.current = r; if (peek) setPeek(r); if (first) redraw((x) => x + 1); }, grid: { hideFilter: !filters, onPeek: setPeek } })}
        {peek && <Drawer vm={vm} row={peek} onClose={closePeek} />}
      </div>
      <div className="m-foot">
        {n > 0
          ? <span className="m-picked">Đã chọn <b>{n.toLocaleString("vi-VN")}</b> chứng từ{pick.all ? " (cả bộ lọc)" : ""}
            {pick.more && <button type="button" className="linkbtn" onClick={pick.more}>Chọn cả {vm.data!.vouchers.toLocaleString("vi-VN")} chứng từ theo bộ lọc</button>}
            <button type="button" className="linkbtn" onClick={pick.clear}>Bỏ chọn</button></span>
          : vm.sums ? <Sums vm={vm} /> : <span>{vm.loading ? "Đang tải…" : "Không có chứng từ"}</span>}
        <div className="spacer" />
        {vm.data && <Paging {...vm.page} />}
      </div>
      {vm.dialogs}
    </div>
  );
}

export function PlainList({ primary, tools, range, status, filters, notice, children, foot }: PlainListProps): ReactNode {
  return (
    <div className="listpage m-list">
      <div className="m-bar toolbar">{primary}{tools}</div>
      {(range || status || filters) && (
        <div className="m-bar m-filter toolbar">
          {range && <RangePick value={range.value} onChange={range.set} />}
          {status && <Chips tabs={status.tabs} value={status.value} set={status.set} />}
          <div className="spacer" />
          {filters}
        </div>
      )}
      {notice}
      <div className="m-gridarea">{children}</div>
      {foot && <div className="m-foot">{foot}</div>}
    </div>
  );
}
