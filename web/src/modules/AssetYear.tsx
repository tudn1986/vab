import { ReportTop } from "../components/ReportHead";
import { useMemo, useState } from "react";
import { api } from "../api";
import { exportTable, ExportButtons } from "../components/Export";
import { moneyZ } from "../format";
import { useLoad } from "../store";
import { CellLink } from "../components/Drill";
import { useReportParams } from "../drill";
import { AssetDetailDialog, type AssetKind, type AssetView } from "./Assets";

export interface YearSchedule { month: string; amount: number; accumulated: number }
export interface YearCard { asset: AssetView; schedule: YearSchedule[] }
export interface YearRow { id: number; code: string; name: string; group: string; cost: number; open: number; months: number[]; total: number; close: number; remaining: number }
export interface YearGroup { group: string; rows: YearRow[]; sum: YearRow }

const zero = (group: string): YearRow => ({ id: 0, code: "", name: "", group, cost: 0, open: 0, months: Array(12).fill(0), total: 0, close: 0, remaining: 0 });

export function yearRow(c: YearCard, year: number): YearRow | null {
  const a = c.asset;
  const y = String(year);
  if (a.in_service.slice(0, 4) > y) return null;
  if (a.disposed_on && a.disposed_on.slice(0, 4) < y) return null;
  const sch = [...c.schedule].sort((p, q) => p.month.localeCompare(q.month));
  const inYear = sch.filter((l) => l.month.slice(0, 4) === y);
  const before = sch.filter((l) => l.month.slice(0, 4) < y);
  const open = inYear.length ? inYear[0].accumulated - inYear[0].amount : before.length ? before[before.length - 1].accumulated : a.depreciated_before;
  const months: number[] = Array(12).fill(0);
  for (const l of inYear) months[Number(l.month.slice(5, 7)) - 1] += l.amount;
  const total = months.reduce((s, v) => s + v, 0);
  const close = open + total;
  return { id: a.id, code: a.code, name: a.name, group: a.expense_account, cost: a.cost, open, months, total, close, remaining: a.cost - close };
}

export function yearTable(cards: YearCard[], year: number, kind: AssetKind): YearGroup[] {
  const rows = cards.filter((c) => c.asset.kind === kind).map((c) => yearRow(c, year)).filter((r): r is YearRow => r !== null);
  const by = new Map<string, YearRow[]>();
  for (const r of rows) by.set(r.group, [...(by.get(r.group) ?? []), r]);
  const add = (s: YearRow, r: YearRow) => {
    s.cost += r.cost; s.open += r.open; s.total += r.total; s.close += r.close; s.remaining += r.remaining;
    r.months.forEach((v, i) => (s.months[i] += v));
  };
  const groups = [...by.keys()].sort().map((g) => {
    const list = by.get(g)!.sort((p, q) => p.code.localeCompare(q.code));
    const sum = zero(g);
    list.forEach((r) => add(sum, r));
    return { group: g, rows: list, sum };
  });
  const all = zero("");
  rows.forEach((r) => add(all, r));
  return [...groups, { group: "", rows: [], sum: all }];
}

const MONTHS = Array.from({ length: 12 }, (_, i) => `T${i + 1}`);

export function AssetYearTable() {
  const [p, setP] = useReportParams("assetyear");
  const year = Number(p.year) || new Date().getFullYear(), kind: AssetKind = p.kind === "prepaid" ? "prepaid" : "fixed";
  const setYear = (v: number) => setP({ year: String(v) }), setKind = (v: AssetKind) => setP({ kind: v });
  const [open, setOpen] = useState<number | null>(null);
  const d = useLoad(async () => {
    const list = await api.get<AssetView[]>("/assets");
    return Promise.all(list.map((a) => api.get<YearCard>(`/assets/${a.id}`)));
  }, []);
  const groups = useMemo(() => yearTable(d.data ?? [], year, kind), [d.data, year, kind]);
  const fixed = kind === "fixed";
  const title = fixed ? "BẢNG TÍNH VÀ PHÂN BỔ KHẤU HAO TSCĐ THEO NĂM" : "BẢNG PHÂN BỔ CÔNG CỤ DỤNG CỤ, CHI PHÍ TRẢ TRƯỚC THEO NĂM";
  const cells = (r: YearRow, label?: string) => [label ?? r.code, label ? "" : r.name, moneyZ(r.cost), moneyZ(r.open), ...r.months.map(moneyZ), moneyZ(r.total), moneyZ(r.close), moneyZ(r.remaining)];
  const excel = () => exportTable({
    title, period: `Năm ${year}`, form: fixed ? "Bảng phân bổ số 3 (theo năm)" : "",
    columns: [{ label: "Mã" }, { label: "Tên" }, { label: fixed ? "Nguyên giá" : "Giá trị", numeric: true }, { label: "Lũy kế đầu năm", numeric: true }, ...MONTHS.map((m) => ({ label: m, numeric: true })), { label: "Cả năm", numeric: true }, { label: "Lũy kế cuối năm", numeric: true }, { label: "Còn lại", numeric: true }],
    rows: groups.flatMap((g) => g.group
      ? [{ cells: [`Bộ phận theo TK chi phí ${g.group}`, ...Array(18).fill("")], strong: true }, ...g.rows.map((r) => ({ cells: cells(r) })), { cells: cells(g.sum, `Cộng TK ${g.group}`), strong: true }]
      : [{ cells: cells(g.sum, "Tổng cộng"), strong: true }]),
    notes: ["Bộ phận sử dụng lấy theo tài khoản chi phí của thẻ."],
  }, `${fixed ? "khau-hao" : "phan-bo-ccdc"}-${year}.xlsx`);
  return (
    <div className="listpage">
      <div className="toolbar">
        <label className="tlabel">Năm</label>
        <input type="number" aria-label="Năm" className="u-w-90" value={year} onChange={(e) => Number(e.target.value) > 1900 && setYear(Number(e.target.value))} />
        <select aria-label="Loại" value={kind} onChange={(e) => setKind(e.target.value as AssetKind)}>
          <option value="fixed">Tài sản cố định</option>
          <option value="prepaid">Công cụ dụng cụ, chi phí trả trước</option>
        </select>
        <div className="spacer" />
        <ExportButtons excel={excel} />
      </div>
      <ReportTop title={fixed ? "Bảng tính và phân bổ khấu hao TSCĐ theo năm" : "Bảng phân bổ công cụ dụng cụ, chi phí trả trước theo năm"} sub={`Năm ${year}`} source="từ thẻ tài sản" />
      {d.error && <div className="alert err" role="alert">{String(d.error)}</div>}
      <p className="muted small">Bộ phận sử dụng lấy theo tài khoản chi phí của thẻ (627, 641, 642...).</p>
      <div className="gridwrap">
        <table className="grid compact">
          <thead><tr><th>Mã</th><th>Tên</th><th>{fixed ? "Nguyên giá" : "Giá trị"}</th><th>Lũy kế đầu năm</th>{MONTHS.map((m) => <th key={m}>{m}</th>)}<th>Cả năm</th><th>Lũy kế cuối năm</th><th>Còn lại</th></tr></thead>
          <tbody>
            {d.loading && <tr><td colSpan={19}>Đang tải...</td></tr>}
            {!d.loading && groups.length === 1 && <tr><td colSpan={19}>Năm {year} không có thẻ nào.</td></tr>}
            {groups.length > 1 && groups.map((g) => g.group ? [
              <tr key={"h" + g.group} className="grouprow"><td colSpan={19}><b>Bộ phận theo TK chi phí {g.group}</b></td></tr>,
              ...g.rows.map((r) => <tr key={r.id} className="openable" onDoubleClick={() => setOpen(r.id)}>{cells(r).map((c, i) => <td key={i} className={i > 1 ? "num" : ""}>{i === 0 ? <CellLink open={() => setOpen(r.id)} title="Xem thẻ và lịch khấu hao từng tháng">{c}</CellLink> : c}</td>)}</tr>),
              <tr key={"s" + g.group} className="sumrow">{cells(g.sum, `Cộng TK ${g.group}`).map((c, i) => <td key={i} className={i > 1 ? "num" : ""}><b>{c}</b></td>)}</tr>,
            ] : <tr key="all" className="sumrow">{cells(g.sum, "Tổng cộng").map((c, i) => <td key={i} className={i > 1 ? "num" : ""}><b>{c}</b></td>)}</tr>)}
          </tbody>
        </table>
      </div>
      {open !== null && <AssetDetailDialog id={open} onClose={() => setOpen(null)} />}
    </div>
  );
}
