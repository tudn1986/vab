import { MonthInput } from "../components/MonthInput";
import { Act } from "../components/Act";
import { MoneyInput } from "../components/MoneyInput";
import { useMemo, useState } from "react";
import { api, errText } from "../api";
import { askConfirm, askReason } from "../components/Ask";
import { DataTable, type Col } from "../components/DataTable";
import { Icon } from "../components/Icons";
import { Modal } from "../components/Modal";
import { Picker } from "../components/Picker";
import { vnoCell } from "./Books";
import { dmy, isoToday, moneyZ, uid } from "../format";
import { useApp, useLoad } from "../store";

export interface DMonth { month: string; amount: number; state: string; voucher_no?: string | null }
export interface Deferred { id: number; code: string; name: string; object_code: string; deferred_account: string; revenue_account: string; amount: number; months: number; start_month: string; status: string; stopped_month: string; note: string; version: number; before_books: number; posted: number; remaining: number; schedule: DMonth[] }
interface RunLine { code: string; name: string; month: string; deferred_account: string; revenue_account: string; amount: number }
interface RunView { month: string; lines: RunLine[]; total: number; vouchers: string[] }
interface RunRec { month: string; items: number; total: number; vouchers: string[] }
interface Check { account: string; schedule: number; ledger: number; difference: number }
export interface DForm { code: string; name: string; object: string; deferred: string; revenue: string; amount: number; months: string; start: string; note: string }

export const D_STATE: Record<string, string> = { before_books: "Trước ngày bắt đầu sổ", posted: "Đã ghi sổ", due: "Chưa ghi sổ", stopped: "Ngừng phân bổ" };
const mm = (m: string) => (m.length === 7 ? `${m.slice(5)}/${m.slice(0, 4)}` : m);

export function splitAmount(amount: number, months: number): number[] {
  if (!(months > 0) || !(amount > 0)) return [];
  const base = Math.floor(amount / months);
  return Array.from({ length: months }, (_, i) => (i === months - 1 ? amount - base * (months - 1) : base));
}

export function buildDeferred(f: DForm, isNew: boolean): { body?: object; error?: string } {
  if (isNew && !f.code.trim()) return { error: "Nhập mã khoản." };
  if (isNew && /\s/.test(f.code.trim())) return { error: "Mã khoản không có khoảng trắng." };
  if (!f.name.trim()) return { error: "Nhập tên khoản." };
  if (!f.revenue) return { error: "Chọn TK doanh thu." };
  if (!(f.amount > 0)) return { error: "Số tiền phải lớn hơn 0." };
  const months = Number(f.months);
  if (!Number.isInteger(months) || months < 1 || months > 600) return { error: "Số tháng phân bổ từ 1 đến 600." };
  if (!/^\d{4}-(0[1-9]|1[0-2])$/.test(f.start)) return { error: "Chọn tháng bắt đầu phân bổ." };
  return {
    body: { code: isNew ? f.code.trim() : "", name: f.name.trim(), object_code: f.object, deferred_account: f.deferred, revenue_account: f.revenue, amount: f.amount, months, start_month: f.start, note: f.note.trim() },
  };
}

function childOf<T extends { code: string }>(items: T[], account: string): T[] {
  return items.filter((a) => a.code !== account && a.code.startsWith(account));
}

function Msg({ m }: { m: { ok: boolean; t: string } | null }) {
  return m ? <div className={`alert ${m.ok ? "ok" : "err"}`} role={m.ok ? undefined : "alert"}>{m.t}</div> : null;
}

function DeferredDialog({ item, onClose, onSaved }: { item: Deferred | null; onClose: () => void; onSaved: () => void }) {
  const { leafAccounts, objects, bump } = useApp();
  const [d, setD] = useState(item);
  const [f, setF] = useState<DForm>(() => ({ code: d?.code ?? "", name: d?.name ?? "", object: d?.object_code ?? "", deferred: d?.deferred_account ?? "", revenue: d?.revenue_account ?? "", amount: d?.amount ?? 0, months: String(d?.months ?? 12), start: d?.start_month ?? isoToday().slice(0, 7), note: d?.note ?? "" }));
  const [msg, setMsg] = useState<{ ok: boolean; t: string } | null>(null);
  const liab = useMemo(() => leafAccounts.filter((a) => a.code.startsWith("338")).map((a) => ({ value: a.code, code: a.code, name: a.name })), [leafAccounts]);
  const rev = useMemo(() => leafAccounts.filter((a) => /^(511|515|711)/.test(a.code)).map((a) => ({ value: a.code, code: a.code, name: a.name })), [leafAccounts]);
  const cust = useMemo(() => objects.filter((o) => o.active).map((o) => ({ value: o.code, code: o.code, name: o.name })), [objects]);
  const locked = !!d && d.posted > 0;
  const preview = useMemo(() => splitAmount(f.amount, Number(f.months)), [f.amount, f.months]);
  const save = async () => {
    const b = buildDeferred(f, !d);
    if (b.error) return setMsg({ ok: false, t: b.error });
    try {
      const r = d ? await api.put<Deferred>(`/deferred-revenues/${d.id}`, { ...b.body, expected_version: d.version }) : await api.post<Deferred>("/deferred-revenues", b.body, uid());
      setD(r); setMsg({ ok: true, t: d ? "Đã cất." : `Đã lập khoản ${r.code}.` }); onSaved(); bump();
    } catch (e) { setMsg({ ok: false, t: errText(e) }); }
  };
  const status = async (s: string) => {
    if (!d) return;
    if (s === "stopped" && !(await askConfirm("Ngừng phân bổ", `Ngừng phân bổ khoản ${d.code} từ tháng sau tháng đã ghi sổ cuối cùng? Phần còn lại trên TK ${d.deferred_account} cần xử lý bằng chứng từ (trả lại khách, ghi nhận một lần…).`))) return;
    try { setD(await api.put<Deferred>(`/deferred-revenues/${d.id}/status`, { status: s, month: "" })); setMsg({ ok: true, t: s === "stopped" ? "Đã ngừng phân bổ." : "Đã cho phân bổ tiếp." }); onSaved(); } catch (e) { setMsg({ ok: false, t: errText(e) }); }
  };
  const remove = async () => {
    if (!d || !(await askConfirm("Xóa khoản", `Xóa khoản ${d.code}?`, { ok: "Xóa", danger: true }))) return;
    try { await api.del(`/deferred-revenues/${d.id}`); onSaved(); onClose(); } catch (e) { setMsg({ ok: false, t: errText(e) }); }
  };
  return (
    <Modal wide title={d ? `Doanh thu chưa thực hiện ${d.code}` : "Thêm khoản doanh thu chưa thực hiện"} onClose={onClose} footer={<>
      {d && d.posted === 0 && <button className="btn ghost danger" onClick={() => void remove()}>Xóa</button>}
      {d?.status === "active" && d.posted > 0 && <button className="btn ghost" onClick={() => void status("stopped")}>Ngừng phân bổ</button>}
      {d?.status === "stopped" && <button className="btn ghost" onClick={() => void status("active")}>Phân bổ tiếp</button>}
      <div className="spacer" /><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" onClick={() => void save()}>Cất</button></>}>
      <Msg m={msg} />
      {d && <div className="balstrip">
        <span>Đã phân bổ trước kỳ sổ: <b>{moneyZ(d.before_books)}</b></span>
        <span>Đã ghi sổ: <b>{moneyZ(d.posted)}</b></span>
        <span>Còn phải phân bổ: <b>{moneyZ(d.remaining)}</b></span>
        {d.status === "stopped" && <span className="errc">Ngừng từ tháng {mm(d.stopped_month)}</span>}
      </div>}
      <div className="form2">
        <label>Mã khoản (*)</label><input aria-label="Mã khoản" disabled={!!d} value={f.code} placeholder="VD: THUE2026" onChange={(e) => setF({ ...f, code: e.target.value })} />
        <label>Tên khoản (*)</label><input aria-label="Tên khoản" value={f.name} placeholder="VD: Tiền thuê văn phòng nhận trước 12 tháng" onChange={(e) => setF({ ...f, name: e.target.value })} />
        <label>Khách hàng</label><Picker items={cust} value={f.object} placeholder="Không bắt buộc" onChange={(v) => setF({ ...f, object: v })} />
        <label>TK doanh thu chưa thực hiện</label>{locked && !childOf(liab, d.deferred_account).length ? <input disabled value={f.deferred || "3387"} /> : <Picker items={locked ? childOf(liab, d.deferred_account) : liab} value={f.deferred} placeholder="3387 (mặc định)" onChange={(v) => setF({ ...f, deferred: v })} />}
        <label>TK doanh thu (*)</label>{locked && !childOf(rev, d.revenue_account).length ? <input disabled value={f.revenue} /> : <Picker items={locked ? childOf(rev, d.revenue_account) : rev} value={f.revenue} placeholder="Chọn TK 511, 515…" onChange={(v) => setF({ ...f, revenue: v })} />}
        <label>Số tiền phân bổ (*)</label><MoneyInput className="num" aria-label="Số tiền phân bổ" disabled={locked} value={f.amount} onValue={(n) => setF({ ...f, amount: n })} />
        <label>Số tháng (*)</label><input className="num" aria-label="Số tháng phân bổ" disabled={locked} value={f.months} onChange={(e) => setF({ ...f, months: e.target.value.replace(/\D/g, "") })} />
        <label>Tháng bắt đầu (*)</label><MonthInput aria-label="Tháng bắt đầu" disabled={locked} value={f.start} onChange={(e) => setF({ ...f, start: e.target.value })} />
        <label>Ghi chú</label><input aria-label="Ghi chú" value={f.note} onChange={(e) => setF({ ...f, note: e.target.value })} />
      </div>
      {!d && preview.length > 0 && <p className="muted small">Mỗi tháng {moneyZ(preview[0])}{preview.length > 1 && preview[preview.length - 1] !== preview[0] ? `, tháng cuối ${moneyZ(preview[preview.length - 1])}` : ""}.</p>}
      {d && <table className="grid compact u-mt-8">
        <thead><tr><th className="u-w-50">Kỳ</th><th>Tháng</th><th className="num">Số tiền</th><th>Tình trạng</th><th>Chứng từ</th></tr></thead>
        <tbody>{d.schedule.map((m, i) => <tr key={m.month}><td>{i + 1}</td><td>{mm(m.month)}</td><td className="num">{moneyZ(m.amount)}</td><td className={m.state === "due" ? "" : "muted"}>{D_STATE[m.state] ?? m.state}</td><td>{vnoCell(m)}</td></tr>)}</tbody>
      </table>}
      <p className="muted small">Ghi nhận khoản nhận trước bằng chứng từ thu tiền hoặc hóa đơn (Có TK {f.deferred || "3387"}). Khoản đã có trước ngày bắt đầu sổ thì chọn tháng bắt đầu thật: các tháng trước ngày bắt đầu sổ coi như đã phân bổ, phần còn lại là số dư đầu kỳ của TK {f.deferred || "3387"}.</p>
    </Modal>
  );
}

function RunPanel({ onChanged }: { onChanged: () => void }) {
  const { bump } = useApp();
  const [month, setMonth] = useState(isoToday().slice(0, 7));
  const [pv, setPv] = useState<RunView | null>(null);
  const [msg, setMsg] = useState<{ ok: boolean; t: string } | null>(null);
  const runs = useLoad(() => api.get<RunRec[]>("/deferred-revenues/runs"), []);
  const done = (t: string) => { setMsg({ ok: true, t }); setPv(null); runs.reload(); onChanged(); bump(); };
  const preview = async () => { setMsg(null); try { setPv(await api.get<RunView>("/deferred-revenues/runs/preview", { month })); } catch (e) { setMsg({ ok: false, t: errText(e) }); } };
  const post = async () => {
    try {
      const r = await api.post<RunView>("/deferred-revenues/runs", { month }, uid());
      done(r.vouchers.length ? `Đã ghi sổ phân bổ tháng ${mm(month)}: ${moneyZ(r.total)}, chứng từ ${r.vouchers.join(", ")}.` : `Tháng ${mm(month)} không còn gì phải phân bổ.`);
    } catch (e) { setMsg({ ok: false, t: errText(e) }); }
  };
  const cancel = async (m: string) => {
    const reason = await askReason(`Hủy phân bổ tháng ${mm(m)}`, "Chứng từ phân bổ sẽ được đảo. Lý do hủy");
    if (!reason) return;
    try { await api.post(`/deferred-revenues/runs/${m}/cancel`, { reason }); done(`Đã hủy phân bổ tháng ${mm(m)}.`); } catch (e) { setMsg({ ok: false, t: errText(e) }); }
  };
  const latest = runs.data?.[0]?.month;
  return (
    <div className="setsec"><h3>Phân bổ hằng tháng</h3>
      <Msg m={msg} />
      <div className="toolbar">
        <label>Tháng</label><MonthInput aria-label="Tháng phân bổ" value={month} onChange={(e) => { setMonth(e.target.value); setPv(null); }} />
        <Act note={pv && pv.lines.length > 0 ? <>Ghi sổ phân bổ tháng {mm(pv.month)}: <b>{moneyZ(pv.total)}</b></> : "Phân bổ hằng tháng: xem trước rồi mới ghi sổ"}><button className="btn" onClick={() => void preview()}>Xem trước</button>
        {pv && pv.lines.length > 0 && <button className="btn primary" onClick={() => void post()}>Ghi sổ</button>}</Act>
      </div>
      {pv && (pv.lines.length === 0 ? <p className="muted u-m-4-12">Tháng {mm(pv.month)} không còn gì phải phân bổ.</p> : <table className="grid compact" style={{ margin: "0 12px", width: "calc(100% - 24px)" }}>
        <thead><tr><th>Khoản</th><th>Tháng của bảng</th><th>Nợ</th><th>Có</th><th className="num">Số tiền</th></tr></thead>
        <tbody>{pv.lines.map((l) => <tr key={l.code + l.month}><td>{l.code} {l.name}</td><td>{mm(l.month)}{l.month !== pv.month ? " (ghi bù)" : ""}</td><td>{l.deferred_account}</td><td>{l.revenue_account}</td><td className="num">{moneyZ(l.amount)}</td></tr>)}</tbody>
        <tfoot><tr><td colSpan={4}>Cộng</td><td className="num">{moneyZ(pv.total)}</td></tr></tfoot>
      </table>)}
      <DataTable cols={[
        { key: "m", title: "Tháng ghi sổ", width: 110, render: (r: RunRec) => mm(r.month) },
        { key: "n", title: "Số dòng", width: 80, align: "right", render: (r: RunRec) => r.items },
        { key: "t", title: "Số tiền", width: 140, align: "right", render: (r: RunRec) => moneyZ(r.total), sum: (r: RunRec) => r.total },
        { key: "v", title: "Chứng từ", render: (r: RunRec) => r.vouchers.map((v, i) => <span key={v}>{i ? ", " : ""}{vnoCell({ voucher_no: v })}</span>), text: (r: RunRec) => r.vouchers.join(", ") },
        { key: "x", title: "", width: 60, render: (r: RunRec) => (r.month === latest ? <button className="btn ghost small" onClick={() => void cancel(r.month)}>Hủy</button> : null) },
      ] as Col<RunRec>[]} rows={runs.data ?? []} rowKey={(r) => r.month} loading={runs.loading} error={runs.error} empty="Chưa ghi sổ tháng nào." />
    </div>
  );
}

export function DeferredCheckStrip({ asOf, rev }: { asOf: string; rev: number }) {
  const ck = useLoad(() => api.get<Check[]>("/deferred-revenues/check", { as_of: asOf }).catch(() => [] as Check[]), [asOf, rev]);
  if (!ck.data?.length) return null;
  return <div className="balstrip">{ck.data.map((c) => (
    <span key={c.account} className={c.difference === 0 ? "okc" : "errc"}>TK {c.account} ngày {dmy(asOf)}: theo bảng <b>{moneyZ(c.schedule)}</b>, trên sổ <b>{moneyZ(c.ledger)}</b>{c.difference ? `, lệch ${moneyZ(c.difference)}` : ", khớp"}</span>
  ))}</div>;
}

export function DeferredScreen({ withRuns = true, asOf }: { withRuns?: boolean; asOf?: string }) {
  const [edit, setEdit] = useState<Deferred | "new" | null>(null);
  const [rev, setRev] = useState(0);
  const list = useLoad(() => api.get<Deferred[]>("/deferred-revenues"), [rev]);
  const reload = () => setRev((r) => r + 1);
  const cols: Col<Deferred>[] = [
    { key: "c", title: "Mã", width: 110, render: (d) => d.code },
    { key: "n", title: "Tên khoản", render: (d) => d.name + (d.object_code ? ` (${d.object_code})` : "") },
    { key: "a", title: "TK", width: 90, render: (d) => `${d.deferred_account}/${d.revenue_account}` },
    { key: "s", title: "Từ tháng", width: 90, render: (d) => mm(d.start_month) },
    { key: "k", title: "Số tháng", width: 75, align: "right", render: (d) => d.months },
    { key: "t", title: "Số tiền", width: 120, align: "right", render: (d) => moneyZ(d.amount), sum: (d) => d.amount },
    { key: "b", title: "Trước kỳ sổ", width: 115, align: "right", render: (d) => moneyZ(d.before_books), sum: (d) => d.before_books },
    { key: "p", title: "Đã ghi sổ", width: 115, align: "right", render: (d) => moneyZ(d.posted), sum: (d) => d.posted },
    { key: "r", title: "Còn lại", width: 115, align: "right", render: (d) => moneyZ(d.remaining), sum: (d) => d.remaining },
    { key: "x", title: "Tình trạng", width: 110, render: (d) => (d.status === "stopped" ? `Ngừng từ ${mm(d.stopped_month)}` : d.remaining > 0 ? "Đang phân bổ" : "Đã phân bổ hết") },
  ];
  return (
    <div className="listpage">
      <div className="toolbar"><b>Doanh thu chưa thực hiện</b><div className="spacer" /><button className="btn primary" onClick={() => setEdit("new")}><Icon name="plus" size={15} /> Thêm khoản</button></div>
      <DataTable cols={cols} rows={list.data ?? []} rowKey={(d) => String(d.id)} onOpen={setEdit} loading={list.loading} error={list.error} sumLabel="Cộng" empty="Chưa có khoản doanh thu chưa thực hiện nào." />
      <DeferredCheckStrip asOf={asOf ?? isoToday()} rev={rev} />
      {withRuns && <RunPanel onChanged={reload} />}
      {edit && <DeferredDialog item={edit === "new" ? null : edit} onClose={() => setEdit(null)} onSaved={reload} />}
    </div>
  );
}
