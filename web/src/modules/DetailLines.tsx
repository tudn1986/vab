import { useLater } from "../later";
import { api } from "../api";
import { DataTable, type Col } from "../components/DataTable";
import { DrillCheck } from "../components/Drill";
import { exportTable } from "../components/Export";
import { initRange, RangeBar, type Range } from "../components/RangeBar";
import { NONE, rangeFrom, rangeParams, useReportParams, type Params } from "../drill";
import { dmy, money, moneyZ } from "../format";
import { useLoad } from "../store";
import { ReportFrame, useBookFilter, useOpenRow, vnoCell } from "./Books";

export interface DetailLineRow {
  entry_no: number; posting_date: string; voucher_no: string | null; voucher_id: string | null; voucher_type: string | null; memo: string;
  account_code: string; contra_code: string | null; object_code: string; object_name: string; debit: number; credit: number;
}
export interface DetailReport { from: string; to: string; turnover_only: boolean; opening: number; rows: DetailLineRow[]; debit: number; credit: number; closing: number }

export const LINE_FILTERS: [string, string][] = [
  ["object", "Đối tượng"], ["department", "Phòng ban"], ["expense_item", "Khoản mục chi phí"], ["project", "Công trình"], ["contract", "Hợp đồng"],
  ["cost_object", "Đối tượng THCP"], ["statistic", "Mã thống kê"], ["order", "Đơn hàng"], ["buyer", "Nhân viên mua bán"], ["cash_item", "Mục thu chi"],
];

export function linesQuery(p: Params, r: Range): { path: string; q: Record<string, string> } {
  const q: Record<string, string> = { from: r.from, to: r.to };
  for (const [k] of LINE_FILTERS) if (p[k]) q[k] = p[k];
  if (p.cash_item) return { path: "/cash-items/lines", q: { cash_item: p.cash_item, from: r.from, to: r.to } };
  if (p.account) q.account = p.account;
  if (p.turnover) q.turnover = "1";
  if (p.incurred) q.incurred = "1";
  return { path: "/reports/detail-lines", q };
}

export function linesValue(d: DetailReport, side?: string): number {
  if (side === "d") return d.debit;
  if (side === "c") return d.credit;
  const net = d.turnover_only ? d.debit - d.credit : d.closing;
  return side === "credit" ? -net : net;
}

export function DetailLinesView() {
  const [p, setP] = useReportParams("lines");
  const range = rangeFrom(p, initRange("month"));
  const setRange = (r: Range) => setP(rangeParams(r));
  const open = useOpenRow();
  const given = !!p.account || LINE_FILTERS.some(([k]) => p[k]);
  const later = JSON.parse(useLater(JSON.stringify(p))) as typeof p;
  const { path, q } = linesQuery(later, range);
  const d = useLoad(() => (given ? api.get<DetailReport>(path, q) : Promise.resolve(null)), [given, path, JSON.stringify(q)]);
  const f = useBookFilter(d.data?.rows ?? [], (r) => `${r.voucher_no ?? ""} ${r.memo} ${r.account_code} ${r.contra_code ?? ""} ${r.object_code} ${r.object_name}`);
  const cols: Col<DetailLineRow>[] = [
    { key: "d", title: "Ngày hạch toán", width: 105, render: (r) => dmy(r.posting_date) },
    { key: "n", title: "Số chứng từ", width: 125, render: (r) => vnoCell(r), text: (r) => r.voucher_no ?? "" },
    { key: "m", title: "Diễn giải", render: (r) => r.memo },
    { key: "o", title: "Đối tượng", width: 170, render: (r) => <>{r.object_code} <span className="muted">{r.object_name}</span></>, text: (r) => `${r.object_code} ${r.object_name}`.trim() },
    { key: "a", title: "Tài khoản", width: 85, render: (r) => r.account_code },
    { key: "c", title: "TK đối ứng", width: 85, render: (r) => r.contra_code ?? "" },
    { key: "dr", title: "Nợ", width: 130, align: "right", render: (r) => money(r.debit), sum: (r) => r.debit },
    { key: "cr", title: "Có", width: 130, align: "right", render: (r) => money(r.credit), sum: (r) => r.credit },
  ];
  const used = LINE_FILTERS.filter(([k]) => p[k]);
  const conds = [p.account && !p.cash_item ? `Tài khoản ${p.account.split(",").join(", ")}` : "", ...used.map(([k, l]) => `${l}: ${p[k] === NONE ? "chưa gắn" : p[k]}`)].filter(Boolean).join(". ");
  const title = "CHI TIẾT PHÁT SINH";
  const sub = `Từ ngày ${dmy(range.from)} đến ngày ${dmy(range.to)}${conds ? `. ${conds}` : ""}${p.turnover || p.cash_item ? ". Không kể kết chuyển cuối kỳ" : ""}`;
  const excel = async () => {
    if (!d.data) return;
    await exportTable({ title, period: sub, columns: cols.map((c) => ({ label: c.title, numeric: c.align === "right" })),
      rows: [...f.rows.map((r) => ({ cells: cols.map((c) => (c.text ? c.text(r) : String(c.render!(r) ?? ""))) })),
        { cells: ["", "", "Cộng", "", "", "", moneyZ(f.rows.reduce((s, r) => s + r.debit, 0)), moneyZ(f.rows.reduce((s, r) => s + r.credit, 0))], strong: true }] }, `chi-tiet-phat-sinh-${range.to}.xlsx`);
  };
  return (
    <ReportFrame title={title} sub={sub} filtered={f.label} excel={excel} signDate={range.to}
      tools={<>{!p.cash_item && <><label className="tlabel">Tài khoản</label><input aria-label="Đầu tài khoản" value={p.account ?? ""} onChange={(e) => setP({ account: e.target.value.replace(/[^0-9,]/g, "") })} placeholder="Ví dụ 641,642" className="u-w-150" /></>}
        <RangeBar value={range} onChange={setRange} />
        {used.map(([k, l]) => <span key={k} className="chip">{l}: {p[k]} <button type="button" className="iconbtn small" aria-label={`Bỏ lọc ${l}`} title={`Bỏ lọc ${l}`} onClick={() => setP({ [k]: "" })}>×</button></span>)}{f.box}</>}>
      {!given && <div className="muted u-p-12">Nhập đầu tài khoản, hoặc nhấp đúp một dòng ở báo cáo quản trị, phát sinh theo phòng ban, thu chi theo mục để xem các chứng từ của dòng đó.</div>}
      {d.data && !d.loading && !f.label && <DrillCheck p={p} value={linesValue(d.data, p.side)} />}
      {d.data && !d.data.turnover_only && <div className="balstrip"><span>Số dư đầu kỳ: <b>{moneyZ(d.data.opening)}</b></span><span>Số dư cuối kỳ: <b>{moneyZ(d.data.closing)}</b></span><span className="muted small">Số dương là dư Nợ, số âm là dư Có</span></div>}
      {given && <DataTable cols={cols} rows={f.rows} rowKey={(r, i) => `${r.entry_no}-${r.account_code}-${i}`} loading={d.loading} error={d.error} onOpen={(r) => void open(r)} canOpen={(r) => !!r.voucher_no}
        sumLabel={f.label ? "Cộng phần đang lọc" : "Cộng phát sinh"} empty="Không có phát sinh nào thỏa điều kiện này." />}
    </ReportFrame>
  );
}
