import { useAccWarn } from "../accwarn";
import { useMemo, useState } from "react";
import { api, errText } from "../api";
import { askConfirm } from "../components/Ask";
import { DataTable, type Col } from "../components/DataTable";
import { DateInput } from "../components/DateInput";
import { Icon } from "../components/Icons";
import { Modal } from "../components/Modal";
import { MoneyInput } from "../components/MoneyInput";
import { Picker } from "../components/Picker";
import { dmy, minorParse, minorText, rateParse, uid } from "../format";
import { useApp, useLoad } from "../store";
import { useVatRates, VatOptions } from "../vat";

export interface Suggestion { rule_id: number; contra_account: string; object: string | null; object_code: string; memo: string }
export interface StmtLine { id: number; date: string; amount: number; description: string; reference: string; entry_no?: number | null; line_no?: number | null; voucher_no?: string | null; match_id?: number | null; suggestion?: Suggestion | null }
export interface VLine { k: string; account: string; amount: number; text: string; memo: string; object: string; inv: boolean; vat: string; vatAmount: number; vatTyped: boolean; lost: boolean; series: string; number: string; date: string; seller: string; mst: string }
export interface VForm { date: string; memo: string; object: string; rate: string; lines: VLine[] }

export const blankVLine = (date: string, amount = 0, minor = 0): VLine => ({ k: uid(), account: "", amount, text: minorText(amount, minor), memo: "", object: "", inv: false, vat: "10", vatAmount: 0, vatTyped: false, lost: false, series: "", number: "", date, seller: "", mst: "" });
export const vlineTotal = (l: VLine) => l.amount + (l.inv ? l.vatAmount : 0);

export function buildBankVoucher(ids: number[], total: number, f: VForm, fx: boolean, mustPick = false): { body?: object; error?: string } {
  if (!f.date) return { error: "Nhập ngày chứng từ." };
  const ls = f.lines.filter((l) => l.account || l.amount || l.memo.trim());
  if (!ls.length) return { error: "Nhập ít nhất một dòng hạch toán." };
  for (const [i, l] of ls.entries()) {
    const n = `Dòng ${i + 1}: `;
    if (!l.account && mustPick) return { error: `${n}chọn TK đối ứng.` };
    if (!(l.amount > 0)) return { error: `${n}số tiền phải lớn hơn 0.` };
    if (l.inv && fx) return { error: `${n}hóa đơn chỉ nhập được khi sao kê bằng đồng.` };
    if (l.inv && (!l.series.trim() || !l.number.trim() || !l.date)) return { error: `${n}nhập ký hiệu, số và ngày hóa đơn.` };
    if (l.inv && (!l.seller.trim() || !l.mst.trim())) return { error: `${n}nhập tên và mã số thuế người bán.` };
  }
  const sum = ls.reduce((a, l) => a + vlineTotal(l), 0);
  if (sum !== total) return { error: "Tổng các dòng phải bằng số tiền trên sao kê." };
  return {
    body: {
      stmt_ids: ids, date: f.date, memo: f.memo.trim(), object: f.object || null, exchange_rate: fx && f.rate.trim() ? rateParse(f.rate) : null, rate_reason: fx && f.rate.trim() ? "Tỷ giá nhập khi lập chứng từ từ sao kê" : "",
      lines: ls.map((l) => ({
        account: l.account, amount: l.amount, memo: l.memo.trim(), object: l.object || null,
        vat_code: l.inv ? l.vat : null, vat_amount: l.inv ? l.vatAmount : null, non_deductible: l.inv && l.lost,
        invoice: l.inv ? { kind: "gtgt", form_no: "1", series: l.series.trim(), number: l.number.trim(), date: l.date, party_tax_code: l.mst.trim(), party_name: l.seller.trim(), party_address: "" } : null,
      })),
    },
  };
}

export function BankVoucherDialog({ account, currency, minor, lines, onClose, onDone }: { account: string; currency: string; minor: number; lines: StmtLine[]; onClose: () => void; onDone: (msg: string) => void }) {
  const { leafAccounts, objects } = useApp();
  const total = Math.abs(lines.reduce((a, l) => a + l.amount, 0));
  const income = lines[0].amount > 0;
  const last = lines.reduce((a, l) => (l.date > a ? l.date : a), lines[0].date);
  const sg = lines.find((l) => l.suggestion)?.suggestion;
  const [f, setF] = useState<VForm>(() => ({ date: last, memo: sg?.memo || lines[0].description, object: sg?.object ?? "", rate: "", lines: [{ ...blankVLine(last, total, minor), account: sg?.contra_account ?? "", object: sg?.object ?? "" }] }));
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const aw = useAccWarn();
  const rates = useVatRates(f.lines.filter((l) => l.inv).map((l) => l.date));
  const accs = useMemo(() => leafAccounts.filter((a) => a.code !== account).map((a) => ({ value: a.code, code: a.code, name: a.name })), [leafAccounts, account]);
  const objs = useMemo(() => objects.filter((o) => o.active).map((o) => ({ value: o.id, code: o.code, name: o.name })), [objects]);
  const set = (k: string, p: Partial<VLine>) => setF((x) => ({
    ...x, lines: x.lines.map((l) => {
      if (l.k !== k) return l;
      const n = { ...l, ...p };
      if (n.inv && !n.vatTyped) n.vatAmount = Math.round((n.amount * Number(rates(n.date).find((r) => r.code === n.vat)?.percent ?? n.vat)) / 100) || 0;
      return n;
    }),
  }));
  const left = total - f.lines.reduce((a, l) => a + vlineTotal(l), 0);
  const save = async () => {
    const b = buildBankVoucher(lines.map((l) => l.id), total, f, !!currency);
    if (b.error) { setErr(b.error); return; }
    setBusy(true); setErr("");
    try { const r = await api.post<{ voucher_no: string }>("/bank/vouchers", b.body, uid()); onDone(`Đã lập, ghi sổ và ghép ${r.voucher_no}.`); onClose(); } catch (e) { setErr(errText(e)); setBusy(false); }
  };
  return (
    <Modal wide="xl" title={income ? "Lập chứng từ thu tiền gửi từ sao kê" : "Lập chứng từ chi tiền gửi từ sao kê"} onClose={onClose}
      footer={<><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" disabled={busy} onClick={() => void save()}>Cất và ghi sổ</button></>}>
      {err && <div className="alert err" role="alert">{err}</div>}
      <div className="balstrip"><span>TK ngân hàng <b>{account}</b></span><span>{income ? "Tiền vào" : "Tiền ra"} <b>{minorText(total, minor)} {currency || "đồng"}</b></span><span>{lines.length} dòng sao kê</span><span className={left ? "errc" : ""}>Còn phải hạch toán <b>{minorText(left, minor)}</b></span></div>
      <div className="form2">
        <label>Ngày chứng từ (*)</label><DateInput aria-label="Ngày chứng từ" value={f.date} onChange={(e) => setF({ ...f, date: e.target.value })} />
        <label>Diễn giải</label><input aria-label="Diễn giải chứng từ" value={f.memo} onChange={(e) => setF({ ...f, memo: e.target.value })} />
        <label>Đối tượng</label><Picker items={objs} value={f.object} placeholder="Người nộp, người nhận" onChange={(v) => setF({ ...f, object: v, lines: f.lines.map((l) => (l.object && l.object !== f.object ? l : { ...l, object: v })) })} />
        {currency && <><label>Tỷ giá {currency}</label><input className="num" aria-label="Tỷ giá" value={f.rate} placeholder="Trống: lấy ở bảng tỷ giá" onChange={(e) => setF({ ...f, rate: e.target.value })} /></>}
      </div>
      <table className="grid edit">
        <thead><tr><th className="u-w-170">TK đối ứng</th><th>Diễn giải</th><th className="u-w-180">Đối tượng</th><th className="num u-w-140">Số tiền chưa thuế</th>{!currency && <th className="u-w-90">Có hóa đơn</th>}<th className="u-w-36" /></tr></thead>
        <tbody>{f.lines.map((l, i) => [
          <tr key={l.k}>
            <td><Picker label={`TK đối ứng dòng ${i + 1}`} items={accs} value={l.account} placeholder={aw.blankHint(income ? "credit" : "debit")} warn={aw.cell({ line: i + 1, fields: ["debit", "credit"], code: l.account, side: income ? "credit" : "debit", what: "TK đối ứng", used: l.amount > 0 })} onChange={(v) => set(l.k, { account: v })} /></td>
            <td><input aria-label={`Diễn giải dòng ${i + 1}`} value={l.memo} placeholder={f.memo} onChange={(e) => set(l.k, { memo: e.target.value })} /></td>
            <td><Picker label={`Đối tượng dòng ${i + 1}`} items={objs} value={l.object} onChange={(v) => set(l.k, { object: v })} /></td>
            <td>{minor ? <input className="num" aria-label={`Số tiền dòng ${i + 1}`} value={l.text} onChange={(e) => set(l.k, { text: e.target.value, amount: minorParse(e.target.value, minor) ?? 0 })} /> : <MoneyInput className="num" aria-label={`Số tiền dòng ${i + 1}`} value={l.amount} onValue={(n) => set(l.k, { amount: n })} />}</td>
            {!currency && <td className="center"><input type="checkbox" aria-label={`Có hóa đơn dòng ${i + 1}`} checked={l.inv} onChange={(e) => set(l.k, { inv: e.target.checked })} /></td>}
            <td><button className="iconbtn small" aria-label={`Xóa dòng ${i + 1}`} disabled={f.lines.length === 1} onClick={() => setF({ ...f, lines: f.lines.filter((x) => x.k !== l.k) })}><Icon name="trash" size={14} /></button></td>
          </tr>,
          l.inv && !currency && <tr key={l.k + "i"}><td colSpan={6}>
            <div className="toolbar">
              <label>Thuế suất</label><select aria-label={`Thuế suất dòng ${i + 1}`} value={l.vat} onChange={(e) => set(l.k, { vat: e.target.value, vatTyped: false })}><VatOptions rates={rates(l.date)} value={l.vat} /></select>
              <label>Tiền thuế</label><MoneyInput className="num" zero style={{ width: 110 }} aria-label={`Tiền thuế dòng ${i + 1}`} value={l.vatAmount} onValue={(n) => set(l.k, { vatAmount: n, vatTyped: true })} />
              <input className="u-w-90" aria-label={`Ký hiệu hóa đơn dòng ${i + 1}`} placeholder="Ký hiệu" value={l.series} onChange={(e) => set(l.k, { series: e.target.value })} />
              <input className="u-w-90" aria-label={`Số hóa đơn dòng ${i + 1}`} placeholder="Số hóa đơn" value={l.number} onChange={(e) => set(l.k, { number: e.target.value })} />
              <DateInput aria-label={`Ngày hóa đơn dòng ${i + 1}`} value={l.date} onChange={(e) => set(l.k, { date: e.target.value })} />
              <input className="u-w-200" aria-label={`Người bán dòng ${i + 1}`} placeholder="Tên người bán" value={l.seller} onChange={(e) => set(l.k, { seller: e.target.value })} />
              <input className="u-w-120" aria-label={`Mã số thuế dòng ${i + 1}`} placeholder="Mã số thuế" value={l.mst} onChange={(e) => set(l.k, { mst: e.target.value })} />
              <label className="chk"><input type="checkbox" checked={l.lost} onChange={(e) => set(l.k, { lost: e.target.checked })} /> Không được khấu trừ</label>
            </div>
          </td></tr>,
        ])}</tbody>
      </table>
      <div className="gridbtns"><button className="btn small" onClick={() => setF({ ...f, lines: [...f.lines, { ...blankVLine(f.date, Math.max(left, 0), minor), object: f.object }] })}><Icon name="plus" size={14} /> Thêm dòng</button></div>
      <p className="muted small">{income ? "Ghi Nợ TK ngân hàng, Có các TK đối ứng." : "Ghi Nợ các TK đối ứng, Có TK ngân hàng."} Phí ngân hàng có hóa đơn thì tách tiền thuế để lên bảng kê mua vào.</p>
    </Modal>
  );
}

interface Rule { id: number; position: number; account: string; direction: string; keyword: string; contra_account: string; object: string | null; object_code: string; object_name: string; memo: string; active: boolean }
const DIR: Record<string, string> = { in: "Tiền vào", out: "Tiền ra", any: "Cả hai" };

export function BankRulesDialog({ onClose, onDone }: { onClose: () => void; onDone: () => void }) {
  const { leafAccounts, objects } = useApp();
  const list = useLoad(() => api.get<Rule[]>("/bank/rules"), []);
  const blank = { id: 0, position: 0, account: "", direction: "out", keyword: "", contra_account: "", object: "", memo: "", active: true };
  const [f, setF] = useState(blank);
  const [err, setErr] = useState("");
  const accs = useMemo(() => leafAccounts.map((a) => ({ value: a.code, code: a.code, name: a.name })), [leafAccounts]);
  const objs = useMemo(() => objects.filter((o) => o.active).map((o) => ({ value: o.id, code: o.code, name: o.name })), [objects]);
  const save = async () => {
    if (!f.keyword.trim() || !f.contra_account) { setErr("Nhập từ khóa và TK đối ứng."); return; }
    const body = { position: f.position || null, account: f.account, direction: f.direction, keyword: f.keyword.trim(), contra_account: f.contra_account, object: f.object || null, memo: f.memo.trim(), active: f.active };
    try { if (f.id) await api.put(`/bank/rules/${f.id}`, body); else await api.post("/bank/rules", body, uid()); setF(blank); setErr(""); list.reload(); onDone(); } catch (e) { setErr(errText(e)); }
  };
  const remove = async (r: Rule) => {
    if (!(await askConfirm("Xóa quy tắc", `Xóa quy tắc "${r.keyword}"? Chứng từ đã lập không thay đổi.`, { ok: "Xóa", danger: true }))) return;
    try { await api.del(`/bank/rules/${r.id}`); if (f.id === r.id) setF(blank); list.reload(); onDone(); } catch (e) { setErr(errText(e)); }
  };
  const cols: Col<Rule>[] = [
    { key: "p", title: "Thứ tự", width: 60, align: "right", render: (r) => r.position },
    { key: "d", title: "Chiều tiền", width: 90, render: (r) => DIR[r.direction] },
    { key: "a", title: "TK ngân hàng", width: 100, render: (r) => r.account || "Tất cả" },
    { key: "k", title: "Từ khóa", render: (r) => r.keyword },
    { key: "c", title: "TK đối ứng", width: 90, render: (r) => r.contra_account },
    { key: "o", title: "Đối tượng", render: (r) => (r.object_code ? `${r.object_code} ${r.object_name}` : "") },
    { key: "m", title: "Diễn giải", render: (r) => r.memo },
    { key: "s", title: "Đang theo dõi", width: 80, render: (r) => (r.active ? "Có" : "Không") },
    { key: "x", title: "", width: 40, render: (r) => <button className="iconbtn small" aria-label={`Xóa quy tắc ${r.keyword}`} onClick={(e) => { e.stopPropagation(); void remove(r); }}><Icon name="trash" size={14} /></button>, text: () => "" },
  ];
  return (
    <Modal wide="xl" title="Quy tắc gợi ý hạch toán sao kê" onClose={onClose} footer={<><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" onClick={() => void save()}>{f.id ? "Cất quy tắc" : "Thêm quy tắc"}</button></>}>
      {err && <div className="alert err" role="alert">{err}</div>}
      <DataTable cols={cols} rows={list.data ?? []} rowKey={(r) => String(r.id)} onOpen={(r) => setF({ ...r, object: r.object ?? "" })} loading={list.loading} error={list.error} empty="Chưa có quy tắc nào." />
      <div className="form2">
        <label>Từ khóa (*)</label><input aria-label="Từ khóa" value={f.keyword} placeholder="VD: phí; sms" onChange={(e) => setF({ ...f, keyword: e.target.value })} />
        <label>TK đối ứng (*)</label><Picker label="TK đối ứng của quy tắc" items={accs} value={f.contra_account} onChange={(v) => setF({ ...f, contra_account: v })} />
        <label>Chiều tiền</label><select aria-label="Chiều tiền" value={f.direction} onChange={(e) => setF({ ...f, direction: e.target.value })}>{Object.entries(DIR).map(([k, t]) => <option key={k} value={k}>{t}</option>)}</select>
        <label>TK ngân hàng</label><Picker label="TK ngân hàng của quy tắc" items={accs.filter((a) => a.code.startsWith("112"))} value={f.account} placeholder="Tất cả" onChange={(v) => setF({ ...f, account: v })} />
        <label>Đối tượng</label><Picker label="Đối tượng của quy tắc" items={objs} value={f.object} onChange={(v) => setF({ ...f, object: v })} />
        <label>Diễn giải chứng từ</label><input aria-label="Diễn giải của quy tắc" value={f.memo} placeholder="Trống: lấy diễn giải sao kê" onChange={(e) => setF({ ...f, memo: e.target.value })} />
        <label>Thứ tự xét</label><input className="num" aria-label="Thứ tự xét" value={f.position || ""} placeholder="Xếp cuối" onChange={(e) => setF({ ...f, position: Number(e.target.value.replace(/\D/g, "")) })} />
        <label>Đang theo dõi</label><input type="checkbox" aria-label="Đang theo dõi" checked={f.active} onChange={(e) => setF({ ...f, active: e.target.checked })} />
      </div>
      <p className="muted small">Từ khóa tìm trong diễn giải và số tham chiếu, không phân biệt hoa thường, dấu. Nhiều từ ngăn bằng dấu chấm phẩy thì phải có đủ. Dòng sao kê lấy quy tắc khớp đầu tiên theo thứ tự.</p>
    </Modal>
  );
}

export const batchText = (r: { created: unknown[]; skipped: { stmt_id: number; reason: string }[] }, lines: StmtLine[]) =>
  [`Đã lập ${r.created.length} chứng từ.`, ...r.skipped.map((s) => { const l = lines.find((x) => x.id === s.stmt_id); return `Bỏ qua dòng ${l ? `${dmy(l.date)} ${l.description}` : s.stmt_id}: ${s.reason}`; })].join("\n");
