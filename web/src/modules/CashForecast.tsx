import { ReportTop } from "../components/ReportHead";
import { useDrillTo, type OpenDetail } from "../components/Drill";
import { useState } from "react";
import { api, errText } from "../api";
import { askConfirm } from "../components/Ask";
import { DataTable, type Col } from "../components/DataTable";
import { DateInput } from "../components/DateInput";
import { ExportButtons } from "../components/Export";
import { Icon } from "../components/Icons";
import { Modal } from "../components/Modal";
import { MoneyInput } from "../components/MoneyInput";
import { dmy, isoToday, moneyZ, uid } from "../format";
import { useApp, useLoad } from "../store";

export interface FlowItem { date: string; bucket: number; source: string; amount: number; code: string; name: string; memo: string; plan_id: number | null }
export interface Bucket { from: string; to: string; opening: number; inflow: number; outflow: number; closing: number }
interface Forecast { as_of: string; step: string; with_overdue: boolean; opening: number; accounts: { account: string; name: string; balance: number }[]; buckets: Bucket[]; overdue_in: number; overdue_out: number; items: FlowItem[]; lowest: number; lowest_on: string }
interface Plan { id: number; date: string; direction: string; amount: number; memo: string; repeat: string; until: string }

export const SOURCE: Record<string, string> = { receivable: "Phải thu khách hàng", payable: "Phải trả nhà cung cấp", loan: "Gốc khế ước vay, cho vay", interest: "Lãi khế ước", recurring: "Chứng từ định kỳ", plan: "Khoản dự kiến nhập tay" };
const REPEAT: Record<string, string> = { none: "Một lần", month: "Hằng tháng", quarter: "Hằng quý" };

export function pivot(items: FlowItem[], count: number, withOverdue: boolean): { source: string; dir: "in" | "out"; cells: number[]; overdue: number }[] {
  const out: { source: string; dir: "in" | "out"; cells: number[]; overdue: number }[] = [];
  for (const dir of ["in", "out"] as const) for (const source of Object.keys(SOURCE)) {
    const row = { source, dir, cells: Array<number>(count).fill(0), overdue: 0 };
    for (const i of items) {
      if (i.source !== source || (i.amount > 0) !== (dir === "in")) continue;
      const a = Math.abs(i.amount);
      if (i.bucket < 0) row.overdue += a;
      const b = i.bucket < 0 ? (withOverdue ? 0 : -1) : i.bucket;
      if (b >= 0 && b < count) row.cells[b] += a;
    }
    if (row.overdue || row.cells.some(Boolean)) out.push(row);
  }
  return out;
}

export function buildPlan(f: { date: string; direction: string; amount: number; memo: string; repeat: string; until: string }): { body?: object; error?: string } {
  if (!f.date) return { error: "Nhập ngày dự kiến." };
  if (!(f.amount > 0)) return { error: "Số tiền phải lớn hơn 0." };
  if (!f.memo.trim()) return { error: "Nhập nội dung khoản thu, chi." };
  if (f.repeat !== "none" && f.until && f.until < f.date) return { error: "Ngày cuối phải từ ngày dự kiến trở đi." };
  return { body: { ...f, memo: f.memo.trim(), until: f.repeat === "none" ? "" : f.until } };
}

function PlanDialog({ item, onClose, onSaved }: { item: Plan | null; onClose: () => void; onSaved: () => void }) {
  const [f, setF] = useState({ date: item?.date ?? isoToday(), direction: item?.direction ?? "out", amount: item?.amount ?? 0, memo: item?.memo ?? "", repeat: item?.repeat || "none", until: item?.until ?? "" });
  const [err, setErr] = useState("");
  const save = async () => {
    const b = buildPlan(f);
    if (b.error) { setErr(b.error); return; }
    try { if (item) await api.put(`/cash-plans/${item.id}`, b.body); else await api.post("/cash-plans", b.body, uid()); onSaved(); onClose(); } catch (e) { setErr(errText(e)); }
  };
  const remove = async () => {
    if (!item || !(await askConfirm("Xóa khoản dự kiến", `Xóa "${item.memo}"?`, { ok: "Xóa", danger: true }))) return;
    try { await api.del(`/cash-plans/${item.id}`); onSaved(); onClose(); } catch (e) { setErr(errText(e)); }
  };
  return (
    <Modal title={item ? "Sửa khoản dự kiến" : "Thêm khoản thu, chi dự kiến"} onClose={onClose} footer={<>{item && <button className="btn ghost danger" onClick={() => void remove()}>Xóa</button>}<div className="spacer" /><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" onClick={() => void save()}>Cất</button></>}>
      {err && <div className="alert err" role="alert">{err}</div>}
      <div className="form2">
        <label>Loại</label><select aria-label="Loại khoản dự kiến" value={f.direction} onChange={(e) => setF({ ...f, direction: e.target.value })}><option value="out">Chi</option><option value="in">Thu</option></select>
        <label>Nội dung (*)</label><input aria-label="Nội dung khoản dự kiến" value={f.memo} placeholder="VD: lương tháng, tiền thuê văn phòng" onChange={(e) => setF({ ...f, memo: e.target.value })} />
        <label>Số tiền (*)</label><MoneyInput className="num" aria-label="Số tiền dự kiến" value={f.amount} onValue={(n) => setF({ ...f, amount: n })} />
        <label>Ngày dự kiến (*)</label><DateInput aria-label="Ngày dự kiến" value={f.date} onChange={(e) => setF({ ...f, date: e.target.value })} />
        <label>Lặp lại</label><select aria-label="Lặp lại" value={f.repeat} onChange={(e) => setF({ ...f, repeat: e.target.value })}>{Object.entries(REPEAT).map(([k, t]) => <option key={k} value={k}>{t}</option>)}</select>
        {f.repeat !== "none" && <><label>Đến ngày</label><DateInput aria-label="Lặp lại đến ngày" value={f.until} onChange={(e) => setF({ ...f, until: e.target.value })} /></>}
      </div>
    </Modal>
  );
}

export function CashForecastScreen() {
  const { dataRev } = useApp();
  const [asOf, setAsOf] = useState(isoToday());
  const [step, setStep] = useState("week");
  const [count, setCount] = useState(8);
  const [overdue, setOverdue] = useState(false);
  const [rev, setRev] = useState(0);
  const [bucket, setBucket] = useState<number | null>(null);
  const [edit, setEdit] = useState<Plan | "new" | null>(null);
  const v = useLoad(() => api.get<Forecast>("/cash-forecast", { as_of: asOf, step, count: String(count), overdue: overdue ? "1" : "0" }), [asOf, step, count, overdue, rev, dataRev]);
  const plans = useLoad(() => api.get<Plan[]>("/cash-plans"), [rev]);
  const d = v.data;
  const rows = d ? pivot(d.items, d.buckets.length, d.with_overdue) : [];
  const items = (d?.items ?? []).filter((i) => bucket === null || i.bucket === bucket);
  const cols: Col<FlowItem>[] = [
    { key: "d", title: "Đến hạn", width: 100, render: (i) => <>{dmy(i.date)}{i.bucket < 0 && <span className="errc"> quá hạn</span>}</>, text: (i) => dmy(i.date) },
    { key: "s", title: "Nguồn", width: 190, render: (i) => SOURCE[i.source] ?? i.source },
    { key: "o", title: "Đối tượng", render: (i) => `${i.code} ${i.name}`.trim() },
    { key: "m", title: "Nội dung", render: (i) => i.memo },
    { key: "i", title: "Thu", width: 130, align: "right", render: (i) => (i.amount > 0 ? moneyZ(i.amount) : ""), sum: (i) => Math.max(i.amount, 0) },
    { key: "c", title: "Chi", width: 130, align: "right", render: (i) => (i.amount < 0 ? moneyZ(-i.amount) : ""), sum: (i) => Math.max(-i.amount, 0) },
  ];
  const drill = useDrillTo("Dự báo dòng tiền"), books: Record<string, OpenDetail | undefined> = { receivable: drill("sell", "debtinv"), payable: drill("buy", "debtinv") };
  const planOf = (i: FlowItem) => (i.plan_id === null ? undefined : plans.data?.find((p) => p.id === i.plan_id));
  const openItem = (i: FlowItem) => { const p = planOf(i); if (p) setEdit(p); else books[i.source]?.({ object: i.code, to: asOf }); };
  const pcols: Col<Plan>[] = [
    { key: "d", title: "Ngày", width: 100, render: (p) => dmy(p.date) },
    { key: "t", title: "Loại", width: 60, render: (p) => (p.direction === "in" ? "Thu" : "Chi") },
    { key: "m", title: "Nội dung", render: (p) => p.memo },
    { key: "a", title: "Số tiền", width: 130, align: "right", render: (p) => moneyZ(p.amount) },
    { key: "r", title: "Lặp lại", width: 190, render: (p) => `${REPEAT[p.repeat || "none"]}${p.until ? ` đến ${dmy(p.until)}` : ""}` },
  ];
  const line = (title: string, cells: number[], od: number, strong = false) => (
    <tr key={title} style={strong ? { fontWeight: 600 } : undefined}><td>{title}</td><td className="num">{od ? moneyZ(od) : ""}</td>{cells.map((n, i) => <td key={i} className={"num" + (n < 0 ? " errc" : "")}>{moneyZ(n)}</td>)}</tr>
  );
  return (
    <div className="listpage">
      <div className="toolbar">
        <label>Số dư tiền đến ngày</label><DateInput aria-label="Số dư tiền đến ngày" value={asOf} onChange={(e) => setAsOf(e.target.value || isoToday())} />
        <label>Xem theo</label><select aria-label="Xem theo" value={step} onChange={(e) => { setStep(e.target.value); setCount(e.target.value === "week" ? 8 : 6); setBucket(null); }}><option value="week">Tuần</option><option value="month">Tháng</option></select>
        <label>Số kỳ</label><select aria-label="Số kỳ" value={count} onChange={(e) => { setCount(Number(e.target.value)); setBucket(null); }}>{(step === "week" ? [4, 8, 13] : [3, 6, 12]).map((n) => <option key={n}>{n}</option>)}</select>
        <label className="chk"><input type="checkbox" checked={overdue} onChange={(e) => setOverdue(e.target.checked)} /> Tính khoản quá hạn vào kỳ đầu</label>
        <div className="spacer" /><ExportButtons /><button className="btn primary" onClick={() => setEdit("new")}><Icon name="plus" size={15} /> Thêm khoản dự kiến</button>
      </div>
      <ReportTop title="Dự báo dòng tiền" sub={`Từ số dư đến ngày ${dmy(asOf)}, ${count} ${step === "week" ? "tuần" : "tháng"} tới`} source="từ sổ, chứng từ và khoản dự kiến" />
      {v.error && <div className="alert err" role="alert">{v.error}</div>}
      {d && <>
        {d.lowest < 0 && <div className="alert warn" role="status">Đến {dmy(d.lowest_on)} thiếu khoảng {moneyZ(-d.lowest)} đồng nếu các khoản thu, chi đúng hạn.</div>}
        <div className="balstrip">
          <span>Tiền hiện có <b>{moneyZ(d.opening)}</b></span>
          <span>Số dư thấp nhất <b>{moneyZ(d.lowest)}</b> ({dmy(d.lowest_on)})</span>
          <span>Quá hạn phải thu <b>{moneyZ(d.overdue_in)}</b></span><span>Quá hạn phải trả <b>{moneyZ(d.overdue_out)}</b></span>
        </div>
        <div className="gridwrap"><table className="grid compact" data-testid="cash-forecast">
          <thead><tr><th style={{ minWidth: 200 }}>Chỉ tiêu</th><th className="num">Quá hạn</th>{d.buckets.map((b, i) => <th key={b.from} className="num"><button className={"btn small ghost" + (bucket === i ? " on" : "")} aria-pressed={bucket === i} title="Xem các khoản của kỳ này" onClick={() => setBucket(bucket === i ? null : i)}>{dmy(b.from).slice(0, 5)} đến {dmy(b.to).slice(0, 5)}</button></th>)}</tr></thead>
          <tbody>
            {line("Tiền đầu kỳ", d.buckets.map((b) => b.opening), 0)}
            {rows.filter((r) => r.dir === "in").map((r) => line(`Thu: ${SOURCE[r.source]}`, r.cells, r.overdue))}
            {line("Cộng thu", d.buckets.map((b) => b.inflow), 0, true)}
            {rows.filter((r) => r.dir === "out").map((r) => line(`Chi: ${SOURCE[r.source]}`, r.cells, r.overdue))}
            {line("Cộng chi", d.buckets.map((b) => b.outflow), 0, true)}
            {line("Tiền cuối kỳ", d.buckets.map((b) => b.closing), 0, true)}
          </tbody>
        </table></div>
      </>}
      <div className="toolbar"><b>Chi tiết các khoản{bucket !== null && d ? ` từ ${dmy(d.buckets[bucket]?.from)} đến ${dmy(d.buckets[bucket]?.to)}` : ""}</b>{bucket !== null && <button className="btn small ghost" onClick={() => setBucket(null)}>Xem tất cả</button>}</div>
      <DataTable cols={cols} rows={items} rowKey={(i) => `${i.source}|${i.date}|${i.code}|${i.memo}|${i.amount}|${i.plan_id ?? ""}`} onOpen={openItem} openCol="o" canOpen={(i) => !!planOf(i) || (!!i.code && !!books[i.source])} openTitle="Xem công nợ theo hóa đơn, hoặc khoản dự kiến" loading={v.loading} empty="Không có khoản thu, chi nào đến hạn." sumLabel="Cộng" />
      <div className="toolbar"><b>Khoản dự kiến nhập tay</b><span className="muted small">Lương, thuế, tiền thuê và các khoản chưa có chứng từ. Mở một dòng để sửa hoặc xóa.</span></div>
      <DataTable cols={pcols} rows={plans.data ?? []} rowKey={(p) => String(p.id)} onOpen={setEdit} error={plans.error} empty="Chưa có khoản dự kiến nào." />
      <p className="muted small">Công nợ lấy theo hạn thanh toán của chứng từ; chứng từ không có hạn coi như đến hạn ngay. Lãi khế ước là số ước tính theo dư nợ và lịch trả gốc. Khoản chưa có trong VAB thì nhập tay để dự báo đủ.</p>
      {edit && <PlanDialog item={edit === "new" ? null : edit} onClose={() => setEdit(null)} onSaved={() => setRev((r) => r + 1)} />}
    </div>
  );
}
