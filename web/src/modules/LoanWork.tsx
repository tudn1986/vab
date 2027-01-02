import { useMemo, useState } from "react";
import { api, errText } from "../api";
import { askReason } from "../components/Ask";
import { DataTable, type Col } from "../components/DataTable";
import { DateInput } from "../components/DateInput";
import { Modal } from "../components/Modal";
import { MoneyInput } from "../components/MoneyInput";
import { ForeignInput } from "../components/ForeignInput";
import { useCurrencies } from "../fx";
import { Picker } from "../components/Picker";
import { dmy, isoToday, minorText, moneyZ, rangeOf, rateParse, rateText, uid } from "../format";
import { useApp, useLoad } from "../store";
import { useOpenRow, vnoCell } from "./Books";
import type { Loan } from "./Loans";

export interface Segment { from: string; to: string; days: number; balance: number; rate: string; interest: number }
export interface InterestLine { contract_id: number; code: string; name: string; side: string; lender_code: string; lender_name: string; from: string; to: string; segments: Segment[]; computed: number; interest_account: string; accrual_account: string; note: string; currency?: string; computed_fc?: number | null; rate_fx?: string }
interface InterestView { id: number; contract_id: number; code: string; from: string; to: string; computed: number; amount: number; note: string; segments: Segment[]; voucher_id: string; voucher_no: string }
interface LVoucher { id: number; kind: string; date: string; principal: number; accrued: number; interest: number; voucher_id: string; voucher_no: string; voucher_type: string }
export interface PickRow { on: boolean; amount: number; note: string;  fc?: number; rate?: string }

export function buildInterest(from: string, to: string, lines: InterestLine[], picks: Record<number, PickRow>): { body?: object; error?: string } {
  const out: { contract_id: number; amount: number | null; note: string; amount_fc?: number; rate?: string }[] = [];
  for (const l of lines) {
    const p = picks[l.contract_id];
    if (!p?.on) continue;
    if (l.currency) {
      const fc = p.fc ?? l.computed_fc ?? 0;
      const rate = p.rate?.trim() ? rateParse(p.rate) : l.rate_fx ?? "";
      if (!(fc > 0)) return { error: `Khế ước ${l.code}: số lãi ${l.currency} phải lớn hơn 0.` };
      if (!(Number(rate) > 0)) return { error: `Khế ước ${l.code}: nhập tỷ giá ${l.currency}.` };
      if (fc !== l.computed_fc && !p.note.trim()) return { error: `Khế ước ${l.code}: ghi lý do vì số lãi khác số tính được.` };
      out.push({ contract_id: l.contract_id, amount: null, amount_fc: fc, rate, note: p.note.trim() });
      continue;
    }
    if (!(p.amount > 0)) return { error: `Khế ước ${l.code}: số lãi phải lớn hơn 0.` };
    if (p.amount !== l.computed && !p.note.trim()) return { error: `Khế ước ${l.code}: ghi lý do vì số lãi khác số tính được.` };
    out.push({ contract_id: l.contract_id, amount: p.amount === l.computed ? null : p.amount, note: p.note.trim() });
  }
  if (!out.length) return { error: "Chọn ít nhất một khế ước." };
  return { body: { from, to, contracts: out } };
}

const segText = (s: Segment[], show: (n: number) => string = moneyZ) => s.map((x) => `${dmy(x.from)} đến ${dmy(x.to)}: ${x.days} ngày × ${show(x.balance)} × ${x.rate.replace(".", ",")}% = ${show(x.interest)}`).join("\n");

export function InterestDialog({ onClose, onDone }: { onClose: () => void; onDone: (msg: string) => void }) {
  const [r, setR] = useState(() => rangeOf("month"));
  const [edits, setEdits] = useState<Record<number, Partial<PickRow>>>({});
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const { minorOf } = useCurrencies();
  const inFc = (l: InterestLine) => (n: number) => (l.currency ? `${minorText(n, minorOf(l.currency))} ${l.currency}` : moneyZ(n));
  const v = useLoad(() => (r.from && r.to ? api.get<InterestLine[]>("/loan-interest/preview", { from: r.from, to: r.to }) : Promise.resolve([])), [r.from, r.to]);
  const lines = v.data ?? [];
  const picks = Object.fromEntries(lines.map((l) => [l.contract_id, { on: l.computed > 0 || (l.computed_fc ?? 0) > 0, amount: l.computed, note: "", ...edits[l.contract_id] }])) as Record<number, PickRow>;
  const set = (id: number, p: Partial<PickRow>) => setEdits((e) => ({ ...e, [id]: { ...e[id], ...p } }));
  const range = (p: Partial<typeof r>) => { setR({ ...r, ...p }); setEdits({}); setErr(""); };
  const save = async () => {
    const b = buildInterest(r.from, r.to, lines, picks);
    if (b.error) { setErr(b.error); return; }
    setBusy(true); setErr("");
    try { const x = await api.post<InterestView[]>("/loan-interest", b.body, uid()); onDone(`Đã ghi sổ lãi của ${x.length} khế ước: ${x.map((i) => i.voucher_no).join(", ")}.`); onClose(); } catch (e) { setErr(errText(e)); setBusy(false); }
  };
  return (
    <Modal wide="xl" title="Tính lãi khế ước và ghi sổ" onClose={onClose} footer={<><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" disabled={busy || !lines.length} onClick={() => void save()}>Ghi sổ lãi</button></>}>
      {(err || v.error) && <div className="alert err" role="alert">{err || v.error}</div>}
      <div className="toolbar"><label>Từ ngày</label><DateInput aria-label="Tính lãi từ ngày" value={r.from} onChange={(e) => range({ from: e.target.value })} /><label>đến ngày</label><DateInput aria-label="Tính lãi đến ngày" value={r.to} onChange={(e) => range({ to: e.target.value })} /></div>
      <table className="grid edit">
        <thead><tr><th className="u-w-32" /><th className="u-w-130">Khế ước</th><th>Dư nợ từng khoảng ngày</th><th className="u-w-110">Hạch toán</th><th className="num u-w-120">Lãi tính được</th><th className="num u-w-130">Lãi ghi sổ</th><th className="u-w-170">Lý do điều chỉnh</th></tr></thead>
        <tbody>
          {!lines.length && <tr><td colSpan={7} className="muted">{v.loading ? "Đang tính..." : "Không có khế ước còn hiệu lực."}</td></tr>}
          {lines.map((l) => {
            const p = picks[l.contract_id];
            return <tr key={l.contract_id}>
              <td><input type="checkbox" aria-label={`Ghi sổ lãi ${l.code}`} checked={p.on} disabled={!l.computed && !l.computed_fc} onChange={(e) => set(l.contract_id, { on: e.target.checked })} /></td>
              <td><b>{l.code}</b><div className="small muted">{l.side === "lend" ? "Cho vay" : "Đi vay"}, {l.lender_name}</div></td>
              <td className="small u-ws-pre-line">{segText(l.segments, inFc(l))}{l.note && <div className="muted">{l.note}</div>}</td>
              <td className="small">{l.side === "lend" ? `Nợ ${l.accrual_account} / Có ${l.interest_account}` : `Nợ ${l.interest_account} / Có ${l.accrual_account}`}</td>
              <td className="num">{moneyZ(l.computed)}{l.currency ? <div className="muted small">{inFc(l)(l.computed_fc ?? 0)}</div> : null}</td>
              <td>{l.currency
                ? <><ForeignInput label={`Lãi ghi sổ ${l.code}`} minor={minorOf(l.currency)} value={p.fc ?? l.computed_fc ?? 0} onValue={(n) => set(l.contract_id, { fc: n })} />
                  <input className="num" aria-label={`Tỷ giá ${l.code}`} value={p.rate ?? ""} placeholder={l.rate_fx ? rateText(l.rate_fx) : "Tỷ giá"} onChange={(e) => set(l.contract_id, { rate: e.target.value })} /></>
                : <MoneyInput className="num" aria-label={`Lãi ghi sổ ${l.code}`} value={p.amount} onValue={(n) => set(l.contract_id, { amount: n })} />}</td>
              <td><input aria-label={`Lý do ${l.code}`} value={p.note} onChange={(e) => set(l.contract_id, { note: e.target.value })} /></td>
            </tr>;
          })}
        </tbody>
        {lines.length > 0 && <tfoot><tr><td colSpan={4}>Cộng</td><td className="num">{moneyZ(lines.reduce((a, l) => a + l.computed, 0))}</td><td className="num">{moneyZ(lines.reduce((a, l) => a + (picks[l.contract_id].on ? picks[l.contract_id].amount : 0), 0))}</td><td /></tr></tfoot>}
      </table>
      <p className="muted small">Lãi một ngày bằng dư nợ gốc nhân lãi suất năm chia số ngày của năm khai trên khế ước. Mỗi khế ước một chứng từ, ghi vào ngày cuối kỳ. Đối chiếu với thông báo lãi của ngân hàng; nếu lệch thì sửa số ghi sổ và ghi lý do. Lãi đủ điều kiện vốn hóa thì đổi TK chi phí lãi trên khế ước.</p>
    </Modal>
  );
}

export interface LVForm { date: string; cash: string; principal: number; accrued: number; interest: number; memo: string;  currency?: string; rate?: string; inDong?: boolean }
export function buildLoanVoucher(kind: string, f: LVForm): { body?: object; error?: string } {
  if (!f.date) return { error: "Nhập ngày chứng từ." };
  if (!f.cash) return { error: "Chọn TK tiền." };
  if (kind === "draw" && !(f.principal > 0)) return { error: "Nhập số tiền gốc." };
  if (f.principal + f.accrued + f.interest <= 0) return { error: "Nhập số tiền gốc hoặc lãi." };
  const accrued = kind === "draw" ? 0 : f.accrued;
  const interest = kind === "draw" ? 0 : f.interest;
  const head = { kind, date: f.date, cash_account: f.cash, memo: f.memo.trim() };
  if (f.currency) return { body: { ...head, principal_fc: f.principal, accrued_fc: accrued, interest_fc: interest, rate: f.rate?.trim() ? rateParse(f.rate) : "", cash_functional: !!f.inDong } };
  return { body: { ...head, principal: f.principal, accrued, interest } };
}

export function LoanVoucherDialog({ loan, kind, onClose, onDone }: { loan: Loan; kind: "draw" | "settle"; onClose: () => void; onDone: (msg: string) => void }) {
  const { leafAccounts } = useApp();
  const lend = loan.side === "lend";
  const cash = useMemo(() => leafAccounts.filter((a) => /^11[12]/.test(a.code)).map((a) => ({ value: a.code, code: a.code, name: a.name })), [leafAccounts]);
  const fc = loan.currency ?? "";
  const { minorOf } = useCurrencies();
  const [f, setF] = useState<LVForm>({ date: isoToday(), cash: cash.find((c) => c.code.startsWith("112"))?.code ?? "", principal: kind === "draw" ? Math.max(fc ? (loan.amount_fc ?? 0) - (loan.balance_fc ?? 0) : loan.amount - loan.balance, 0) : 0, accrued: kind === "settle" ? (fc ? loan.accrued_fc ?? 0 : loan.accrued) : 0, interest: 0, memo: "", currency: fc, rate: "", inDong: false });
  const money = (label: string, value: number, onValue: (n: number) => void) => (fc
    ? <ForeignInput label={label} minor={minorOf(fc)} value={value} onValue={onValue} />
    : <MoneyInput className="num" aria-label={label} value={value} onValue={onValue} />);
  const show = (n: number) => (fc ? `${minorText(n, minorOf(fc))} ${fc}` : moneyZ(n));
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const title = kind === "draw" ? (lend ? "Giải ngân cho vay" : "Nhận tiền vay") : lend ? "Thu nợ, thu lãi" : "Trả nợ, trả lãi";
  const save = async () => {
    const b = buildLoanVoucher(kind, f);
    if (b.error) { setErr(b.error); return; }
    setBusy(true); setErr("");
    try { const r = await api.post<LVoucher>(`/loan-contracts/${loan.id}/vouchers`, b.body, uid()); onDone(`Đã ghi sổ ${r.voucher_no}.`); onClose(); } catch (e) { setErr(errText(e)); setBusy(false); }
  };
  return (
    <Modal title={`${title}: ${loan.code}`} onClose={onClose} footer={<><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" disabled={busy} onClick={() => void save()}>Cất và ghi sổ</button></>}>
      {err && <div className="alert err" role="alert">{err}</div>}
      <div className="form2">
        <label>Ngày chứng từ (*)</label><DateInput aria-label="Ngày chứng từ khế ước" value={f.date} onChange={(e) => setF({ ...f, date: e.target.value })} />
        <label>TK tiền (*)</label><Picker label="TK tiền" items={cash} value={f.cash} onChange={(v) => setF({ ...f, cash: v })} />
        <label>Gốc (TK {loan.account})</label>{money("Tiền gốc", f.principal, (n) => setF({ ...f, principal: n }))}
        {kind === "settle" && <>
          <label>Lãi đã ghi sổ (TK {loan.accrual_account})</label>{money("Lãi đã ghi sổ", f.accrued, (n) => setF({ ...f, accrued: n }))}
          <label>Lãi chưa ghi sổ (TK {loan.interest_account})</label>{money("Lãi chưa ghi sổ", f.interest, (n) => setF({ ...f, interest: n }))}
        </>}
        <label>Diễn giải</label><input aria-label="Diễn giải khế ước" value={f.memo} placeholder={`${title} ${loan.code}`} onChange={(e) => setF({ ...f, memo: e.target.value })} />
        {fc && <>
          <label>Tỷ giá {fc}</label><input className="num" aria-label="Tỷ giá" value={f.rate ?? ""} placeholder="Để trống: theo bảng tỷ giá" onChange={(e) => setF({ ...f, rate: e.target.value })} />
          <label>Tiền đồng</label><label className="radio"><input type="checkbox" checked={!!f.inDong} onChange={(e) => setF({ ...f, inDong: e.target.checked })} /> {kind === "draw" !== lend ? "Nhận" : "Trả"} bằng tiền đồng</label>
        </>}
        <label>Tổng tiền</label><b>{show(f.principal + f.accrued + f.interest)}</b>
      </div>
      <p className="muted small">Dư nợ gốc {show(fc ? loan.balance_fc ?? 0 : loan.balance)}, lãi đã ghi sổ còn {show(fc ? loan.accrued_fc ?? 0 : loan.accrued)} ở ngày {dmy(loan.as_of)}.</p>
    </Modal>
  );
}

export function LoanHistoryView({ loan, rev, onChanged }: { loan: Loan; rev: number; onChanged: (msg: string) => void }) {
  const h = useLoad(() => api.get<{ interest: InterestView[]; vouchers: LVoucher[] }>(`/loan-contracts/${loan.id}/history`), [loan.id, rev]);
  const [err, setErr] = useState("");
  const lend = loan.side === "lend";
  const cancel = async (path: string, vno: string) => {
    const reason = await askReason("Hủy chứng từ", `Hủy ${vno} của khế ước ${loan.code}? VAB ghi bút toán đảo.`, { ok: "Hủy chứng từ" });
    if (!reason) return;
    try { await api.post(path, { reason }, uid()); setErr(""); onChanged(`Đã hủy ${vno}.`); } catch (e) { setErr(errText(e)); }
  };
  const btn = (path: string, vno: string) => <button className="btn small ghost" onClick={(e) => { e.stopPropagation(); void cancel(path, vno); }}>Hủy</button>;
  const openRow = useOpenRow();
  const ic: Col<InterestView>[] = [
    { key: "p", title: "Kỳ tính lãi", width: 190, render: (x) => `${dmy(x.from)} đến ${dmy(x.to)}` },
    { key: "v", title: "Chứng từ", width: 120, render: (x) => vnoCell({ voucher_no: x.voucher_no, voucher_id: x.voucher_id, voucher_type: "PKT" }), text: (x) => x.voucher_no },
    { key: "c", title: "Tính được", width: 110, align: "right", render: (x) => moneyZ(x.computed) },
    { key: "a", title: "Ghi sổ", width: 110, align: "right", render: (x) => moneyZ(x.amount) },
    { key: "n", title: "Lý do điều chỉnh", render: (x) => x.note },
    { key: "x", title: "", width: 70, render: (x) => btn(`/loan-interest/${x.id}/cancel`, x.voucher_no), text: () => "" },
  ];
  const vc: Col<LVoucher>[] = [
    { key: "d", title: "Ngày", width: 90, render: (x) => dmy(x.date) },
    { key: "k", title: "Nghiệp vụ", render: (x) => (x.kind === "draw" ? (lend ? "Giải ngân" : "Nhận nợ") : lend ? "Thu nợ, thu lãi" : "Trả nợ, trả lãi") },
    { key: "v", title: "Chứng từ", width: 120, render: (x) => vnoCell({ voucher_no: x.voucher_no, voucher_id: x.voucher_id, voucher_type: x.voucher_type }), text: (x) => x.voucher_no },
    { key: "p", title: "Gốc", width: 120, align: "right", render: (x) => moneyZ(x.principal) },
    { key: "i", title: "Lãi", width: 110, align: "right", render: (x) => moneyZ(x.accrued + x.interest) },
    { key: "x", title: "", width: 70, render: (x) => btn(`/loan-vouchers/${x.id}/cancel`, x.voucher_no), text: () => "" },
  ];
  if (!h.data?.interest.length && !h.data?.vouchers.length) return h.error ? <div className="alert err">{h.error}</div> : null;
  return (
    <>
      {err && <div className="alert err" role="alert">{err}</div>}
      {!!h.data.vouchers.length && <><div className="toolbar"><b>Chứng từ lập từ khế ước</b></div><DataTable cols={vc} rows={h.data.vouchers} onOpen={(x) => void openRow(x)} rowKey={(x) => String(x.id)} /></>}
      {!!h.data.interest.length && <><div className="toolbar"><b>Các lần tính lãi</b></div><DataTable cols={ic} rows={h.data.interest} onOpen={(x) => void openRow({ voucher_no: x.voucher_no, voucher_id: x.voucher_id, voucher_type: "PKT" })} rowKey={(x) => String(x.id)} /></>}
    </>
  );
}
