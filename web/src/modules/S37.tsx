import { MonthInput } from "../components/MonthInput";
import { ReportTop } from "../components/ReportHead";
import { useMemo, useState } from "react";
import { api } from "../api";
import { exportTable, ExportButtons } from "../components/Export";
import { money, moneyZ } from "../format";
import { useLoad } from "../store";
import { vnoCell } from "./Books";
import type { ProdCost } from "./Costing";

export interface S37Row { key: string; kind: "head" | "line" | "strong"; label: string; qty: string; unit: number | null; amount: number | null; run?: ProdCost }

export function s37Rows(runs: ProdCost[], from: string, to: string): S37Row[] {
  const list = runs.filter((r) => r.status === "posted" && r.month >= from && r.month <= to)
    .sort((a, b) => (a.month === b.month ? a.id - b.id : a.month < b.month ? -1 : 1));
  const out: S37Row[] = [];
  for (const r of list) {
    const k = String(r.id);
    const row = (key: string, kind: S37Row["kind"], label: string, amount: number | null, qty = "", unit: number | null = null) => out.push({ key: key + k, kind, label, qty, unit, amount });
    row("h", "head", `Tháng ${r.month.slice(5)}/${r.month.slice(0, 4)}${r.voucher_no ? `, chứng từ ${r.voucher_no}` : ""}. TK dở dang ${r.acct_wip}, thành phẩm ${r.acct_finished}`, null);
    out[out.length - 1].run = r;
    row("w", "line", "Chi phí sản xuất dở dang đầu kỳ", r.wip_balance);
    r.lines.forEach((l, i) => row(`c${i}-`, "line", `Chi phí phát sinh trong kỳ, TK ${l.account}`, l.amount));
    row("p", "line", "Cộng chi phí phát sinh trong kỳ", r.pool);
    row("t", "strong", "Tổng chi phí cần phân bổ", r.total_cost);
    row("d", "line", "Trừ: chi phí sản xuất dở dang cuối kỳ", r.wip_close);
    row("f", "strong", "Giá thành sản phẩm, dịch vụ hoàn thành", r.finished);
    r.outputs.forEach((o, i) => row(`o${i}-`, "line", `Thành phẩm ${o.code}${o.coef && o.coef !== "1" ? ` (hệ số ${o.coef})` : ""}`, o.total, o.qty, o.unit));
  }
  return out;
}

export function S37Screen() {
  const y = String(new Date().getFullYear());
  const [from, setFrom] = useState(`${y}-01`);
  const [to, setTo] = useState(`${y}-12`);
  const years = useMemo(() => {
    const a = Number(from.slice(0, 4)), b = Number(to.slice(0, 4));
    return a <= b && b - a < 5 ? Array.from({ length: b - a + 1 }, (_, i) => String(a + i)) : [from.slice(0, 4)];
  }, [from, to]);
  const d = useLoad(async () => (await Promise.all(years.map((yr) => api.get<ProdCost[]>("/prodcost/runs", { year: yr })))).flat(), [years.join(",")]);
  const rows = useMemo(() => s37Rows(d.data ?? [], from, to), [d.data, from, to]);
  const excel = () => exportTable({
    title: "THẺ TÍNH GIÁ THÀNH SẢN PHẨM, DỊCH VỤ", period: `Từ tháng ${from} đến tháng ${to}`, form: "Mẫu số S37-DN",
    columns: [{ label: "Khoản mục chi phí" }, { label: "Số lượng", numeric: true }, { label: "Giá thành đơn vị", numeric: true }, { label: "Số tiền", numeric: true }],
    rows: rows.map((r) => ({ cells: [r.label, r.qty, r.unit === null ? "" : moneyZ(r.unit), r.amount === null ? "" : moneyZ(r.amount)], strong: r.kind !== "line" })),
    notes: ["Lập từ các lần tính giá thành đã ghi sổ; lần đã hủy không tính."],
  }, `s37-${from}-${to}.xlsx`);
  return (
    <div className="listpage">
      <div className="toolbar">
        <label className="tlabel">Từ tháng</label><MonthInput aria-label="Từ tháng" value={from} onChange={(e) => e.target.value && setFrom(e.target.value)} />
        <label className="tlabel">Đến tháng</label><MonthInput aria-label="Đến tháng" value={to} onChange={(e) => e.target.value && setTo(e.target.value)} />
        <div className="spacer" />
        <ExportButtons excel={excel} />
      </div>
      <ReportTop title="Thẻ tính giá thành sản phẩm, dịch vụ (S37-DN)" sub={`Từ tháng ${from.slice(5)}/${from.slice(0, 4)} đến tháng ${to.slice(5)}/${to.slice(0, 4)}`} />
      {d.error && <div className="alert err" role="alert">{String(d.error)}</div>}
      <div className="gridwrap">
        <table className="grid compact">
          <thead><tr><th>Khoản mục chi phí</th><th>Số lượng</th><th>Giá thành đơn vị</th><th>Số tiền</th></tr></thead>
          <tbody>
            {d.loading && <tr><td colSpan={4}>Đang tải...</td></tr>}
            {!d.loading && !rows.length && <tr><td colSpan={4}>Chưa có lần tính giá thành đã ghi sổ trong khoảng này.</td></tr>}
            {rows.map((r) => {
              const b = (x: string) => (r.kind === "line" ? x : <b>{x}</b>);
              return <tr key={r.key}><td>{r.run?.voucher_no ? <>{b(`Tháng ${r.run.month.slice(5)}/${r.run.month.slice(0, 4)}, chứng từ `)}<b>{vnoCell(r.run)}</b>{b(`. TK dở dang ${r.run.acct_wip}, thành phẩm ${r.run.acct_finished}`)}</> : b(r.label)}</td><td className="num">{r.qty}</td><td className="num">{r.unit === null ? "" : money(r.unit)}</td><td className="num">{r.amount === null ? "" : b(moneyZ(r.amount))}</td></tr>;
            })}
          </tbody>
        </table>
      </div>
      <p className="muted small">Mỗi tháng một khối theo các lần tính giá thành đã ghi sổ. Mẫu S37-DN đang chờ kế toán trưởng đối chiếu.</p>
    </div>
  );
}
