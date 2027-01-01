import { MonthInput } from "../components/MonthInput";
import { Act } from "../components/Act";
import { useDrillTo } from "../components/Drill";
import { CostAccounts, NO_ACC } from "../components/CostAccounts";
import { PostingPreview } from "../components/PostingPreview";
import { confirmPairs } from "../pairs";
import { useMemo, useState } from "react";
import { api, errText } from "../api";
import { askConfirm, askReason } from "../components/Ask";
import { DataTable, type Col } from "../components/DataTable";
import { ExportButtons } from "../components/Export";
import { Icon } from "../components/Icons";
import { Modal } from "../components/Modal";
import { MoneyInput } from "../components/MoneyInput";
import { Picker } from "../components/Picker";
import { qtyNum, qtyShow, qtyToApi, useStockCatalog } from "../components/TradeForm";
import { moneyZ, uid } from "../format";
import { useApp, useLoad } from "../store";
import type { DimValue } from "./Catalog";
import { vnoCell } from "./Books";

export interface SStep { id: number; seq: number; name: string; cost_object: string; cost_object_name: string; item: string; material_at: string }
export interface SRoute { id: number; code: string; name: string; note: string; active: boolean; last_month: string; steps: SStep[] }
export interface SCell { origin: number; element: string; opening: number; added: number; wip: number; stocked: number; moved: number }
export interface SRunStep { step_id: number; seq: number; name: string; cost_object: string; item: string; wip_open_qty: string; received_qty: string; completed: string; wip_qty: string; wip_percent: string; wip_method: string; stocked_qty: string; warehouse: string; lines: { account: string; amount: number }[]; direct_wip: number; cells: SCell[]; opening: number; added: number; received: number; wip: number; finished: number; unit_cost?: number | null }
export interface SRun { id: number; route_id: number; route_code: string; route_name: string; month: string; acct_wip: string; acct_finished: string; memo: string; steps: SRunStep[]; voucher_id?: string | null; voucher_no?: string | null; status: string; cancel_reason: string; warnings: string[] }
export interface QRow { step_id: number; completed: string; wip: string; method: string; percent: string; amount: number; stocked: string; warehouse: string }

export const ELEMENT: Record<string, string> = { material: "NVL trực tiếp", labor: "Nhân công trực tiếp", machine: "Máy thi công", overhead: "Chi phí chung" };
export const WIP_METHOD: Record<string, string> = { equivalent: "Sản lượng tương đương", material: "Chỉ tính vật liệu", manual: "Nhập số tiền", none: "Không có dở dang" };
const ST: Record<string, string> = { posted: "Đã ghi sổ", cancelled: "Đã hủy" };
const lastMonth = () => { const d = new Date(); d.setDate(0); return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}`; };
export const blankQty = (id: number): QRow => ({ step_id: id, completed: "", wip: "", method: "equivalent", percent: "", amount: 0, stocked: "", warehouse: "" });

export function buildStageRun(route: SRoute, month: string, rows: QRow[], memo = ""): { body?: object; error?: string } {
  if (!/^\d{4}-\d{2}$/.test(month)) return { error: "Chọn tháng tính giá thành." };
  if (route.last_month && month <= route.last_month) return { error: `Quy trình đã tính giá thành đến tháng ${route.last_month}. Hủy lần tính đó trước khi tính lại.` };
  const steps = [];
  for (const [i, s] of route.steps.entries()) {
    const r = rows.find((x) => x.step_id === s.id) ?? blankQty(s.id);
    const last = i === route.steps.length - 1;
    const n = `Công đoạn ${s.name}: `;
    const [done, wip, pct, stocked] = [r.completed, r.wip, r.percent, r.stocked].map(qtyNum);
    if (done < 0 || wip < 0 || stocked < 0) return { error: `${n}số lượng không được âm.` };
    if (pct < 0 || pct > 100) return { error: `${n}mức độ hoàn thành từ 0 đến 100%.` };
    if (r.method === "equivalent" && wip > 0 && !r.percent.trim()) return { error: `${n}nhập mức độ hoàn thành của sản phẩm dở dang.` };
    if (!last && stocked > done) return { error: `${n}số lượng nhập kho lớn hơn số hoàn thành.` };
    if (!last && stocked > 0 && !r.warehouse) return { error: `${n}chọn kho nhập bán thành phẩm.` };
    if ((last ? !!r.warehouse && done > 0 : stocked > 0) && !s.item) return { error: `${n}khai mã hàng của công đoạn ở quy trình trước khi nhập kho.` };
    steps.push({ step_id: s.id, completed: qtyToApi(r.completed), wip_qty: qtyToApi(r.wip), wip_method: r.method, wip_percent: qtyToApi(r.percent), wip_amount: r.method === "manual" ? r.amount : 0, stocked_qty: last ? "" : qtyToApi(r.stocked), warehouse: last || stocked > 0 ? r.warehouse : "" });
  }
  return { body: { route_id: route.id, month, steps, memo: memo.trim() } };
}

export function finishedByOrigin(s: SRunStep): { origin: number; element: string; amount: number }[] {
  return s.cells.map((c) => ({ origin: c.origin, element: c.element, amount: c.stocked + c.moved })).filter((c) => c.amount !== 0);
}

interface RForm { code: string; name: string; note: string; active: boolean; steps: { k: string; name: string; cost_object: string; item: string; material_at: string }[] }
export function buildRoute(f: RForm, isNew: boolean): { body?: object; error?: string } {
  if (isNew && (!f.code.trim() || /\s/.test(f.code.trim()))) return { error: "Nhập mã quy trình, không có khoảng trắng." };
  if (!f.name.trim()) return { error: "Nhập tên quy trình." };
  if (f.steps.length < 2) return { error: "Quy trình cần ít nhất hai công đoạn. Một công đoạn thì dùng màn Giá thành sản xuất." };
  const seen = new Set<string>();
  for (const [i, s] of f.steps.entries()) {
    if (!s.name.trim() || !s.cost_object) return { error: `Công đoạn ${i + 1}: nhập tên và chọn đối tượng tập hợp chi phí.` };
    if (seen.has(s.cost_object)) return { error: `Công đoạn ${i + 1}: đối tượng ${s.cost_object} đã dùng cho công đoạn trước.` };
    seen.add(s.cost_object);
  }
  return { body: { code: isNew ? f.code.trim() : "", name: f.name.trim(), note: f.note.trim(), active: f.active, steps: f.steps.map((s) => ({ name: s.name.trim(), cost_object: s.cost_object, item: s.item, material_at: s.material_at })) } };
}

function RouteDialog({ item, onClose, onSaved }: { item: SRoute | null; onClose: () => void; onSaved: (id: number) => void }) {
  const { items } = useStockCatalog();
  const dims = useLoad(() => api.get<DimValue[]>("/dimensions").catch(() => [] as DimValue[]), []).data ?? [];
  const blank = () => ({ k: uid(), name: "", cost_object: "", item: "", material_at: "start" });
  const [f, setF] = useState<RForm>(() => (item ? { ...item, steps: item.steps.map((s) => ({ k: uid(), name: s.name, cost_object: s.cost_object, item: s.item, material_at: s.material_at })) } : { code: "", name: "", note: "", active: true, steps: [blank(), blank()] }));
  const [err, setErr] = useState("");
  const locked = !!item?.last_month;
  const objs = dims.filter((d) => d.kind === "cost_object" && d.active).map((d) => ({ value: d.code, code: d.code, name: d.name }));
  const goods = items.map((i) => ({ value: i.code, code: i.code, name: i.name }));
  const set = (k: string, p: object) => setF({ ...f, steps: f.steps.map((s) => (s.k === k ? { ...s, ...p } : s)) });
  const move = (i: number, d: number) => { const s = [...f.steps]; [s[i], s[i + d]] = [s[i + d], s[i]]; setF({ ...f, steps: s }); };
  const save = async () => {
    const b = buildRoute(f, !item);
    if (b.error) { setErr(b.error); return; }
    try { const r = item ? await api.put<SRoute>(`/stagecost/routes/${item.id}`, b.body) : await api.post<SRoute>("/stagecost/routes", b.body, uid()); onSaved(r.id); onClose(); } catch (e) { setErr(errText(e)); }
  };
  const remove = async () => {
    if (!item || !(await askConfirm("Xóa quy trình", `Xóa quy trình ${item.code}?`, { ok: "Xóa", danger: true }))) return;
    try { await api.del(`/stagecost/routes/${item.id}`); onSaved(0); onClose(); } catch (e) { setErr(errText(e)); }
  };
  return (
    <Modal wide="xl" title={item ? `Quy trình ${item.code}` : "Thêm quy trình sản xuất"} onClose={onClose} footer={<>{item && !locked && <button className="btn ghost danger" onClick={() => void remove()}>Xóa</button>}<div className="spacer" /><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" onClick={() => void save()}>Cất</button></>}>
      {err && <div className="alert err" role="alert">{err}</div>}
      {locked && <div className="alert info">Quy trình đã tính giá thành nên chỉ sửa được tên, mã hàng, cách bỏ vật liệu.</div>}
      <div className="form2">
        <label>Mã quy trình (*)</label><input aria-label="Mã quy trình" disabled={!!item} value={f.code} onChange={(e) => setF({ ...f, code: e.target.value })} />
        <label>Tên quy trình (*)</label><input aria-label="Tên quy trình" value={f.name} onChange={(e) => setF({ ...f, name: e.target.value })} />
        <label>Ghi chú</label><input aria-label="Ghi chú quy trình" value={f.note} onChange={(e) => setF({ ...f, note: e.target.value })} />
        <label>Đang theo dõi</label><input type="checkbox" aria-label="Đang theo dõi" checked={f.active} onChange={(e) => setF({ ...f, active: e.target.checked })} />
      </div>
      <table className="grid edit">
        <thead><tr><th className="u-w-40">TT</th><th>Tên công đoạn</th><th className="u-w-200">Đối tượng THCP</th><th className="u-w-200">Mã hàng làm ra</th><th className="u-w-210">Vật liệu bỏ vào</th><th className="u-w-100" /></tr></thead>
        <tbody>{f.steps.map((s, i) => <tr key={s.k}>
          <td className="center">{i + 1}</td>
          <td><input aria-label={`Tên công đoạn ${i + 1}`} value={s.name} onChange={(e) => set(s.k, { name: e.target.value })} /></td>
          <td>{locked ? s.cost_object : <Picker label={`Đối tượng công đoạn ${i + 1}`} items={objs} value={s.cost_object} onChange={(v) => set(s.k, { cost_object: v })} />}</td>
          <td><Picker label={`Mã hàng công đoạn ${i + 1}`} items={goods} value={s.item} placeholder={i === f.steps.length - 1 ? "Thành phẩm" : "Bán thành phẩm"} onChange={(v) => set(s.k, { item: v })} /></td>
          <td><select aria-label={`Vật liệu công đoạn ${i + 1}`} value={s.material_at} onChange={(e) => set(s.k, { material_at: e.target.value })}><option value="start">Từ đầu công đoạn</option><option value="along">Dần theo mức độ hoàn thành</option></select></td>
          <td>{!locked && <><button className="iconbtn small" aria-label={`Đưa công đoạn ${i + 1} lên`} disabled={!i} onClick={() => move(i, -1)}>↑</button><button className="iconbtn small" aria-label={`Đưa công đoạn ${i + 1} xuống`} disabled={i === f.steps.length - 1} onClick={() => move(i, 1)}>↓</button><button className="iconbtn small" aria-label={`Xóa công đoạn ${i + 1}`} disabled={f.steps.length <= 2} onClick={() => setF({ ...f, steps: f.steps.filter((x) => x.k !== s.k) })}><Icon name="trash" size={14} /></button></>}</td>
        </tr>)}</tbody>
      </table>
      {!locked && <div className="gridbtns"><button className="btn small" onClick={() => setF({ ...f, steps: [...f.steps, blank()] })}><Icon name="plus" size={14} /> Thêm công đoạn</button></div>}
      <p className="muted small">Mỗi công đoạn tập hợp chi phí 621, 622, 623, 627 theo một đối tượng THCP riêng: khai ở Danh mục, rồi gắn trên dòng chứng từ và phiếu xuất kho. Chi phí chung của cả xưởng thì phân bổ ở màn Phân bổ chi phí chung.</p>
    </Modal>
  );
}

export function StageResult({ run, onLeave }: { run: SRun; onLeave?: () => void }) {
  const last = run.steps[run.steps.length - 1];
  const nameOf = (n: number) => run.steps.find((s) => s.seq === n)?.name ?? "";
  const cols: Col<SRunStep>[] = [
    { key: "n", title: "Công đoạn", render: (s) => `${s.seq}. ${s.name}` },
    { key: "o", title: "Dở dang đầu kỳ", width: 120, align: "right", render: (s) => moneyZ(s.opening) },
    { key: "r", title: "Nhận từ công đoạn trước", width: 130, align: "right", render: (s) => moneyZ(s.received) },
    { key: "c", title: "Chi phí công đoạn", width: 130, align: "right", render: (s) => moneyZ(s.added - s.received) },
    { key: "w", title: "Dở dang cuối kỳ", width: 120, align: "right", render: (s) => moneyZ(s.wip) },
    { key: "f", title: "Giá thành hoàn thành", width: 140, align: "right", render: (s) => moneyZ(s.finished) },
    { key: "q", title: "SL hoàn thành", width: 100, align: "right", render: (s) => qtyShow(s.completed) },
    { key: "u", title: "Đơn giá", width: 100, align: "right", render: (s) => (s.unit_cost == null ? "" : moneyZ(s.unit_cost)) },
    { key: "k", title: "Nhập kho", width: 120, render: (s) => (qtyNum(s.stocked_qty) > 0 ? `${qtyShow(s.stocked_qty)} vào ${s.warehouse}` : "") },
  ];
  const lines = useDrillTo("Giá thành nhiều công đoạn")("reports", "lines");
  const own = (s: SRunStep) => s.lines.reduce((t, l) => t + l.amount, 0);
  const [y, m] = run.month.split("-").map(Number);
  const open = lines && ((s: SRunStep) => { onLeave?.(); lines({ account: "621,622,623,627", cost_object: s.cost_object, from: `${run.month}-01`, to: `${run.month}-${String(new Date(y, m, 0).getDate()).padStart(2, "0")}`, rk: "custom", turnover: "1", incurred: "1" }, { name: `Chi phí tập hợp của công đoạn ${s.name}`, value: own(s) }); });
  const parts = last ? finishedByOrigin(last) : [];
  return (
    <>
      {run.warnings.map((w) => <div key={w} className="alert warn">{w}</div>)}
      <DataTable cols={cols} rows={run.steps} onOpen={open} openCol="n" canOpen={(s) => own(s) !== 0} openTitle="Xem các chứng từ chi phí của công đoạn" rowKey={(s) => String(s.step_id)} />
      {parts.length > 0 && <>
        <div className="toolbar"><b>Giá thành {last.item || "sản phẩm cuối"} theo khoản mục của từng công đoạn</b></div>
        <DataTable rows={parts} rowKey={(p) => `${p.origin}${p.element}`} sumLabel="Cộng" cols={[
          { key: "o", title: "Phát sinh ở công đoạn", render: (p) => `${p.origin}. ${nameOf(p.origin)}` },
          { key: "e", title: "Khoản mục", render: (p) => ELEMENT[p.element] ?? p.element },
          { key: "a", title: "Số tiền", width: 150, align: "right", render: (p) => moneyZ(p.amount), sum: (p) => p.amount },
          { key: "u", title: "Trên một sản phẩm", width: 150, align: "right", render: (p) => (qtyNum(qtyShow(last.completed)) ? moneyZ(Math.round(p.amount / qtyNum(qtyShow(last.completed)))) : "") },
        ]} />
      </>}
    </>
  );
}

export function StageCostScreen() {
  const { bump } = useApp();
  const { warehouses } = useStockCatalog();
  const routes = useLoad(() => api.get<SRoute[]>("/stagecost/routes"), []);
  const [rid, setRid] = useState(0);
  const route = routes.data?.find((r) => r.id === rid) ?? routes.data?.find((r) => r.active) ?? null;
  const [month, setMonth] = useState(lastMonth());
  const [q, setQ] = useState<Record<number, Partial<QRow>>>({});
  const [memo, setMemo] = useState("");
  const [pv, setPv] = useState<SRun | null>(null);
  const [view, setView] = useState<SRun | null>(null);
  const [edit, setEdit] = useState<SRoute | "new" | null>(null);
  const [msg, setMsg] = useState<{ ok: boolean; t: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const runs = useLoad(() => (route ? api.get<SRun[]>("/stagecost/runs", { route: String(route.id) }) : Promise.resolve([])), [route?.id, route?.last_month]);
  const rows = useMemo(() => (route?.steps ?? []).map((s) => ({ ...blankQty(s.id), ...q[s.id] })), [route, q]);
  const set = (id: number, p: Partial<QRow>) => { setQ((x) => ({ ...x, [id]: { ...x[id], ...p } })); setPv(null); };
  const [acc, setAcc] = useState(NO_ACC);
  const build = (r: SRoute) => { const b = buildStageRun(r, month, rows, memo); return b.body ? { ...b, body: { ...b.body, acct_wip: acc.wip, acct_finished: acc.fin } } : b; };
  const go = async (post: boolean) => {
    if (!route) return;
    const b = build(route);
    if (b.error) { setMsg({ ok: false, t: b.error }); return; }
    if (post && !(await askConfirm("Ghi sổ giá thành", `Kết chuyển chi phí các công đoạn và nhập kho tháng ${month}?`, { ok: "Ghi sổ" }))) return;
    setBusy(true); setMsg(null);
    try {
      if (post && !(await confirmPairs("POST", "/stagecost/runs", b.body))) { setBusy(false); return; }
      if (post) { const r = await api.post<SRun>("/stagecost/runs", b.body, uid()); setPv(null); setQ({}); routes.reload(); bump(); setMsg({ ok: true, t: `Đã ghi sổ giá thành ${r.route_code} tháng ${r.month}${r.voucher_no ? `, chứng từ ${r.voucher_no}` : ""}.` }); }
      else setPv(await api.post<SRun>("/stagecost/preview", b.body));
    } catch (e) { setMsg({ ok: false, t: errText(e) }); }
    setBusy(false);
  };
  const cancel = async (r: SRun) => {
    const reason = await askReason(`Hủy giá thành tháng ${r.month}`, "Phiếu nhập kho và bút toán kết chuyển của lần tính sẽ bị hủy. Lý do hủy");
    if (!reason) return;
    try { await api.post(`/stagecost/runs/${r.id}/cancel`, { reason }); routes.reload(); runs.reload(); bump(); setMsg({ ok: true, t: `Đã hủy giá thành tháng ${r.month}.` }); } catch (e) { setMsg({ ok: false, t: errText(e) }); }
  };
  const rcols: Col<SRun>[] = [
    { key: "m", title: "Tháng", width: 90, render: (r) => r.month },
    { key: "f", title: "Giá thành sản phẩm cuối", width: 170, align: "right", render: (r) => moneyZ(r.steps[r.steps.length - 1]?.finished) },
    { key: "u", title: "Đơn giá", width: 110, align: "right", render: (r) => { const u = r.steps[r.steps.length - 1]?.unit_cost; return u == null ? "" : moneyZ(u); } },
    { key: "w", title: "Dở dang cuối kỳ các công đoạn", width: 200, align: "right", render: (r) => moneyZ(r.steps.reduce((a, s) => a + s.wip, 0)) },
    { key: "v", title: "Chứng từ", render: (r) => vnoCell({ voucher_no: r.voucher_no, voucher_id: r.voucher_id, voucher_type: "PKT" }), text: (r) => r.voucher_no ?? "" },
    { key: "s", title: "Trạng thái", width: 100, render: (r) => ST[r.status] ?? r.status },
    { key: "x", title: "", width: 60, render: (r) => (r.status === "posted" && r.month === route?.last_month ? <button className="btn ghost small" onClick={(e) => { e.stopPropagation(); void cancel(r); }}>Hủy</button> : null), text: () => "" },
  ];
  return (
    <div className="listpage">
      {msg && <div className={`alert ${msg.ok ? "ok" : "err"}`} role={msg.ok ? "status" : "alert"}>{msg.t}</div>}
      {routes.error && <div className="alert err">{routes.error}</div>}
      <div className="toolbar">
        <label>Quy trình</label><select aria-label="Quy trình" value={route?.id ?? ""} onChange={(e) => { setRid(Number(e.target.value)); setPv(null); setQ({}); setMsg(null); }}>{!routes.data?.length && <option value="">Chưa có quy trình</option>}{(routes.data ?? []).map((r) => <option key={r.id} value={r.id}>{r.code} {r.name}{r.active ? "" : " (ngừng theo dõi)"}</option>)}</select>
        {route && <button className="btn ghost small" onClick={() => setEdit(route)}>Sửa quy trình</button>}
        <button className="btn ghost small" onClick={() => setEdit("new")}><Icon name="plus" size={14} /> Thêm quy trình</button>
        <label>Tháng</label><MonthInput aria-label="Tháng tính giá thành" value={month} onChange={(e) => { setMonth(e.target.value); setPv(null); }} />
        {route?.last_month && <span className="muted small">Đã tính đến tháng {route.last_month}</span>}
        <div className="spacer" /><ExportButtons /><Act note={pv ? `Kết chuyển chi phí các công đoạn và nhập kho tháng ${month.split("-").reverse().join("/")}` : "Tính thử, xem kết quả rồi mới ghi sổ"}><button className="btn" disabled={busy || !route} onClick={() => void go(false)}>Tính thử</button><button className="btn primary" disabled={busy || !pv} title={pv ? "" : "Tính thử trước khi ghi sổ"} onClick={() => void go(true)}>Ghi sổ</button></Act>
      </div>
      {route && <table className="grid edit">
        <thead><tr><th>Công đoạn</th><th className="num u-w-110">SL hoàn thành</th><th className="num u-w-110">SL dở dang</th><th className="u-w-180">Đánh giá dở dang</th><th className="num u-w-130">% hoàn thành, số tiền</th><th className="num u-w-120">SL nhập kho</th><th className="u-w-180">Kho nhập</th></tr></thead>
        <tbody>{route.steps.map((s, i) => { const r = rows[i]; const last = i === route.steps.length - 1; return <tr key={s.id}>
          <td>{s.seq}. {s.name}<div className="small muted">{s.cost_object}{s.item ? `, làm ra ${s.item}` : ""}</div></td>
          <td><input className="num" aria-label={`Hoàn thành ${s.name}`} value={r.completed} onChange={(e) => set(s.id, { completed: e.target.value })} /></td>
          <td><input className="num" aria-label={`Dở dang ${s.name}`} value={r.wip} onChange={(e) => set(s.id, { wip: e.target.value })} /></td>
          <td><select aria-label={`Cách đánh giá ${s.name}`} value={r.method} onChange={(e) => set(s.id, { method: e.target.value })}>{Object.entries(WIP_METHOD).map(([k, t]) => <option key={k} value={k}>{t}</option>)}</select></td>
          <td>{r.method === "equivalent" && <input className="num" aria-label={`Mức hoàn thành ${s.name}`} value={r.percent} placeholder="%" onChange={(e) => set(s.id, { percent: e.target.value })} />}{r.method === "manual" && <MoneyInput className="num" aria-label={`Giá trị dở dang ${s.name}`} value={r.amount} onValue={(n) => set(s.id, { amount: n })} />}</td>
          <td>{last ? <span className="muted small">Toàn bộ khi chọn kho</span> : <input className="num" aria-label={`Nhập kho ${s.name}`} value={r.stocked} placeholder="0" onChange={(e) => set(s.id, { stocked: e.target.value })} />}</td>
          <td><select aria-label={`Kho nhập ${s.name}`} value={r.warehouse} onChange={(e) => set(s.id, { warehouse: e.target.value })}><option value="">{last ? `Không nhập kho (Nợ ${acc.fin || "155"})` : "Chuyển thẳng công đoạn sau"}</option>{warehouses.map((w) => <option key={w.code} value={w.code}>{w.code} {w.name}</option>)}</select></td>
        </tr>; })}</tbody>
      </table>}
      {route && <div className="toolbar"><label>Diễn giải</label><input style={{ width: 320 }} aria-label="Diễn giải giá thành" value={memo} placeholder={`Giá thành ${route.code} tháng ${month}`} onChange={(e) => setMemo(e.target.value)} /><CostAccounts value={acc} onChange={(v) => { setAcc(v); setPv(null); }} /></div>}
      {pv && <StageResult run={pv} />}
      {pv && route && <PostingPreview path="/stagecost/runs" body={build(route).body} />}
      <div className="toolbar"><b>Các lần tính giá thành</b><span className="muted small">Mở một dòng để xem lại bảng tính.</span></div>
      <DataTable cols={rcols} rows={runs.data ?? []} rowKey={(r) => String(r.id)} onOpen={setView} loading={runs.loading} error={runs.error} empty="Chưa có lần tính nào." />
      <p className="muted small u-m-4-12">Bán thành phẩm không nhập kho được chuyển thẳng sang công đoạn sau cùng giá thành của nó. Bán thành phẩm đã nhập kho mà công đoạn sau dùng thì lập phiếu xuất kho, Nợ 621 theo đối tượng của công đoạn đó.</p>
      {edit && <RouteDialog item={edit === "new" ? null : edit} onClose={() => setEdit(null)} onSaved={(id) => { setRid(id); setPv(null); routes.reload(); }} />}
      {view && <Modal wide="xl" title={`Giá thành ${view.route_code} tháng ${view.month}`} onClose={() => setView(null)} footer={<button className="btn ghost" onClick={() => setView(null)}>Đóng</button>}>{view.status === "cancelled" && <div className="alert warn">Đã hủy: {view.cancel_reason}</div>}<StageResult run={view} onLeave={() => setView(null)} /></Modal>}
    </div>
  );
}
