import { useAccWarn } from "../accwarn";
import { accountPick } from "../accpick";
import { useDrillTo } from "../components/Drill";
import { useReportParams } from "../drill";
import { useEffect, useMemo, useState } from "react";
import { api, errText } from "../api";
import { askReason } from "../components/Ask";
import { DataTable, type Col } from "../components/DataTable";
import { DateInput } from "../components/DateInput";
import { Icon } from "../components/Icons";
import { Modal } from "../components/Modal";
import { MoneyInput } from "../components/MoneyInput";
import { Picker } from "../components/Picker";
import { dmy, isoToday, moneyZ, uid } from "../format";
import { docSo, esc, ngay, printHtml, sigs, unitHead, type PrintUnit } from "../print";
import { useApp, useLoad } from "../store";
import { takesObject } from "../voucherform";
import { useVatRates, VatOptions } from "../vat";
import { printUnitOf, useOpenRow, usePrintHeader, vnoCell } from "./Books";

export interface OpenItem { source_ref: string; voucher_no: string; voucher_type: string; date: string; memo: string; employee: string; employee_code: string; employee_name: string; account: string; amount: number; settled: number; returned: number; remaining: number }
interface Employee { employee: string; code: string; name: string; account: string; balance: number; oldest?: string | null; pending_differences: number }
interface OpenView { as_of: string; employees: Employee[]; items: OpenItem[] }
interface Invoice { kind: string; form_no: string; series: string; number: string; date: string; party_tax_code: string; party_name: string; party_address: string }
interface Expense { debit_account: string; amount: number; memo: string; debit_object?: string | null; vat_code?: string | null; vat_amount?: number | null; non_deductible: boolean; invoice?: Invoice | null; dims?: Record<string, string | null> }
export interface Settlement {
  id: number; voucher_id: string; voucher_no: string; date: string; memo: string; employee: string; employee_code: string; employee_name: string; advance_account: string;
  applied: number; spent: number; difference: number; difference_state: string; difference_method?: string | null; difference_voucher_id?: string | null; difference_voucher_no?: string | null; difference_voucher_type?: string | null;
  items: { source_ref: string; voucher_no: string; date: string; amount: number }[]; lines: Expense[]; warnings: string[]; version?: number;
}
interface DimValue { id: string; kind: string; code: string; name: string; active: boolean }

export interface AdvLine { k: string; account: string; memo: string; object: string; amount: number; inv: boolean; vat: string; vatAmount: number; vatTyped: boolean; lost: boolean; series: string; number: string; date: string; form: string; seller: string; mst: string; address: string; dims: Record<string, string> }
export interface AdvForm { no: string; date: string; memo: string; employee: string; account: string; perItem: boolean; items: Record<string, number>; applied: number; lines: AdvLine[]; method: string; methodAccount: string; methodDate: string }

export const blankLine = (date: string): AdvLine => ({ k: uid(), account: "", memo: "", object: "", amount: 0, inv: true, vat: "10", vatAmount: 0, vatTyped: false, lost: false, series: "", number: "", date, form: "1", seller: "", mst: "", address: "", dims: {} });
export const METHOD: Record<string, string> = { cash: "Tiền mặt", bank: "Tiền gửi", salary: "Trừ hoặc trả cùng lương" };
const PREFIX: Record<string, string> = { cash: "111", bank: "112", salary: "334" };

export const vatOf = (amount: number, percent: number) => Math.round((amount * percent) / 100);
export const lineTotal = (l: AdvLine) => l.amount + (l.inv ? l.vatAmount : 0);

export function advTotals(f: AdvForm): { applied: number; spent: number; diff: number } {
  const applied = f.perItem ? Object.values(f.items).reduce((a, b) => a + (b || 0), 0) : f.applied;
  const spent = f.lines.reduce((a, l) => a + lineTotal(l), 0);
  return { applied, spent, diff: applied - spent };
}

const ADV_ODD = /^(111|112|113|133|911)/;

export function buildSettlement(f: AdvForm, mustPick = false): { body?: object; error?: string } {
  if (!f.employee) return { error: "Chọn nhân viên tạm ứng." };
  if (!f.date) return { error: "Nhập ngày quyết toán." };
  const ls = f.lines.filter((l) => l.account || l.amount || l.memo.trim());
  if (!ls.length) return { error: "Nhập ít nhất một khoản chi." };
  for (const [i, l] of ls.entries()) {
    const n = `Dòng ${i + 1}: `;
    if (!l.account && mustPick) return { error: `${n}chọn TK chi phí.` };
    if (!(l.amount > 0)) return { error: `${n}số tiền phải lớn hơn 0.` };
    if (l.inv && (!l.series.trim() || !l.number.trim() || !l.date)) return { error: `${n}nhập ký hiệu, số và ngày hóa đơn, hoặc bỏ dấu Có hóa đơn.` };
    if (l.inv && (!l.seller.trim() || !l.mst.trim())) return { error: `${n}nhập tên và mã số thuế người bán.` };
  }
  const t = advTotals({ ...f, lines: ls });
  const items = f.perItem ? Object.entries(f.items).filter(([, a]) => a > 0).map(([source_ref, amount]) => ({ source_ref, amount })) : [];
  if (f.perItem && !items.length) return { error: "Chọn lần tạm ứng đem quyết toán, hoặc bỏ dấu Quyết toán theo từng lần." };
  if (f.method && t.diff !== 0 && !f.methodAccount) return { error: "Chọn TK xử lý chênh lệch." };
  return {
    body: {
      voucher_no: f.no.trim() || null, date: f.date, memo: f.memo.trim(), employee: f.employee, advance_account: f.account, items,
      applied: f.perItem ? null : f.applied,
      lines: ls.map((l) => ({
        debit_account: l.account, amount: l.amount, memo: l.memo.trim() || f.memo.trim(), debit_object: l.object || null,
        vat_code: l.inv ? l.vat : null, vat_amount: l.inv ? l.vatAmount : null, non_deductible: l.inv && l.lost,
        invoice: l.inv ? { kind: "gtgt", form_no: l.form.trim(), series: l.series.trim(), number: l.number.trim(), date: l.date, party_tax_code: l.mst.trim(), party_name: l.seller.trim(), party_address: l.address.trim() } : null,
        dims: Object.fromEntries(Object.entries(l.dims).filter(([, v]) => v)),
      })),
      difference: f.method && t.diff !== 0 ? { method: f.method, account: f.methodAccount, date: f.methodDate || null } : null,
    },
  };
}

export function advanceSlipHtml(s: Settlement, u: PrintUnit): string {
  const row = (t: string, n: number) => `<tr><td>${t}</td><td class="n">${moneyZ(n)}</td></tr>`;
  const items = s.items.map((i) => row(`&nbsp;&nbsp;${esc(i.voucher_no)}${i.date ? ` ngày ${dmy(i.date)}` : ""}`, i.amount)).join("");
  const lines = s.lines.map((l) => row(`&nbsp;&nbsp;${esc(l.memo)}${l.invoice ? `, hóa đơn ${esc(l.invoice.series)} số ${esc(l.invoice.number)} ngày ${dmy(l.invoice.date)}` : ""}`, l.amount + (l.vat_amount ?? 0))).join("");
  return `${unitHead(u, "04-TT")}<h1>GIẤY THANH TOÁN TIỀN TẠM ỨNG</h1><div class="c i">${ngay(s.date)}</div><div class="c">Số: ${esc(s.voucher_no)}</div>
<div class="row">Họ tên người thanh toán: ${esc(s.employee_name)} (${esc(s.employee_code)})</div><div class="row">Nội dung: ${esc(s.memo)}</div>
<table class="l"><thead><tr><th>Diễn giải</th><th>Số tiền</th></tr></thead><tbody>
${row("<b>I. Số tiền tạm ứng đem quyết toán</b>", s.applied)}${items}
${row("<b>II. Số tiền đã chi</b>", s.spent)}${lines}
${row("<b>III. Chênh lệch</b>", Math.abs(s.difference))}
${row("&nbsp;&nbsp;1. Số tạm ứng chi không hết, nộp lại (I − II)", Math.max(s.difference, 0))}
${row("&nbsp;&nbsp;2. Chi quá số tạm ứng, chi thêm (II − I)", Math.max(-s.difference, 0))}
</tbody></table><div class="row">Số tiền đã chi bằng chữ: <i>${docSo(s.spent)}</i></div>
${sigs([["Giám đốc", "(Ký, họ tên)", u.director], ["Kế toán trưởng", "(Ký, họ tên)", u.chief], ["Kế toán thanh toán", "(Ký, họ tên)"], ["Người thanh toán", "(Ký, họ tên)", s.employee_name]])}`;
}

const Msg = ({ m }: { m: { ok: boolean; t: string } | null }) => (m ? <div className={`alert ${m.ok ? "ok" : "err"}`} role={m.ok ? "status" : "alert"}>{m.t}</div> : null);
const diffText = (n: number) => (n > 0 ? `Nhân viên nộp lại ${moneyZ(n)}` : n < 0 ? `Chi thêm cho nhân viên ${moneyZ(-n)}` : "Khớp, không có chênh lệch");

export function AdvancesScreen() {
  const [p, setP] = useReportParams("advances");
  const asOf = p.to || isoToday();
  const setAsOf = (v: string) => setP({ to: v });
  const openRow = useOpenRow();
  const book = useDrillTo("Tạm ứng còn phải quyết toán")("reports", "detail");
  const openBook = book && ((e: Employee) => book({ account: e.account, object: e.code, from: `${asOf.slice(0, 4)}-01-01`, to: asOf, rk: "custom" }, { name: `Còn tạm ứng của ${e.name}`, value: e.balance }));
  const [edit, setEdit] = useState<{ employee?: string; settlement?: Settlement } | null>(null);
  const open = useLoad(() => api.get<OpenView>("/advances/open", { as_of: asOf }), [asOf]);
  const list = useLoad(() => api.get<Settlement[]>("/advances/settlements"), []);
  const ecols: Col<Employee>[] = [
    { key: "c", title: "Mã", width: 100, render: (e) => e.code },
    { key: "n", title: "Nhân viên", render: (e) => e.name },
    { key: "a", title: "TK", width: 70, render: (e) => e.account },
    { key: "b", title: "Còn tạm ứng", width: 150, align: "right", render: (e) => moneyZ(e.balance), sum: (e) => e.balance },
    { key: "o", title: "Lần cũ nhất", width: 110, render: (e) => dmy(e.oldest ?? "") },
    { key: "p", title: "Chênh lệch chưa xử lý", width: 170, render: (e) => (e.pending_differences ? `${e.pending_differences} lần` : "") },
    { key: "x", title: "", width: 120, render: (e) => <button className="btn small" onClick={(ev) => { ev.stopPropagation(); setEdit({ employee: e.employee }); }}>Quyết toán</button>, text: () => "" },
  ];
  const icols: Col<OpenItem>[] = [
    { key: "d", title: "Ngày", width: 100, render: (i) => dmy(i.date) },
    { key: "v", title: "Chứng từ", width: 130, render: (i) => vnoCell({ voucher_no: i.voucher_no, voucher_id: i.source_ref === "opening" ? null : i.source_ref, voucher_type: i.voucher_type }), text: (i) => i.voucher_no },
    { key: "n", title: "Nhân viên", render: (i) => `${i.employee_code} ${i.employee_name}` },
    { key: "m", title: "Diễn giải", render: (i) => i.memo },
    { key: "a", title: "Tạm ứng", width: 130, align: "right", render: (i) => moneyZ(i.amount), sum: (i) => i.amount },
    { key: "s", title: "Đã quyết toán, hoàn", width: 150, align: "right", render: (i) => moneyZ(i.settled + i.returned), sum: (i) => i.settled + i.returned },
    { key: "r", title: "Còn lại", width: 130, align: "right", render: (i) => moneyZ(i.remaining), sum: (i) => i.remaining },
  ];
  const scols: Col<Settlement>[] = [
    { key: "d", title: "Ngày", width: 100, render: (s) => dmy(s.date) },
    { key: "v", title: "Số chứng từ", width: 130, render: (s) => vnoCell({ voucher_no: s.voucher_no, voucher_id: s.voucher_id, voucher_type: "PKT" }), text: (s) => s.voucher_no },
    { key: "n", title: "Nhân viên", render: (s) => `${s.employee_code} ${s.employee_name}` },
    { key: "m", title: "Diễn giải", render: (s) => s.memo },
    { key: "a", title: "Đem quyết toán", width: 130, align: "right", render: (s) => moneyZ(s.applied) },
    { key: "p", title: "Đã chi", width: 130, align: "right", render: (s) => moneyZ(s.spent) },
    { key: "x", title: "Chênh lệch", width: 130, align: "right", render: (s) => moneyZ(s.difference) },
    { key: "t", title: "Xử lý chênh lệch", width: 190, render: (s) => (s.difference_state === "none" ? "Không có" : s.difference_state === "pending" ? <span className="errc">{s.difference > 0 ? "Chưa thu lại" : "Chưa chi thêm"}</span> : `${METHOD[s.difference_method ?? ""] ?? ""}, ${s.difference_voucher_no}`) },
  ];
  const reload = () => { open.reload(); list.reload(); };
  return (
    <div className="listpage">
      <div className="toolbar"><b>Tạm ứng còn phải quyết toán đến ngày</b><DateInput aria-label="Tạm ứng đến ngày" value={asOf} onChange={(e) => e.target.value && setAsOf(e.target.value)} /><div className="spacer" /><button className="btn primary" onClick={() => setEdit({})}><Icon name="plus" size={15} /> Lập quyết toán</button></div>
      <DataTable cols={ecols} rows={open.data?.employees ?? []} rowKey={(e) => e.employee + e.account} onOpen={openBook} openCol="c" openTitle="Xem sổ chi tiết tạm ứng của nhân viên" loading={open.loading} error={open.error} empty="Không còn nhân viên nào giữ tạm ứng." />
      {!!open.data?.items.length && <><div className="toolbar"><b>Từng lần tạm ứng còn lại</b></div><DataTable cols={icols} rows={open.data.items} rowKey={(i) => i.employee + i.account + i.source_ref} onOpen={(i) => void openRow({ voucher_no: i.voucher_no, voucher_id: i.source_ref === "opening" ? null : i.source_ref, voucher_type: i.voucher_type })} canOpen={(i) => !!i.voucher_no} /></>}
      <div className="toolbar"><b>Các lần đã quyết toán</b><span className="muted small">Mở một dòng để xem, sửa, in, thu lại hoặc chi thêm phần chênh lệch.</span></div>
      <DataTable cols={scols} rows={list.data ?? []} rowKey={(s) => String(s.id)} onOpen={(s) => setEdit({ settlement: s })} loading={list.loading} error={list.error} empty="Chưa có lần quyết toán tạm ứng nào." />
      {edit && <SettleDialog key={edit.settlement?.id ?? "new"} employee={edit.employee ?? ""} item={edit.settlement ?? null} onClose={() => setEdit(null)} onSaved={reload} />}
    </div>
  );
}

function formOf(s: Settlement | null, employee: string): AdvForm {
  const date = s?.date ?? isoToday();
  return {
    no: s?.voucher_no ?? "", date, memo: s?.memo ?? "", employee: s?.employee ?? employee, account: s?.advance_account ?? "", perItem: s ? s.items.length > 0 : true,
    items: Object.fromEntries((s?.items ?? []).map((i) => [i.source_ref, i.amount])), applied: s?.applied ?? 0,
    lines: s?.lines.map((l) => ({
      k: uid(), account: l.debit_account, memo: l.memo, object: l.debit_object ?? "", amount: l.amount, inv: !!l.invoice, vat: l.vat_code ?? "10", vatAmount: l.vat_amount ?? 0, vatTyped: l.vat_amount != null, lost: l.non_deductible,
      series: l.invoice?.series ?? "", number: l.invoice?.number ?? "", date: l.invoice?.date ?? date, form: l.invoice?.form_no || "1", seller: l.invoice?.party_name ?? "", mst: l.invoice?.party_tax_code ?? "", address: l.invoice?.party_address ?? "",
      dims: Object.fromEntries(Object.entries(l.dims ?? {}).filter((e): e is [string, string] => !!e[1])),
    })) ?? [blankLine(date)],
    method: "", methodAccount: "", methodDate: "",
  };
}

const DIM_LABEL: [string, string][] = [["department", "Phòng ban"], ["expense_item", "Khoản mục"], ["project", "Công trình"], ["contract", "Hợp đồng"]];

function SettleDialog({ item, employee, onClose, onSaved }: { item: Settlement | null; employee: string; onClose: () => void; onSaved: () => void }) {
  const { leafAccounts, objects, accByCode, bump, company } = useApp();
  const head = usePrintHeader();
  const [s, setS] = useState(item);
  const [f, setF] = useState<AdvForm>(() => formOf(item, employee));
  const [msg, setMsg] = useState<{ ok: boolean; t: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const locked = !!s && s.difference_state === "done";
  const emps = useMemo(() => objects.filter((o) => o.active && (o.kind === "employee" || o.roles?.some((r) => r.role === "employee" && r.active))).map((o) => ({ value: o.id, code: o.code, name: o.name })), [objects]);
  const advAccs = useMemo(() => leafAccounts.filter((a) => a.code.startsWith("141")).map((a) => a.code), [leafAccounts]);
  const costs = useMemo(() => accountPick(leafAccounts.filter((a) => !a.code.startsWith("141")), /^(6|8|15[2346]|2[14]|331)/, ADV_ODD), [leafAccounts]);
  const aw = useAccWarn();
  const objs = useMemo(() => objects.filter((o) => o.active).map((o) => ({ value: o.id, code: o.code, name: o.name })), [objects]);
  const dims = useLoad(() => api.get<DimValue[]>("/dimensions").catch(() => [] as DimValue[]), []).data ?? [];
  const kinds = DIM_LABEL.filter(([k]) => dims.some((d) => d.kind === k && d.active));
  const open = useLoad(() => api.get<OpenView>("/advances/open", { as_of: f.date || isoToday() }), [f.date]);
  const account = f.account || advAccs[0] || "141";
  const mine = useMemo(() => {
    const own = new Map((s?.employee === f.employee ? s?.items ?? [] : []).map((i) => [i.source_ref, i] as const));
    const rows = (open.data?.items ?? []).filter((i) => i.employee === f.employee && i.account === account).map((i) => ({ ref: i.source_ref, no: i.voucher_no, date: i.date, memo: i.memo, left: i.remaining + (own.get(i.source_ref)?.amount ?? 0) }));
    for (const i of own.values()) if (!rows.some((r) => r.ref === i.source_ref)) rows.push({ ref: i.source_ref, no: i.voucher_no, date: i.date, memo: "", left: i.amount });
    return rows;
  }, [open.data, f.employee, account, s]);
  const total = mine.reduce((a, i) => a + i.left, 0);
  useEffect(() => { if (!s && !f.perItem) setF((x) => ({ ...x, applied: total })); }, [total, f.perItem, s]);
  const rates = useVatRates(f.lines.filter((l) => l.inv).map((l) => l.date));
  const pct = (l: AdvLine) => Number(rates(l.date).find((r) => r.code === l.vat)?.percent ?? 0);
  const setLine = (k: string, p: Partial<AdvLine>) => setF((x) => ({
    ...x, lines: x.lines.map((l) => {
      if (l.k !== k) return l;
      const n = { ...l, ...p };
      if (!n.vatTyped) n.vatAmount = n.inv ? vatOf(n.amount, pct(n)) : 0;
      return n;
    }),
  }));
  const rateKey = f.lines.map((l) => `${l.k}:${pct(l)}`).join();
  useEffect(() => { setF((x) => ({ ...x, lines: x.lines.map((l) => (l.vatTyped ? l : { ...l, vatAmount: l.inv ? vatOf(l.amount, pct(l)) : 0 })) })); }, [rateKey]); // eslint-disable-line react-hooks/exhaustive-deps
  const t = advTotals(f);
  const pay = (m: string) => leafAccounts.filter((a) => a.code.startsWith(PREFIX[m] ?? "?")).map((a) => ({ value: a.code, code: a.code, name: a.name }));
  const setMethod = (m: string) => setF({ ...f, method: m, methodAccount: m ? pay(m)[0]?.value ?? "" : "" });
  const run = async (fn: () => Promise<Settlement | null>, ok: (r: Settlement) => string) => {
    setBusy(true); setMsg(null);
    try {
      const r = await fn();
      onSaved(); bump();
      if (!r) return onClose();
      setS(r); setF(formOf(r, ""));
      setMsg({ ok: true, t: [ok(r), ...r.warnings].join(" ") });
    } catch (e) { setMsg({ ok: false, t: errText(e) }); } finally { setBusy(false); }
  };
  const save = () => {
    const b = buildSettlement({ ...f, account }, aw.mustPick);
    if (b.error) return setMsg({ ok: false, t: b.error });
    void run(() => (s ? api.put<Settlement>(`/advances/settlements/${s.id}`, { ...b.body, expected_version: s.version }) : api.post<Settlement>("/advances/settlements", b.body, uid())), (r) => `Đã ghi sổ quyết toán ${r.voucher_no}. ${diffText(r.difference)}.`);
  };
  const settle = () => {
    if (!s) return;
    if (!f.method || !f.methodAccount) return setMsg({ ok: false, t: "Chọn cách xử lý và TK." });
    void run(() => api.post<Settlement>(`/advances/settlements/${s.id}/difference`, { method: f.method, account: f.methodAccount, date: f.methodDate || null }, uid()), (r) => `Đã ghi sổ chứng từ chênh lệch ${r.difference_voucher_no}.`);
  };
  const undo = async () => {
    const reason = s && (await askReason("Bỏ chứng từ chênh lệch", `Chứng từ ${s.difference_voucher_no} sẽ bị hủy, quyết toán vẫn còn.`));
    if (reason) await run(() => api.post<Settlement>(`/advances/settlements/${s.id}/difference/cancel`, { reason }), () => "Đã bỏ chứng từ chênh lệch.");
  };
  const cancel = async () => {
    const reason = s && (await askReason("Bỏ quyết toán", `Hủy chứng từ ${s.voucher_no}${s.difference_voucher_no ? ` và chứng từ chênh lệch ${s.difference_voucher_no}` : ""}. Các lần tạm ứng trở lại chưa quyết toán.`, { ok: "Bỏ quyết toán" }));
    if (reason) await run(async () => { await api.post(`/advances/settlements/${s.id}/cancel`, { reason }); return null; }, () => "");
  };
  const print = () => { if (s && !printHtml(`Thanh toán tạm ứng ${s.voucher_no}`, advanceSlipHtml(s, printUnitOf(head, company)))) setMsg({ ok: false, t: "Trình duyệt chặn cửa sổ in. Hãy cho phép mở cửa sổ mới." }); };
  const diffForm = (
    <div className="toolbar" style={{ padding: "6px 0", border: 0 }}>
      <label>Xử lý chênh lệch</label>
      <select aria-label="Xử lý chênh lệch" value={f.method} onChange={(e) => setMethod(e.target.value)}><option value="">Để sau</option>{Object.entries(METHOD).map(([k, l]) => <option key={k} value={k}>{l}</option>)}</select>
      {f.method && <><Picker width={200} items={pay(f.method)} value={f.methodAccount} label="TK xử lý" onChange={(v) => setF({ ...f, methodAccount: v })} /><label>Ngày</label><DateInput aria-label="Ngày xử lý chênh lệch" value={f.methodDate || f.date} onChange={(e) => setF({ ...f, methodDate: e.target.value })} /></>}
      {s && <button className="btn" disabled={busy || !f.method} onClick={settle}>{s.difference > 0 ? "Ghi sổ thu lại" : "Ghi sổ chi thêm"}</button>}
    </div>
  );
  return (
    <Modal wide="xl" title={s ? `Quyết toán tạm ứng ${s.voucher_no}` : "Quyết toán tạm ứng"} onClose={onClose} footer={<>
      {s && <button className="btn ghost danger" disabled={busy} onClick={() => void cancel()}>Bỏ quyết toán</button>}
      {s && <button className="btn ghost" onClick={print}>In giấy thanh toán</button>}
      <div className="spacer" /><button className="btn ghost" onClick={onClose}>Đóng</button>
      {!locked && <button className="btn primary" disabled={busy} onClick={save}>{s ? "Sửa và ghi sổ lại" : "Cất và ghi sổ"}</button>}</>}>
      <Msg m={msg} />
      {locked && <div className="alert info">Chênh lệch đã xử lý trên chứng từ {s.difference_voucher_no}. Muốn sửa khoản chi thì bỏ chứng từ chênh lệch trước. <button className="btn small" disabled={busy} onClick={() => void undo()}>Bỏ chứng từ chênh lệch</button></div>}
      <div className="form2">
        <label>Nhân viên (*)</label><Picker items={emps} value={f.employee} label="Nhân viên" placeholder="Chọn nhân viên" onChange={(v) => setF({ ...f, employee: v, items: {} })} />
        <label>Ngày quyết toán (*)</label><DateInput aria-label="Ngày quyết toán" value={f.date} onChange={(e) => setF({ ...f, date: e.target.value })} />
        <label>Số chứng từ</label><input aria-label="Số chứng từ" value={f.no} placeholder="Tự đánh số" onChange={(e) => setF({ ...f, no: e.target.value })} />
        <label>Diễn giải</label><input aria-label="Diễn giải" value={f.memo} placeholder="VD: Quyết toán công tác phí" onChange={(e) => setF({ ...f, memo: e.target.value })} />
        {advAccs.length > 1 && <><label>TK tạm ứng</label><select aria-label="TK tạm ứng" value={account} onChange={(e) => setF({ ...f, account: e.target.value, items: {} })}>{advAccs.map((a) => <option key={a}>{a}</option>)}</select></>}
      </div>
      <label className="chk u-mt-8"><input type="checkbox" checked={f.perItem} onChange={(e) => setF({ ...f, perItem: e.target.checked })} /> Quyết toán theo từng lần tạm ứng</label>
      {f.perItem ? (
        <table className="grid edit compact u-mt-6">
          <thead><tr><th className="u-w-36" /><th className="u-w-130">Chứng từ</th><th className="u-w-100">Ngày</th><th>Diễn giải</th><th className="num u-w-130">Còn lại</th><th className="u-w-150">Quyết toán lần này</th></tr></thead>
          <tbody>{mine.length === 0 && <tr className="emptyrow"><td colSpan={6}>{f.employee ? "Nhân viên này không còn tạm ứng đến ngày quyết toán. Bỏ dấu trên để quyết toán khoản nhân viên tự bỏ tiền." : "Chọn nhân viên để xem các lần tạm ứng."}</td></tr>}
            {mine.map((i) => (
              <tr key={i.ref}>
                <td className="center"><input type="checkbox" aria-label={`Chọn ${i.no}`} checked={(f.items[i.ref] ?? 0) > 0} onChange={(e) => setF({ ...f, items: { ...f.items, [i.ref]: e.target.checked ? i.left : 0 } })} /></td>
                <td className="center">{i.no}</td><td className="center">{dmy(i.date)}</td><td className="muted">{i.memo}</td><td className="num">{moneyZ(i.left)}</td>
                <td><MoneyInput className={"num" + ((f.items[i.ref] ?? 0) > i.left ? " invalid" : "")} aria-label={`Quyết toán ${i.no}`} value={f.items[i.ref] ?? 0} onValue={(n) => setF({ ...f, items: { ...f.items, [i.ref]: n } })} /></td>
              </tr>))}</tbody>
        </table>
      ) : (
        <div className="form2"><label>Số tạm ứng đem quyết toán</label><MoneyInput zero className={"num" + (f.applied > total ? " invalid" : "")} aria-label="Số tạm ứng đem quyết toán" value={f.applied} onValue={(n) => setF({ ...f, applied: n })} /><span className="muted small">Còn tạm ứng {moneyZ(total)}. Nhập 0 nếu nhân viên tự bỏ tiền.</span></div>
      )}
      <h4 className="u-m-14-0-4">Các khoản đã chi</h4>
      <table className="grid edit compact">
        <thead><tr><th>Diễn giải</th><th className="u-w-170">TK chi phí, tài sản</th><th className="u-w-130">Tiền chưa thuế</th><th className="u-w-110">Có hóa đơn</th><th className="u-w-110">Thuế suất</th><th className="u-w-120">Tiền thuế</th><th className="num u-w-130">Cộng</th><th className="u-w-36" /></tr></thead>
        {f.lines.map((l, i) => (
          <tbody key={l.k}>
            <tr>
              <td><input aria-label={`Diễn giải dòng ${i + 1}`} value={l.memo} onChange={(e) => setLine(l.k, { memo: e.target.value })} /></td>
              <td><Picker items={costs} value={l.account} label={`TK chi phí dòng ${i + 1}`} placeholder={aw.blankHint("debit")} warn={aw.cell({ line: i + 1, fields: ["debit"], code: l.account, side: "debit", what: "TK chi phí", used: l.amount > 0, deny: ADV_ODD })} onChange={(v) => setLine(l.k, { account: v })} /></td>
              <td><MoneyInput className="num" aria-label={`Tiền chưa thuế dòng ${i + 1}`} value={l.amount} onValue={(n) => setLine(l.k, { amount: n })} /></td>
              <td className="center"><input type="checkbox" aria-label={`Có hóa đơn dòng ${i + 1}`} checked={l.inv} onChange={(e) => setLine(l.k, { inv: e.target.checked, vatTyped: false })} /></td>
              <td>{l.inv && <select aria-label={`Thuế suất dòng ${i + 1}`} value={l.vat} onChange={(e) => setLine(l.k, { vat: e.target.value, vatTyped: false })}><VatOptions rates={rates(l.date)} value={l.vat} /></select>}</td>
              <td>{l.inv && <MoneyInput zero className="num" aria-label={`Tiền thuế dòng ${i + 1}`} value={l.vatAmount} onValue={(n) => setLine(l.k, { vatAmount: n, vatTyped: true })} />}</td>
              <td className="num">{moneyZ(lineTotal(l))}</td>
              <td><button className="iconbtn small" aria-label={`Xóa dòng ${i + 1}`} title="Xóa dòng" onClick={() => setF({ ...f, lines: f.lines.filter((x) => x.k !== l.k) })}><Icon name="trash" size={15} /></button></td>
            </tr>
            {(l.inv || kinds.length > 0 || takesObject(accByCode.get(l.account))) && <tr><td colSpan={8}>
              <div className="toolbar u-p-2-0-6 u-bd-0">
                {l.inv && <>
                  <input className="u-w-90" aria-label={`Ký hiệu hóa đơn dòng ${i + 1}`} placeholder="Ký hiệu" value={l.series} onChange={(e) => setLine(l.k, { series: e.target.value })} />
                  <input className="u-w-90" aria-label={`Số hóa đơn dòng ${i + 1}`} placeholder="Số" value={l.number} onChange={(e) => setLine(l.k, { number: e.target.value })} />
                  <DateInput aria-label={`Ngày hóa đơn dòng ${i + 1}`} value={l.date} onChange={(e) => setLine(l.k, { date: e.target.value })} />
                  <input className="u-w-130" aria-label={`Mã số thuế người bán dòng ${i + 1}`} placeholder="MST người bán" value={l.mst} onChange={(e) => setLine(l.k, { mst: e.target.value })} />
                  <input className="u-w-220" aria-label={`Tên người bán dòng ${i + 1}`} placeholder="Tên người bán" value={l.seller} onChange={(e) => setLine(l.k, { seller: e.target.value })} />
                  <label className="chk" title="Thuế cộng vào chi phí, hóa đơn không lên bảng kê mua vào"><input type="checkbox" checked={l.lost} onChange={(e) => setLine(l.k, { lost: e.target.checked })} /> Thuế không khấu trừ</label>
                </>}
                {takesObject(accByCode.get(l.account)) && <Picker width={200} items={objs} value={l.object} label={`Đối tượng dòng ${i + 1}`} placeholder="Đối tượng của TK Nợ" onChange={(v) => setLine(l.k, { object: v })} />}
                {kinds.map(([k, label]) => <select key={k} aria-label={`${label} dòng ${i + 1}`} value={l.dims[k] ?? ""} onChange={(e) => setLine(l.k, { dims: { ...l.dims, [k]: e.target.value } })}><option value="">{label}</option>{dims.filter((d) => d.kind === k && (d.active || d.id === l.dims[k])).map((d) => <option key={d.id} value={d.id}>{d.code} {d.name}</option>)}</select>)}
              </div></td></tr>}
          </tbody>))}
      </table>
      <button className="btn small u-mt-6" onClick={() => setF({ ...f, lines: [...f.lines, blankLine(f.date)] })}><Icon name="plus" size={15} /> Thêm khoản chi</button>
      <div className="balstrip"><span>Đem quyết toán: <b>{moneyZ(t.applied)}</b></span><span>Đã chi: <b>{moneyZ(t.spent)}</b></span><span className={t.diff ? "errc" : ""}><b>{diffText(t.diff)}</b></span></div>
      {!locked && (s ? s.difference !== 0 : t.diff !== 0) && diffForm}
      <p className="muted small">Ghi sổ Nợ chi phí, Nợ 1331 / Có {account}. Phần thừa thu lại Nợ 111, 112, 334 / Có {account}; phần thiếu chi thêm Nợ {account} / Có 111, 112, 334.</p>
    </Modal>
  );
}
