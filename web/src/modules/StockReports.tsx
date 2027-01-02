import { BrokenItems } from "../components/BrokenItems";
import { ReportMeta, RhTitle } from "../components/ReportHead";
import { useMemo, useState } from "react";
import { linkKey } from "../a11y";
import { api } from "../api";
import { DataTable, type Col } from "../components/DataTable";
import { BackBar, CellLink, DrillCheck, useDrillTo } from "../components/Drill";
import { DateInput } from "../components/DateInput";
import { Icon } from "../components/Icons";
import { initRange, RangeBar, type Range } from "../components/RangeBar";
import { qtyShow, useStockCatalog } from "../components/TradeForm";
import { NONE, orNone, rangeFrom, rangeParams, useReportParams, type Params } from "../drill";
import { dmy, isoToday, money } from "../format";
import { groupLines, pivotOnHand, SLIP_TITLE, SOURCE_LABEL, type AgingRow, type GroupedLine, type LotBalance, type OnHandRow, type PivotRow, type StockDocLine } from "../stockdoc";
import { useLoad } from "../store";
import { vnoCell } from "./Books";
import { useExt } from "./CatalogMore";
import { StockDocDialog } from "./StockDocs";
import { StockBranchNote } from "./StockNote";

const n = (x: number) => (x ? qtyShow(String(x)) : "");
const VIEWS = [["lines", "Sổ chi tiết nhập, xuất"], ["pivot", "Tồn nhiều kho, tồn tối thiểu"], ["aging", "Tuổi tồn, chậm luân chuyển"], ["lots", "Tồn theo số lô, hạn dùng"]] as const;
type View = (typeof VIEWS)[number][0];

function WhSelect({ value, onChange }: { value: string; onChange: (v: string) => void }) {
  const { warehouses } = useStockCatalog();
  return <select aria-label="Kho" value={value} onChange={(e) => onChange(e.target.value)}><option value="">Tất cả kho</option>{warehouses.map((w) => <option key={w.code} value={w.code}>{w.code} - {w.name}</option>)}</select>;
}
function Head({ title, sub }: { title: string; sub: string }) { return <div className="reporthead"><ReportMeta /><RhTitle>{title}</RhTitle><div className="rh-sub">{sub}</div></div>; }

const NO_LINE_FILTER: Params = { gb: "", gk: "", item: "", wh: "", lot: "", exp: "" };
const pick = (p: Params, keys: string[]): Params => Object.fromEntries(keys.filter((k) => p[k]).map((k) => [k, p[k]]));
const toDate = (d: string): Params => ({ from: `${d.slice(0, 4)}-01-01`, to: d, rk: "custom" });
type Tools = { tools: React.ReactNode; p: Params; setP: (patch: Params) => void };
type LineGroup = "reason" | "contra" | "object" | "warehouse" | "item";
const GROUP_NAME: Record<LineGroup, string> = { reason: "loại nghiệp vụ", contra: "tài khoản đối ứng", object: "đối tượng", warehouse: "kho", item: "mặt hàng" };

export function filterLines(rows: StockDocLine[], p: Params): StockDocLine[] {
  const gb = p.gb as LineGroup | undefined, gk = p.gk === NONE ? "" : p.gk ?? "";
  return rows.filter((r) => (!gb || groupLines([r], gb)[0].key === gk) && (!p.item || r.item === p.item) && (!p.wh || r.warehouse === p.wh || r.to_warehouse === p.wh)
    && (!p.lot || r.lot_no === p.lot) && (!p.lot || (r.expiry ?? "") === (p.exp ?? "")));
}
export function linesBalance(rows: StockDocLine[], wh: string): number {
  const q = rows.reduce((t, r) => {
    const v = Number(r.qty) || 0;
    if (r.kind === "transfer") return t + (wh && r.to_warehouse === wh ? v : 0) - (wh && r.warehouse === wh ? v : 0);
    return t + (r.kind === "receipt" ? v : -v);
  }, 0);
  return Math.round(q * 1e4) / 1e4;
}

function Lines({ tools, p, setP }: Tools) {
  const range = rangeFrom(p, initRange("month"));
  const setRange = (r: Range) => setP(rangeParams(r));
  const kind = p.kind ?? "", by = (p.by ?? "") as "" | LineGroup;
  const setKind = (v: string) => setP({ kind: v }), setBy = (v: string) => setP({ by: v, ...NO_LINE_FILTER });
  const [open, setOpen] = useState<string | null>(null);
  const { data, error, loading } = useLoad(() => api.get<StockDocLine[]>("/stock/docs/lines", { from: range.from, to: range.to, kind }), [range.from, range.to, kind]);
  const rows = useMemo(() => filterLines(data ?? [], p), [data, p]);
  const only = [p.gb && `${GROUP_NAME[p.gb as LineGroup] ?? "nhóm"} ${p.gk === NONE ? "chưa gắn" : p.gk}`, p.item && `mặt hàng ${p.item}`, p.wh && `kho ${p.wh}`, p.lot && `số lô ${p.lot}`].filter(Boolean).join(", ");
  const toLines = useDrillTo("Tổng hợp nhập, xuất kho")("stock", "stockreports");
  const openGroup = toLines && by ? (r: GroupedLine) => toLines({ v: "lines", ...rangeParams(range), kind, gb: by, gk: orNone(r.key), ...pick(p, ["item", "wh", "lot", "exp"]) }, { name: `Giá trị của ${GROUP_NAME[by]} ${r.key || "chưa gắn"}`, value: r.amount }) : undefined;
  const cols: Col<StockDocLine>[] = [
    { key: "d", title: "Ngày", width: 92, render: (r) => dmy(r.date) }, { key: "n", title: "Số phiếu", width: 120, render: (r) => <a className="link" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => setOpen(r.key)}>{r.doc_no || "(chưa có số)"}</a>, text: (r) => r.doc_no },
    { key: "k", title: "Phiếu", width: 95, render: (r) => SLIP_TITLE[r.kind] }, { key: "r", title: "Loại nghiệp vụ", width: 170, render: (r) => r.reason_name || SOURCE_LABEL[r.source] || r.source },
    { key: "i", title: "Mã hàng", width: 100, render: (r) => r.item }, { key: "t", title: "Tên hàng", render: (r) => r.item_name }, { key: "u", title: "ĐVT", width: 55, render: (r) => r.unit }, { key: "w", title: "Kho", width: 85, render: (r) => (r.to_warehouse ? `${r.warehouse} → ${r.to_warehouse}` : r.warehouse) },
    { key: "qi", title: "SL nhập", width: 80, align: "right", render: (r) => (r.kind === "receipt" ? qtyShow(r.qty) : "") }, { key: "qo", title: "SL xuất", width: 80, align: "right", render: (r) => (r.kind !== "receipt" ? qtyShow(r.qty) : "") },
    { key: "a", title: "Giá trị", width: 120, align: "right", render: (r) => (r.amount === null ? <span className="muted small">chưa tính giá</span> : money(r.amount)), sum: (r) => r.amount ?? 0, text: (r) => money(r.amount) },
    { key: "dr", title: "TK Nợ", width: 65, render: (r) => r.debit_account }, { key: "cr", title: "TK Có", width: 65, render: (r) => r.credit_account }, { key: "o", title: "Đối tượng", width: 130, render: (r) => r.object_name || r.object_code }, { key: "v", title: "Chứng từ", width: 115, render: (r) => vnoCell(r) },
  ];
  const gcols: Col<GroupedLine>[] = [
    { key: "g", title: { reason: "Loại nghiệp vụ", contra: "Tài khoản đối ứng", object: "Đối tượng", warehouse: "Kho", item: "Mặt hàng", "": "" }[by], render: (r) => r.label }, { key: "l", title: "Số dòng", width: 90, align: "right", render: (r) => r.lines, sum: (r) => r.lines },
    { key: "a", title: "Giá trị", width: 150, align: "right", render: (r) => money(r.amount), sum: (r) => r.amount }, { key: "u", title: "Dòng chưa tính giá", width: 140, align: "right", render: (r) => r.uncosted || "" },
  ];
  return <>
    <div className="toolbar">{tools}<RangeBar value={range} onChange={setRange} />
      <select aria-label="Loại phiếu" value={kind} onChange={(e) => setKind(e.target.value)}><option value="">Nhập, xuất, chuyển</option><option value="receipt">Nhập kho</option><option value="issue">Xuất kho</option><option value="transfer">Chuyển kho</option></select>
      <select aria-label="Cách xem" value={by} onChange={(e) => setBy(e.target.value)}><option value="">Từng dòng hàng</option><option value="reason">Cộng theo loại nghiệp vụ</option><option value="contra">Cộng theo tài khoản đối ứng</option><option value="object">Cộng theo đối tượng</option><option value="item">Cộng theo mặt hàng</option><option value="warehouse">Cộng theo kho</option></select>
      <div className="spacer" /><button className="iconbtn" aria-label="In" title="In" onClick={() => window.print()}><Icon name="print" /></button></div>
    <Head title={by ? "TỔNG HỢP NHẬP, XUẤT KHO" : "SỔ CHI TIẾT NHẬP, XUẤT KHO"} sub={`Từ ${dmy(range.from)} đến ${dmy(range.to)}`} />
    <StockBranchNote />
    {only && <div className="alert info noprint" role="status">Chỉ xem {only}. <button type="button" className="btn small" onClick={() => setP(NO_LINE_FILTER)}>Xem đủ</button></div>}
    {data && !loading && !by && <DrillCheck p={p} value={p.lot ? linesBalance(rows, p.wh ?? "") : rows.reduce((t, r) => t + (r.amount ?? 0), 0)} unit={p.lot ? rows[0]?.unit || "đơn vị" : ""} />}
    {by ? <DataTable cols={gcols} rows={groupLines(rows, by)} rowKey={(r) => r.key} onOpen={openGroup} openCol="g" openTitle="Xem từng dòng phiếu của nhóm" loading={loading} error={error} empty="Không có phiếu kho trong kỳ." />
      : <DataTable cols={cols} rows={rows} rowKey={(r) => String(r.move_id)} onOpen={(r) => setOpen(r.key)} loading={loading} error={error} empty="Không có phiếu kho trong kỳ." />}
    {open && <StockDocDialog docKey={open} onClose={() => setOpen(null)} />}
  </>;
}

function Pivot({ tools, p, setP }: Tools) {
  const date = p.to || isoToday(), only = p.low === "1";
  const setDate = (v: string) => v && setP({ to: v }), setOnly = (v: boolean) => setP({ low: v ? "1" : "" });
  const card = useDrillTo("Tồn kho trên nhiều kho")("stock", "card");
  const openItem = card && ((r: PivotRow, wh = "") => card({ item: r.item, wh, ...toDate(date) }, { name: wh ? `Tồn của kho ${wh}` : "Tổng tồn các kho", value: wh ? r.by[wh] ?? 0 : r.total }));
  const ext = useExt("item");
  const { data, error, loading } = useLoad(() => api.get<OnHandRow[]>("/stock/on-hand", { date }), [date]);
  const whs = useMemo(() => [...new Set((data ?? []).map((r) => r.warehouse))].sort(), [data]);
  const rows = useMemo(() => pivotOnHand(data ?? [], (i) => ext.map.get(i)?.min_stock), [data, ext.map]);
  const cols: Col<PivotRow>[] = [
    { key: "i", title: "Mã hàng", width: 110, render: (r) => r.item }, { key: "t", title: "Tên hàng", render: (r) => r.item_name }, { key: "u", title: "ĐVT", width: 60, render: (r) => r.unit },
    ...whs.map((w): Col<PivotRow> => ({ key: `w${w}`, title: `Kho ${w}`, width: 95, align: "right", render: (r) => <CellLink open={!!openItem && !!r.by[w] && (() => openItem(r, w))} title={`Xem thẻ kho ở kho ${w}`}>{n(r.by[w] ?? 0)}</CellLink>, text: (r) => n(r.by[w] ?? 0) })),
    { key: "tt", title: "Tổng tồn", width: 95, align: "right", render: (r) => <b>{n(r.total) || "0"}</b> }, { key: "m", title: "Tồn tối thiểu", width: 100, align: "right", render: (r) => (r.min === null ? "" : n(r.min)) },
    { key: "s", title: "Cần nhập thêm", width: 110, align: "right", render: (r) => (r.short ? <span className="bad">{n(r.short)}</span> : "") },
  ];
  return <>
    <div className="toolbar">{tools}<label className="tlabel">Đến ngày</label><DateInput aria-label="Đến ngày" value={date} onChange={(e) => setDate(e.target.value)} /><label className="chk"><input type="checkbox" checked={only} onChange={(e) => setOnly(e.target.checked)} /> Chỉ hàng dưới mức tối thiểu</label><div className="spacer" /><button className="iconbtn" aria-label="In" title="In" onClick={() => window.print()}><Icon name="print" /></button></div>
    <Head title="TỒN KHO TRÊN NHIỀU KHO" sub={`Đến ngày ${dmy(date)}. Mức tối thiểu khai ở Danh mục, Vật tư hàng hóa`} />
    <DataTable cols={cols} rows={only ? rows.filter((r) => r.short > 0) : rows} rowKey={(r) => r.item} onOpen={openItem && ((r) => openItem(r))} openCol="i" openTitle="Xem thẻ kho của mặt hàng ở mọi kho" loading={loading} error={error} empty={only ? "Không mặt hàng nào dưới mức tồn tối thiểu." : "Không có hàng tồn vào ngày này."} />
  </>;
}

const AGES = ["Đến 30 ngày", "31–90", "91–180", "181–365", "Trên 365"];
function Aging({ tools, p, setP }: Tools) {
  const asOf = p.to || isoToday(), wh = p.wh ?? "", idle = p.idle || "0";
  const setAsOf = (v: string) => v && setP({ to: v }), setWh = (v: string) => setP({ wh: v }), setIdle = (v: string) => setP({ idle: v });
  const card = useDrillTo("Tuổi tồn kho")("stock", "card");
  const openItem = card && ((r: AgingRow) => card({ item: r.item, wh: r.warehouse, ...toDate(asOf) }, { name: `Tồn của kho ${r.warehouse} ở báo cáo tuổi tồn`, value: Number(r.qty) }));
  const { data, error, loading } = useLoad(() => api.get<AgingRow[]>("/stock/aging", { as_of: asOf, warehouse: wh }), [asOf, wh]);
  const rows = (data ?? []).filter((r) => r.idle_days >= Number(idle));
  const cols: Col<AgingRow>[] = [
    { key: "i", title: "Mã hàng", width: 105, render: (r) => r.item }, { key: "t", title: "Tên hàng", render: (r) => r.item_name }, { key: "w", title: "Kho", width: 60, render: (r) => r.warehouse }, { key: "q", title: "SL tồn", width: 85, align: "right", render: (r) => qtyShow(r.qty) }, { key: "a", title: "Giá trị tồn", width: 125, align: "right", render: (r) => money(r.amount), sum: (r) => r.amount },
    ...AGES.map((t, k): Col<AgingRow> => ({ key: `b${k}`, title: t, width: 90, align: "right", render: (r) => (Number(r.buckets[k]) ? qtyShow(r.buckets[k]) : "") })),
    { key: "li", title: "Nhập gần nhất", width: 100, render: (r) => dmy(r.last_in) }, { key: "lo", title: "Xuất gần nhất", width: 100, render: (r) => dmy(r.last_out) || "chưa xuất" }, { key: "d", title: "Số ngày không xuất", width: 110, align: "right", render: (r) => <span className={r.idle_days > 180 ? "bad" : ""}>{r.idle_days}</span> },
  ];
  return <>
    <div className="toolbar">{tools}<label className="tlabel">Đến ngày</label><DateInput aria-label="Đến ngày" value={asOf} onChange={(e) => setAsOf(e.target.value)} /><WhSelect value={wh} onChange={setWh} />
      <select aria-label="Số ngày không xuất" value={idle} onChange={(e) => setIdle(e.target.value)}><option value="0">Mọi mặt hàng</option><option value="90">Không xuất từ 90 ngày</option><option value="180">Không xuất từ 180 ngày</option><option value="365">Không xuất từ 365 ngày</option></select><div className="spacer" /><button className="iconbtn" aria-label="In" title="In" onClick={() => window.print()}><Icon name="print" /></button></div>
    <Head title="TUỔI TỒN KHO, HÀNG CHẬM LUÂN CHUYỂN" sub={`Đến ngày ${dmy(asOf)}. Tuổi tính theo ngày nhập, coi hàng nhập trước đã xuất trước; chỉ để phân tích, không đổi giá vốn`} />
    <BrokenItems rows={rows} what="chưa tính được giá trị" />
    <DataTable cols={cols} rows={rows} rowKey={(r) => `${r.item}|${r.warehouse}`} onOpen={openItem} openCol="i" openTitle="Xem thẻ kho" loading={loading} error={error} empty="Không có hàng tồn phù hợp." />
  </>;
}

function Lots({ tools, p, setP }: Tools) {
  const asOf = p.to || isoToday(), wh = p.wh ?? "", near = p.near ?? "";
  const setAsOf = (v: string) => v && setP({ to: v }), setWh = (v: string) => setP({ wh: v }), setNear = (v: string) => setP({ near: v });
  const lines = useDrillTo("Tồn kho theo số lô")("stock", "stockreports");
  const openLot = lines && ((r: LotBalance) => lines({ v: "lines", from: "2000-01-01", to: asOf, rk: "custom", item: r.item, wh: r.warehouse, lot: r.lot_no, exp: r.expiry ?? "" }, { name: `Tồn của lô ${r.lot_no}`, value: Number(r.qty) }));
  const { data, error, loading } = useLoad(() => api.get<LotBalance[]>("/stock/lot-balance", { as_of: asOf, warehouse: wh }), [asOf, wh]);
  const rows = (data ?? []).filter((r) => near === "" || (r.days_left !== null && r.days_left <= Number(near)));
  return <>
    <div className="toolbar">{tools}<label className="tlabel">Đến ngày</label><DateInput aria-label="Đến ngày" value={asOf} onChange={(e) => setAsOf(e.target.value)} /><WhSelect value={wh} onChange={setWh} />
      <select aria-label="Hạn dùng" value={near} onChange={(e) => setNear(e.target.value)}><option value="">Mọi lô</option><option value="0">Đã hết hạn</option><option value="30">Hết hạn trong 30 ngày</option><option value="90">Hết hạn trong 90 ngày</option></select><div className="spacer" /><button className="iconbtn" aria-label="In" title="In" onClick={() => window.print()}><Icon name="print" /></button></div>
    <Head title="TỒN KHO THEO SỐ LÔ, HẠN DÙNG" sub={`Đến ngày ${dmy(asOf)}`} />
    <DataTable<LotBalance> rows={rows} rowKey={(r) => `${r.item}|${r.warehouse}|${r.lot_no}|${r.expiry ?? ""}`} onOpen={openLot} openCol="i" openTitle="Xem các phiếu nhập, xuất của lô" loading={loading} error={error} empty="Chưa có lô nào. Nhập số lô, hạn dùng trên dòng của phiếu nhập kho." cols={[
      { key: "i", title: "Mã hàng", width: 110, render: (r) => r.item }, { key: "t", title: "Tên hàng", render: (r) => r.item_name }, { key: "u", title: "ĐVT", width: 60, render: (r) => r.unit }, { key: "w", title: "Kho", width: 70, render: (r) => r.warehouse }, { key: "l", title: "Số lô", width: 130, render: (r) => r.lot_no },
      { key: "e", title: "Hạn dùng", width: 110, render: (r) => dmy(r.expiry) }, { key: "q", title: "SL tồn", width: 100, align: "right", render: (r) => qtyShow(r.qty) },
      { key: "d", title: "Còn lại", width: 130, align: "right", render: (r) => (r.days_left === null ? "" : r.days_left < 0 ? <span className="bad">quá hạn {-r.days_left} ngày</span> : <span className={r.days_left <= 30 ? "warn" : ""}>{r.days_left} ngày</span>) },
    ]} />
  </>;
}

export function StockReportsView() {
  const [p, setP] = useReportParams("stockreports");
  const v: View = VIEWS.some(([k]) => k === p.v) ? (p.v as View) : "lines";
  const setV = (x: View) => setP({ ...NO_LINE_FILTER, v: x, by: "", kind: "", low: "", idle: "", near: "", back: "" });
  const tools = <select aria-label="Báo cáo kho" value={v} onChange={(e) => setV(e.target.value as View)} className="u-fw-600">{VIEWS.map(([k, t]) => <option key={k} value={k}>{t}</option>)}</select>;
  const q = { tools, p, setP };
  return <div className="listpage"><BackBar />{v === "lines" ? <Lines {...q} /> : v === "pivot" ? <Pivot {...q} /> : v === "aging" ? <Aging {...q} /> : <Lots {...q} />}</div>;
}
