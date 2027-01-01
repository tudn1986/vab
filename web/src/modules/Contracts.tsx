import { MoneyInput } from "../components/MoneyInput";
import { DateInput } from "../components/DateInput";
import { useMemo, useState } from "react";
import { api, errText } from "../api";
import { askConfirm } from "../components/Ask";
import { DataTable, type Col } from "../components/DataTable";
import { Icon } from "../components/Icons";
import { Modal } from "../components/Modal";
import { Picker } from "../components/Picker";
import { dmy, isoToday, moneyZ, uid } from "../format";
import { useApp, useLoad } from "../store";

export type Side = "sale" | "purchase";
export interface CStage { due_date: string; amount: number; note: string; paid: number; remaining: number; overdue: boolean }
export interface Contract { id: string; side: Side; code: string; name: string; partner_code: string; partner_name: string; signed_date: string; end_date: string; value: number; status: string; note: string; as_of: string; invoiced: number; settled: number; revenue: number; cost: number; to_invoice: number; outstanding: number; overdue_amount: number; progress_permille: number; stages: CStage[] }
interface ListView { side: Side; as_of: string; contracts: Contract[]; total_value: number; total_invoiced: number; total_settled: number; total_overdue: number }
export interface CForm { code: string; name: string; partner: string; signed: string; end: string; value: number; note: string }
export interface SRow { k: string; date: string; amount: number; note: string }

export const C_STATE: Record<string, string> = { open: "Đang thực hiện", done: "Đã thanh lý", cancelled: "Đã hủy" };
const isDate = (s: string) => /^\d{4}-\d{2}-\d{2}$/.test(s);
export const pct = (permille: number) => `${(permille / 10).toLocaleString("vi-VN", { maximumFractionDigits: 1 })}%`;

export function buildContract(side: Side, f: CForm, rows: SRow[], isNew: boolean): { body?: object; error?: string } {
  const code = f.code.trim();
  if (isNew && !code) return { error: "Nhập số hợp đồng." };
  if (isNew && (/\s/.test(code) || code.length > 20)) return { error: "Số hợp đồng tối đa 20 ký tự, không có khoảng trắng." };
  if (!f.name.trim()) return { error: "Nhập tên hợp đồng." };
  if (!f.partner) return { error: side === "sale" ? "Chọn khách hàng." : "Chọn nhà cung cấp." };
  if (!isDate(f.signed)) return { error: "Chọn ngày ký." };
  if (f.end && (!isDate(f.end) || f.end < f.signed)) return { error: "Ngày hết hiệu lực phải từ ngày ký trở đi." };
  if (!(f.value > 0)) return { error: "Giá trị hợp đồng phải lớn hơn 0." };
  const used = rows.filter((r) => r.date || r.amount);
  const seen = new Set<string>();
  for (const [i, r] of used.entries()) {
    if (!isDate(r.date) || !(r.amount > 0)) return { error: `Đợt ${i + 1}: nhập ngày đến hạn và số tiền.` };
    if (seen.has(r.date)) return { error: `Đợt ${i + 1}: trùng ngày đến hạn với đợt khác.` };
    seen.add(r.date);
  }
  const sum = used.reduce((s, r) => s + r.amount, 0);
  if (used.length && sum !== f.value) return { error: `Tổng các đợt là ${moneyZ(sum)}, phải bằng giá trị hợp đồng ${moneyZ(f.value)}.` };
  return {
    body: {
      side, code: isNew ? code : "", name: f.name.trim(), partner_code: f.partner, signed_date: f.signed, end_date: f.end,
      value: f.value, note: f.note.trim(), stages: used.map((r) => ({ due_date: r.date, amount: r.amount, note: r.note.trim() })),
    },
  };
}

export const base = (side: Side) => `/${side}-contracts`;

function ContractDialog({ side, item, onClose, onSaved }: { side: Side; item: Contract | null; onClose: () => void; onSaved: () => void }) {
  const { objects } = useApp();
  const [d, setD] = useState(item);
  const [f, setF] = useState<CForm>(() => ({ code: d?.code ?? "", name: d?.name ?? "", partner: d?.partner_code ?? "", signed: d?.signed_date ?? isoToday(), end: d?.end_date ?? "", value: d?.value ?? 0, note: d?.note ?? "" }));
  const [rows, setRows] = useState<SRow[]>(() => (d?.stages ?? []).map((x) => ({ k: uid(), date: x.due_date, amount: x.amount, note: x.note })));
  const [msg, setMsg] = useState<{ ok: boolean; t: string } | null>(null);
  const role = side === "sale" ? "customer" : "supplier";
  const partners = useMemo(
    () => objects.filter((o) => o.active && (o.kind === role || (o.roles ?? []).some((r) => r.role === role && r.active))).map((o) => ({ value: o.code, code: o.code, name: o.name })),
    [objects, role],
  );
  const set = (k: string, p: Partial<SRow>) => setRows((rs) => rs.map((r) => (r.k === k ? { ...r, ...p } : r)));
  const save = async () => {
    const b = buildContract(side, f, rows, !d);
    if (b.error) return setMsg({ ok: false, t: b.error });
    try {
      const r = d ? await api.put<Contract>(`${base(side)}/${d.id}`, b.body) : await api.post<Contract>(base(side), b.body, uid());
      setD(r); setMsg({ ok: true, t: d ? "Đã cất." : `Đã lập hợp đồng ${r.code}.` }); onSaved();
    } catch (e) { setMsg({ ok: false, t: errText(e) }); }
  };
  const status = async (s: string) => {
    if (!d) return;
    try { setD(await api.put<Contract>(`${base(side)}/${d.id}/status`, { status: s })); onSaved(); setMsg({ ok: true, t: `Đã chuyển sang: ${C_STATE[s]}.` }); } catch (e) { setMsg({ ok: false, t: errText(e) }); }
  };
  const remove = async () => {
    if (!d || !(await askConfirm("Xóa hợp đồng", `Xóa thông tin hợp đồng ${d.code}? Mã hợp đồng trong chiều phân tích và chứng từ đã gắn vẫn giữ nguyên.`, { ok: "Xóa", danger: true }))) return;
    try { await api.del(`${base(side)}/${d.id}`); onSaved(); onClose(); } catch (e) { setMsg({ ok: false, t: errText(e) }); }
  };
  const who = side === "sale" ? "Khách hàng" : "Nhà cung cấp";
  return (
    <Modal wide title={d ? `Hợp đồng ${side === "sale" ? "bán" : "mua"} ${d.code}` : `Thêm hợp đồng ${side === "sale" ? "bán" : "mua"}`} onClose={onClose} footer={<>
      {d && <button className="btn ghost danger" onClick={() => void remove()}>Xóa</button>}
      {d && d.status !== "done" && <button className="btn ghost" onClick={() => void status("done")}>Thanh lý</button>}
      {d && d.status === "open" && <button className="btn ghost" onClick={() => void status("cancelled")}>Hủy hợp đồng</button>}
      {d && d.status !== "open" && <button className="btn ghost" onClick={() => void status("open")}>Mở lại</button>}
      <div className="spacer" /><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" onClick={() => void save()}>Cất</button></>}>
      {msg && <div className={`alert ${msg.ok ? "ok" : "err"}`} role={msg.ok ? undefined : "alert"}>{msg.t}</div>}
      {d && <div className="balstrip">
        <span>{side === "sale" ? "Đã xuất hóa đơn" : "Đã nhận hóa đơn"}: <b>{moneyZ(d.invoiced)}</b> ({pct(d.progress_permille)})</span>
        <span>{side === "sale" ? "Đã thu" : "Đã trả"}: <b>{moneyZ(d.settled)}</b></span>
        <span>{side === "sale" ? "Còn phải thu" : "Còn phải trả"}: <b>{moneyZ(d.outstanding)}</b></span>
        {d.overdue_amount > 0 && <span className="errc">Quá hạn: <b>{moneyZ(d.overdue_amount)}</b></span>}
        {side === "sale" && <span>Doanh thu: <b>{moneyZ(d.revenue)}</b>, giá vốn: <b>{moneyZ(d.cost)}</b>, lãi gộp: <b>{moneyZ(d.revenue - d.cost)}</b></span>}
      </div>}
      <div className="form2">
        <label>Số hợp đồng (*)</label><input aria-label="Số hợp đồng" disabled={!!d} value={f.code} placeholder="VD: HD2026-01" onChange={(e) => setF({ ...f, code: e.target.value })} />
        <label>Tên hợp đồng (*)</label><input aria-label="Tên hợp đồng" value={f.name} onChange={(e) => setF({ ...f, name: e.target.value })} />
        <label>{who} (*)</label><Picker items={partners} value={f.partner} placeholder={who} onChange={(v) => setF({ ...f, partner: v })} />
        <label>Giá trị hợp đồng (*)</label><MoneyInput className="num" aria-label="Giá trị hợp đồng" value={f.value} onValue={(n) => setF({ ...f, value: n })} />
        <label>Ngày ký (*)</label><DateInput aria-label="Ngày ký" value={f.signed} onChange={(e) => setF({ ...f, signed: e.target.value })} />
        <label>Ngày hết hiệu lực</label><DateInput aria-label="Ngày hết hiệu lực" value={f.end} onChange={(e) => setF({ ...f, end: e.target.value })} />
        <label>Ghi chú</label><input aria-label="Ghi chú" value={f.note} onChange={(e) => setF({ ...f, note: e.target.value })} />
        {d && <><label>Tình trạng</label><span>{C_STATE[d.status] ?? d.status}</span></>}
      </div>
      <div className="toolbar"><b>Các đợt thanh toán</b><span className="muted small">Số {side === "sale" ? "đã thu" : "đã trả"} trừ vào các đợt theo thứ tự đến hạn.</span><div className="spacer" />
        <button className="btn ghost" onClick={() => setRows((rs) => [...rs, { k: uid(), date: "", amount: 0, note: "" }])}><Icon name="plus" size={15} /> Thêm đợt</button>
      </div>
      {rows.length > 0 && <table className="grid edit compact">
        <thead><tr><th className="u-w-50">Đợt</th><th>Ngày đến hạn</th><th className="num">Số tiền</th><th>Nội dung</th>{d && <th className="num">{side === "sale" ? "Đã thu" : "Đã trả"}</th>}{d && <th className="num">Còn lại</th>}<th className="u-w-36" /></tr></thead>
        <tbody>{rows.map((r, i) => {
          const p = d?.stages.find((s) => s.due_date === r.date && s.amount === r.amount);
          return <tr key={r.k}>
            <td className="center">{i + 1}</td>
            <td><DateInput aria-label={`Ngày đến hạn đợt ${i + 1}`} value={r.date} onChange={(e) => set(r.k, { date: e.target.value })} /></td>
            <td><MoneyInput className="num" aria-label={`Số tiền đợt ${i + 1}`} value={r.amount} onValue={(n) => set(r.k, { amount: n })} /></td>
            <td><input aria-label={`Nội dung đợt ${i + 1}`} value={r.note} onChange={(e) => set(r.k, { note: e.target.value })} /></td>
            {d && <td className="num">{p ? moneyZ(p.paid) : ""}</td>}
            {d && <td className={`num ${p?.overdue ? "errc" : ""}`}>{p ? moneyZ(p.remaining) + (p.overdue ? " (quá hạn)" : "") : ""}</td>}
            <td><button className="iconbtn small" aria-label="Xóa đợt" onClick={() => setRows((rs) => rs.filter((x) => x.k !== r.k))}><Icon name="trash" size={14} /></button></td>
          </tr>;
        })}</tbody>
        <tfoot><tr><td colSpan={2}>Cộng</td><td className="num">{moneyZ(rows.reduce((s, r) => s + r.amount, 0))}</td><td colSpan={d ? 4 : 2} /></tr></tfoot>
      </table>}
      <p className="muted small">Chọn mã hợp đồng ở cột "Hợp đồng" trên dòng chứng từ {side === "sale" ? "bán hàng, thu tiền" : "mua hàng, trả tiền"} để tính tiến độ. {side === "sale" ? "Đã xuất hóa đơn là phát sinh Nợ 131, đã thu là phát sinh Có 131" : "Đã nhận hóa đơn là phát sinh Có 331, đã trả là phát sinh Nợ 331"} theo hợp đồng.</p>
    </Modal>
  );
}

export function ContractsScreen({ side }: { side: Side }) {
  const [asOf, setAsOf] = useState(isoToday());
  const [edit, setEdit] = useState<Contract | "new" | null>(null);
  const [rev, setRev] = useState(0);
  const v = useLoad(() => api.get<ListView>(base(side), { as_of: asOf }), [side, asOf, rev]);
  const sale = side === "sale";
  const cols: Col<Contract>[] = [
    { key: "c", title: "Số hợp đồng", width: 120, render: (x) => x.code },
    { key: "d", title: "Ngày ký", width: 95, render: (x) => dmy(x.signed_date) },
    { key: "n", title: "Tên hợp đồng", render: (x) => x.name },
    { key: "p", title: sale ? "Khách hàng" : "Nhà cung cấp", render: (x) => `${x.partner_code} ${x.partner_name}` },
    { key: "v", title: "Giá trị", width: 125, align: "right", render: (x) => moneyZ(x.value), sum: (x) => x.value },
    { key: "i", title: sale ? "Đã xuất HĐ" : "Đã nhận HĐ", width: 125, align: "right", render: (x) => moneyZ(x.invoiced), sum: (x) => x.invoiced },
    { key: "g", title: "Tiến độ", width: 70, align: "right", render: (x) => pct(x.progress_permille) },
    { key: "s", title: sale ? "Đã thu" : "Đã trả", width: 125, align: "right", render: (x) => moneyZ(x.settled), sum: (x) => x.settled },
    { key: "o", title: sale ? "Còn phải thu" : "Còn phải trả", width: 125, align: "right", render: (x) => moneyZ(x.outstanding), sum: (x) => x.outstanding },
    { key: "q", title: "Quá hạn", width: 115, align: "right", render: (x) => (x.overdue_amount ? <span className="errc">{moneyZ(x.overdue_amount)}</span> : ""), text: (x) => String(x.overdue_amount), sum: (x) => x.overdue_amount },
    ...(sale ? [{ key: "r", title: "Lãi gộp", width: 115, align: "right" as const, render: (x: Contract) => moneyZ(x.revenue - x.cost), sum: (x: Contract) => x.revenue - x.cost }] : []),
    { key: "st", title: "Tình trạng", width: 110, render: (x) => C_STATE[x.status] ?? x.status },
  ];
  return (
    <div className="listpage">
      <div className="toolbar"><b>{sale ? "Hợp đồng bán" : "Hợp đồng mua"}</b><label>Tình hình đến ngày</label><DateInput aria-label="Tình hình đến ngày" value={asOf} onChange={(e) => setAsOf(e.target.value || isoToday())} />
        <div className="spacer" /><button className="btn primary" onClick={() => setEdit("new")}><Icon name="plus" size={15} /> Thêm hợp đồng</button></div>
      {v.data && v.data.total_overdue > 0 && <div className="alert warn">Có {moneyZ(v.data.total_overdue)} đã quá hạn {sale ? "thu" : "trả"} theo các đợt thanh toán.</div>}
      <DataTable cols={cols} rows={v.data?.contracts ?? []} rowKey={(x) => x.id} onOpen={setEdit} loading={v.loading} error={v.error} sumLabel="Cộng" empty={sale ? "Chưa có hợp đồng bán nào." : "Chưa có hợp đồng mua nào."} />
      {edit && <ContractDialog side={side} item={edit === "new" ? null : edit} onClose={() => setEdit(null)} onSaved={() => setRev((r) => r + 1)} />}
    </div>
  );
}
