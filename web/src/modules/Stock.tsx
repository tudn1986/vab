import { BrokenItems } from "../components/BrokenItems";
import { RowCancel } from "../components/RowCancel";
import { ReportMeta, RhTitle } from "../components/ReportHead";
import { SCREENS } from "../screens";
import { linkKey } from "../a11y";
import { printUnitOf, useOpenRow, usePrintHeader, vnoCell } from "./Books";
import { BackBar, DrillCheck, useDrillTo } from "../components/Drill";
import { rangeFrom, rangeParams, useReportParams } from "../drill";
import { useMemo, useState } from "react";
import { useExt } from "./CatalogMore";
import { api, errText } from "../api";
import { DataTable, type Col } from "../components/DataTable";
import { Icon } from "../components/Icons";
import { Picker, type PickItem } from "../components/Picker";
import { ProcessFlow } from "../components/ProcessFlow";
import { initRange, RangeBar, type Range } from "../components/RangeBar";
import { qtyShow, useStockCatalog } from "../components/TradeForm";
import { dmy, money } from "../format";
import { useApp, useLoad } from "../store";
import { openPrintWindow, writePrint } from "../print";
import { cardHtml, type CardRow } from "../stockprint";
import type { StockCardLine, StockSummaryRow } from "../types";
import { Page, type P } from "./Modules";
import { askConfirm, askReason } from "../components/Ask";
import { AssemblyScreen } from "./Costing";
import { StockSlipDialog, type SlipKind } from "../components/StockSlip";
import { S10View } from "./DetailBooks";
import { moveLabel } from "../components/StockCount";
import { CostingView } from "./StockCosting";
import { StockCountsView } from "./StockCounts";
import { NormsView, StockDocDialog, StockDocList, StockReasonsView } from "./StockDocs";
import { ProvisionView } from "./StockProvision";
import { StockBranchNote } from "./StockNote";
import { StockReportsView } from "./StockReports";
import { TransitScreen } from "./StockTransit";
import { CustodyScreen } from "./Custody";

const num = (s: string) => Number(s) || 0;
const r4 = (n: number) => Math.round(n * 1e4) / 1e4;
export function cardRows(lines: StockCardLine[], from: string, to: string): { opening: number; rows: CardRow[] } {
  const signed = (l: StockCardLine) => (/opening|receipt|transfer_in/.test(l.kind) ? 1 : -1) * num(l.qty);
  const used = lines.filter((l) => !l.adjust_of && l.date <= to);
  const before = (l: StockCardLine) => l.date < from || l.kind === "opening";
  const opening = used.filter(before).reduce((t, l) => r4(t + signed(l)), 0);
  let bal = opening;
  const rows: CardRow[] = used.filter((l) => !before(l)).map((l) => {
    const q = signed(l), isIn = q > 0 || /receipt|transfer_in/.test(l.kind);
    bal = r4(bal + q);
    const no = l.doc_no || l.voucher_no || "";
    return { date: l.date, noIn: isIn ? no : "", noOut: isIn ? "" : no, memo: l.memo, qin: isIn ? num(l.qty) : 0, qout: isIn ? 0 : num(l.qty), bal };
  });
  return { opening, rows };
}

function useStockPicks() {
  const cat = useStockCatalog();
  const itemPick: PickItem[] = useMemo(() => cat.items.filter((i) => i.active).map((i) => ({ value: i.code, code: i.code, name: i.name, hint: i.unit })), [cat.items]);
  const whPick: PickItem[] = useMemo(() => cat.warehouses.filter((w) => w.active).map((w) => ({ value: w.code, code: w.code, name: w.name })), [cat.warehouses]);
  return { ...cat, itemPick, whPick };
}

const NO_GROUP = "(Chưa phân nhóm)";
export interface StockGroupRow { group: string; items: number; opening_amount: number; in_amount: number; out_amount: number; closing_amount: number }
export function stockByGroup(rows: StockSummaryRow[], groupOf: (item: string) => string): StockGroupRow[] {
  const m = new Map<string, StockGroupRow & { set: Set<string> }>();
  for (const r of rows) {
    const g = groupOf(r.item).trim() || NO_GROUP;
    let x = m.get(g);
    if (!x) { x = { group: g, items: 0, opening_amount: 0, in_amount: 0, out_amount: 0, closing_amount: 0, set: new Set() }; m.set(g, x); }
    x.set.add(r.item);
    x.opening_amount += r.opening_amount; x.in_amount += r.in_amount; x.out_amount += r.out_amount; x.closing_amount += r.closing_amount;
  }
  return [...m.values()].map(({ set, ...x }) => ({ ...x, items: set.size })).sort((a, b) => a.group.localeCompare(b.group));
}

export function stockFlag(qty: string, d?: Record<string, string>): string {
  const q = Number(qty), lo = Number(d?.min_stock ?? ""), hi = Number(d?.max_stock ?? "");
  if (d?.min_stock && Number.isFinite(lo) && q < lo) return `Dưới mức tồn tối thiểu ${d.min_stock}`;
  if (d?.max_stock && Number.isFinite(hi) && hi > 0 && q > hi) return `Trên mức tồn tối đa ${d.max_stock}`;
  return "";
}

function SummaryView() {
  const itemExt = useExt("item");
  const [p, setP] = useReportParams("stocksum");
  const range = rangeFrom(p, initRange("year"));
  const setRange = (r: Range) => setP(rangeParams(r));
  const wh = p.wh ?? "", byGroup = p.by === "g", account = p.account ?? "", group = p.g ?? "";
  const setWh = (v: string) => setP({ wh: v }), setByGroup = (v: boolean) => setP({ by: v ? "g" : "", g: "" });
  const { whPick } = useStockPicks();
  const { data, error, loading } = useLoad(() => api.get<StockSummaryRow[]>("/stock/summary", { from: range.from, to: range.to, warehouse: wh }), [range.from, range.to, wh]);
  const groupOf = (i: string) => String(itemExt.map.get(i)?.group ?? "").trim() || NO_GROUP;
  const rows = (data ?? []).filter((r) => (!group || groupOf(r.item) === group) && (!account || (r.account ?? "").startsWith(account)));
  const drill = useDrillTo("Tổng hợp tồn kho"), byG = useDrillTo("Tổng hợp tồn kho theo nhóm");
  const toCard = drill("stock", "card"), toGroup = byG("stock", "summary");
  const openCard = toCard && ((r: StockSummaryRow) => toCard({ item: r.item, wh: r.warehouse, ...rangeParams(range), u: r.unit }, { name: "Số lượng tồn ở Tổng hợp tồn kho", value: Number(r.closing_qty) }));
  const openGroup = toGroup && ((r: StockGroupRow) => toGroup({ g: r.group, wh, ...rangeParams(range), ...(account ? { account } : {}) }, { name: `Giá trị tồn của nhóm ${r.group}`, value: r.closing_amount }));
  const cols: Col<StockSummaryRow>[] = [
    { key: "wh", title: "Kho", width: 80, render: (r) => r.warehouse },
    { key: "item", title: "Mã hàng", width: 110, render: (r) => r.item },
    { key: "name", title: "Tên hàng", render: (r) => <>{r.item_name}{r.provisional && <span className="muted small"> (tạm tính)</span>}</> },
    { key: "unit", title: "ĐVT", width: 60, render: (r) => r.unit },
    { key: "oq", title: "SL đầu kỳ", width: 85, align: "right", render: (r) => qtyShow(r.opening_qty) },
    { key: "oa", title: "Giá trị đầu kỳ", width: 120, align: "right", render: (r) => money(r.opening_amount), sum: (r) => r.opening_amount },
    { key: "iq", title: "SL nhập", width: 80, align: "right", render: (r) => qtyShow(r.in_qty) },
    { key: "ia", title: "Giá trị nhập", width: 120, align: "right", render: (r) => money(r.in_amount), sum: (r) => r.in_amount },
    { key: "xq", title: "SL xuất", width: 80, align: "right", render: (r) => qtyShow(r.out_qty) },
    { key: "xa", title: "Giá trị xuất", width: 120, align: "right", render: (r) => money(r.out_amount), sum: (r) => r.out_amount },
    { key: "cq", title: "SL tồn", width: 95, align: "right", render: (r) => { const f = stockFlag(r.closing_qty, itemExt.map.get(r.item)); return <b className={f ? "warn" : undefined} title={f}>{qtyShow(r.closing_qty)}{f ? " !" : ""}</b>; } },
    { key: "ca", title: "Giá trị tồn", width: 125, align: "right", render: (r) => money(r.closing_amount), sum: (r) => r.closing_amount },
  ];
  const gcols: Col<StockGroupRow>[] = [
    { key: "g", title: "Nhóm vật tư hàng hóa", render: (r) => r.group },
    { key: "n", title: "Số mặt hàng", width: 100, align: "right", render: (r) => r.items },
    { key: "oa", title: "Giá trị đầu kỳ", width: 130, align: "right", render: (r) => money(r.opening_amount), sum: (r) => r.opening_amount },
    { key: "ia", title: "Giá trị nhập", width: 130, align: "right", render: (r) => money(r.in_amount), sum: (r) => r.in_amount },
    { key: "xa", title: "Giá trị xuất", width: 130, align: "right", render: (r) => money(r.out_amount), sum: (r) => r.out_amount },
    { key: "ca", title: "Giá trị tồn", width: 130, align: "right", render: (r) => money(r.closing_amount), sum: (r) => r.closing_amount },
  ];
  return (
    <div className="listpage">
      <BackBar />
      <div className="toolbar">
        <RangeBar value={range} onChange={setRange} />
        <label className="tlabel">Kho</label>
        <select aria-label="Kho" value={wh} onChange={(e) => setWh(e.target.value)}><option value="">Tất cả kho</option>{whPick.map((w) => <option key={w.value} value={w.value}>{w.code} - {w.name}</option>)}</select>
        <select aria-label="Cách xem" value={byGroup ? "g" : ""} onChange={(e) => setByGroup(e.target.value === "g")}><option value="">Theo mặt hàng</option><option value="g">Theo nhóm vật tư hàng hóa</option></select>
        <div className="spacer" />
        <button className="iconbtn" aria-label="In" title="In" onClick={() => window.print()}><Icon name="print" /></button>
      </div>
      <div className="reporthead"><ReportMeta /><RhTitle>TỔNG HỢP TỒN KHO</RhTitle><div className="rh-sub">Từ {dmy(range.from)} đến {dmy(range.to)}</div></div>
      <StockBranchNote />
      {(group || account) && <div className="alert info noprint" role="status">Chỉ xem {[group && `nhóm ${group}`, account && `tài khoản kho ${account}`].filter(Boolean).join(", ")}. <button type="button" className="btn small" onClick={() => setP({ g: "", account: "" })}>Xem đủ</button></div>}
      {data && !loading && !byGroup && <DrillCheck p={p} value={rows.reduce((t, r) => t + r.closing_amount, 0)} />}
      <BrokenItems rows={rows} what="chưa tính được giá trị" />
      {byGroup ? <DataTable cols={gcols} rows={stockByGroup(rows, (i) => String(itemExt.map.get(i)?.group ?? ""))} rowKey={(r) => r.group} onOpen={openGroup} openCol="g" openTitle="Xem các mặt hàng của nhóm" loading={loading} error={error} empty="Chưa có phát sinh kho trong kỳ." sumLabel="Cộng" />
        : <DataTable cols={cols} rows={rows} rowKey={(r) => r.item + "|" + r.warehouse} onOpen={openCard} openCol="item" openTitle="Xem thẻ kho cùng kỳ, cùng kho" loading={loading} error={error} empty="Chưa có phát sinh kho trong kỳ." />}
      {(data ?? []).some((r) => r.provisional) && <div className="reportfoot muted small">Có số tạm tính: còn phiếu xuất chưa tính giá hoặc mặt hàng tính giá bình quân cuối kỳ.</div>}
    </div>
  );
}

function CardView() {
  const { bump } = useApp();
  const { itemPick, whPick, items } = useStockPicks();
  const [p, setP] = useReportParams("card");
  const item = p.item ?? "", wh = p.wh ?? "";
  const setItem = (v: string) => setP({ item: v }), setWh = (v: string) => setP({ wh: v });
  const [err, setErr] = useState("");
  const range = rangeFrom(p, initRange("year"));
  const setRange = (r: Range) => setP(rangeParams(r));
  const openRow = useOpenRow();
  const header = usePrintHeader();
  const [open, setOpen] = useState<string | null>(null);
  const { data, error, loading } = useLoad(() => (item ? api.get<StockCardLine[]>("/stock/card", { item, warehouse: wh }) : Promise.resolve([])), [item, wh]);
  const it = items.find((i) => i.code === item);
  const shown = (data ?? []).filter((r) => r.date >= range.from && r.date <= range.to);
  const card = cardRows(data ?? [], range.from, range.to);
  const closing = card.rows.length ? card.rows[card.rows.length - 1].bal : card.opening;
  const openLine = (r: StockCardLine) => { if (r.doc_id) setOpen(`d${r.doc_id}`); else void openRow(r); };
  const print = () => {
    const w = it && openPrintWindow();
    if (w && it) writePrint(w, `Thẻ kho ${it.code}`, cardHtml({ item: it.code, name: it.name, unit: it.unit, warehouse: wh ? whPick.find((x) => x.value === wh)?.name ?? wh : "Tất cả kho", from: range.from, to: range.to, ...card }, printUnitOf(header)));
  };
  const cancel = async (r: StockCardLine) => {
    const label = moveLabel(r.kind, r.memo, r);
    setErr("");
    try {
      if (r.kind === "receipt") {
        const reason = await askReason(`Hủy phiếu nhập kho ngày ${dmy(r.date)}`, "Lõi VAB lập bút toán đảo cho phiếu này. Phiếu nhập nhiều mặt hàng thì cả phiếu bị hủy.", { ok: "Hủy phiếu" });
        if (!reason) return;
        await api.post(`/stock/receipts/${r.id}/cancel`, { reason });
      } else if (r.kind === "issue") {
        if (!(await askConfirm("Hủy phiếu xuất kho", `Hủy phiếu xuất kho ngày ${dmy(r.date)}?`, { ok: "Hủy phiếu", danger: true }))) return;
        await api.del(`/stock/issues/${r.id}`);
      } else if (r.kind === "opening") {
        if (!(await askConfirm("Hủy tồn kho đầu kỳ", `Hủy dòng tồn đầu kỳ ${qtyShow(r.qty)} của ${r.item} ở kho ${r.warehouse}?`, { ok: "Hủy dòng", danger: true }))) return;
        await api.del(`/stock/opening/${r.id}`);
      } else if (r.kind === "transfer_out") {
        if (!(await askConfirm("Hủy phiếu chuyển kho", `Hủy phiếu chuyển kho ngày ${dmy(r.date)}?`, { ok: "Hủy phiếu", danger: true }))) return;
        await api.del(`/stock/transfers/${r.id}`);
      } else return;
      bump();
    } catch (e) {
      setErr(`${label}: ${errText(e)}`);
    }
  };
  const cols: Col<StockCardLine>[] = [
    { key: "d", title: "Ngày", width: 100, render: (r) => dmy(r.date), bookOrder: true },
    { key: "no", title: "Số chứng từ", width: 135, render: (r) => (r.doc_id ? <a className="link" role="button" tabIndex={0} onKeyDown={linkKey} title="Mở phiếu kho" onClick={() => setOpen(`d${r.doc_id}`)}>{r.doc_no}</a> : vnoCell(r)), text: (r) => r.doc_no || r.voucher_no || "" },
    { key: "k", title: "Loại", width: 100, render: (r) => moveLabel(r.kind, r.memo, r) },
    { key: "wh", title: "Kho", width: 70, render: (r) => r.warehouse },
    { key: "memo", title: "Diễn giải", render: (r) => r.memo },
    { key: "c", title: "TK đối ứng", width: 90, render: (r) => r.contra_account ?? "" },
    { key: "in", title: "SL nhập", width: 85, align: "right", render: (r) => (/opening|receipt|transfer_in/.test(r.kind) && !r.adjust_of ? qtyShow(r.qty) : "") },
    { key: "out", title: "SL xuất", width: 85, align: "right", render: (r) => (/issue|transfer_out/.test(r.kind) ? qtyShow(r.qty) : "") },
    { key: "bal", title: "SL tồn", width: 85, align: "right", render: (r) => <b>{qtyShow(r.running_qty)}</b>, running: true },
    { key: "amt", title: "Giá trị", width: 120, align: "right", render: (r) => (r.amount == null ? <span className="muted small">chưa tính</span> : money(r.amount)) },
    { key: "x", title: "", width: 60, render: (r) => (/opening|receipt|issue|transfer_out/.test(r.kind) && !r.adjust_of && !r.transit_of && !r.doc_id ? <RowCancel what="Hủy phiếu" onClick={() => void cancel(r)} /> : null) },
  ];
  return (
    <div className="listpage">
      <BackBar />
      <div className="toolbar">
        <label className="tlabel">Mặt hàng</label><Picker items={itemPick} value={item} onChange={setItem} width={150} placeholder="Chọn mã hàng" />
        <label className="tlabel">Kho</label>
        <select aria-label="Kho" value={wh} onChange={(e) => setWh(e.target.value)}><option value="">Tất cả kho</option>{whPick.map((w) => <option key={w.value} value={w.value}>{w.code}</option>)}</select>
        <RangeBar value={range} onChange={setRange} />
        <div className="spacer" />
        <button className="btn" disabled={!it} onClick={print}>In thẻ kho S12-DN</button>
      </div>
      <div className="reporthead"><ReportMeta /><RhTitle>THẺ KHO</RhTitle><div className="rh-sub">{it ? `${it.code} - ${it.name} (${it.unit}). Tồn đầu kỳ ${qtyShow(String(card.opening)) || "0"}, cuối kỳ ${qtyShow(String(card.rows.length ? card.rows[card.rows.length - 1].bal : card.opening)) || "0"}` : "Chọn mặt hàng để xem thẻ kho"}</div></div>
      {err && <div className="alert err">{err}</div>}
      <StockBranchNote />
      {item && data && !loading && <DrillCheck p={p} value={closing} unit={it?.unit || p.u || "đơn vị"} />}
      <DataTable cols={cols} rows={shown} onOpen={openLine} canOpen={(r) => !!(r.doc_id || r.voucher_no)} rowKey={(r) => String(r.id)} loading={loading} error={error} empty={item ? "Mặt hàng không có phát sinh trong kỳ." : "Chưa chọn mặt hàng."} />
      {open && <StockDocDialog docKey={open} onClose={() => setOpen(null)} />}
    </div>
  );
}

function ItemsView() {
  return (
    <div className="listpage">
      <div className="panel u-p-16 u-maxw-640">
        <p className="u-mt-0">Vật tư, hàng hóa và kho khai báo ở Danh mục, nhóm Vật tư, hàng hóa, kho. Một nơi sửa, cùng một biểu mẫu cho mọi phân hệ.</p>
        <div className="toolbar">
          <button className="btn primary" onClick={() => { location.hash = "/catalog/items"; }}>Mở Vật tư, hàng hóa, dịch vụ</button>
          <button className="btn" onClick={() => { location.hash = "/catalog/warehouses"; }}>Mở Kho</button>
          <button className="btn" onClick={() => { location.hash = "/catalog/unit"; }}>Đơn vị tính</button>
        </div>
      </div>
    </div>
  );
}

export function StockModule({ tab, setTab, go }: P) {
  const { openTrade } = useApp();
  const [dlg, setDlg] = useState<SlipKind | null>(null);
  const LIST: Record<SlipKind, string> = { receipt: "in", issue: "out", transfer: "transfer" };
  const tabs = SCREENS.stock;
  return (
    <Page title="Kho" tabs={tabs} tab={tab} setTab={setTab}>
      {tab === "flow" && (
        <ProcessFlow
          title="Quy trình quản lý kho"
          nodes={[
            { id: "buy", label: "Mua hàng", icon: "buy", col: 0, row: 0, onClick: () => openTrade({ kind: "purchase" }) },
            { id: "in", label: "Nhập kho", icon: "receipt", col: 0, row: 1, onClick: () => setDlg("receipt") },
            { id: "inv", label: "Tồn kho", icon: "stock", col: 1, row: 0, onClick: () => setTab("summary"), tone: "book" },
            { id: "tr", label: "Chuyển kho", icon: "refresh", col: 1, row: 1, onClick: () => setDlg("transfer") },
            { id: "sell", label: "Bán hàng", icon: "sell", col: 2, row: 0, onClick: () => openTrade({ kind: "sale" }) },
            { id: "out", label: "Xuất kho", icon: "payment", col: 2, row: 1, onClick: () => setDlg("issue") },
            { id: "cost", label: "Tính giá xuất kho", icon: "balance", col: 3, row: 0, onClick: () => setTab("costing"), tone: "end" },
            { id: "count", label: "Kiểm kê", icon: "count", col: 3, row: 1, onClick: () => setTab("stocktake") },
          ]}
          edges={[["buy", "inv"], ["in", "inv"], ["inv", "sell"], ["tr", "inv"], ["inv", "out"], ["sell", "cost"], ["out", "cost"]]}
          links={[
            { label: "Danh sách phiếu nhập kho", onClick: () => setTab("in") },
            { label: "Danh sách phiếu xuất kho", onClick: () => setTab("out") },
            { label: "Danh sách phiếu chuyển kho", onClick: () => setTab("transfer") },
            { label: "Hàng đang chuyển kho, chờ kho nhận", onClick: () => setTab("transit") },
            { label: "Hàng nhận giữ hộ, gia công, bán hộ", onClick: () => setTab("custody") },
            { label: "Dự phòng giảm giá hàng tồn kho", onClick: () => setTab("provision") },
            { label: "Tồn nhiều kho, tuổi tồn, số lô, hạn dùng", onClick: () => setTab("stockreports") },
            { label: "Tổng hợp tồn kho", onClick: () => setTab("summary") },
            { label: "Thẻ kho", onClick: () => setTab("card") },
            { label: "Sổ chi tiết vật tư hàng hóa (S10-DN)", onClick: () => setTab("s10") },
            { label: "Đối chiếu kho và sổ cái", onClick: () => setTab("costing") },
            { label: "Sổ cái TK 156", onClick: () => go("general", "ledger", { account: "156" }) },
          ]}
        />
      )}
      {tab === "summary" && (
        <>
          <div className="toolbar u-mb-0">
            <button className="btn" onClick={() => setDlg("receipt")}><Icon name="plus" size={15} /> Nhập kho</button>
            <button className="btn" onClick={() => setDlg("issue")}><Icon name="plus" size={15} /> Xuất kho</button>
            <button className="btn" onClick={() => setDlg("transfer")}><Icon name="plus" size={15} /> Chuyển kho</button>
          </div>
          <SummaryView />
        </>
      )}
      {tab === "card" && <CardView />}
      {tab === "s10" && <S10View />}
      {tab === "costing" && <CostingView />}
      {tab === "stocktake" && <StockCountsView />}
      {tab === "in" && <StockDocList key="in" kind="receipt" />}
      {tab === "out" && <StockDocList key="out" kind="issue" />}
      {tab === "transfer" && <StockDocList key="transfer" kind="transfer" />}
      {tab === "transit" && <TransitScreen />}
      {tab === "custody" && <CustodyScreen />}
      {tab === "provision" && <ProvisionView />}
      {tab === "stockreports" && <StockReportsView />}
      {tab === "norms" && <NormsView />}
      {tab === "reasons" && <StockReasonsView />}
      {tab === "assembly" && <AssemblyScreen />}
      {tab === "items" && <ItemsView />}
      {dlg && <StockSlipDialog kind={dlg} onClose={() => setDlg(null)} onSaved={(v) => setTab(LIST[v.kind])} />}
    </Page>
  );
}
