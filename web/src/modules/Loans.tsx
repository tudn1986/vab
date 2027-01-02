import { MoneyInput } from "../components/MoneyInput";
import { ForeignInput } from "../components/ForeignInput";
import { useCurrencies } from "../fx";
import { DateInput } from "../components/DateInput";
import { useMemo, useState } from "react";
import { api, errText } from "../api";
import { askConfirm } from "../components/Ask";
import { DataTable, type Col } from "../components/DataTable";
import { Icon } from "../components/Icons";
import { Modal } from "../components/Modal";
import { Picker } from "../components/Picker";
import { dmy, isoToday, minorText, moneyZ, uid } from "../format";
import { useApp, useLoad } from "../store";
import { InterestDialog, LoanHistoryView, LoanVoucherDialog } from "./LoanWork";

export interface LInst { due_date: string; principal: number; principal_fc?: number | null }
export interface Loan { id: number; code: string; name: string; lender_code: string; lender_name: string; account: string; amount: number; rate: string; start_date: string; maturity_date: string; purpose: string; status: string; note: string; installments: LInst[]; as_of: string; balance: number; short_term: number; long_term: number; monthly_interest: number; shared_with: number; side: string; day_basis: number; day_rule: string; interest_account: string; accrual_account: string; rates: { from_date: string; rate: string }[]; accrued: number; interest_to: string; version?: number; currency?: string; amount_fc?: number | null; balance_fc?: number | null; accrued_fc?: number | null }
interface Pair { account: string; lender_code: string; ledger: number; contracts: number; uncovered: number }
interface TermView { as_of: string; contracts: Loan[]; short_total: number; long_total: number; lend_short_total: number; lend_long_total: number; pairs: Pair[] }
export interface LForm { code: string; name: string; lender: string; account: string; amount: number; rate: string; start: string; maturity: string; purpose: string; note: string; side: string; basis: number; dayRule: string; interest: string; accrual: string; rates: RRow[]; currency?: string;  amountFc?: number }
export interface IRow { k: string; date: string; amount: number }
export interface RRow { k: string; date: string; rate: string }

const isDate = (s: string) => /^\d{4}-\d{2}-\d{2}$/.test(s);

export function buildLoan(f: LForm, rows: IRow[], isNew: boolean): { body?: object; error?: string } {
  if (isNew && !f.code.trim()) return { error: "Nhập số khế ước." };
  if (isNew && /\s/.test(f.code.trim())) return { error: "Số khế ước không có khoảng trắng." };
  if (!f.name.trim()) return { error: "Nhập tên khế ước." };
  if (!f.lender) return { error: f.side === "lend" ? "Chọn bên vay." : "Chọn bên cho vay." };
  const units = f.currency ? f.amountFc ?? 0 : f.amount;
  if (!(units > 0)) return { error: f.currency ? `Nhập số tiền vay theo ${f.currency}.` : "Số tiền vay phải lớn hơn 0." };
  const rate = f.rate.trim().replace(",", ".");
  if (rate && !/^\d+(\.\d{1,4})?$/.test(rate)) return { error: "Lãi suất ghi theo %/năm, ví dụ 8,5." };
  if (!isDate(f.start) || !isDate(f.maturity)) return { error: "Chọn ngày vay và ngày đáo hạn." };
  if (f.maturity < f.start) return { error: "Ngày đáo hạn phải từ ngày vay trở đi." };
  const rates = f.rates.filter((r) => r.date || r.rate.trim()).map((r) => ({ from_date: r.date, rate: r.rate.trim().replace(",", ".") }));
  for (const [i, r] of rates.entries()) {
    if (!isDate(r.from_date) || !/^\d+(\.\d{1,4})?$/.test(r.rate)) return { error: `Lần đổi lãi suất ${i + 1}: nhập ngày và lãi suất, ví dụ 9,2.` };
    if (r.from_date <= f.start || r.from_date > f.maturity) return { error: `Lần đổi lãi suất ${i + 1}: ngày áp dụng phải sau ngày vay và không quá ngày đáo hạn.` };
  }
  const used = rows.filter((r) => r.date || r.amount);
  for (const [i, r] of used.entries()) {
    if (!isDate(r.date) || !(r.amount > 0)) return { error: `Kỳ trả ${i + 1}: nhập ngày và số gốc.` };
    if (r.date < f.start || r.date > f.maturity) return { error: `Kỳ trả ${i + 1}: ngày trả phải trong thời hạn vay.` };
  }
  const sum = used.reduce((s, r) => s + r.amount, 0);
  if (used.length && sum !== units) return { error: `Tổng gốc của lịch trả là ${moneyZ(sum)}, phải bằng số tiền vay ${moneyZ(units)}.` };
  return {
    body: {
      code: isNew ? f.code.trim() : "", name: f.name.trim(), lender_code: f.lender, account: f.account, amount: f.amount, rate,
      start_date: f.start, maturity_date: f.maturity, purpose: f.purpose.trim(), note: f.note.trim(),
      installments: used.map((r) => (f.currency ? { due_date: r.date, principal: 0, principal_fc: r.amount } : { due_date: r.date, principal: r.amount })),
      ...(f.currency ? { currency: f.currency, amount_fc: units } : {}),
      side: f.side, day_basis: f.basis, day_rule: f.dayRule, interest_account: f.interest, accrual_account: f.accrual, rates,
    },
  };
}

export function evenSchedule(amount: number, start: string, maturity: string, n: number): IRow[] {
  if (!(n > 0) || !(amount > 0) || !isDate(start) || !isDate(maturity)) return [];
  const [y0, m0, d0] = start.split("-").map(Number);
  const [y1, m1] = maturity.split("-").map(Number);
  const months = Math.max(1, (y1 - y0) * 12 + (m1 - m0));
  const step = Math.max(1, Math.floor(months / n));
  const base = Math.floor(amount / n);
  return Array.from({ length: n }, (_, i) => {
    let date = maturity;
    if (i < n - 1) {
      const t = new Date(Date.UTC(y0, m0 - 1 + step * (i + 1), 1));
      const last = new Date(Date.UTC(t.getUTCFullYear(), t.getUTCMonth() + 1, 0)).getUTCDate();
      date = `${t.getUTCFullYear()}-${String(t.getUTCMonth() + 1).padStart(2, "0")}-${String(Math.min(d0, last)).padStart(2, "0")}`;
      if (date > maturity) date = maturity;
    }
    return { k: `${i}`, date, amount: i === n - 1 ? amount - base * (n - 1) : base };
  });
}

function LoanDialog({ item, side, onClose, onSaved }: { item: Loan | null; side: string; onClose: () => void; onSaved: () => void }) {
  const { leafAccounts, objects } = useApp();
  const [d, setD] = useState(item);
  const [f, setF] = useState<LForm>(() => ({ code: d?.code ?? "", name: d?.name ?? "", lender: d?.lender_code ?? "", account: d?.account ?? "", amount: d?.amount ?? 0, rate: (d?.rate ?? "").replace(".", ","), start: d?.start_date ?? isoToday(), maturity: d?.maturity_date ?? "", purpose: d?.purpose ?? "", note: d?.note ?? "", side: d?.side ?? side, basis: d?.day_basis ?? 365, dayRule: d?.day_rule ?? "first", interest: d?.interest_account ?? "", accrual: d?.accrual_account ?? "", rates: (d?.rates ?? []).map((x) => ({ k: uid(), date: x.from_date, rate: x.rate.replace(".", ",") })), currency: d?.currency ?? "", amountFc: d?.amount_fc ?? 0 }));
  const currencies = useCurrencies();
  const fc = f.currency ?? "";
  const minor = currencies.minorOf(fc);
  const show = (v: number) => (fc ? `${minorText(v, minor)} ${fc}` : moneyZ(v));
  const lend = f.side === "lend";
  const [work, setWork] = useState<"" | "draw" | "settle">("");
  const [rev, setRev] = useState(0);
  const [rows, setRows] = useState<IRow[]>(() => (d?.installments ?? []).map((x) => ({ k: uid(), date: x.due_date, amount: d?.currency ? x.principal_fc ?? 0 : x.principal })));
  const [n, setN] = useState("4");
  const [msg, setMsg] = useState<{ ok: boolean; t: string } | null>(null);
  const accs = useMemo(() => leafAccounts.filter((a) => a.code.startsWith(lend ? "128" : "341")).map((a) => ({ value: a.code, code: a.code, name: a.name })), [leafAccounts, lend]);
  const all = useMemo(() => leafAccounts.map((a) => ({ value: a.code, code: a.code, name: a.name })), [leafAccounts]);
  const lenders = useMemo(() => objects.filter((o) => o.active).map((o) => ({ value: o.code, code: o.code, name: o.name })), [objects]);
  const set = (k: string, p: Partial<IRow>) => setRows((rs) => rs.map((r) => (r.k === k ? { ...r, ...p } : r)));
  const save = async () => {
    const b = buildLoan(f, rows, !d);
    if (b.error) return setMsg({ ok: false, t: b.error });
    try {
      const r = d ? await api.put<Loan>(`/loan-contracts/${d.id}`, { ...b.body, expected_version: d.version }) : await api.post<Loan>("/loan-contracts", b.body, uid());
      setD(r); setMsg({ ok: true, t: d ? "Đã cất." : `Đã lập khế ước ${r.code}.` }); onSaved();
    } catch (e) { setMsg({ ok: false, t: errText(e) }); }
  };
  const status = async (s: string) => {
    if (!d) return;
    try { setD(await api.put<Loan>(`/loan-contracts/${d.id}/status`, { status: s })); onSaved(); setMsg({ ok: true, t: s === "closed" ? "Đã đánh dấu tất toán." : "Đã mở lại khế ước." }); } catch (e) { setMsg({ ok: false, t: errText(e) }); }
  };
  const refresh = async (t: string) => {
    if (!d) return;
    onSaved(); setRev((x) => x + 1); setMsg({ ok: true, t });
    try { setD(await api.get<Loan>(`/loan-contracts/${d.id}`, { as_of: d.as_of })); } catch (e) { setMsg({ ok: false, t: errText(e) }); }
  };
  const remove = async () => {
    if (!d || !(await askConfirm("Xóa khế ước", `Xóa khế ước ${d.code}? Chứng từ vay, trả nợ đã ghi sổ không bị xóa.`, { ok: "Xóa", danger: true }))) return;
    try { await api.del(`/loan-contracts/${d.id}`); onSaved(); onClose(); } catch (e) { setMsg({ ok: false, t: errText(e) }); }
  };
  return (
    <Modal wide title={`${d ? "" : "Thêm "}${d ? (lend ? "Khế ước cho vay" : "Khế ước vay") : lend ? "khế ước cho vay" : "khế ước vay"}${d ? ` ${d.code}` : ""}`} onClose={onClose} footer={<>
      {d && <button className="btn ghost danger" onClick={() => void remove()}>Xóa</button>}
      {d?.status === "active" && <button className="btn ghost" onClick={() => void status("closed")}>Đã tất toán</button>}
      {d?.status === "closed" && <button className="btn ghost" onClick={() => void status("active")}>Mở lại</button>}
      {d?.status === "active" && <button className="btn" onClick={() => setWork("draw")}>{lend ? "Giải ngân" : "Nhận nợ"}</button>}
      {d?.status === "active" && <button className="btn" onClick={() => setWork("settle")}>{lend ? "Thu nợ, thu lãi" : "Trả nợ, trả lãi"}</button>}
      <div className="spacer" /><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" onClick={() => void save()}>Cất</button></>}>
      {msg && <div className={`alert ${msg.ok ? "ok" : "err"}`} role={msg.ok ? undefined : "alert"}>{msg.t}</div>}
      {d && <div className="balstrip">
        <span>Dư nợ ngày {dmy(d.as_of)}: <b>{moneyZ(d.balance)}</b>{d.currency ? ` (${minorText(d.balance_fc ?? 0, currencies.minorOf(d.currency))} ${d.currency})` : ""}</span>
        <span>Ngắn hạn: <b>{moneyZ(d.short_term)}</b></span>
        <span>Dài hạn: <b>{moneyZ(d.long_term)}</b></span>
        {d.monthly_interest > 0 && <span>Lãi ước tính một tháng: <b>{moneyZ(d.monthly_interest)}</b></span>}
        <span>Lãi đã ghi sổ chưa {lend ? "thu" : "trả"}: <b>{moneyZ(d.accrued)}</b></span>
        {d.interest_to && <span>Đã tính lãi đến <b>{dmy(d.interest_to)}</b></span>}
        {d.shared_with > 1 && <span className="muted">Dư nợ của {lend ? "bên vay" : "bên cho vay"} chia cho {d.shared_with} khế ước, khế ước đáo hạn muộn nhận trước.</span>}
      </div>}
      <div className="form2">
        <label>Số khế ước (*)</label><input aria-label="Số khế ước" disabled={!!d} value={f.code} placeholder="VD: KU2026-01" onChange={(e) => setF({ ...f, code: e.target.value })} />
        <label>Tên khế ước (*)</label><input aria-label="Tên khế ước" value={f.name} onChange={(e) => setF({ ...f, name: e.target.value })} />
        <label>{lend ? "Bên vay (*)" : "Bên cho vay (*)"}</label><Picker items={lenders} value={f.lender} placeholder={lend ? "Tổ chức, cá nhân vay" : "Ngân hàng, tổ chức, cá nhân"} onChange={(v) => setF({ ...f, lender: v })} />
        <label>{lend ? "TK cho vay" : "TK vay"}</label><Picker items={accs} value={f.account} placeholder={lend ? "1283 (mặc định)" : "3411 (mặc định)"} onChange={(v) => setF({ ...f, account: v })} />
        {(currencies.on || fc) && <><label>Loại tiền</label><select aria-label="Loại tiền" value={fc} onChange={(e) => { setF({ ...f, currency: e.target.value, amountFc: 0, amount: 0 }); setRows([]); }}><option value="">VND</option>{currencies.list.map((c) => <option key={c.code} value={c.code}>{c.code}</option>)}</select></>}
        {fc
          ? <><label>Số tiền vay {fc} (*)</label><ForeignInput label="Số tiền vay nguyên tệ" minor={minor} value={f.amountFc ?? 0} onValue={(n) => setF({ ...f, amountFc: n })} />
            <label>Số đồng quy đổi</label><MoneyInput className="num" aria-label="Số tiền vay" value={f.amount} onValue={(n) => setF({ ...f, amount: n })} placeholder="Để trống: theo tỷ giá ngày vay" /></>
          : <><label>Số tiền vay (*)</label><MoneyInput className="num" aria-label="Số tiền vay" value={f.amount} onValue={(n) => setF({ ...f, amount: n })} /></>}
        <label>Lãi suất %/năm</label><input aria-label="Lãi suất" value={f.rate} placeholder="VD: 8,5" onChange={(e) => setF({ ...f, rate: e.target.value })} />
        <label>Ngày vay (*)</label><DateInput aria-label="Ngày vay" value={f.start} onChange={(e) => setF({ ...f, start: e.target.value })} />
        <label>Ngày đáo hạn (*)</label><DateInput aria-label="Ngày đáo hạn" value={f.maturity} onChange={(e) => setF({ ...f, maturity: e.target.value })} />
        <label>Số ngày của năm</label><select aria-label="Số ngày của năm" value={f.basis} onChange={(e) => setF({ ...f, basis: Number(e.target.value) })}><option value={365}>365 ngày</option><option value={360}>360 ngày</option></select>
        <label>Cách đếm ngày</label><select aria-label="Cách đếm ngày" value={f.dayRule} onChange={(e) => setF({ ...f, dayRule: e.target.value })}><option value="first">Tính ngày nhận tiền, bỏ ngày trả</option><option value="last">Bỏ ngày nhận tiền, tính ngày trả</option></select>
        <label>{lend ? "TK doanh thu lãi" : "TK chi phí lãi"}</label><Picker label="TK lãi" items={all} value={f.interest} placeholder={lend ? "515 (mặc định)" : "635 (mặc định)"} onChange={(v) => setF({ ...f, interest: v })} />
        <label>{lend ? "TK lãi phải thu" : "TK lãi phải trả"}</label><Picker label="TK lãi trích trước" items={all} value={f.accrual} placeholder={lend ? "1388 (mặc định)" : "335 (mặc định)"} onChange={(v) => setF({ ...f, accrual: v })} />
        <label>Mục đích vay</label><input aria-label="Mục đích vay" value={f.purpose} onChange={(e) => setF({ ...f, purpose: e.target.value })} />
        <label>Ghi chú</label><input aria-label="Ghi chú" value={f.note} onChange={(e) => setF({ ...f, note: e.target.value })} />
      </div>
      <div className="toolbar"><b>Lịch trả gốc</b><span className="muted small">Bỏ trống là trả một lần vào ngày đáo hạn.</span><div className="spacer" />
        <input className="num u-w-50" aria-label="Số kỳ" value={n} onChange={(e) => setN(e.target.value.replace(/\D/g, ""))} />
        <button className="btn ghost" onClick={() => setRows(evenSchedule(fc ? f.amountFc ?? 0 : f.amount, f.start, f.maturity, Number(n)).map((r) => ({ ...r, k: uid() })))}>Chia đều</button>
        <button className="btn ghost" onClick={() => setRows((rs) => [...rs, { k: uid(), date: "", amount: 0 }])}><Icon name="plus" size={15} /> Thêm kỳ</button>
      </div>
      {rows.length > 0 && <table className="grid edit compact">
        <thead><tr><th className="u-w-50">Kỳ</th><th>Ngày trả</th><th className="num">Số gốc</th><th className="u-w-36" /></tr></thead>
        <tbody>{rows.map((r, i) => <tr key={r.k}>
          <td className="center">{i + 1}</td>
          <td><DateInput aria-label={`Ngày trả kỳ ${i + 1}`} value={r.date} onChange={(e) => set(r.k, { date: e.target.value })} /></td>
          <td>{fc
            ? <ForeignInput label={`Số gốc kỳ ${i + 1}`} minor={minor} value={r.amount} onValue={(n) => set(r.k, { amount: n })} />
            : <MoneyInput className="num" aria-label={`Số gốc kỳ ${i + 1}`} value={r.amount} onValue={(n) => set(r.k, { amount: n })} />}</td>
          <td><button className="iconbtn small" aria-label="Xóa kỳ" onClick={() => setRows((rs) => rs.filter((x) => x.k !== r.k))}><Icon name="trash" size={14} /></button></td>
        </tr>)}</tbody>
        <tfoot><tr><td colSpan={2}>Cộng</td><td className="num">{show(rows.reduce((s, r) => s + r.amount, 0))}</td><td /></tr></tfoot>
      </table>}
      <div className="toolbar"><b>Các lần đổi lãi suất</b><span className="muted small">Lãi suất ở trên áp dụng từ ngày vay.</span><div className="spacer" />
        <button className="btn ghost" onClick={() => setF({ ...f, rates: [...f.rates, { k: uid(), date: "", rate: "" }] })}><Icon name="plus" size={15} /> Thêm lần đổi</button></div>
      {f.rates.length > 0 && <table className="grid edit compact">
        <thead><tr><th>Áp dụng từ ngày</th><th className="num">Lãi suất %/năm</th><th className="u-w-36" /></tr></thead>
        <tbody>{f.rates.map((x, i) => <tr key={x.k}>
          <td><DateInput aria-label={`Ngày đổi lãi suất ${i + 1}`} value={x.date} onChange={(e) => setF({ ...f, rates: f.rates.map((y) => (y.k === x.k ? { ...y, date: e.target.value } : y)) })} /></td>
          <td><input className="num" aria-label={`Lãi suất lần ${i + 1}`} value={x.rate} onChange={(e) => setF({ ...f, rates: f.rates.map((y) => (y.k === x.k ? { ...y, rate: e.target.value } : y)) })} /></td>
          <td><button className="iconbtn small" aria-label="Xóa lần đổi lãi suất" onClick={() => setF({ ...f, rates: f.rates.filter((y) => y.k !== x.k) })}><Icon name="trash" size={14} /></button></td>
        </tr>)}</tbody></table>}
      {d && <LoanHistoryView loan={d} rev={rev} onChanged={(t) => void refresh(t)} />}
      {d && work && <LoanVoucherDialog loan={d} kind={work} onClose={() => setWork("")} onDone={(t) => void refresh(t)} />}
      <p className="muted small">{lend ? "Giải ngân ghi Nợ TK cho vay / Có tiền; thu nợ ghi ngược lại." : "Nhận nợ ghi Nợ tiền / Có TK vay; trả nợ ghi ngược lại."} Chứng từ thu, chi thường có chọn đúng TK và đối tượng cũng được tính vào dư nợ. Phần gốc đến hạn trong 12 tháng tới lên chỉ tiêu ngắn hạn, phần còn lại lên chỉ tiêu dài hạn của bảng cân đối kế toán.</p>
    </Modal>
  );
}

export function LoansScreen() {
  const [asOf, setAsOf] = useState(isoToday());
  const [edit, setEdit] = useState<Loan | "borrow" | "lend" | null>(null);
  const [interest, setInterest] = useState(false);
  const [msg, setMsg] = useState("");
  const { bump } = useApp();
  const currencies = useCurrencies();
  const also = (x: Loan, v: number | null | undefined) => (x.currency ? <div className="muted small">{minorText(v ?? 0, currencies.minorOf(x.currency))} {x.currency}</div> : null);
  const v = useLoad(() => api.get<TermView>("/loan-contracts", { as_of: asOf }), [asOf]);
  const cols: Col<Loan>[] = [
    { key: "c", title: "Số khế ước", width: 120, render: (x) => x.code },
    { key: "n", title: "Tên khế ước", render: (x) => x.name },
    { key: "sd", title: "Loại", width: 80, render: (x) => (x.side === "lend" ? "Cho vay" : "Đi vay") },
    { key: "l", title: "Đối tác", render: (x) => `${x.lender_code} ${x.lender_name}` },
    { key: "a", title: "TK", width: 60, render: (x) => x.account },
    { key: "r", title: "Lãi %/năm", width: 80, align: "right", render: (x) => x.rate.replace(".", ",") },
    { key: "s", title: "Ngày vay", width: 95, render: (x) => dmy(x.start_date) },
    { key: "m", title: "Đáo hạn", width: 95, render: (x) => dmy(x.maturity_date) },
    { key: "t", title: "Số tiền vay", width: 125, align: "right", render: (x) => <>{moneyZ(x.amount)}{also(x, x.amount_fc)}</> },
    { key: "b", title: "Dư nợ", width: 125, align: "right", render: (x) => <>{moneyZ(x.balance)}{also(x, x.balance_fc)}</> },
    { key: "sh", title: "Ngắn hạn", width: 125, align: "right", render: (x) => moneyZ(x.short_term) },
    { key: "lg", title: "Dài hạn", width: 125, align: "right", render: (x) => moneyZ(x.long_term) },
    { key: "i", title: "Lãi một tháng", width: 115, align: "right", render: (x) => moneyZ(x.monthly_interest) },
    { key: "ac", title: "Lãi chưa trả, chưa thu", width: 125, align: "right", render: (x) => moneyZ(x.accrued) },
    { key: "st", title: "Tình trạng", width: 95, render: (x) => (x.status === "closed" ? "Đã tất toán" : "Còn hiệu lực") },
  ];
  const warn = (v.data?.pairs ?? []).filter((p) => p.uncovered > 0);
  return (
    <div className="listpage">
      <div className="toolbar"><b>Khế ước đi vay, cho vay</b><label>Dư nợ đến ngày</label><DateInput aria-label="Dư nợ đến ngày" value={asOf} onChange={(e) => setAsOf(e.target.value || isoToday())} />
        <div className="spacer" /><button className="btn" onClick={() => { setMsg(""); setInterest(true); }}>Tính lãi và ghi sổ</button><button className="btn" onClick={() => setEdit("lend")}><Icon name="plus" size={15} /> Thêm khế ước cho vay</button><button className="btn primary" onClick={() => setEdit("borrow")}><Icon name="plus" size={15} /> Thêm khế ước vay</button></div>
      {msg && <div className="alert ok" role="status">{msg}</div>}
      {v.data && <div className="balstrip"><span>Vay ngắn hạn (đến hạn trong 12 tháng): <b>{moneyZ(v.data.short_total)}</b></span><span>Vay dài hạn: <b>{moneyZ(v.data.long_total)}</b></span>{(v.data.lend_short_total > 0 || v.data.lend_long_total > 0) && <><span>Cho vay ngắn hạn: <b>{moneyZ(v.data.lend_short_total)}</b></span><span>Cho vay dài hạn: <b>{moneyZ(v.data.lend_long_total)}</b></span></>}</div>}
      {warn.map((p) => <div key={p.account + p.lender_code} className="alert warn">TK {p.account}, {p.lender_code}: dư nợ trên sổ {moneyZ(p.ledger)} vượt số tiền vay của các khế ước {moneyZ(p.uncovered)}. Phần vượt được tính vào khế ước đáo hạn muộn nhất.</div>)}
      <DataTable cols={cols} rows={v.data?.contracts ?? []} rowKey={(x) => String(x.id)} onOpen={setEdit} loading={v.loading} error={v.error} empty="Chưa có khế ước nào." />
      {interest && <InterestDialog onClose={() => setInterest(false)} onDone={(t) => { setMsg(t); bump(); }} />}
      {edit && <LoanDialog item={typeof edit === "string" ? null : edit} side={edit === "lend" ? "lend" : "borrow"} onClose={() => setEdit(null)} onSaved={bump} />}
    </div>
  );
}
