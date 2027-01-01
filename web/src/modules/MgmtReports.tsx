import { ReportTop } from "../components/ReportHead";
import { AllocReportView } from "./CostAlloc";
import { DateInput } from "../components/DateInput";
import { FormulaScope } from "../components/FormulaCols";
import { useMemo } from "react";
import { api } from "../api";
import { CutNotice } from "../components/CutNotice";
import { DataTable, type Col } from "../components/DataTable";
import { dmy, isoToday, money, moneyZ } from "../format";
import { useApp, useLoad } from "../store";
import { BackBar, CellLink, DrillCheck, useDrillTo } from "../components/Drill";
import { orNone, useReportParams } from "../drill";
import { useOpenRow, vnoCell } from "./Books";
import { useExt } from "./CatalogMore";

const y = isoToday().slice(0, 4);
export const bpText = (bp: number | null | undefined) => (bp === null || bp === undefined ? "" : `${(bp / 100).toLocaleString("vi-VN", { minimumFractionDigits: 1, maximumFractionDigits: 1 })} %`);
export const monthShort = (m: string) => `T${Number(m.slice(5, 7))}/${m.slice(0, 4)}`;

const YMD = /^\d{4}-\d{2}-\d{2}$/;
function useView(key: string, start = `${y}-01-01`) {
  const [p, setP] = useReportParams(`mgmt.${key}`);
  const from = YMD.test(p.from ?? "") ? p.from : start, to = YMD.test(p.to ?? "") ? p.to : isoToday();
  return { p, setP, from, to, setFrom: (v: string) => setP({ from: v }), setTo: (v: string) => setP({ to: v }) };
}
export function monthRange(m: string, from: string, to: string): { from: string; to: string } {
  const last = new Date(Date.UTC(Number(m.slice(0, 4)), Number(m.slice(5, 7)), 0)).getUTCDate();
  const a = `${m}-01`, b = `${m}-${String(last).padStart(2, "0")}`;
  return { from: a < from ? from : a, to: b > to ? to : b };
}

function Range({ from, to, setFrom, setTo, children }: { from: string; to: string; setFrom: (s: string) => void; setTo: (s: string) => void; children?: React.ReactNode }) {
  return (<>
    <BackBar />
    <div className="toolbar">
      <label className="tlabel">Từ ngày</label><DateInput aria-label="Từ ngày" value={from} onChange={(e) => e.target.value && setFrom(e.target.value)} />
      <label className="tlabel">Đến ngày</label><DateInput aria-label="Đến ngày" value={to} onChange={(e) => e.target.value && setTo(e.target.value)} />
      {children}
      <div className="spacer" />
    </div>
  </>);
}
const Note = ({ text }: { text?: string }) => (text ? <p className="muted small">{text}</p> : null);

interface PnlRow { code: string; label: string; percent: boolean; strong: boolean; total: number; values: number[];  accounts?: string[]; credit?: boolean }
interface Pnl { from: string; to: string; months: string[]; note: string; rows: PnlRow[] }

export function MgmtPnlView() {
  const { from, to, setFrom, setTo } = useView("pnl");
  const r = useLoad(() => api.get<Pnl>(`/reports/management/pnl?from=${from}&to=${to}`), [from, to]);
  const lines = useDrillTo("Kết quả kinh doanh theo tháng")("reports", "lines");
  const cell = (row: PnlRow, v: number) => (row.percent ? bpText(v) : moneyZ(v));
  const canOpen = (row: PnlRow) => !!lines && !!row.accounts?.length;
  const open = (row: PnlRow, month?: string, value = row.total) => canOpen(row) && lines!(
    { account: row.accounts!.join(","), turnover: "1", side: row.credit ? "credit" : "debit", ...(month ? monthRange(month, from, to) : { from, to }) },
    { name: `${row.label}${month ? `, ${monthShort(month)}` : ""}`, value });
  const months = r.data?.months ?? [];
  const cols: Col<PnlRow>[] = [
    { key: "label", title: "Chỉ tiêu", render: (row) => (row.strong ? <b>{row.label}</b> : row.label), noSort: true },
    ...months.map((m, i): Col<PnlRow> => ({ key: m, title: monthShort(m), align: "right", noSort: true, render: (row) => <CellLink open={canOpen(row) && !!row.values[i] && (() => open(row, m, row.values[i]))} title={`Xem phát sinh ${monthShort(m)}`}>{cell(row, row.values[i])}</CellLink>, text: (row) => cell(row, row.values[i]) })),
    { key: "total", title: "Cộng", align: "right", noSort: true, render: (row) => <b>{cell(row, row.total)}</b>, text: (row) => cell(row, row.total) },
  ];
  return (
    <div className="listpage">
      <Range from={from} to={to} setFrom={setFrom} setTo={setTo} />
      <DataTable cols={cols} rows={r.data?.rows ?? []} rowKey={(row) => row.code} loading={r.loading} error={r.error} sortable={false} onOpen={lines && ((row) => open(row))} openCol="label" canOpen={canOpen} openTitle="Xem các chứng từ của chỉ tiêu" rowClass={(row) => (row.strong ? "lvl1" : "")} empty="Không có số liệu." />
      <Note text={r.data?.note} />
    </div>
  );
}

interface CmpRow { code: string; name: string; current: number; previous: number; change: number; change_bp?: number | null; share_bp: number }
interface Cmp { from: string; to: string; prev_from: string; prev_to: string; prefix: string; side: string; note: string; rows: CmpRow[]; total: CmpRow }
export const CMP_GROUPS: [string, string][] = [["6", "Chi phí (loại 6)"], ["64", "Chi phí bán hàng, quản lý (64)"], ["5", "Doanh thu (loại 5)"], ["7", "Thu nhập khác (loại 7)"], ["8", "Chi phí khác, thuế TNDN (loại 8)"], ["15", "Hàng tồn kho (15)"]];

export function CompareView() {
  const { p, setP, from, to, setFrom, setTo } = useView("compare");
  const prefix = p.prefix || "6", mode = p.mode || "prev", level = p.level || "3";
  const setPrefix = (v: string) => setP({ prefix: v }), setMode = (v: string) => setP({ mode: v }), setLevel = (v: string) => setP({ level: v });
  const r = useLoad(() => api.get<Cmp>(`/reports/management/compare?from=${from}&to=${to}&prefix=${prefix}&mode=${mode}&level=${level}`), [from, to, prefix, mode, level]);
  const lines = useDrillTo("So sánh hai kỳ")("reports", "lines");
  const open = (x: CmpRow, prev: boolean) => lines && r.data && x.code ? () => lines(
    { account: x.code, turnover: "1", side: r.data!.side, from: prev ? r.data!.prev_from : from, to: prev ? r.data!.prev_to : to },
    { name: `${x.code} ${x.name}${prev ? ", kỳ so sánh" : ""}`, value: prev ? x.previous : x.current }) : undefined;
  const cols: Col<CmpRow>[] = [
    { key: "c", title: "Tài khoản", width: 100, render: (x) => x.code },
    { key: "n", title: "Tên", render: (x) => x.name },
    { key: "p", title: "Kỳ so sánh", width: 140, align: "right", render: (x) => <CellLink open={!!x.previous && open(x, true)} title="Xem phát sinh của kỳ so sánh">{moneyZ(x.previous)}</CellLink>, text: (x) => moneyZ(x.previous) },
    { key: "k", title: "Kỳ này", width: 140, align: "right", render: (x) => <CellLink open={!!x.current && open(x, false)} title="Xem phát sinh của kỳ này">{moneyZ(x.current)}</CellLink>, text: (x) => moneyZ(x.current) },
    { key: "d", title: "Chênh lệch", width: 140, align: "right", render: (x) => <span className={x.change < 0 ? "bad" : ""}>{moneyZ(x.change)}</span> },
    { key: "r", title: "Tỷ lệ tăng giảm", width: 110, align: "right", render: (x) => bpText(x.change_bp) },
    { key: "s", title: "Tỷ trọng", width: 90, align: "right", render: (x) => bpText(x.share_bp) },
  ];
  return (
    <div className="listpage">
      <Range from={from} to={to} setFrom={setFrom} setTo={setTo}>
        <select aria-label="Nhóm tài khoản" value={prefix} onChange={(e) => setPrefix(e.target.value)}>{CMP_GROUPS.map(([v, l]) => <option key={v} value={v}>{l}</option>)}</select>
        <select aria-label="So với" value={mode} onChange={(e) => setMode(e.target.value)}><option value="prev">So với kỳ liền trước</option><option value="year">So với cùng kỳ năm trước</option></select>
        <select aria-label="Mức tài khoản" value={level} onChange={(e) => setLevel(e.target.value)}><option value="3">Tài khoản cấp 1</option><option value="4">Tài khoản cấp 2</option></select>
      </Range>
      {r.data && <p className="small">Kỳ so sánh: {dmy(r.data.prev_from)} – {dmy(r.data.prev_to)}.</p>}
      <DataTable cols={cols} rows={r.data ? [...r.data.rows, { ...r.data.total, code: "", name: "Cộng" }] : []} rowKey={(x) => x.code || "total"} onOpen={lines && ((x) => open(x, !x.current && !!x.previous)?.())} openCol="c" canOpen={(x) => !!x.code} openTitle="Xem các chứng từ của tài khoản trong kỳ này" pinLast={(x) => !x.code && x.name === "Cộng"} loading={r.loading} error={r.error} empty="Không có phát sinh" />
      <Note text={r.data?.note} />
    </div>
  );
}

interface Cross { side?: string; row_label: string; col_label: string; cols: { code: string; name: string }[]; rows: { code: string; name: string; cells: number[]; total: number }[]; col_totals: number[]; total: number; note: string }
export const DIMS: [string, string][] = [["department", "Phòng ban"], ["expense_item", "Khoản mục chi phí"], ["project", "Công trình"], ["contract", "Hợp đồng"], ["cost_object", "Đối tượng THCP"], ["statistic", "Mã thống kê"]];

export function CrossView() {
  const { p, setP, from, to, setFrom, setTo } = useView("cross");
  const row = p.row || "department", col = p.col || "expense_item", prefix = p.prefix || "6";
  const setRow = (v: string) => setP({ row: v }), setCol = (v: string) => setP({ col: v }), setPrefix = (v: string) => setP({ prefix: v });
  const lines = useDrillTo("Bảng chéo")("reports", "lines");
  type R = Cross["rows"][number];
  const open = (x: R, i = -1) => lines && r.data ? () => lines(
    { account: prefix, turnover: "1", side: r.data!.side ?? "debit", [row]: orNone(x.code), ...(i >= 0 ? { [col]: orNone(r.data!.cols[i].code) } : {}), from, to },
    { name: `${x.name || x.code}${i >= 0 ? `, ${r.data!.cols[i].name || r.data!.cols[i].code}` : ""}`, value: i >= 0 ? x.cells[i] : x.total }) : undefined;
  const r = useLoad(() => (row === col ? Promise.reject(new Error("Chọn hai chiều khác nhau.")) : api.get<Cross>(`/reports/management/cross?from=${from}&to=${to}&row=${row}&col=${col}&prefix=${prefix}`)), [from, to, row, col, prefix]);
  return (
    <div className="listpage">
      <Range from={from} to={to} setFrom={setFrom} setTo={setTo}>
        <label className="tlabel">Dòng</label><select aria-label="Chiều theo dòng" value={row} onChange={(e) => setRow(e.target.value)}>{DIMS.map(([v, l]) => <option key={v} value={v}>{l}</option>)}</select>
        <label className="tlabel">Cột</label><select aria-label="Chiều theo cột" value={col} onChange={(e) => setCol(e.target.value)}>{DIMS.map(([v, l]) => <option key={v} value={v}>{l}</option>)}</select>
        <select aria-label="Nhóm tài khoản" value={prefix} onChange={(e) => setPrefix(e.target.value)}>{CMP_GROUPS.map(([v, l]) => <option key={v} value={v}>{l}</option>)}</select>
      </Range>
      {r.error && <div className="alert err">{r.error}</div>}
      {r.data && (r.data.rows.length === 0 ? <p className="muted">Không có phát sinh gắn {r.data.row_label.toLowerCase()} và {r.data.col_label.toLowerCase()} trong kỳ.</p> : (
        <div style={{ overflowX: "auto" }}>
          <DataTable<Cross["rows"][number]> rows={r.data.rows} rowKey={(x) => x.code} sumLabel="Cộng" onOpen={lines && ((x) => open(x)?.())} openCol="name" openTitle="Xem các chứng từ của dòng" cols={[
            { key: "name", title: `${r.data.row_label} \\ ${r.data.col_label}`, render: (x) => x.name || x.code },
            ...r.data.cols.map((c, i) => ({ key: `c${i}:${c.code}`, title: c.name || c.code, align: "right" as const, render: (x: Cross["rows"][number]) => <CellLink open={!!x.cells[i] && open(x, i)}>{money(x.cells[i])}</CellLink>, text: (x: Cross["rows"][number]) => money(x.cells[i]), sum: (x: Cross["rows"][number]) => x.cells[i] })),
            { key: "total", title: "Cộng", align: "right", render: (x) => <b>{moneyZ(x.total)}</b>, text: (x) => moneyZ(x.total), sum: (x) => x.total },
          ]} />
        </div>
      ))}
      <Note text={r.data?.note} />
    </div>
  );
}

interface TwoWayRow { object_code: string; object_name: string; receivable_open: number; payable_open: number; receivable_close: number; payable_close: number; net_close: number }
export function TwoWayView() {
  const { p, setP, from, to, setFrom, setTo } = useView("twoway");
  const all = p.all === "1";
  const setAll = (v: boolean) => setP({ all: v ? "1" : "" });
  const drill = useDrillTo("Công nợ hai chiều");
  const recv = drill("sell", "s31"), pay = drill("buy", "s31");
  const toRecv = (x: TwoWayRow) => recv && (() => recv({ account: "131", object: orNone(x.object_code), from, to }, { name: "Phải thu cuối kỳ ở Công nợ hai chiều", value: x.receivable_close }));
  const toPay = (x: TwoWayRow) => pay && (() => pay({ account: "331", object: orNone(x.object_code), from, to }, { name: "Phải trả cuối kỳ ở Công nợ hai chiều (dư Có ghi âm)", value: -x.payable_close }));
  const hasRecv = (x: TwoWayRow) => !!(x.receivable_open || x.receivable_close);
  const r = useLoad(() => api.get<{ rows: TwoWayRow[]; total: TwoWayRow; note: string }>(`/reports/management/two-way?from=${from}&to=${to}${all ? "&all=1" : ""}`), [from, to, all]);
  const cols: Col<TwoWayRow>[] = [
    { key: "c", title: "Mã đối tượng", width: 120, render: (x) => x.object_code },
    { key: "n", title: "Tên đối tượng", render: (x) => x.object_name },
    { key: "ro", title: "Phải thu đầu kỳ", width: 130, align: "right", render: (x) => money(x.receivable_open), sum: (x) => x.receivable_open },
    { key: "po", title: "Phải trả đầu kỳ", width: 130, align: "right", render: (x) => money(x.payable_open), sum: (x) => x.payable_open },
    { key: "rc", title: "Phải thu cuối kỳ", width: 130, align: "right", render: (x) => <CellLink open={!!x.receivable_close && toRecv(x)} title="Xem sổ chi tiết phải thu">{money(x.receivable_close)}</CellLink>, text: (x) => money(x.receivable_close), sum: (x) => x.receivable_close },
    { key: "pc", title: "Phải trả cuối kỳ", width: 130, align: "right", render: (x) => <CellLink open={!!x.payable_close && toPay(x)} title="Xem sổ chi tiết phải trả">{money(x.payable_close)}</CellLink>, text: (x) => money(x.payable_close), sum: (x) => x.payable_close },
    { key: "nc", title: "Bù trừ còn (thu + / trả −)", width: 170, align: "right", render: (x) => <b>{moneyZ(x.net_close)}</b>, sum: (x) => x.net_close },
  ];
  return (
    <div className="listpage">
      <Range from={from} to={to} setFrom={setFrom} setTo={setTo}>
        <label className="chk"><input type="checkbox" checked={all} onChange={(e) => setAll(e.target.checked)} /> Cả đối tượng chỉ có một chiều</label>
      </Range>
      <DataTable cols={cols} rows={r.data?.rows ?? []} rowKey={(x) => x.object_code} onOpen={recv && ((x) => (hasRecv(x) ? toRecv(x) : toPay(x))?.())} openCol="c" openTitle="Xem sổ chi tiết công nợ" loading={r.loading} error={r.error} empty="Không có đối tượng vừa phải thu vừa phải trả" sumLabel="Cộng" />
      <Note text={r.data?.note} />
    </div>
  );
}

interface PartyRow { party_name: string; party_tax_code: string; invoices: number; base_by_month: number[]; total_base: number; total_vat: number }
interface PartyMonth { months: string[]; rows: PartyRow[]; month_totals: number[]; total_base: number; total_vat: number; invoices: number; note: string }
export function PartyMonthView() {
  const { p, setP, from, to, setFrom, setTo } = useView("party");
  const dir = p.dir === "input" ? "input" : "output";
  const setDir = (v: string) => setP({ dir: v });
  const list = useDrillTo("Doanh thu, mua hàng theo đối tượng và tháng")("tax", dir);
  const open = (x: PartyRow, month?: string, value = x.total_base) => list && (() => list(
    { ...(x.party_tax_code ? { mst: x.party_tax_code } : { party: orNone(x.party_name) }), ...(month ? monthRange(month, from, to) : { from, to }) },
    { name: `${x.party_name || "Chưa có tên"}${month ? `, ${monthShort(month)}` : ""}`, value }));
  const r = useLoad(() => api.get<PartyMonth>(`/reports/trade/party-month?from=${from}&to=${to}&direction=${dir}`), [from, to, dir]);
  return (
    <div className="listpage">
      <Range from={from} to={to} setFrom={setFrom} setTo={setTo}>
        <select aria-label="Chiều" value={dir} onChange={(e) => setDir(e.target.value)}><option value="output">Doanh thu theo khách hàng</option><option value="input">Mua hàng theo nhà cung cấp</option></select>
      </Range>
      {r.error && <div className="alert err">{r.error}</div>}
      {r.data && (
        <div style={{ overflowX: "auto" }}>
          <DataTable<PartyRow> rows={r.data.rows} rowKey={(x, i) => `${x.party_tax_code}:${i}`} sumLabel="Cộng" onOpen={list && ((x) => open(x)?.())} openCol="party" openTitle="Xem các hóa đơn của đối tượng" cols={[
            { key: "party", title: dir === "output" ? "Khách hàng" : "Nhà cung cấp", render: (x) => x.party_name },
            { key: "mst", title: "MST", width: 120, render: (x) => x.party_tax_code },
            { key: "inv", title: "Số HĐ", width: 80, align: "right", render: (x) => String(x.invoices), sum: (x) => x.invoices },
            ...r.data.months.map((m, j) => ({ key: `m${m}`, title: monthShort(m), align: "right" as const, render: (x: PartyRow) => <CellLink open={!!x.base_by_month[j] && open(x, m, x.base_by_month[j])} title={`Xem hóa đơn ${monthShort(m)}`}>{money(x.base_by_month[j])}</CellLink>, text: (x: PartyRow) => money(x.base_by_month[j]), sum: (x: PartyRow) => x.base_by_month[j] })),
            { key: "base", title: "Cộng chưa thuế", align: "right", render: (x) => <b>{moneyZ(x.total_base)}</b>, text: (x) => moneyZ(x.total_base), sum: (x) => x.total_base },
            { key: "vat", title: "Thuế GTGT", align: "right", render: (x) => moneyZ(x.total_vat), sum: (x) => x.total_vat },
          ]} />
        </div>
      )}
      <Note text={r.data?.note} />
    </div>
  );
}

export interface TradeLine { voucher_no: string; voucher_id?: string | null; active?: boolean; kind: string; date: string; partner: string; partner_name: string; invoice_no: string; line_no: number; item: string; description: string; unit: string; qty: string; unit_price: string; cost_price: string; amount: number; vat_code: string }
export type TradeGroup = "item" | "partner" | "both" | "item_group" | "partner_group" | "province";
const GROUPED = (by: TradeGroup) => by === "item_group" || by === "partner_group" || by === "province";
export interface TradeLook { itemGroup?: (item: string) => string; partnerGroup?: (partner: string) => string; province?: (partner: string) => string }
const NO_GROUP = "(Chưa phân nhóm)";
const NO_PROVINCE = "(Chưa có tỉnh, thành phố)";

export function provinceOf(address: string): string {
  const last = address.split(",").map((x) => x.trim()).filter(Boolean).pop() ?? "";
  return last.replace(/^(tỉnh|thành phố|tp\.?)\s+/i, "").trim();
}
export interface TradeSum { key: string; item: string; description: string; unit: string; partner: string; partner_name: string; qty: number; amount: number; lines: number }
export function summarizeLines(rows: TradeLine[], by: TradeGroup, look?: TradeLook): TradeSum[] {
  const m = new Map<string, TradeSum>();
  for (const r of rows) {
    if (GROUPED(by)) {
      const label = (by === "item_group" ? look?.itemGroup?.(r.item) : by === "partner_group" ? look?.partnerGroup?.(r.partner) : look?.province?.(r.partner))?.trim() || (by === "province" ? NO_PROVINCE : NO_GROUP);
      let g = m.get(label);
      if (!g) { g = { key: label, item: "", description: label, unit: "", partner: "", partner_name: "", qty: 0, amount: 0, lines: 0 }; m.set(label, g); }
      g.amount += r.amount;
      g.lines += 1;
      continue;
    }
    const it = by === "partner" ? "" : r.item || r.description;
    const pa = by === "item" ? "" : r.partner;
    const key = `${it}\u0001${pa}`;
    let g = m.get(key);
    if (!g) {
      g = { key, item: by === "partner" ? "" : r.item, description: by === "partner" ? "" : r.description, unit: by === "partner" ? "" : r.unit, partner: pa, partner_name: by === "item" ? "" : r.partner_name, qty: 0, amount: 0, lines: 0 };
      m.set(key, g);
    }
    const q = Number(r.qty);
    g.qty = Math.round((g.qty + (Number.isFinite(q) ? q : 0)) * 1000) / 1000;
    g.amount += r.amount;
    g.lines += 1;
  }
  if (GROUPED(by)) return [...m.values()].sort((a, b) => b.amount - a.amount || a.key.localeCompare(b.key));
  return [...m.values()].sort((a, b) => a.item.localeCompare(b.item) || a.partner.localeCompare(b.partner));
}

function TradeSumTable({ rows, by, onOpen, loading, error }: { rows: TradeSum[]; by: TradeGroup; onOpen?: (r: TradeSum) => void; loading?: boolean; error?: string }) {
  const more = { onOpen, loading, error, openTitle: "Xem từng dòng hàng" };
  if (GROUPED(by)) {
    const total = rows.reduce((s, x) => s + x.amount, 0);
    const gcols: Col<TradeSum>[] = [
      { key: "g", title: by === "item_group" ? "Nhóm vật tư hàng hóa" : by === "partner_group" ? "Nhóm đối tượng" : "Tỉnh, thành phố", render: (x) => x.description },
      { key: "n", title: "Số dòng", width: 80, align: "right", render: (x) => x.lines },
      { key: "a", title: "Thành tiền", width: 140, align: "right", render: (x) => moneyZ(x.amount), sum: (x) => x.amount },
      { key: "p", title: "Tỷ trọng", width: 90, align: "right", render: (x) => (total ? `${((x.amount / total) * 100).toLocaleString("vi-VN", { maximumFractionDigits: 1 })}%` : "") },
    ];
    return <DataTable cols={gcols} rows={rows} rowKey={(x) => x.key} {...more} openCol="g" empty="Không có dòng hàng nào" sumLabel="Cộng" />;
  }
  const cols: Col<TradeSum>[] = [
    ...(by !== "partner" ? [
      { key: "h", title: "Mã hàng", width: 100, render: (x: TradeSum) => x.item },
      { key: "m", title: "Tên hàng", render: (x: TradeSum) => x.description || x.item },
      { key: "u", title: "ĐVT", width: 60, render: (x: TradeSum) => x.unit },
    ] : []),
    ...(by !== "item" ? [{ key: "p", title: "Đối tượng", width: 240, render: (x: TradeSum) => `${x.partner} ${x.partner_name}`.trim() }] : []),
    ...(by !== "partner" ? [
      { key: "q", title: "Số lượng", width: 100, align: "right" as const, render: (x: TradeSum) => x.qty.toLocaleString("vi-VN", { maximumFractionDigits: 3 }) },
      { key: "g", title: "Đơn giá bình quân", width: 130, align: "right" as const, render: (x: TradeSum) => (x.qty ? moneyZ(Math.round(x.amount / x.qty)) : "") },
    ] : []),
    { key: "n", title: "Số dòng", width: 80, align: "right", render: (x) => x.lines },
    { key: "a", title: "Thành tiền", width: 140, align: "right", render: (x) => moneyZ(x.amount), sum: (x) => x.amount },
  ];
  return <DataTable cols={cols} rows={rows} rowKey={(x) => x.key} {...more} openCol={by === "partner" ? "p" : "m"} empty="Không có dòng hàng nào" sumLabel="Cộng" />;
}

export function TradeLinesView() {
  const { objects } = useApp();
  const itemExt = useExt("item");
  const objExt = useExt("object");
  const look: TradeLook = useMemo(() => {
    const addr = new Map(objects.map((o) => [o.code, o.address]));
    return {
      itemGroup: (item) => String(itemExt.map.get(item)?.group ?? ""),
      partnerGroup: (p) => String(objExt.map.get(p)?.group ?? ""),
      province: (p) => String(objExt.map.get(p)?.province ?? "") || provinceOf(addr.get(p) ?? ""),
    };
  }, [objects, itemExt.map, objExt.map]);
  const { p, setP, from, to, setFrom, setTo } = useView("lines", `${y}-${isoToday().slice(5, 7)}-01`);
  const by = (p.by ?? "") as "" | TradeGroup, kind = p.kind === "purchase" ? "purchase" : "sale", partner = p.partner ?? "", item = p.item ?? "", drafts = p.drafts === "1";
  const setBy = (v: string) => setP({ by: v }), setKind = (v: string) => setP({ kind: v }), setPartner = (v: string) => setP({ partner: v }), setItem = (v: string) => setP({ item: v });
  const openRow = useOpenRow();
  const drill = useDrillTo("Tổng hợp hàng hóa, dịch vụ mua bán")("reports", "mgmt");
  const r = useLoad(() => api.page<TradeLine>("/reports/trade/lines", { from, to, kind, partner: partner.trim(), item: item.trim(), order: p.order ?? "", posted: drafts ? "" : "1" }), [from, to, kind, partner, item, p.order, drafts]);
  const label = (g: string, x: TradeLine) => summarizeLines([x], g as TradeGroup, look)[0]?.key;
  const all = r.data?.rows ?? [];
  const cut = (r.data?.total ?? 0) > all.length;
  const rows = all.filter((x) => (!p.desc || (!x.item && x.description === p.desc)) && (!p.g || !p.gv || label(p.g, x) === p.gv));
  const open = (x: TradeSum) => drill?.({
    view: "lines", kind, from, to, partner: x.partner || partner, order: p.order ?? "", ...(drafts ? { drafts: "1" } : {}),
    ...(GROUPED(by as TradeGroup) ? { item, g: by, gv: x.key } : by === "partner" ? { item } : x.item ? { item: x.item } : { desc: x.description }),
  }, { name: `Thành tiền của ${x.item || x.description || `${x.partner} ${x.partner_name}`.trim()}`, value: x.amount });
  const extra: [string, string][] = [[p.order, "Đơn hàng"], [p.desc, "Diễn giải"], [p.gv, "Nhóm"]].filter(([v]) => v) as [string, string][];
  const cols: Col<TradeLine>[] = [
    { key: "d", title: "Ngày", width: 95, render: (x) => dmy(x.date) },
    { key: "v", title: "Số chứng từ", width: 130, render: (x) => <>{vnoCell({ ...x, voucher_type: "PKT" })}{x.active === false && <span className="badge draft" title="Chưa ghi sổ hoặc đã bỏ ghi, đã hủy">chưa ghi sổ</span>}</>, text: (x) => x.voucher_no },
    { key: "i", title: "Số HĐ", width: 90, render: (x) => x.invoice_no },
    { key: "p", title: "Đối tượng", width: 200, render: (x) => `${x.partner} ${x.partner_name}`.trim() },
    { key: "h", title: "Mã hàng", width: 100, render: (x) => x.item },
    { key: "m", title: "Diễn giải", render: (x) => x.description },
    { key: "u", title: "ĐVT", width: 60, render: (x) => x.unit },
    { key: "q", title: "Số lượng", width: 90, align: "right", render: (x) => x.qty },
    { key: "g", title: "Đơn giá", width: 110, align: "right", render: (x) => x.unit_price },
    { key: "a", title: "Thành tiền", width: 130, align: "right", render: (x) => moneyZ(x.amount), sum: (x) => x.amount },
    ...(kind === "purchase" ? [{ key: "c", title: "Giá nhập kho", width: 110, align: "right" as const, render: (x: TradeLine) => x.cost_price }] : []),
  ];
  return (
    <div className="listpage">
      <Range from={from} to={to} setFrom={setFrom} setTo={setTo}>
        <select aria-label="Loại" value={kind} onChange={(e) => setKind(e.target.value)}><option value="sale">Bán hàng</option><option value="purchase">Mua hàng</option></select>
        <input aria-label="Mã đối tượng" placeholder="Mã đối tượng" className="u-w-120" value={partner} onChange={(e) => setPartner(e.target.value)} />
        <input aria-label="Mã hàng" placeholder="Mã hàng" className="u-w-110" value={item} onChange={(e) => setItem(e.target.value)} />
        <label className="chk"><input type="checkbox" checked={drafts} onChange={(e) => setP({ drafts: e.target.checked ? "1" : "" })} /> Cả chứng từ chưa ghi sổ</label>
        <select aria-label="Cách xem" value={by} onChange={(e) => setBy(e.target.value)}>
          <option value="">Chi tiết từng dòng</option>
          <option value="item">Tổng hợp theo mặt hàng</option>
          <option value="partner">Tổng hợp theo {kind === "sale" ? "khách hàng" : "nhà cung cấp"}</option>
          <option value="both">Tổng hợp theo mặt hàng và {kind === "sale" ? "khách hàng" : "nhà cung cấp"}</option>
          <option value="item_group">Tổng hợp theo nhóm vật tư hàng hóa</option>
          <option value="partner_group">Tổng hợp theo nhóm {kind === "sale" ? "khách hàng" : "nhà cung cấp"}</option>
          <option value="province">Tổng hợp theo tỉnh, thành phố của {kind === "sale" ? "khách hàng" : "nhà cung cấp"}</option>
        </select>
      </Range>
      {extra.length > 0 && <div className="alert info noprint" role="status">Chỉ xem {extra.map(([v, l]) => `${l.toLowerCase()} ${v}`).join(", ")}. <button type="button" className="btn small" onClick={() => setP({ order: "", desc: "", g: "", gv: "" })}>Bỏ điều kiện này</button></div>}
      {!r.loading && <CutNotice shown={all.length} total={r.data?.total} />}
      {!by && !cut && r.data && !r.loading && <DrillCheck p={p} value={rows.reduce((t, x) => t + x.amount, 0)} />}
      {by ? <TradeSumTable rows={summarizeLines(rows, by, look)} by={by} onOpen={drill && open} loading={r.loading} error={r.error} /> : <DataTable cols={cols} rows={rows} rowKey={(x) => `${x.voucher_no}-${x.line_no}`} loading={r.loading} error={r.error} onOpen={(x) => void openRow({ voucher_no: x.voucher_no, voucher_id: x.voucher_id, voucher_type: "PKT" })} canOpen={(x) => !!x.voucher_no} empty="Không có dòng hàng nào" sumLabel="Cộng" />}
    </div>
  );
}

const VIEWS: [string, string][] = [["pnl", "Kết quả kinh doanh theo tháng, lãi gộp"], ["compare", "So sánh hai kỳ, cơ cấu chi phí, doanh thu"], ["cross", "Bảng chéo phòng ban, khoản mục, công trình"], ["alloc", "Kết quả sau phân bổ chi phí chung"], ["twoway", "Công nợ hai chiều"], ["party", "Doanh thu, mua hàng theo đối tượng và tháng"], ["lines", "Chi tiết, tổng hợp hàng hóa, dịch vụ mua bán"]];
export const MGMT_VIEWS = VIEWS;

export function MgmtReportsView({ view, setView }: { view: string; setView: (v: string) => void }) {
  const v = VIEWS.some(([k]) => k === view) ? view : "pnl";
  return (
    <div>
      <div className="toolbar">
        <label className="tlabel">Báo cáo</label>
        <select aria-label="Báo cáo quản trị" value={v} onChange={(e) => setView(e.target.value)}>{VIEWS.map(([k, l]) => <option key={k} value={k}>{l}</option>)}</select>
        <span className="muted small">Báo cáo quản trị nội bộ, không thay báo cáo tài chính.</span>
      </div>
      <ReportTop title={VIEWS.find(([k]) => k === v)![1]} />
      {}
      <FormulaScope.Provider value={`mgmt.${v}`}>
        {v === "pnl" && <MgmtPnlView />}
        {v === "compare" && <CompareView />}
        {v === "cross" && <CrossView />}
        {v === "alloc" && <AllocReportView />}
        {v === "twoway" && <TwoWayView />}
        {v === "party" && <PartyMonthView />}
        {v === "lines" && <TradeLinesView />}
      </FormulaScope.Provider>
    </div>
  );
}
