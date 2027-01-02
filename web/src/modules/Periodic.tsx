import { MonthInput } from "../components/MonthInput";
import { Act } from "../components/Act";
import { MoneyInput } from "../components/MoneyInput";
import { vnoCell } from "./Books";
import { DateInput } from "../components/DateInput";
import { useMemo, useState } from "react";
import { api, errText } from "../api";
import { askConfirm, askReason, askWide } from "../components/Ask";
import { DataTable, type Col } from "../components/DataTable";
import { Icon } from "../components/Icons";
import { Modal } from "../components/Modal";
import { Picker } from "../components/Picker";
import { dmy, isoToday, money, moneyZ, uid } from "../format";
import { useApp, useLoad } from "../store";
import { takesObject } from "../voucherform";
import { useVatRates, VatOptions } from "../vat";

const thisMonth = () => isoToday().slice(0, 7);
const Msg = ({ m }: { m: { ok: boolean; t: string } | null }) => (m ? <div className={`alert ${m.ok ? "ok" : "err"}`}>{m.t}</div> : null);

interface RecLine { debit_account: string; credit_account: string; amount: number; memo: string; debit_object?: string | null; credit_object?: string | null; debit_object_label: string; credit_object_label: string; original?: number | null; dims?: Record<string, string | null> }
export interface RecInvoice { direction: string; vat_code: string; vat_account: string; kind: string; form_no: string; series: string; party_name: string; party_tax_code: string; party_address: string; non_deductible: boolean }
export interface Recurring { id: number; code: string; name: string; voucher_type: string; day_of_month: number; start_month: string; end_month?: string | null; active: boolean; memo: string; object_id?: string | null; object_label: string; total: number; runs: number; last_month?: string | null; currency?: string | null; invoice?: RecInvoice | null; lines: RecLine[] }
interface Due { id: number; code: string; name: string; voucher_type: string; date: string; state: string; total: number; voucher_no?: string | null; voucher_id?: string | null; vat?: number; currency?: string | null; invoice_state?: string }
const STATE: Record<string, string> = { pending: "Chưa lập", done: "Đã lập", inactive: "Ngừng theo dõi", out_of_range: "Ngoài thời hạn" };

export interface RecForm { code: string; name: string; type: string; day: string; start: string; end: string; memo: string; active: boolean; lines: RecFormLine[]; invoice?: RecInvoice | null; objectId?: string | null; currency?: string | null }
export interface RecFormLine { k: string; debit: string; credit: string; amount: number; memo: string; debitObj?: string; creditObj?: string; original?: number | null; dims?: Record<string, string | null> }
export const blankRecInvoice = (): RecInvoice => ({ direction: "input", vat_code: "10", vat_account: "", kind: "gtgt", form_no: "1", series: "", party_name: "", party_tax_code: "", party_address: "", non_deductible: false });
export interface MonthInvoice { number: string; date: string; series: string; amount: number; vat: number; vatTyped: boolean }

export function monthInvoiceBody(m: MonthInvoice | undefined, total: number): { number: string; date: string; series: string; amount: number | null; vat_amount: number | null } | null {
  if (!m?.number.trim()) return null;
  return { number: m.number.trim(), date: m.date, series: m.series.trim(), amount: m.amount && m.amount !== total ? m.amount : null, vat_amount: m.vatTyped ? m.vat : null };
}

export function buildRecurring(f: RecForm): { body?: object; error?: string } {
  if (!f.code.trim() || !f.name.trim()) return { error: "Cần nhập mã và tên mẫu." };
  const d = Number(f.day);
  if (!Number.isInteger(d) || d < 1 || d > 31) return { error: "Ngày trong tháng phải từ 1 đến 31." };
  if (!/^\d{4}-\d{2}$/.test(f.start)) return { error: "Chọn tháng bắt đầu." };
  if (f.end && f.end < f.start) return { error: "Tháng kết thúc phải sau tháng bắt đầu." };
  const ls = f.lines.filter((l) => l.debit || l.credit || l.amount);
  if (!ls.length) return { error: "Mẫu chưa có dòng định khoản." };
  for (const [i, l] of ls.entries()) {
    if (!l.debit || !l.credit) return { error: `Dòng ${i + 1}: chọn TK Nợ và TK Có.` };
    if (!(l.amount > 0)) return { error: `Dòng ${i + 1}: số tiền phải lớn hơn 0.` };
  }
  const inv = f.invoice;
  if (inv && !inv.party_name.trim()) return { error: "Nhập tên bên bán hoặc bên mua trên hóa đơn." };
  if (inv && !inv.vat_code) return { error: "Chọn thuế suất của hóa đơn." };
  return { body: { code: f.code.trim(), name: f.name.trim(), voucher_type: f.type, day_of_month: d, start_month: f.start, end_month: f.end || null, memo: f.memo.trim(), active: f.active, object_id: f.objectId || null, currency: f.currency || null,
    invoice: inv ? { ...inv, series: inv.series.trim(), party_name: inv.party_name.trim(), party_tax_code: inv.party_tax_code.trim(), party_address: inv.party_address.trim() } : null,
    lines: ls.map((l) => ({ debit_code: l.debit, credit_code: l.credit, debit_object: l.debitObj || null, credit_object: l.creditObj || null, amount: l.amount, original: l.original ?? null, memo: l.memo.trim() || f.memo.trim(), dims: Object.fromEntries(Object.entries(l.dims ?? {}).filter(([, v]) => v)) })) } };
}

export function RecurringScreen() {
  const { bump } = useApp();
  const [month, setMonth] = useState(thisMonth());
  const [edit, setEdit] = useState<Recurring | "new" | null>(null);
  const [fromV, setFromV] = useState(false);
  const [sel, setSel] = useState<number[]>([]);
  const [post, setPost] = useState(true);
  const [msg, setMsg] = useState<{ ok: boolean; t: string } | null>(null);
  const list = useLoad(() => api.get<Recurring[]>("/recurring"), []);
  const due = useLoad(() => api.get<Due[]>("/recurring/due", { month }), [month, list.data]);
  const [invs, setInvs] = useState<Record<number, MonthInvoice>>({});
  const [early, setEarly] = useState(false);
  const changeMonth = (m: string) => { setMonth(m); setInvs({}); setSel([]); };
  const needs = (due.data ?? []).filter((d) => (d.state === "pending" && d.invoice_state === "needed") || d.invoice_state === "missing");
  const blankMonth = (d: Due): MonthInvoice => ({ number: "", date: d.date, series: list.data?.find((r) => r.id === d.id)?.invoice?.series ?? "", amount: d.total, vat: d.vat ?? 0, vatTyped: false });
  const setInv = (d: Due, p: Partial<MonthInvoice>) => setInvs((x) => ({ ...x, [d.id]: { ...(x[d.id] ?? blankMonth(d)), ...p } }));
  const addInvoice = async (d: Due) => {
    const invoice = monthInvoiceBody(invs[d.id], d.total);
    if (!invoice) return setMsg({ ok: false, t: `Nhập số hóa đơn của mẫu ${d.code}.` });
    try {
      await api.post(`/recurring/${d.id}/invoice`, { month, invoice }, uid());
      setMsg({ ok: true, t: `Đã thêm hóa đơn ${invoice.number} vào chứng từ ${d.voucher_no}.` });
      setInvs(({ [d.id]: _, ...rest }) => rest);
      due.reload(); bump();
    } catch (e) { setMsg({ ok: false, t: errText(e) }); }
  };
  const pending = (due.data ?? []).filter((d) => d.state === "pending");
  const chosen = pending.filter((d) => sel.includes(d.id));
  const run = async () => {
    const ids = sel.filter((id) => pending.some((p) => p.id === id));
    if (!ids.length) return setMsg({ ok: false, t: "Chọn ít nhất một mẫu chưa lập trong tháng." });
    if (!(await askWide(post ? "Lập và ghi sổ hàng loạt" : "Lập hàng loạt", `${post ? "Lập và ghi sổ" : "Lập nháp"} ${ids.length} chứng từ tháng ${month.split("-").reverse().join("/")}, tổng ${moneyZ(chosen.reduce((s, d) => s + d.total, 0))}?`, { ok: post ? "Lập và ghi sổ" : "Lập nháp" }))) return;
    try {
      const r = await api.post<{ created: number; failed: number; skipped: number; items: { code: string; status: string; message: string; voucher_no?: string | null }[] }>("/recurring/run", { month, ids, post, without_invoice: early, invoices: ids.flatMap((id) => { const d = pending.find((p) => p.id === id)!; const invoice = d.invoice_state === "needed" ? monthInvoiceBody(invs[id], d.total) : null; return invoice ? [{ id, invoice }] : []; }) }, uid());
      const bad = r.items.filter((i) => i.status === "error");
      setMsg({ ok: r.failed === 0, t: `Đã lập ${r.created} chứng từ${r.skipped ? `, bỏ qua ${r.skipped}` : ""}${r.failed ? `, lỗi ${r.failed}: ${bad.map((b) => `${b.code} ${b.message}`).join("; ")}` : ""}.` });
      setSel([]); setInvs((x) => Object.fromEntries(Object.entries(x).filter(([id]) => bad.some((b) => b.code === pending.find((p) => p.id === Number(id))?.code))));
      due.reload(); list.reload(); bump();
    } catch (e) { setMsg({ ok: false, t: errText(e) }); }
  };
  const dcols: Col<Due>[] = [
    { key: "s", title: "", width: 36, render: (d) => <input type="checkbox" aria-label={`Chọn mẫu ${d.code}`} disabled={d.state !== "pending"} checked={sel.includes(d.id)} onChange={(e) => setSel(e.target.checked ? [...sel, d.id] : sel.filter((x) => x !== d.id))} /> },
    { key: "c", title: "Mã mẫu", width: 120, render: (d) => d.code },
    { key: "n", title: "Tên mẫu", render: (d) => d.name },
    { key: "t", title: "Loại", width: 70, render: (d) => d.voucher_type },
    { key: "d", title: "Ngày lập", width: 100, render: (d) => dmy(d.date) },
    { key: "a", title: "Số tiền", width: 130, align: "right", render: (d) => money(d.total) },
    { key: "vat", title: "Thuế GTGT", width: 110, align: "right", render: (d) => (d.vat ? money(d.vat) : "") },
    { key: "st", title: "Tình trạng", width: 160, render: (d) => (d.invoice_state === "missing" ? <span className="errc">Đã lập, thiếu hóa đơn</span> : STATE[d.state] ?? d.state) },
    { key: "v", title: "Chứng từ", width: 120, render: (d) => vnoCell(d), text: (d) => d.voucher_no ?? "" },
  ];
  const tcols: Col<Recurring>[] = [
    { key: "c", title: "Mã mẫu", width: 120, render: (r) => r.code },
    { key: "n", title: "Tên mẫu", render: (r) => r.name },
    { key: "t", title: "Loại", width: 70, render: (r) => r.voucher_type },
    { key: "d", title: "Ngày hằng tháng", width: 120, align: "right", render: (r) => r.day_of_month },
    { key: "p", title: "Thời hạn", width: 170, render: (r) => `${r.start_month} đến ${r.end_month ?? "không hạn"}` },
    { key: "a", title: "Số tiền", width: 130, align: "right", render: (r) => money(r.total) },
    { key: "i", title: "Hóa đơn", width: 90, render: (r) => (r.invoice ? `${r.invoice.vat_code}${/^\d/.test(r.invoice.vat_code) ? " %" : ""}` : "") },
    { key: "r", title: "Đã lập", width: 110, render: (r) => `${r.runs} lần${r.last_month ? `, ${r.last_month}` : ""}` },
    { key: "s", title: "Trạng thái", width: 100, render: (r) => (r.active ? "Đang theo dõi" : "Ngừng theo dõi") },
  ];
  return (
    <div className="listpage">
      <div className="toolbar">
        <b>Chứng từ định kỳ tháng</b><MonthInput aria-label="Tháng lập" value={month} onChange={(e) => changeMonth(e.target.value)} />
        <button className="btn small" onClick={() => setSel(pending.map((p) => p.id))}>Chọn tất cả chưa lập</button>
        <label className="chk"><input type="checkbox" checked={post} onChange={(e) => setPost(e.target.checked)} /> Ghi sổ luôn</label>
        <div className="spacer" />
        <Act note={<>Đã chọn <b>{chosen.length}</b> mẫu của tháng {month.split("-").reverse().join("/")}{chosen.length ? <>, tổng <b>{money(chosen.reduce((s, d) => s + d.total, 0))}</b></> : ""}{post ? ": lập và ghi sổ ngay" : ": chỉ lập nháp"}</>}><button className="btn primary" onClick={run}>Lập chứng từ đã chọn</button></Act>
      </div>
      <Msg m={msg} />
      <DataTable cols={dcols} rows={due.data ?? []} rowKey={(d) => String(d.id)} loading={due.loading} error={due.error} empty="Chưa có mẫu chứng từ định kỳ." />
      {needs.length > 0 && <>
        <div className="toolbar u-mt-12"><b>Hóa đơn của tháng</b><span className="muted small">Nhập số hóa đơn rồi bấm Lập chứng từ đã chọn.</span><div className="spacer" /><label className="chk" title="Ghi trước phần chưa thuế; khi hóa đơn về thì thêm hóa đơn vào chính chứng từ đó"><input type="checkbox" checked={early} onChange={(e) => setEarly(e.target.checked)} /> Lập trước khi hóa đơn về</label></div>
        <table className="grid edit compact">
          <thead><tr><th className="u-w-120">Mã mẫu</th><th>Bên bán, bên mua</th><th className="u-w-100">Ký hiệu</th><th className="u-w-110">Số hóa đơn</th><th className="u-w-140">Ngày hóa đơn</th><th className="u-w-130">Tiền chưa thuế</th><th className="u-w-120">Tiền thuế</th><th className="u-w-130" /></tr></thead>
          <tbody>{needs.map((d) => { const v = invs[d.id] ?? blankMonth(d), tpl = list.data?.find((r) => r.id === d.id); const one = (tpl?.lines.length ?? 0) === 1; return (
            <tr key={d.id}>
              <td className="center">{d.code}</td><td className="muted">{tpl?.invoice?.party_name ?? d.name}</td>
              <td><input aria-label={`Ký hiệu hóa đơn ${d.code}`} value={v.series} onChange={(e) => setInv(d, { series: e.target.value })} /></td>
              <td><input aria-label={`Số hóa đơn ${d.code}`} value={v.number} onChange={(e) => { setInv(d, { number: e.target.value }); if (d.state === "pending" && e.target.value.trim() && !sel.includes(d.id)) setSel([...sel, d.id]); }} /></td>
              <td><DateInput aria-label={`Ngày hóa đơn ${d.code}`} value={v.date} onChange={(e) => setInv(d, { date: e.target.value })} /></td>
              <td className={one ? undefined : "num"}>{one ? <MoneyInput className="num" aria-label={`Tiền chưa thuế ${d.code}`} value={v.amount} onValue={(n) => setInv(d, { amount: n, ...(v.vatTyped ? {} : { vat: d.total ? Math.round(((d.vat ?? 0) * n) / d.total) : 0 }) })} /> : money(d.total)}</td>
              <td><MoneyInput zero className="num" aria-label={`Tiền thuế ${d.code}`} value={v.vat} onValue={(n) => setInv(d, { vat: n, vatTyped: true })} /></td>
              <td className="center">{d.invoice_state === "missing" ? <button className="btn small" onClick={() => void addInvoice(d)}>Thêm vào {d.voucher_no}</button> : v.number.trim() ? "Đủ hóa đơn" : early ? "Lập trước" : "Chưa có số"}</td>
            </tr>); })}</tbody>
        </table></>}
      <div className="toolbar u-mt-12"><b>Mẫu chứng từ định kỳ</b><div className="spacer" /><button className="btn" onClick={() => setFromV(true)}>Lập mẫu từ chứng từ có sẵn</button><button className="btn" onClick={() => setEdit("new")}><Icon name="plus" size={15} /> Thêm mẫu</button></div>
      <DataTable cols={tcols} rows={list.data ?? []} rowKey={(r) => String(r.id)} onOpen={setEdit} loading={list.loading} error={list.error} empty="Chưa có mẫu. Ví dụ: trích trước chi phí, phân bổ tiền thuê, lãi vay hằng tháng." />
      {edit && <RecurringDialog rec={edit === "new" ? null : edit} onClose={() => setEdit(null)} onSaved={() => { setEdit(null); list.reload(); }} />}
      {fromV && <FromVoucherDialog onClose={() => setFromV(false)} onSaved={(m) => { setFromV(false); setMsg({ ok: true, t: m }); list.reload(); }} />}
    </div>
  );
}

interface VRow { id: string; voucher_type: string; voucher_no: string; voucher_date: string; memo: string; status: string; total: number }

function FromVoucherDialog({ onClose, onSaved }: { onClose: () => void; onSaved: (msg: string) => void }) {
  const [q, setQ] = useState("");
  const [found, setFound] = useState<VRow[] | null>(null);
  const [v, setV] = useState<VRow | null>(null);
  const [f, setF] = useState({ code: "", name: "", day: "28", start: thisMonth(), end: "" });
  const [err, setErr] = useState("");
  const search = async () => {
    setErr(""); setV(null);
    try { setFound(await api.get<VRow[]>("/vouchers", { q: q.trim(), limit: "30" })); } catch (e) { setErr(errText(e)); }
  };
  const pick = (r: VRow) => { setV(r); setF({ ...f, code: f.code || `DK-${r.voucher_no}`.slice(0, 30), name: f.name || r.memo || `Theo chứng từ ${r.voucher_no}` }); };
  const save = async () => {
    if (!v) return setErr("Chọn chứng từ làm mẫu.");
    const day = Number(f.day);
    if (!f.code.trim() || !f.name.trim()) return setErr("Nhập mã mẫu và tên mẫu.");
    if (!Number.isInteger(day) || day < 1 || day > 31) return setErr("Ngày hằng tháng từ 1 đến 31.");
    try {
      await api.post("/recurring/from-voucher", { voucher_id: v.id, code: f.code.trim(), name: f.name.trim(), day_of_month: day, start_month: f.start, end_month: f.end || null });
      onSaved(`Đã lập mẫu ${f.code.trim()} từ chứng từ ${v.voucher_no}.`);
    } catch (e) { setErr(errText(e)); }
  };
  return (
    <Modal wide title="Lập mẫu định kỳ từ chứng từ có sẵn" onClose={onClose} footer={<><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" disabled={!v} onClick={save}>Lập mẫu</button></>}>
      {err && <div className="alert err" role="alert">{err}</div>}
      <div className="toolbar"><input placeholder="Số chứng từ hoặc diễn giải" aria-label="Tìm chứng từ" value={q} onChange={(e) => setQ(e.target.value)} onKeyDown={(e) => { if (e.key === "Enter") void search(); }} /><button className="btn" onClick={search}>Tìm</button></div>
      {found && (found.length === 0 ? <p className="muted">Không có chứng từ khớp.</p> : (
        <table className="grid compact"><thead><tr><th /><th>Số</th><th>Ngày</th><th>Loại</th><th>Diễn giải</th><th className="right">Số tiền</th></tr></thead>
          <tbody>{found.map((r) => (
            <tr key={r.id} className={v?.id === r.id ? "sel" : undefined} onClick={() => pick(r)} style={{ cursor: "pointer" }}>
              <td><input type="radio" aria-label={`Chọn ${r.voucher_no}`} checked={v?.id === r.id} onChange={() => pick(r)} /></td>
              <td>{r.voucher_no}</td><td>{dmy(r.voucher_date)}</td><td>{r.voucher_type}</td><td>{r.memo}</td><td className="right">{money(r.total)}</td>
            </tr>))}</tbody></table>))}
      {v && <div className="form2 u-mt-10">
        <label>Mã mẫu<input value={f.code} onChange={(e) => setF({ ...f, code: e.target.value })} /></label>
        <label>Tên mẫu<input value={f.name} onChange={(e) => setF({ ...f, name: e.target.value })} /></label>
        <label>Ngày lập hằng tháng<input type="number" min={1} max={31} value={f.day} onChange={(e) => setF({ ...f, day: e.target.value })} /></label>
        <label>Từ tháng<MonthInput value={f.start} onChange={(e) => setF({ ...f, start: e.target.value })} /></label>
        <label>Đến tháng (bỏ trống: không hạn)<MonthInput value={f.end} onChange={(e) => setF({ ...f, end: e.target.value })} /></label>
      </div>}
      <p className="muted small">Mẫu chép loại chứng từ, diễn giải và các dòng hạch toán, hóa đơn và thuế suất của chứng từ đã chọn; sửa số tiền trong mẫu sau khi lập nếu cần.</p>
    </Modal>
  );
}

function RecurringDialog({ rec, onClose, onSaved }: { rec: Recurring | null; onClose: () => void; onSaved: () => void }) {
  const { leafAccounts, accById, accByCode, objects } = useApp();
  const accItems = useMemo(() => leafAccounts.map((a) => ({ value: a.code, code: a.code, name: a.name })), [leafAccounts]);
  const objs = useMemo(() => objects.filter((o) => o.active).map((o) => ({ value: o.id, code: o.code, name: o.name })), [objects]);
  const code = (x: string) => accById.get(x)?.code ?? x;
  const [f, setF] = useState<RecForm>(() => ({
    code: rec?.code ?? "", name: rec?.name ?? "", type: rec?.voucher_type ?? "PKT", day: String(rec?.day_of_month ?? 28), start: rec?.start_month ?? thisMonth(), end: rec?.end_month ?? "", memo: rec?.memo ?? "", active: rec?.active ?? true,
    invoice: rec?.invoice ?? null, objectId: rec?.object_id ?? null, currency: rec?.currency ?? null,
    lines: rec?.lines.map((l) => ({ k: uid(), debit: code(l.debit_account), credit: code(l.credit_account), amount: l.amount, memo: l.memo, debitObj: l.debit_object ?? "", creditObj: l.credit_object ?? "", original: l.original ?? null, dims: l.dims })) ?? [{ k: uid(), debit: "", credit: "", amount: 0, memo: "" }],
  }));
  const [err, setErr] = useState("");
  const inv = f.invoice;
  const setI = (p: Partial<RecInvoice>) => setF({ ...f, invoice: { ...(inv ?? blankRecInvoice()), ...p } });
  const rates = useVatRates([isoToday()])(isoToday());
  const total = f.lines.reduce((a, l) => a + l.amount, 0);
  const vat = inv ? Math.round((total * Number(rates.find((r) => r.code === inv.vat_code)?.percent ?? 0)) / 100) : 0;
  const setLine = (k: string, p: Partial<RecForm["lines"][number]>) => setF({ ...f, lines: f.lines.map((l) => (l.k === k ? { ...l, ...p } : l)) });
  const save = async () => {
    const b = buildRecurring(f);
    if (b.error) return setErr(b.error);
    try { if (rec) await api.put(`/recurring/${rec.id}`, b.body); else await api.post("/recurring", b.body); onSaved(); } catch (e) { setErr(errText(e)); }
  };
  const del = async () => {
    if (!rec || !(await askConfirm("Xóa mẫu định kỳ", `Xóa mẫu ${rec.code}? Chứng từ đã lập từ mẫu vẫn giữ nguyên.`, { danger: true, ok: "Xóa" }))) return;
    try { await api.del(`/recurring/${rec.id}`); onSaved(); } catch (e) { setErr(errText(e)); }
  };
  return (
    <Modal wide title={rec ? `Mẫu định kỳ ${rec.code}` : "Thêm mẫu chứng từ định kỳ"} onClose={onClose} footer={<>
      {rec && <button className="btn ghost danger" onClick={del}>Xóa mẫu</button>}<div className="spacer" />
      <button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" onClick={save}>Cất</button></>}>
      {err && <div className="alert err">{err}</div>}
      <div className="form2">
        <label>Mã mẫu (*)</label><input value={f.code} onChange={(e) => setF({ ...f, code: e.target.value })} />
        <label>Tên mẫu (*)</label><input value={f.name} onChange={(e) => setF({ ...f, name: e.target.value })} />
        <label>Loại chứng từ</label><select value={f.type} onChange={(e) => setF({ ...f, type: e.target.value })}>{[["PKT", "Chứng từ nghiệp vụ khác"], ["PC", "Phiếu chi"], ["PT", "Phiếu thu"], ["BN", "Chi tiền gửi"], ["BC", "Thu tiền gửi"]].map(([v, l]) => <option key={v} value={v}>{l}</option>)}</select>
        <label>Ngày lập hằng tháng</label><input type="number" min={1} max={31} value={f.day} onChange={(e) => setF({ ...f, day: e.target.value })} />
        <label>Từ tháng</label><MonthInput value={f.start} onChange={(e) => setF({ ...f, start: e.target.value })} />
        <label>Đến tháng</label><MonthInput value={f.end} onChange={(e) => setF({ ...f, end: e.target.value })} />
        <label>Diễn giải</label><input value={f.memo} onChange={(e) => setF({ ...f, memo: e.target.value })} />
        <label>Trạng thái</label><label className="chk"><input type="checkbox" checked={f.active} onChange={(e) => setF({ ...f, active: e.target.checked })} /> Đang theo dõi</label>
      </div>
      <table className="grid edit compact u-mt-10">
        <thead><tr><th>Diễn giải</th><th className="u-w-170">TK Nợ</th><th className="u-w-170">TK Có</th><th className="u-w-150">Số tiền</th><th className="u-w-36" /></tr></thead>
        {f.lines.map((l, i) => { const od = takesObject(accByCode.get(l.debit)), oc = takesObject(accByCode.get(l.credit)); return (
          <tbody key={l.k}><tr>
            <td><input aria-label={`Diễn giải dòng ${i + 1}`} value={l.memo} onChange={(e) => setLine(l.k, { memo: e.target.value })} /></td>
            <td><Picker items={accItems} value={l.debit} label={`TK Nợ dòng ${i + 1}`} onChange={(v) => setLine(l.k, { debit: v })} /></td>
            <td><Picker items={accItems} value={l.credit} label={`TK Có dòng ${i + 1}`} onChange={(v) => setLine(l.k, { credit: v })} /></td>
            <td><MoneyInput className="num" aria-label={`Số tiền dòng ${i + 1}`} value={l.amount} disabled={l.original != null} title={l.original != null ? "Mẫu ngoại tệ: lập lại mẫu từ chứng từ để đổi số tiền" : undefined} onValue={(n) => setLine(l.k, { amount: n })} /></td>
            <td><button className="iconbtn small" aria-label="Xóa dòng" title="Xóa dòng" onClick={() => setF({ ...f, lines: f.lines.filter((x) => x.k !== l.k) })}><Icon name="trash" size={15} /></button></td>
          </tr>
          {(od || oc) && <tr><td colSpan={5}><div className="toolbar u-p-2-0-6 u-bd-0">
            {od && <Picker width={230} items={objs} value={l.debitObj ?? ""} label={`Đối tượng Nợ dòng ${i + 1}`} placeholder={`Đối tượng của TK ${l.debit}`} onChange={(v) => setLine(l.k, { debitObj: v })} />}
            {oc && <Picker width={230} items={objs} value={l.creditObj ?? ""} label={`Đối tượng Có dòng ${i + 1}`} placeholder={`Đối tượng của TK ${l.credit}`} onChange={(v) => setLine(l.k, { creditObj: v })} />}
          </div></td></tr>}</tbody>); })}
      </table>
      <button className="btn small u-mt-6" onClick={() => setF({ ...f, lines: [...f.lines, { k: uid(), debit: "", credit: "", amount: 0, memo: "" }] })}><Icon name="plus" size={15} /> Thêm dòng</button>
      <label className="chk u-mt-12"><input type="checkbox" checked={!!inv} onChange={(e) => setF({ ...f, invoice: e.target.checked ? blankRecInvoice() : null })} /> Có hóa đơn hằng tháng</label>
      {inv && <>
        <div className="form2 u-mt-6">
          <label>Loại hóa đơn</label><select aria-label="Loại hóa đơn" value={inv.direction || "input"} onChange={(e) => setI({ direction: e.target.value, vat_account: "", non_deductible: false })}><option value="input">Hóa đơn mua vào</option><option value="output">Hóa đơn bán ra</option></select>
          <label>Thuế suất</label><select aria-label="Thuế suất hóa đơn" value={inv.vat_code} onChange={(e) => setI({ vat_code: e.target.value })}><VatOptions rates={rates} value={inv.vat_code} /></select>
          <label>{inv.direction === "output" ? "Bên mua (*)" : "Bên bán (*)"}</label><input aria-label="Tên trên hóa đơn" value={inv.party_name} onChange={(e) => setI({ party_name: e.target.value })} />
          <label>Mã số thuế</label><input aria-label="Mã số thuế trên hóa đơn" value={inv.party_tax_code} onChange={(e) => setI({ party_tax_code: e.target.value })} />
          <label>Địa chỉ</label><input aria-label="Địa chỉ trên hóa đơn" value={inv.party_address} onChange={(e) => setI({ party_address: e.target.value })} />
          <label>Ký hiệu thường dùng</label><input aria-label="Ký hiệu thường dùng" value={inv.series} placeholder="VD: C26TAA" onChange={(e) => setI({ series: e.target.value })} />
          {inv.direction !== "output" && <><label>Khấu trừ</label><label className="chk"><input type="checkbox" checked={inv.non_deductible} onChange={(e) => setI({ non_deductible: e.target.checked })} /> Thuế không được khấu trừ, cộng vào chi phí</label></>}
        </div>
        <p className="muted small">Số tiền ở các dòng trên là tiền chưa thuế. Mỗi tháng VAB thêm thuế GTGT {money(vat)}, tổng thanh toán {money(total + vat)}, và đưa hóa đơn lên bảng kê thuế. Số và ngày hóa đơn nhập khi lập chứng từ của tháng.</p>
      </>}
    </Modal>
  );
}

export const DENOMS = [500_000, 200_000, 100_000, 50_000, 20_000, 10_000, 5_000, 2_000, 1_000, 500, 200, 100];
interface CashCount { id: number; count_no: string; date: string; gl_account: string; status: string; counted: number; book_balance: number; book_now: number; difference: number; stale: boolean; denominations: { denom: number; qty: number }[]; other_amount: number; counter: string; treasurer: string; accountant: string; explanation: string; resolution: string; surplus_account: string; shortage_account: string; voucher_no?: string | null }
const CC_STATUS: Record<string, string> = { draft: "Nháp", confirmed: "Đã chốt", cancelled: "Đã hủy" };

export const countTotal = (q: Record<number, number>, other = 0) => DENOMS.reduce((a, d) => a + d * (q[d] || 0), 0) + other;

export function CashCountScreen() {
  const { bump } = useApp();
  const [edit, setEdit] = useState<CashCount | "new" | null>(null);
  const now = Number(isoToday().slice(0, 4));
  const [year, setYear] = useState(now);
  const list = useLoad(() => api.get<CashCount[]>("/cash-counts", { from: `${year}-01-01`, to: `${year}-12-31` }), [year]);
  const cols: Col<CashCount>[] = [
    { key: "n", title: "Số biên bản", width: 120, render: (c) => c.count_no },
    { key: "d", title: "Ngày", width: 100, render: (c) => dmy(c.date) },
    { key: "a", title: "TK quỹ", width: 80, render: (c) => c.gl_account },
    { key: "b", title: "Theo sổ", width: 130, align: "right", render: (c) => money(c.book_balance || c.book_now) },
    { key: "k", title: "Thực tế", width: 130, align: "right", render: (c) => money(c.counted) },
    { key: "c", title: "Chênh lệch", width: 130, align: "right", render: (c) => <span className={c.difference ? "bad" : ""}>{moneyZ(c.difference)}</span> },
    { key: "s", title: "Trạng thái", width: 100, render: (c) => CC_STATUS[c.status] ?? c.status },
    { key: "v", title: "Chứng từ xử lý", width: 120, render: (c) => vnoCell(c), text: (c) => c.voucher_no ?? "" },
  ];
  return (
    <div className="listpage">
      <div className="toolbar"><b>Biên bản kiểm kê quỹ</b><select aria-label="Năm kiểm kê" value={year} onChange={(e) => setYear(Number(e.target.value))}>{Array.from({ length: 6 }, (_, i) => now - i).map((y) => <option key={y} value={y}>Năm {y}</option>)}</select><div className="spacer" /><button className="btn primary" onClick={() => setEdit("new")}><Icon name="plus" size={15} /> Kiểm kê quỹ</button></div>
      <DataTable cols={cols} rows={list.data ?? []} rowKey={(c) => String(c.id)} onOpen={setEdit} loading={list.loading} error={list.error} empty="Chưa có biên bản kiểm kê quỹ." />
      {edit && <CashCountDialog cc={edit === "new" ? null : edit} onClose={() => setEdit(null)} onSaved={() => { list.reload(); bump(); }} />}
    </div>
  );
}

function CashCountDialog({ cc: initial, onClose, onSaved }: { cc: CashCount | null; onClose: () => void; onSaved: () => void }) {
  const { leafAccounts } = useApp();
  const cash = useMemo(() => leafAccounts.filter((a) => a.code.startsWith("111")).map((a) => ({ value: a.code, code: a.code, name: a.name })), [leafAccounts]);
  const accs = useMemo(() => leafAccounts.map((a) => ({ value: a.code, code: a.code, name: a.name })), [leafAccounts]);
  const [cc, setCc] = useState(initial);
  const draft = !cc || cc.status === "draft";
  const [f, setF] = useState(() => ({
    date: cc?.date ?? isoToday(), gl: cc?.gl_account ?? cash[0]?.value ?? "1111", other: cc?.other_amount ?? 0, counter: cc?.counter ?? "", treasurer: cc?.treasurer ?? "", accountant: cc?.accountant ?? "",
    explanation: cc?.explanation ?? "", resolution: cc?.resolution ?? "", surplus: cc?.surplus_account || leafAccounts.find((a) => a.code.startsWith("3381"))?.code || "", shortage: cc?.shortage_account || leafAccounts.find((a) => a.code.startsWith("1381"))?.code || "",
    q: Object.fromEntries((cc?.denominations ?? []).map((d) => [d.denom, d.qty])) as Record<number, number>,
  }));
  const book = useLoad(() => api.get<{ balance: number }>("/cash-counts/book-balance", { gl_account: f.gl, date: f.date }), [f.gl, f.date]);
  const total = countTotal(f.q, f.other);
  const diff = total - (book.data?.balance ?? 0);
  const [msg, setMsg] = useState<{ ok: boolean; t: string } | null>(null);
  const body = () => ({ date: f.date, gl_account: f.gl, other_amount: f.other, counter: f.counter, treasurer: f.treasurer, accountant: f.accountant, explanation: f.explanation, resolution: f.resolution, surplus_account: f.surplus || null, shortage_account: f.shortage || null, denominations: DENOMS.filter((d) => f.q[d] > 0).map((d) => ({ denom: d, qty: f.q[d] })) });
  const save = async () => {
    try {
      const r = cc ? await api.put<CashCount>(`/cash-counts/${cc.id}`, body()) : await api.post<CashCount>("/cash-counts", body(), uid());
      setCc(r); onSaved(); setMsg({ ok: true, t: `Đã cất biên bản ${r.count_no}.` });
      return r;
    } catch (e) { setMsg({ ok: false, t: errText(e) }); return null; }
  };
  const confirm = async () => {
    const r = await save();
    if (!r || !(await askConfirm("Chốt biên bản kiểm kê quỹ", r.difference ? `Chênh lệch ${moneyZ(r.difference)} sẽ được ghi chứng từ ${r.difference > 0 ? "thừa quỹ" : "thiếu quỹ"}. Chốt biên bản?` : "Số thực tế khớp sổ. Chốt biên bản?"))) return;
    try { const x = await api.post<CashCount>(`/cash-counts/${r.id}/confirm`); setCc(x); onSaved(); setMsg({ ok: true, t: x.voucher_no ? `Đã chốt, ghi chứng từ ${x.voucher_no}.` : "Đã chốt." }); } catch (e) { setMsg({ ok: false, t: errText(e) }); }
  };
  const cancel = async () => {
    if (!cc) return;
    const reason = await askReason("Hủy biên bản kiểm kê quỹ", cc.status === "confirmed" ? "Chứng từ thừa, thiếu quỹ sẽ được đảo." : "Lý do hủy");
    if (!reason) return;
    try { const x = await api.post<CashCount>(`/cash-counts/${cc.id}/cancel`, { reason }); setCc(x); onSaved(); setMsg({ ok: true, t: "Đã hủy biên bản." }); } catch (e) { setMsg({ ok: false, t: errText(e) }); }
  };
  return (
    <Modal wide title={cc ? `Biên bản kiểm kê quỹ ${cc.count_no}` : "Kiểm kê quỹ tiền mặt"} onClose={onClose} footer={<>
      {cc && cc.status !== "cancelled" && <button className="btn ghost danger" onClick={cancel}>Hủy biên bản</button>}
      {cc && <button className="btn ghost" onClick={() => void api.download(`/cash-counts/${cc.id}/export`, `kiem-ke-quy-${cc.count_no}.xlsx`).catch((e) => { setMsg({ ok: false, t: errText(e) }); })}>Xuất Excel</button>}
      <div className="spacer" /><button className="btn ghost" onClick={onClose}>Đóng</button>
      {draft && <><button className="btn" data-save="" onClick={() => void save()}>Cất nháp</button><button className="btn primary" onClick={confirm}>Chốt và ghi sổ</button></>}</>}>
      <Msg m={msg} />
      {cc?.stale && <div className="alert warn">Số dư sổ đã thay đổi sau khi chốt: hiện là {money(cc.book_now)}.</div>}
      <div className="form2">
        <label>Ngày kiểm kê</label><DateInput disabled={!draft} value={f.date} onChange={(e) => setF({ ...f, date: e.target.value })} />
        <label>TK quỹ</label>{!draft ? <input aria-label="TK quỹ" value={f.gl} disabled /> : <Picker items={cash} value={f.gl} onChange={(v) => draft && setF({ ...f, gl: v })} />}
        <label>Người kiểm kê</label><input disabled={!draft} value={f.counter} onChange={(e) => setF({ ...f, counter: e.target.value })} />
        <label>Thủ quỹ</label><input disabled={!draft} value={f.treasurer} onChange={(e) => setF({ ...f, treasurer: e.target.value })} />
        <label>Kế toán</label><input disabled={!draft} value={f.accountant} onChange={(e) => setF({ ...f, accountant: e.target.value })} />
      </div>
      <table className="grid compact u-mt-10">
        <thead><tr><th>Mệnh giá</th><th className="u-w-120">Số tờ</th><th className="u-w-160">Số tiền</th></tr></thead>
        <tbody>
          {DENOMS.map((d) => <tr key={d}><td>{money(d)}</td><td><input className="num" disabled={!draft} value={f.q[d] || ""} onChange={(e) => setF({ ...f, q: { ...f.q, [d]: Math.max(0, Math.floor(Number(e.target.value.replace(/\D/g, "")) || 0)) } })} /></td><td className="num">{moneyZ(d * (f.q[d] || 0))}</td></tr>)}
          <tr><td>Khoản khác (ngân phiếu, vàng bạc quy đổi)</td><td /><td><MoneyInput className="num" disabled={!draft} value={f.other} onValue={(n) => setF({ ...f, other: n })} /></td></tr>
        </tbody>
      </table>
      <div className="balstrip"><span>Thực tế: <b>{moneyZ(total)}</b></span><span>Theo sổ: <b>{moneyZ(book.data?.balance ?? 0)}</b></span><span>Chênh lệch: <b className={diff ? "bad" : ""}>{moneyZ(diff)}</b></span></div>
      {diff !== 0 && <div className="form2">
        {diff > 0 ? <><label>TK thừa quỹ (Có)</label><Picker items={accs} value={f.surplus} onChange={(v) => draft && setF({ ...f, surplus: v })} /></> : <><label>TK thiếu quỹ (Nợ)</label><Picker items={accs} value={f.shortage} onChange={(v) => draft && setF({ ...f, shortage: v })} /></>}
        <label>Lý do chênh lệch</label><input disabled={!draft} value={f.explanation} onChange={(e) => setF({ ...f, explanation: e.target.value })} />
        <label>Kiến nghị xử lý</label><input disabled={!draft} value={f.resolution} onChange={(e) => setF({ ...f, resolution: e.target.value })} />
      </div>}
    </Modal>
  );
}

interface RateRow { currency: string; date: string; rate: string }

export function normRate(s: string): string | null {
  let t = s.trim().replace(/\s/g, "");
  if (!t) return null;
  if (t.includes(",")) t = t.replace(/\./g, "").replace(",", ".");
  else if (/^\d{1,3}(\.\d{3})+$/.test(t)) t = t.replace(/\./g, "");
  return /^\d+(\.\d{1,6})?$/.test(t) && Number(t) > 0 ? t : null;
}

export function ExchangeRatesScreen() {
  const list = useLoad(() => api.get<RateRow[]>("/exchange-rates"), []);
  const curList = useLoad(() => api.get<{ code: string; name: string; active: boolean }[]>("/currencies"), []);
  const fxs = (curList.data ?? []).filter((c) => c.active && c.code !== "VND");
  const [f, setF] = useState({ currency: "", date: isoToday(), rate: "" });
  const [msg, setMsg] = useState<{ ok: boolean; t: string } | null>(null);
  const [cur, setCur] = useState("");
  const [curDlg, setCurDlg] = useState(false);
  const rows = (list.data ?? []).filter((r) => !cur || r.currency === cur).sort((a, b) => b.date.localeCompare(a.date) || a.currency.localeCompare(b.currency));
  const currencies = [...new Set((list.data ?? []).map((r) => r.currency))].sort();
  const add = async () => {
    const rate = normRate(f.rate);
    const c = f.currency || fxs[0]?.code || "";
    if (!c) return setMsg({ ok: false, t: "Danh mục chưa có ngoại tệ nào đang theo dõi." });
    if (!rate) return setMsg({ ok: false, t: "Tỷ giá phải là số dương." });
    const old = (list.data ?? []).find((r) => r.currency === c && r.date === f.date);
    if (old && Number(old.rate) !== Number(rate) && !(await askWide("Ghi đè tỷ giá", `Tỷ giá ${c} ngày ${dmy(f.date)} đang là ${Number(old.rate).toLocaleString("vi-VN", { maximumFractionDigits: 6 })}. Thay bằng ${f.rate.trim()}? Chứng từ đã ghi giữ tỷ giá cũ; chứng từ lập sau và đánh giá lại cuối kỳ dùng tỷ giá mới.`, { ok: "Thay tỷ giá" }))) return;
    try { await api.put("/exchange-rates", { currency: c, date: f.date, rate }); setMsg({ ok: true, t: `Đã cất tỷ giá ${c} ngày ${dmy(f.date)}.` }); setF({ ...f, rate: "" }); list.reload(); } catch (e) { setMsg({ ok: false, t: errText(e) }); }
  };
  const remove = async (r: RateRow) => {
    const before = (list.data ?? []).filter((x) => x.currency === r.currency && x.date < r.date).sort((a, b) => b.date.localeCompare(a.date))[0];
    if (!(await askConfirm("Xóa tỷ giá", `Xóa tỷ giá ${r.currency} ngày ${dmy(r.date)}. Chứng từ đã lập giữ tỷ giá của nó. Chứng từ lập sau và đánh giá lại cuối kỳ dùng ${before ? `tỷ giá ngày ${dmy(before.date)}` : "tỷ giá nhập tiếp theo, vì không còn tỷ giá nào trước ngày này"}.`, { ok: "Xóa", danger: true }))) return;
    try { await api.del(`/exchange-rates/${r.currency}/${r.date}`); setMsg({ ok: true, t: `Đã xóa tỷ giá ${r.currency} ngày ${dmy(r.date)}.` }); list.reload(); } catch (e) { setMsg({ ok: false, t: errText(e) }); }
  };
  const cols: Col<RateRow>[] = [
    { key: "c", title: "Ngoại tệ", width: 90, render: (r) => r.currency },
    { key: "d", title: "Ngày áp dụng", width: 120, render: (r) => dmy(r.date) },
    { key: "r", title: "Tỷ giá", width: 140, align: "right", render: (r) => Number(r.rate).toLocaleString("vi-VN", { maximumFractionDigits: 6 }) },
    { key: "x", title: "", width: 60, noExport: true, noSort: true, render: (r) => <button className="iconbtn" aria-label={`Xóa tỷ giá ${r.currency} ngày ${dmy(r.date)}`} title="Xóa dòng tỷ giá này" onClick={(e) => { e.stopPropagation(); void remove(r); }}><Icon name="trash" size={14} /></button> },
  ];
  return (
    <div className="listpage">
      <div className="toolbar">
        <select aria-label="Ngoại tệ" value={f.currency || fxs[0]?.code || ""} onChange={(e) => setF({ ...f, currency: e.target.value })}>{fxs.map((c) => <option key={c.code} value={c.code}>{c.code} {c.name}</option>)}</select>
        <DateInput aria-label="Ngày áp dụng tỷ giá" value={f.date} onChange={(e) => setF({ ...f, date: e.target.value })} />
        <input className="num u-w-130" value={f.rate} onChange={(e) => setF({ ...f, rate: e.target.value })} placeholder="Tỷ giá" onKeyDown={(e) => e.key === "Enter" && void add()} />
        <button className="btn primary" onClick={() => void add()}>Cất tỷ giá</button>
        <div className="spacer" />
        <button className="btn" onClick={() => setCurDlg(true)}>Loại tiền</button>
        <select aria-label="Lọc ngoại tệ" value={cur} onChange={(e) => setCur(e.target.value)}><option value="">Tất cả ngoại tệ</option>{currencies.map((c) => <option key={c}>{c}</option>)}</select>
      </div>
      <Msg m={msg} />
      <p className="muted u-m-4-12">Nhập lại cùng ngoại tệ và ngày để sửa tỷ giá. Chứng từ ngoại tệ và đánh giá lại cuối kỳ lấy tỷ giá gần nhất không sau ngày hạch toán.</p>
      <DataTable cols={cols} rows={rows} rowKey={(r) => r.currency + r.date} loading={list.loading} error={list.error} empty="Chưa có tỷ giá." onOpen={(r) => setF({ ...f, currency: r.currency, date: r.date, rate: Number(r.rate).toLocaleString("vi-VN", { maximumFractionDigits: 6, useGrouping: false }) })} />
      {curDlg && <CurrenciesDialog onClose={() => { setCurDlg(false); curList.reload(); }} />}
    </div>
  );
}

interface CurRow { code: string; name: string; minor_units: number; conversion: string; active: boolean }
export const CUR_BLANK = { code: "", name: "", minor_units: "2", conversion: "M", active: true };

export function currencyBody(f: typeof CUR_BLANK): { code: string; name: string; minor_units: number; conversion: string; active: boolean } | string {
  const code = f.code.trim().toUpperCase();
  if (!/^[A-Z]{3}$/.test(code)) return "Mã tiền tệ gồm đúng 3 chữ cái (ví dụ USD, EUR, JPY).";
  if (!f.name.trim()) return "Hãy nhập tên loại tiền.";
  const mu = Number(f.minor_units);
  if (!Number.isInteger(mu) || mu < 0 || mu > 4) return "Số chữ số thập phân từ 0 đến 4.";
  return { code, name: f.name.trim(), minor_units: mu, conversion: f.conversion, active: f.active };
}

function CurrenciesDialog({ onClose }: { onClose: () => void }) {
  return (
    <Modal title="Danh mục loại tiền" onClose={onClose} wide footer={<button className="btn" onClick={onClose}>Đóng</button>}>
      <CurrenciesView />
    </Modal>
  );
}

export function CurrenciesView() {
  const list = useLoad(() => api.get<CurRow[]>("/currencies"), []);
  const [f, setF] = useState(CUR_BLANK);
  const [editing, setEditing] = useState(false);
  const [msg, setMsg] = useState<{ ok: boolean; t: string } | null>(null);
  const save = async () => {
    const b = currencyBody(f);
    if (typeof b === "string") return setMsg({ ok: false, t: b });
    try {
      await api.post("/currencies", b);
      setMsg({ ok: true, t: `Đã cất loại tiền ${b.code}.` });
      setF(CUR_BLANK); setEditing(false); list.reload();
    } catch (e) { setMsg({ ok: false, t: errText(e) }); }
  };
  const cols: Col<CurRow>[] = [
    { key: "c", title: "Mã", width: 70, render: (r) => r.code },
    { key: "n", title: "Tên", render: (r) => r.name },
    { key: "m", title: "Số lẻ", width: 60, align: "right", render: (r) => r.minor_units },
    { key: "v", title: "Quy đổi", width: 80, render: (r) => (r.conversion === "D" ? "Chia" : "Nhân") },
    { key: "a", title: "Trạng thái", width: 110, render: (r) => (r.active ? "Đang theo dõi" : "Ngừng theo dõi") },
    { key: "e", title: "", width: 60, render: (r) => <button className="btn small" onClick={() => { setEditing(true); setF({ code: r.code, name: r.name, minor_units: String(r.minor_units), conversion: r.conversion, active: r.active }); }}>Sửa</button> },
  ];
  return (
    <div className="listpage">
      <div className="toolbar">
        <input className="u-w-70" value={f.code} disabled={editing} placeholder="Mã" maxLength={3} onChange={(e) => setF({ ...f, code: e.target.value.toUpperCase() })} />
        <input className="u-w-200" value={f.name} placeholder="Tên loại tiền" onChange={(e) => setF({ ...f, name: e.target.value })} />
        <label>Số lẻ <input className="num u-w-40" value={f.minor_units} onChange={(e) => setF({ ...f, minor_units: e.target.value })} /></label>
        <select aria-label="Cách quy đổi" value={f.conversion} onChange={(e) => setF({ ...f, conversion: e.target.value })}><option value="M">Quy đổi: nhân tỷ giá</option><option value="D">Quy đổi: chia tỷ giá</option></select>
        <label><input type="checkbox" checked={f.active} onChange={(e) => setF({ ...f, active: e.target.checked })} /> Theo dõi</label>
        <button className="btn primary" onClick={() => void save()}>{editing ? "Cất" : "Thêm"}</button>
        {editing && <button className="btn" onClick={() => { setEditing(false); setF(CUR_BLANK); }}>Hủy sửa</button>}
      </div>
      <Msg m={msg} />
      <p className="muted u-m-4-0">Loại tiền đã có chứng từ chỉ đổi được tên và trạng thái theo dõi.</p>
      <DataTable cols={cols} rows={list.data ?? []} rowKey={(r) => r.code} loading={list.loading} error={list.error} empty="Chưa có loại tiền." />
    </div>
  );
}

interface CitSetting { rate_bp: number; acct_expense: string; acct_payable: string }
interface CitAdj { id: number; date: string; direction: string; amount: number; reason: string; category: string }
interface CitRun { id: number; period: string; year: number; from: string; to: string; status: string; accounting_profit: number; add_total: number; sub_total: number; loss_used: number; loss_carried: number; taxable_income: number; rate_bp: number; tax_ytd: number; paid_before: number; due: number; voucher_no?: string | null; losses: { year: number; amount: number }[] }
const PERIODS = [["Q1", "Quý 1"], ["Q2", "Quý 2"], ["Q3", "Quý 3"], ["Q4", "Quý 4"], ["Y", "Cả năm (quyết toán)"]] as const;
const periodName = (p: string) => PERIODS.find((x) => x[0] === p)?.[1] ?? p;

export function CitScreen() {
  const { leafAccounts, bump } = useApp();
  const accs = useMemo(() => leafAccounts.map((a) => ({ value: a.code, code: a.code, name: a.name })), [leafAccounts]);
  const [year, setYear] = useState(Number(isoToday().slice(0, 4)));
  const [period, setPeriod] = useState<string>(`Q${Math.floor((Number(isoToday().slice(5, 7)) - 1) / 3) + 1}`);
  const setting = useLoad(() => api.get<CitSetting>("/cit/setting"), []);
  const adjs = useLoad(() => api.get<CitAdj[]>("/cit/adjustments", { year }), [year]);
  const runs = useLoad(() => api.get<CitRun[]>("/cit/runs", { year }), [year]);
  const [st, setSt] = useState<CitSetting | null>(null);
  const [pv, setPv] = useState<CitRun | null>(null);
  const [adj, setAdj] = useState({ date: isoToday(), direction: "add", amount: 0, reason: "", category: "" });
  const [msg, setMsg] = useState<{ ok: boolean; t: string } | null>(null);
  const s = st ?? setting.data;
  const fail = (e: unknown) => setMsg({ ok: false, t: errText(e) });

  const saveSetting = async () => {
    if (!s) return;
    try { const r = await api.put<CitSetting>("/cit/setting", s); setSt(r); setting.reload(); setMsg({ ok: true, t: "Đã lưu thiết lập thuế TNDN." }); } catch (e) { fail(e); }
  };
  const addAdj = async () => {
    if (!adj.reason.trim() || adj.amount <= 0) return setMsg({ ok: false, t: "Cần nhập số tiền và nội dung điều chỉnh." });
    try { await api.post("/cit/adjustments", adj, uid()); setAdj({ ...adj, amount: 0, reason: "", category: "" }); adjs.reload(); setPv(null); } catch (e) { fail(e); }
  };
  const delAdj = async (a: CitAdj) => {
    if (!(await askConfirm("Xóa điều chỉnh", `Xóa khoản ${a.direction === "add" ? "tăng" : "giảm"} ${money(a.amount)}: ${a.reason}?`, { ok: "Xóa", danger: true }))) return;
    try { await api.del(`/cit/adjustments/${a.id}`); adjs.reload(); setPv(null); } catch (e) { fail(e); }
  };
  const preview = async () => { setMsg(null); try { setPv(await api.post<CitRun>("/cit/preview", { period, year })); } catch (e) { fail(e); } };
  const run = async () => {
    if (!pv || !(await askConfirm("Ghi sổ thuế TNDN", `Ghi chứng từ thuế TNDN ${periodName(period)} năm ${year}, số phải nộp thêm ${moneyZ(pv.due)}?`))) return;
    try { const r = await api.post<CitRun>("/cit/runs", { period, year }, uid()); setPv(null); runs.reload(); bump(); setMsg({ ok: true, t: r.voucher_no ? `Đã ghi chứng từ ${r.voucher_no}.` : "Đã ghi nhận, kỳ này không phát sinh thuế phải nộp thêm." }); } catch (e) { fail(e); }
  };
  const cancelRun = async (r: CitRun) => {
    const reason = await askReason(`Hủy lần tính ${periodName(r.period)} năm ${r.year}`, r.voucher_no ? `Chứng từ ${r.voucher_no} sẽ bị hủy. Lý do hủy` : "Lý do hủy");
    if (!reason) return;
    try { await api.post(`/cit/runs/${r.id}/cancel`, { reason }); runs.reload(); bump(); setMsg({ ok: true, t: "Đã hủy lần tính thuế." }); } catch (e) { fail(e); }
  };
  const activeRuns = (runs.data ?? []).filter((r) => r.status !== "cancelled");
  const latest = activeRuns.reduce<CitRun | null>((a, r) => (!a || r.id > a.id ? r : a), null);

  const adjCols: Col<CitAdj>[] = [
    { key: "d", title: "Ngày", width: 100, render: (a) => dmy(a.date) },
    { key: "k", title: "Loại", width: 110, render: (a) => (a.direction === "add" ? "Tăng thu nhập" : "Giảm thu nhập") },
    { key: "r", title: "Nội dung", render: (a) => a.reason + (a.category ? ` (${a.category})` : "") },
    { key: "a", title: "Số tiền", width: 130, align: "right", render: (a) => money(a.amount) },
    { key: "x", title: "", width: 50, render: (a) => <button className="btn ghost small" title="Xóa" onClick={() => void delAdj(a)}><Icon name="trash" size={14} /></button> },
  ];
  const runCols: Col<CitRun>[] = [
    { key: "p", title: "Kỳ", width: 150, render: (r) => periodName(r.period) },
    { key: "t", title: "Thu nhập tính thuế", width: 150, align: "right", render: (r) => moneyZ(r.taxable_income) },
    { key: "y", title: "Thuế lũy kế", width: 130, align: "right", render: (r) => moneyZ(r.tax_ytd) },
    { key: "u", title: "Phải nộp thêm", width: 130, align: "right", render: (r) => moneyZ(r.due) },
    { key: "v", title: "Chứng từ", width: 110, render: (r) => vnoCell(r), text: (r) => r.voucher_no ?? "" },
    { key: "s", title: "Trạng thái", width: 90, render: (r) => (r.status === "cancelled" ? "Đã hủy" : "Đã ghi") },
    { key: "x", title: "", width: 70, render: (r) => (latest && r.id === latest.id ? <button className="btn ghost small" onClick={() => void cancelRun(r)}>Hủy</button> : null) },
  ];
  return (
    <div className="listpage">
      <Msg m={msg} />
      <div className="setsec">
        <h3>Thiết lập</h3>
        {s && <div className="toolbar">
          <label>Thuế suất (%)</label><input className="num u-w-70" value={s.rate_bp / 100} onChange={(e) => setSt({ ...s, rate_bp: Math.round((Number(e.target.value.replace(",", ".")) || 0) * 100) })} />
          <label>TK chi phí</label><Picker items={accs} value={s.acct_expense} onChange={(v) => setSt({ ...s, acct_expense: v })} width={130} />
          <label>TK phải nộp</label><Picker items={accs} value={s.acct_payable} onChange={(v) => setSt({ ...s, acct_payable: v })} width={130} />
          <button className="btn" onClick={() => void saveSetting()}>Lưu</button>
        </div>}
      </div>
      <div className="setsec">
        <h3>Điều chỉnh thu nhập chịu thuế năm <input type="number" aria-label="Năm tính thuế" className="u-w-80" value={year} onChange={(e) => { setYear(Number(e.target.value) || year); setPv(null); }} /></h3>
        <div className="toolbar">
          <DateInput aria-label="Ngày điều chỉnh" value={adj.date} onChange={(e) => setAdj({ ...adj, date: e.target.value })} />
          <select aria-label="Tăng hay giảm thu nhập" value={adj.direction} onChange={(e) => setAdj({ ...adj, direction: e.target.value })}><option value="add">Tăng thu nhập (chi phí không được trừ)</option><option value="sub">Giảm thu nhập (thu nhập miễn thuế)</option></select>
          <input className="u-fx-1" placeholder="Nội dung" value={adj.reason} onChange={(e) => setAdj({ ...adj, reason: e.target.value })} />
          <MoneyInput className="num" style={{ width: 130 }} placeholder="Số tiền" value={adj.amount} onValue={(n) => setAdj({ ...adj, amount: n })} />
          <button className="btn" onClick={() => void addAdj()}>Thêm</button>
        </div>
        <DataTable cols={adjCols} rows={adjs.data ?? []} rowKey={(a) => String(a.id)} loading={adjs.loading} error={adjs.error} empty="Chưa có khoản điều chỉnh." />
      </div>
      <div className="setsec">
        <h3>Tính thuế</h3>
        <div className="toolbar">
          <select aria-label="Kỳ tính thuế" value={period} onChange={(e) => { setPeriod(e.target.value); setPv(null); }}>{PERIODS.map(([v, l]) => <option key={v} value={v}>{l}</option>)}</select>
          <Act note={pv ? <>Ghi sổ thuế TNDN {periodName(pv.period).toLowerCase()} năm {pv.year}: phải ghi nhận thêm <b>{moneyZ(pv.due)}</b></> : <>Thuế TNDN tạm tính {periodName(period).toLowerCase()} năm {year}: tính thử rồi mới ghi sổ</>}><button className="btn" onClick={() => void preview()}>Tính thử</button>
          {pv && <button className="btn primary" onClick={() => void run()}>Ghi sổ</button>}</Act>
        </div>
        {pv && <table className="grid compact" style={{ maxWidth: 520 }}><tbody>
          <tr><td>Lợi nhuận kế toán trước thuế ({dmy(pv.from)} đến {dmy(pv.to)})</td><td className="num">{moneyZ(pv.accounting_profit)}</td></tr>
          <tr><td>Cộng: điều chỉnh tăng</td><td className="num">{moneyZ(pv.add_total)}</td></tr>
          <tr><td>Trừ: điều chỉnh giảm</td><td className="num">{moneyZ(pv.sub_total)}</td></tr>
          <tr><td>Trừ: lỗ các năm trước chuyển sang</td><td className="num">{moneyZ(pv.loss_used)}</td></tr>
          <tr><td><b>Thu nhập tính thuế</b></td><td className="num"><b>{moneyZ(pv.taxable_income)}</b></td></tr>
          <tr><td>Thuế suất</td><td className="num">{pv.rate_bp / 100}%</td></tr>
          <tr><td>Thuế TNDN lũy kế từ đầu năm</td><td className="num">{moneyZ(pv.tax_ytd)}</td></tr>
          <tr><td>Đã ghi nhận các kỳ trước</td><td className="num">{moneyZ(pv.paid_before)}</td></tr>
          <tr><td><b>Phải ghi nhận thêm kỳ này</b></td><td className="num"><b>{moneyZ(pv.due)}</b></td></tr>
          {pv.loss_carried > 0 && <tr><td>Lỗ còn được chuyển sang năm sau</td><td className="num">{moneyZ(pv.loss_carried)}</td></tr>}
        </tbody></table>}
        <DataTable cols={runCols} rows={runs.data ?? []} rowKey={(r) => String(r.id)} loading={runs.loading} error={runs.error} empty="Chưa tính thuế kỳ nào trong năm." />
      </div>
    </div>
  );
}
