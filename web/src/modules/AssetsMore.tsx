import { MonthInput } from "../components/MonthInput";
import { useAccWarn } from "../accwarn";
import { vnoCell } from "./Books";
import { MoneyInput } from "../components/MoneyInput";
import { DateInput } from "../components/DateInput";
import { useMemo, useState } from "react";
import { api, errText } from "../api";
import { askConfirm, askReason } from "../components/Ask";
import { DataTable, type Col } from "../components/DataTable";
import { Icon } from "../components/Icons";
import { Modal } from "../components/Modal";
import { Picker } from "../components/Picker";
import { dmy, isoToday, moneyZ, parseMoney, uid } from "../format";
import { useApp, useLoad } from "../store";

export interface Revalue { id: number; date: string; effective_month: string; old_cost: number; new_cost: number; old_accumulated: number; new_accumulated: number; months: number; note: string; reserve_account: string; voucher_no?: string | null; by: string }
export interface Upgrade { id: number; date: string; effective_month: string; added_cost: number; months: number; monthly: number; note: string; source_account: string; voucher_no?: string | null; by: string }
interface Output { month: string; units: number; amount: number; posted: boolean; note: string }
type Change = { kind: "revalue" | "upgrade"; asset: { id: number; code: string; name: string; cost: number; accumulated: number; remaining: number; months: number; life_months: number; kind?: string } };

export function buildRevalue(f: { date: string; cost: number; acc: string; months: string; reserve: string; note: string }): { body?: object; error?: string } {
  const m = Number(f.months);
  if (!(f.cost > 0)) return { error: "Nhập nguyên giá sau đánh giá lại." };
  if (!Number.isInteger(m) || m < 1) return { error: "Thời gian sử dụng còn lại phải là số tháng nguyên dương." };
  const acc = f.acc.trim() === "" ? null : parseMoney(f.acc);
  if (acc !== null && (acc < 0 || acc > f.cost)) return { error: "Hao mòn lũy kế sau đánh giá phải từ 0 đến nguyên giá mới." };
  if (!f.note.trim()) return { error: "Nhập căn cứ đánh giá lại (biên bản, quyết định)." };
  return { body: { date: f.date, new_cost: f.cost, new_accumulated: acc, months: m, reserve_account: f.reserve || undefined, note: f.note.trim() } };
}
export function buildToolAdjust(f: { date: string; cost: number; remain: string; months: string; reserve: string; note: string }, mustPick = false): { body?: object; error?: string } {
  const m = Number(f.months);
  if (f.remain.trim() === "") return { error: "Nhập giá trị còn lại sau điều chỉnh." };
  const r = parseMoney(f.remain);
  if (!(r >= 0) || r > f.cost) return { error: "Giá trị còn lại phải từ 0 đến giá trị công cụ dụng cụ." };
  if (!Number.isInteger(m) || m < 1) return { error: "Số kỳ phân bổ còn lại phải là số tháng nguyên dương." };
  if (!f.reserve && mustPick) return { error: "Chọn tài khoản đối ứng cho phần chênh lệch (ví dụ 6423, 811, 711)." };
  if (!f.note.trim()) return { error: "Nhập căn cứ điều chỉnh (biên bản, quyết định)." };
  return { body: { date: f.date, new_cost: f.cost, new_accumulated: f.cost - r, months: m, reserve_account: f.reserve, note: f.note.trim() } };
}
export function buildUpgrade(f: { date: string; added: number; months: string; source: string; object: string; note: string }): { body?: object; error?: string } {
  const m = Number(f.months);
  if (!(f.added > 0)) return { error: "Nhập chi phí nâng cấp." };
  if (!Number.isInteger(m) || m < 1) return { error: "Thời gian sử dụng còn lại phải là số tháng nguyên dương." };
  if (!f.note.trim()) return { error: "Nhập nội dung nâng cấp." };
  return { body: { date: f.date, added_cost: f.added, months: m, source_account: f.source || undefined, object_code: f.object || undefined, note: f.note.trim() } };
}

export function AssetChangeDialog({ change, onClose, onDone }: { change: Change; onClose: () => void; onDone: () => void }) {
  const { leafAccounts, objects } = useApp();
  const accs = useMemo(() => leafAccounts.map((a) => ({ value: a.code, code: a.code, name: a.name })), [leafAccounts]);
  const objs = useMemo(() => objects.filter((o) => o.active).map((o) => ({ value: o.code, code: o.code, name: o.name })), [objects]);
  const a = change.asset;
  const rev = change.kind === "revalue";
  const tool = rev && a.kind === "prepaid";
  const left = String(Math.max(1, a.life_months - a.months));
  const [f, setF] = useState({ date: isoToday(), cost: a.cost, acc: "", months: left, reserve: tool ? "" : leafAccounts.find((x) => x.code.startsWith("412"))?.code ?? "", remain: "", added: 0, source: leafAccounts.find((x) => x.code.startsWith("2413"))?.code ?? "", object: "", note: "" });
  const [err, setErr] = useState("");
  const aw = useAccWarn();
  const gap = tool && f.remain.trim() !== "" ? parseMoney(f.remain) - a.remaining : 0;
  const save = async () => {
    const b = tool ? buildToolAdjust(f, aw.mustPick) : rev ? buildRevalue(f) : buildUpgrade(f);
    if (b.error) return setErr(b.error);
    if (!(await askConfirm(tool ? "Điều chỉnh công cụ dụng cụ" : rev ? "Đánh giá lại tài sản" : "Nâng cấp tài sản", tool ? `Ghi điều chỉnh giá trị còn lại của ${a.code} và lập chứng từ điều chỉnh? Phân bổ các tháng sau được tính lại.` : `Ghi ${rev ? "đánh giá lại" : "nâng cấp"} ${a.code} và lập chứng từ điều chỉnh? Khấu hao các tháng sau được tính lại.`))) return;
    try { await api.post(`/assets/${a.id}/${change.kind}`, b.body, uid()); onDone(); } catch (e) { setErr(errText(e)); }
  };
  return (
    <Modal title={`${tool ? "Điều chỉnh CCDC" : rev ? "Đánh giá lại" : "Nâng cấp, sửa chữa lớn"} ${a.code} - ${a.name}`} onClose={onClose} footer={<><div className="spacer" /><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" onClick={() => void save()}>Ghi sổ</button></>}>
      {err && <div className="alert err">{err}</div>}
      <div className="balstrip"><span>{tool ? "Giá trị" : "Nguyên giá"} <b>{moneyZ(a.cost)}</b></span><span>{tool ? "Đã phân bổ" : "Hao mòn"} <b>{moneyZ(a.accumulated)}</b></span><span>Còn lại <b>{moneyZ(a.remaining)}</b></span></div>
      <div className="form2">
        <label>Ngày</label><DateInput value={f.date} onChange={(e) => setF({ ...f, date: e.target.value })} />
        {tool ? <>
          <label>Giá trị còn lại mới</label><input className="num" value={f.remain} placeholder={moneyZ(a.remaining)} onChange={(e) => setF({ ...f, remain: e.target.value })} />
          <label>TK đối ứng</label><Picker label="TK đối ứng" warn={gap ? aw.cell({ fields: ["reserve"], code: f.reserve, side: gap < 0 ? "debit" : "credit", what: "TK đối ứng của phần chênh lệch" }) : ""} items={accs} value={f.reserve} onChange={(v) => setF({ ...f, reserve: v })} placeholder="6423, 811, 711..." />
        </> : rev ? <>
          <label>Nguyên giá mới</label><MoneyInput className="num" zero value={f.cost} onValue={(n) => setF({ ...f, cost: n })} />
          <label>Hao mòn mới</label><input className="num" value={f.acc} placeholder="Để trống: giữ tỷ lệ hao mòn" onChange={(e) => setF({ ...f, acc: e.target.value })} />
          <label>TK chênh lệch</label><Picker items={accs} value={f.reserve} onChange={(v) => setF({ ...f, reserve: v })} placeholder="412 (mặc định)" />
        </> : <>
          <label>Chi phí nâng cấp</label><MoneyInput className="num" value={f.added} onValue={(n) => setF({ ...f, added: n })} />
          <label>TK nguồn</label><Picker items={accs} value={f.source} onChange={(v) => setF({ ...f, source: v })} placeholder="2413 (mặc định)" />
          <label>Đối tượng</label><Picker items={objs} value={f.object} onChange={(v) => setF({ ...f, object: v })} placeholder="Không bắt buộc" />
        </>}
        <label>Số tháng còn lại</label><input className="num" value={f.months} onChange={(e) => setF({ ...f, months: e.target.value })} />
        <label>{rev ? "Căn cứ" : "Nội dung"}</label><input value={f.note} placeholder={rev ? "Biên bản đánh giá lại số..." : "Thay động cơ, mở rộng..."} onChange={(e) => setF({ ...f, note: e.target.value })} />
      </div>
    </Modal>
  );
}

export function AssetChanges({ id, revalues, upgrades, onChanged }: { id: number; revalues: Revalue[]; upgrades: Upgrade[]; onChanged: () => void }) {
  const [err, setErr] = useState("");
  if (!revalues.length && !upgrades.length) return null;
  const cancel = async (kind: "revalue" | "upgrade") => {
    const reason = await askReason(kind === "revalue" ? "Hủy đánh giá lại" : "Hủy nâng cấp", "Chứng từ điều chỉnh sẽ bị hủy, khấu hao các tháng sau tính lại. Lý do hủy");
    if (!reason) return;
    try { await api.post(`/assets/${id}/${kind}/cancel`, { reason }); onChanged(); } catch (e) { setErr(errText(e)); }
  };
  const lastR = revalues.reduce((m, r) => Math.max(m, r.id), 0), lastU = upgrades.reduce((m, r) => Math.max(m, r.id), 0);
  return (
    <div className="setsec">
      <h3>Đánh giá lại, nâng cấp</h3>
      {err && <div className="alert err">{err}</div>}
      <table className="grid compact"><thead><tr><th>Ngày</th><th>Nghiệp vụ</th><th>Thay đổi</th><th>Số tháng còn lại</th><th>Chứng từ</th><th /></tr></thead><tbody>
        {revalues.map((r) => <tr key={"r" + r.id}><td>{dmy(r.date)}</td><td>Đánh giá lại: {r.note}</td><td className="num">NG {moneyZ(r.old_cost)} → {moneyZ(r.new_cost)}; HM {moneyZ(r.old_accumulated)} → {moneyZ(r.new_accumulated)}</td><td className="num">{r.months}</td><td>{vnoCell(r)}</td><td>{r.id === lastR && <button className="btn ghost small" onClick={() => void cancel("revalue")}>Hủy</button>}</td></tr>)}
        {upgrades.map((u) => <tr key={"u" + u.id}><td>{dmy(u.date)}</td><td>Nâng cấp: {u.note}</td><td className="num">+{moneyZ(u.added_cost)}, khấu hao {moneyZ(u.monthly)}/tháng</td><td className="num">{u.months}</td><td>{vnoCell(u)}</td><td>{u.id === lastU && <button className="btn ghost small" onClick={() => void cancel("upgrade")}>Hủy</button>}</td></tr>)}
      </tbody></table>
    </div>
  );
}

export function AssetOutputPanel({ id, totalUnits, onChanged }: { id: number; totalUnits: number; onChanged: () => void }) {
  const list = useLoad(() => api.get<Output[]>(`/assets/${id}/output`), [id]);
  const [f, setF] = useState({ month: isoToday().slice(0, 7), units: "", note: "" });
  const [err, setErr] = useState("");
  const save = async () => {
    const u = Number(f.units.replace(/\D/g, ""));
    if (!/^\d{4}-\d{2}$/.test(f.month) || !(u >= 0) || f.units.trim() === "") return setErr("Chọn tháng và nhập sản lượng.");
    try { await api.put(`/assets/${id}/output`, { month: f.month, units: u, note: f.note }); setErr(""); setF({ ...f, units: "", note: "" }); list.reload(); onChanged(); } catch (e) { setErr(errText(e)); }
  };
  const done = (list.data ?? []).reduce((s, o) => s + o.units, 0);
  return (
    <div className="setsec">
      <h3>Sản lượng thực tế (tổng theo thiết kế {totalUnits.toLocaleString("vi-VN")}, đã khai {done.toLocaleString("vi-VN")})</h3>
      {err && <div className="alert err">{err}</div>}
      <div className="toolbar"><MonthInput value={f.month} onChange={(e) => setF({ ...f, month: e.target.value })} /><input className="num u-w-120" placeholder="Sản lượng" value={f.units} onChange={(e) => setF({ ...f, units: e.target.value })} /><input placeholder="Ghi chú" value={f.note} onChange={(e) => setF({ ...f, note: e.target.value })} /><button className="btn" onClick={() => void save()}>Lưu sản lượng</button></div>
      <table className="grid compact"><thead><tr><th>Tháng</th><th>Sản lượng</th><th>Khấu hao</th><th>Ghi chú</th></tr></thead><tbody>
        {(list.data ?? []).map((o) => <tr key={o.month}><td>{o.month}</td><td className="num">{o.units.toLocaleString("vi-VN")}</td><td className="num">{moneyZ(o.amount)}{o.posted ? "" : " (chưa ghi)"}</td><td>{o.note}</td></tr>)}
      </tbody></table>
    </div>
  );
}

interface CountSummary { id: number; count_no: string; date: string; scope: string; status: string; lines: number; pending: number; found: number; missing: number; damaged: number; extras: number; note: string }
interface CountLine { asset_id: number; code: string; name: string; kind: string; cost: number; remaining: number; result: string; note: string }
interface CountView { summary: CountSummary; lines: CountLine[]; extras: { id: number; name: string; location: string; note: string }[]; missing_value: number }
const SCOPE: Record<string, string> = { all: "Tất cả", fixed: "Tài sản cố định", prepaid: "Công cụ dụng cụ" };
export const RESULT: Record<string, string> = { pending: "Chưa kiểm", found: "Có, đang dùng tốt", damaged: "Có, hỏng, cần sửa", missing: "Không thấy (thiếu)" };

export function AssetCountScreen() {
  const [open, setOpen] = useState<number | null>(null);
  const [f, setF] = useState({ date: isoToday(), scope: "all", note: "" });
  const [err, setErr] = useState("");
  const list = useLoad(() => api.get<CountSummary[]>("/assets/counts"), []);
  const create = async () => {
    try { const r = await api.post<CountView>("/assets/counts", f, uid()); list.reload(); setOpen(r.summary.id); setErr(""); } catch (e) { setErr(errText(e)); }
  };
  const cols: Col<CountSummary>[] = [
    { key: "n", title: "Số biên bản", width: 120, render: (c) => c.count_no },
    { key: "d", title: "Ngày", width: 100, render: (c) => dmy(c.date) },
    { key: "s", title: "Phạm vi", width: 140, render: (c) => SCOPE[c.scope] ?? c.scope },
    { key: "l", title: "Số thẻ", width: 70, align: "right", render: (c) => c.lines },
    { key: "p", title: "Chưa kiểm", width: 90, align: "right", render: (c) => c.pending },
    { key: "f", title: "Tốt", width: 60, align: "right", render: (c) => c.found },
    { key: "h", title: "Hỏng", width: 60, align: "right", render: (c) => c.damaged },
    { key: "m", title: "Thiếu", width: 60, align: "right", render: (c) => <span className={c.missing ? "bad" : ""}>{c.missing}</span> },
    { key: "x", title: "Thừa", width: 60, align: "right", render: (c) => c.extras },
    { key: "t", title: "Trạng thái", width: 100, render: (c) => (c.status === "closed" ? "Đã chốt" : "Đang kiểm") },
  ];
  return (
    <div className="listpage">
      {err && <div className="alert err">{err}</div>}
      <div className="toolbar">
        <label>Ngày kiểm kê</label><DateInput value={f.date} onChange={(e) => setF({ ...f, date: e.target.value })} />
        <select aria-label="Phạm vi kiểm kê" value={f.scope} onChange={(e) => setF({ ...f, scope: e.target.value })}>{Object.entries(SCOPE).map(([k, v]) => <option key={k} value={k}>{v}</option>)}</select>
        <input placeholder="Ghi chú, thành phần ban kiểm kê" className="u-fx-1" value={f.note} onChange={(e) => setF({ ...f, note: e.target.value })} />
        <button className="btn primary" onClick={() => void create()}><Icon name="plus" size={15} /> Lập biên bản kiểm kê</button>
      </div>
      <DataTable cols={cols} rows={list.data ?? []} rowKey={(c) => String(c.id)} onOpen={(c) => setOpen(c.id)} loading={list.loading} error={list.error} empty="Chưa có biên bản kiểm kê tài sản." />
      {open !== null && <AssetCountDialog id={open} onClose={() => setOpen(null)} onChanged={list.reload} />}
    </div>
  );
}

function AssetCountDialog({ id, onClose, onChanged }: { id: number; onClose: () => void; onChanged: () => void }) {
  const d = useLoad(() => api.get<CountView>(`/assets/counts/${id}`), [id]);
  const [view, setView] = useState<CountView | null>(null);
  const [err, setErr] = useState("");
  const [extra, setExtra] = useState({ name: "", location: "", note: "" });
  const v = view ?? d.data;
  const open = v?.summary.status !== "closed";
  const run = async (fn: () => Promise<CountView | unknown>) => { setErr(""); try { const r = await fn(); if (r && typeof r === "object" && "summary" in r) setView(r as CountView); else { setView(null); d.reload(); } onChanged(); } catch (e) { setErr(errText(e)); } };
  const setLine = (l: CountLine, result: string, note = l.note) => run(() => api.post<CountView>(`/assets/counts/${id}/line`, { asset_id: l.asset_id, result, note }));
  const allFound = () => run(async () => { let r: CountView | null = null; for (const l of v!.lines.filter((x) => x.result === "pending")) r = await api.post<CountView>(`/assets/counts/${id}/line`, { asset_id: l.asset_id, result: "found", note: l.note }); return r ?? v; });
  const del = async () => { if (await askConfirm("Xóa biên bản", "Xóa biên bản kiểm kê đang làm?", { danger: true, ok: "Xóa" })) { try { await api.del(`/assets/counts/${id}`); onChanged(); onClose(); } catch (e) { setErr(errText(e)); } } };
  const cols: Col<CountLine>[] = [
    { key: "c", title: "Mã", width: 100, render: (l) => l.code },
    { key: "n", title: "Tên tài sản", render: (l) => l.name },
    { key: "k", title: "Loại", width: 70, render: (l) => (l.kind === "fixed" ? "TSCĐ" : "CCDC") },
    { key: "g", title: "Nguyên giá", width: 120, align: "right", render: (l) => moneyZ(l.cost) },
    { key: "r", title: "Còn lại", width: 120, align: "right", render: (l) => moneyZ(l.remaining) },
    { key: "x", title: "Kết quả", width: 170, render: (l) => (open ? <select aria-label={`Kết quả ${l.code}`} value={l.result} onChange={(e) => void setLine(l, e.target.value)}>{Object.entries(RESULT).map(([k, t]) => <option key={k} value={k}>{t}</option>)}</select> : RESULT[l.result] ?? l.result) },
    { key: "t", title: "Ghi chú", width: 180, render: (l) => (open ? <input defaultValue={l.note} onBlur={(e) => e.target.value !== l.note && void setLine(l, l.result, e.target.value)} /> : l.note) },
  ];
  const s = v?.summary;
  return (
    <Modal wide="xl" title={s ? `Biên bản kiểm kê tài sản ${s.count_no} ngày ${dmy(s.date)}` : "Biên bản kiểm kê"} onClose={onClose} footer={<>
      {s && open && <button className="btn ghost danger" onClick={() => void del()}>Xóa</button>}
      <div className="spacer" /><button className="btn ghost" onClick={onClose}>Đóng</button>
      {s && open && <button className="btn" onClick={() => void allFound()}>Đánh dấu còn lại là tốt</button>}
      {s && (open ? <button className="btn primary" data-nosave="" onClick={() => void run(() => api.post<CountView>(`/assets/counts/${id}/close`))}>Chốt biên bản</button> : <button className="btn" onClick={() => void run(() => api.post<CountView>(`/assets/counts/${id}/reopen`))}>Mở lại</button>)}</>}>
      {err && <div className="alert err">{err}</div>}
      {d.error && <div className="alert err">{d.error}</div>}
      {s && <div className="balstrip"><span>{s.lines} thẻ</span><span>Chưa kiểm {s.pending}</span><span>Tốt {s.found}</span><span>Hỏng {s.damaged}</span><span className={s.missing ? "bad" : ""}>Thiếu {s.missing}, giá trị còn lại {moneyZ(v!.missing_value)}</span><span>Thừa {s.extras}</span></div>}
      {s?.missing ? <p className="muted small">Tài sản thiếu cần xử lý theo quyết định của người có thẩm quyền: ghi giảm trên thẻ tài sản (Tài sản, nhấp đúp thẻ, Ghi giảm) và hạch toán phần bồi thường.</p> : null}
      <DataTable cols={cols} rows={v?.lines ?? []} rowKey={(l) => String(l.asset_id)} loading={d.loading} empty="Không có thẻ nào trong phạm vi kiểm kê." />
      <div className="setsec"><h3>Tài sản thừa (có thực tế, chưa có thẻ)</h3>
        <table className="grid compact"><tbody>
          {(v?.extras ?? []).map((x) => <tr key={x.id}><td>{x.name}</td><td>{x.location}</td><td>{x.note}</td><td className="u-w-40">{open && <button className="iconbtn small" aria-label="Xóa" title="Xóa" onClick={() => void run(() => api.del(`/assets/counts/${id}/extra/${x.id}`))}><Icon name="trash" size={14} /></button>}</td></tr>)}
        </tbody></table>
        {open && <div className="toolbar"><input placeholder="Tên tài sản" value={extra.name} onChange={(e) => setExtra({ ...extra, name: e.target.value })} /><input placeholder="Vị trí" value={extra.location} onChange={(e) => setExtra({ ...extra, location: e.target.value })} /><input placeholder="Ghi chú" value={extra.note} onChange={(e) => setExtra({ ...extra, note: e.target.value })} /><button className="btn" onClick={() => { if (extra.name.trim()) void run(() => api.post<CountView>(`/assets/counts/${id}/extra`, extra)).then(() => setExtra({ name: "", location: "", note: "" })); }}>Thêm</button></div>}
      </div>
    </Modal>
  );
}
