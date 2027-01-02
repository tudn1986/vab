import { Act } from "../components/Act";
import { PostingPreview } from "../components/PostingPreview";
import { confirmPairs } from "../pairs";
import { useMemo, useState } from "react";
import { api, errText } from "../api";
import { askReason } from "../components/Ask";
import { DataTable, type Col } from "../components/DataTable";
import { DateInput } from "../components/DateInput";
import { ExportButtons } from "../components/Export";
import { Icon } from "../components/Icons";
import { Picker } from "../components/Picker";
import { qtyShow, qtyToApi } from "../components/TradeForm";
import { dmy, moneyZ, rangeOf, uid } from "../format";
import { useApp, useLoad } from "../store";
import type { DimValue } from "./Catalog";
import { useOpenRow, vnoCell } from "./Books";

export interface OSource { account: string; name: string; amount: number; fixed: boolean; idle: number }
export interface OTarget { code: string; name: string; weight: number; amount: number }
export interface OverheadRun { id: number; kind: string; from: string; to: string; basis: string; capacity: string; acct_wip: string; acct_idle: string; memo: string; sources: OSource[]; targets: OTarget[]; total: number; idle: number; allocated: number; voucher_id?: string | null; voucher_no?: string | null; status: string; cancel_reason: string }
export interface OForm { from: string; to: string; kind: string; basis: string; off: string[]; fixed: string[]; capacity: string; wip: string; idle: string; memo: string; weights: { k: string; code: string; weight: string }[] }

export const BASIS: Record<string, string> = { material: "Chi phí NVL trực tiếp (621)", labor: "Chi phí nhân công trực tiếp (622)", direct: "Tổng chi phí trực tiếp (621, 622, 623)", revenue: "Doanh thu (511)", manual: "Nhập tay" };
const KIND: Record<string, string> = { project: "Công trình, vụ việc", contract: "Hợp đồng, đơn hàng", cost_object: "Đối tượng THCP, công đoạn" };
const ST: Record<string, string> = { posted: "Đã ghi sổ", cancelled: "Đã hủy" };

export function buildOverhead(f: OForm, sources: OSource[]): { body?: object; error?: string } {
  if (!f.from || !f.to || f.from > f.to) return { error: "Chọn từ ngày, đến ngày hợp lệ." };
  const accounts = sources.map((s) => s.account).filter((a) => !f.off.includes(a));
  if (!accounts.length) return { error: "Chọn ít nhất một TK chi phí để phân bổ." };
  const rows = f.weights.filter((w) => w.code || w.weight.trim());
  if (f.basis === "manual") {
    if (!rows.length) return { error: "Nhập đối tượng nhận và tiêu thức của từng đối tượng." };
    for (const [i, w] of rows.entries()) {
      if (!w.code) return { error: `Dòng ${i + 1}: chọn đối tượng.` };
      if (!(Number(qtyToApi(w.weight)) > 0)) return { error: `Dòng ${i + 1}: tiêu thức phải lớn hơn 0.` };
    }
  }
  const cap = f.capacity.trim() ? qtyToApi(f.capacity) : "";
  if (cap && !(Number(cap) >= 0)) return { error: "Mức công suất ghi theo %, ví dụ 80." };
  if (cap && Number(cap) < 100 && !f.fixed.some((a) => accounts.includes(a))) return { error: "Đánh dấu TK định phí khi mức công suất dưới 100%." };
  return {
    body: {
      from: f.from, to: f.to, kind: f.kind, basis: f.basis, accounts, fixed_accounts: f.fixed.filter((a) => accounts.includes(a)), capacity: cap, acct_wip: f.wip, acct_idle: f.idle, memo: f.memo.trim(),
      targets: rows.filter((w) => w.code).map((w) => ({ code: w.code, weight: f.basis === "manual" ? qtyToApi(w.weight) : "" })),
    },
  };
}

export function OverheadScreen() {
  const { bump, dataRev, leafAccounts } = useApp();
  const [f, setF] = useState<OForm>(() => ({ ...rangeOf("lastmonth"), kind: "project", basis: "direct", off: [], fixed: [], capacity: "", wip: "", idle: "", memo: "", weights: [] }));
  const [pv, setPv] = useState<OverheadRun | null>(null);
  const [msg, setMsg] = useState<{ ok: boolean; t: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const year = Number(f.to.slice(0, 4)) || new Date().getFullYear();
  const src = useLoad(() => (f.from && f.to && f.from <= f.to ? api.get<OSource[]>("/overhead/sources", { from: f.from, to: f.to }) : Promise.resolve([])), [f.from, f.to, dataRev]);
  const runs = useLoad(() => api.get<OverheadRun[]>("/overhead/runs", { year }), [year, dataRev]);
  const dims = useLoad(() => api.get<DimValue[]>("/dimensions").catch(() => [] as DimValue[]), []).data ?? [];
  const pick = useMemo(() => dims.filter((d) => d.kind === f.kind && d.active).map((d) => ({ value: d.code, code: d.code, name: d.name })), [dims, f.kind]);
  const accs = useMemo(() => leafAccounts.map((a) => ({ value: a.code, code: a.code, name: a.name })), [leafAccounts]);
  const sources = src.data ?? [];
  const [more, setMore] = useState<string[]>([]);
  const off = sources.map((s) => s.account).filter((a) => (a.startsWith("627") ? f.off.includes(a) : !more.includes(a)));
  const set = (p: Partial<OForm>) => { setF((x) => ({ ...x, ...p })); setPv(null); setMsg(null); };
  const toggle = (a: string) => { setPv(null); if (a.startsWith("627")) set({ off: f.off.includes(a) ? f.off.filter((x) => x !== a) : [...f.off, a] }); else setMore((m) => (m.includes(a) ? m.filter((x) => x !== a) : [...m, a])); };
  const go = async (post: boolean) => {
    const b = buildOverhead({ ...f, off }, sources);
    if (b.error) { setMsg({ ok: false, t: b.error }); return; }
    setBusy(true); setMsg(null);
    try {
      if (post && !(await confirmPairs("POST", "/overhead/runs", b.body))) { setBusy(false); return; }
      if (post) { const r = await api.post<OverheadRun>("/overhead/runs", b.body, uid()); setPv(null); bump(); setMsg({ ok: true, t: `Đã phân bổ ${moneyZ(r.allocated)} cho ${r.targets.length} đối tượng, chứng từ ${r.voucher_no}.` }); }
      else setPv(await api.post<OverheadRun>("/overhead/preview", b.body));
    } catch (e) { setMsg({ ok: false, t: errText(e) }); }
    setBusy(false);
  };
  const cancel = async (r: OverheadRun) => {
    const reason = await askReason("Hủy phân bổ chi phí chung", `Bút toán ${r.voucher_no} sẽ bị hủy, chi phí trở lại TK chi phí. Lý do hủy`);
    if (!reason) return;
    try { await api.post(`/overhead/runs/${r.id}/cancel`, { reason }); bump(); setMsg({ ok: true, t: "Đã hủy lần phân bổ." }); } catch (e) { setMsg({ ok: false, t: errText(e) }); }
  };
  const openRow = useOpenRow();
  const cols: Col<OverheadRun>[] = [
    { key: "d", title: "Kỳ", width: 190, render: (r) => `${dmy(r.from)} đến ${dmy(r.to)}` },
    { key: "k", title: "Nhận chi phí", width: 160, render: (r) => KIND[r.kind] },
    { key: "b", title: "Tiêu thức", render: (r) => BASIS[r.basis] },
    { key: "t", title: "Đối tượng", render: (r) => r.targets.map((t) => `${t.code} ${moneyZ(t.amount)}`).join("; ") },
    { key: "a", title: "Đã phân bổ", width: 125, align: "right", render: (r) => moneyZ(r.allocated) },
    { key: "i", title: "Vào giá vốn", width: 115, align: "right", render: (r) => (r.idle ? moneyZ(r.idle) : "") },
    { key: "v", title: "Chứng từ", width: 120, render: (r) => vnoCell({ voucher_no: r.voucher_no, voucher_id: r.voucher_id, voucher_type: "PKT" }), text: (r) => r.voucher_no ?? "" },
    { key: "s", title: "Trạng thái", width: 90, render: (r) => ST[r.status] ?? r.status },
    { key: "x", title: "", width: 60, render: (r) => (r.status === "posted" ? <button className="btn ghost small" onClick={(e) => { e.stopPropagation(); void cancel(r); }}>Hủy</button> : null), text: () => "" },
  ];
  const weightText = (r: OverheadRun, t: OTarget) => (r.basis === "manual" ? qtyShow(String(t.weight / 10000)) : moneyZ(t.weight));
  const sum = pv?.targets.reduce((a, t) => a + t.weight, 0) ?? 0;
  return (
    <div className="listpage">
      {msg && <div className={`alert ${msg.ok ? "ok" : "err"}`} role={msg.ok ? "status" : "alert"}>{msg.t}</div>}
      <div className="toolbar">
        <label>Từ ngày</label><DateInput aria-label="Phân bổ từ ngày" value={f.from} onChange={(e) => set({ from: e.target.value })} />
        <label>đến ngày</label><DateInput aria-label="Phân bổ đến ngày" value={f.to} onChange={(e) => set({ to: e.target.value })} />
        <label>Phân bổ cho</label><select aria-label="Phân bổ cho" value={f.kind} onChange={(e) => set({ kind: e.target.value, weights: [] })}>{Object.entries(KIND).map(([k, t]) => <option key={k} value={k}>{t}</option>)}</select>
        <label>Tiêu thức</label><select aria-label="Tiêu thức phân bổ" value={f.basis} onChange={(e) => set({ basis: e.target.value })}>{Object.entries(BASIS).map(([k, t]) => <option key={k} value={k}>{t}</option>)}</select>
        <div className="spacer" /><Act note={pv ? <>Ghi sổ phân bổ <b>{moneyZ(pv.allocated)}</b> cho {pv.targets.length} đối tượng</> : "Tính thử, xem kết quả rồi mới ghi sổ"}><button className="btn" disabled={busy} onClick={() => void go(false)}>Tính thử</button><button className="btn primary" disabled={busy || !pv} title={pv ? "" : "Tính thử trước khi ghi sổ"} onClick={() => void go(true)}>Ghi sổ</button></Act>
      </div>
      {src.error && <div className="alert err">{src.error}</div>}
      <table className="grid edit compact">
        <thead><tr><th className="u-w-70">Phân bổ</th><th className="u-w-80">TK</th><th>Tên</th><th className="num u-w-150">Chưa phân bổ</th><th className="u-w-90">Định phí</th><th className="num u-w-150">Vào giá vốn</th></tr></thead>
        <tbody>
          {!sources.length && <tr><td colSpan={6} className="muted">{src.loading ? "Đang tải..." : "Trong kỳ không còn chi phí 621, 622, 623, 627 nào chưa gắn đối tượng."}</td></tr>}
          {sources.map((s) => <tr key={s.account}>
            <td className="center"><input type="checkbox" aria-label={`Phân bổ ${s.account}`} checked={!off.includes(s.account)} onChange={() => toggle(s.account)} /></td>
            <td>{s.account}</td><td>{s.name}</td><td className="num">{moneyZ(s.amount)}</td>
            <td className="center"><input type="checkbox" aria-label={`Định phí ${s.account}`} disabled={off.includes(s.account)} checked={f.fixed.includes(s.account)} onChange={() => set({ fixed: f.fixed.includes(s.account) ? f.fixed.filter((x) => x !== s.account) : [...f.fixed, s.account] })} /></td>
            <td className="num">{pv?.sources.find((x) => x.account === s.account)?.idle ? moneyZ(pv.sources.find((x) => x.account === s.account)!.idle) : ""}</td>
          </tr>)}
        </tbody>
      </table>
      <div className="toolbar">
        <label>Sản lượng thực tế so với công suất bình thường (%)</label><input className="num u-w-70" aria-label="Mức công suất" value={f.capacity} placeholder="100" onChange={(e) => set({ capacity: e.target.value })} />
        <label>TK dở dang</label><Picker label="TK dở dang" items={accs.filter((a) => a.code.startsWith("154"))} value={f.wip} placeholder="154" width={110} onChange={(v) => set({ wip: v })} />
        <label>TK giá vốn</label><Picker label="TK giá vốn" items={accs.filter((a) => a.code.startsWith("632"))} value={f.idle} placeholder="632" width={110} onChange={(v) => set({ idle: v })} />
        <label>Diễn giải</label><input className="u-w-260" aria-label="Diễn giải phân bổ" value={f.memo} placeholder="Phân bổ chi phí chung" onChange={(e) => set({ memo: e.target.value })} />
      </div>
      <div className="toolbar"><b>{f.basis === "manual" ? "Đối tượng nhận và tiêu thức" : "Chỉ phân bổ cho các đối tượng"}</b><span className="muted small">{f.basis === "manual" ? "Giờ máy, diện tích, tỷ lệ hoặc số bất kỳ dùng để chia." : "Bỏ trống là mọi đối tượng có số tiêu thức trong kỳ."}</span>
        <button className="btn small" onClick={() => set({ weights: [...f.weights, { k: uid(), code: "", weight: "" }] })}><Icon name="plus" size={14} /> Thêm đối tượng</button></div>
      {f.weights.length > 0 && <table className="grid edit compact u-maxw-640"><tbody>{f.weights.map((w, i) => <tr key={w.k}>
        <td><Picker label={`Đối tượng nhận ${i + 1}`} items={pick} value={w.code} onChange={(v) => set({ weights: f.weights.map((x) => (x.k === w.k ? { ...x, code: v } : x)) })} /></td>
        {f.basis === "manual" && <td className="u-w-140"><input className="num" aria-label={`Tiêu thức ${i + 1}`} value={w.weight} onChange={(e) => set({ weights: f.weights.map((x) => (x.k === w.k ? { ...x, weight: e.target.value } : x)) })} /></td>}
        <td className="u-w-36"><button className="iconbtn small" aria-label={`Xóa đối tượng ${i + 1}`} onClick={() => set({ weights: f.weights.filter((x) => x.k !== w.k) })}><Icon name="trash" size={14} /></button></td>
      </tr>)}</tbody></table>}
      {pv && <>
        <div className="balstrip"><span>Đem phân bổ <b>{moneyZ(pv.total)}</b></span><span>Chia cho đối tượng <b>{moneyZ(pv.allocated)}</b> (Nợ {pv.acct_wip})</span>{pv.idle > 0 && <span>Định phí dưới công suất <b>{moneyZ(pv.idle)}</b> (Nợ {pv.acct_idle})</span>}</div>
        <DataTable rows={pv.targets} rowKey={(t) => t.code} sumLabel="Cộng" cols={[
          { key: "c", title: "Đối tượng", render: (t) => `${t.code} ${t.name}` },
          { key: "w", title: "Tiêu thức", width: 160, align: "right", render: (t) => weightText(pv, t) },
          { key: "p", title: "Tỷ lệ", width: 90, align: "right", render: (t) => (sum ? `${((t.weight / sum) * 100).toFixed(2).replace(".", ",")}%` : "") },
          { key: "a", title: "Số phân bổ", width: 160, align: "right", render: (t) => moneyZ(t.amount), sum: (t) => t.amount },
        ]} />
        <PostingPreview path="/overhead/runs" body={buildOverhead({ ...f, off }, sources).body} />
      </>}
      <div className="toolbar"><b>Các lần phân bổ năm {year}</b><div className="spacer" /><ExportButtons /></div>
      <DataTable cols={cols} rows={runs.data ?? []} onOpen={(r) => void openRow({ voucher_no: r.voucher_no, voucher_id: r.voucher_id, voucher_type: "PKT" })} rowKey={(r) => String(r.id)} loading={runs.loading} error={runs.error} empty="Chưa có lần phân bổ nào." />
      <p className="muted small u-m-4-12">Chỉ lấy chi phí chưa gắn công trình, hợp đồng hoặc đối tượng nào. Khi sản lượng thấp hơn công suất bình thường, phần định phí ứng với công suất không dùng đến ghi vào giá vốn, không tính vào giá thành. Phân bổ trước khi tính giá thành của các đối tượng.</p>
    </div>
  );
}
