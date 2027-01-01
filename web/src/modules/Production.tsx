import { Act } from "../components/Act";
import { PostingPreview } from "../components/PostingPreview";
import { confirmPairs } from "../pairs";
import { DateInput } from "../components/DateInput";
import { useMemo, useState } from "react";
import { api, errText } from "../api";
import { askConfirm, askReason } from "../components/Ask";
import { DataTable, type Col } from "../components/DataTable";
import { Icon } from "../components/Icons";
import { Modal } from "../components/Modal";
import { Picker } from "../components/Picker";
import { qtyShow, qtyToApi, useStockCatalog } from "../components/TradeForm";
import { dmy, isoToday, moneyZ, parseMoney, uid } from "../format";
import { useApp, useLoad } from "../store";

export interface PLine { account: string; amount: number }
export interface JobOut { code: string; qty: string; coef: string; total: number; unit: number; warehouse?: string | null; receipt_move_id?: number | null }
export interface JobRun { id: number; kind: string; code: string; name: string; date: string; status: string; pool: number; wip_balance: number; wip_close: number; finished: number; unit_cost?: number | null; qty: string; voucher_no?: string | null; lines: PLine[]; outputs?: JobOut[] }
export interface ProdLine { item: string; item_name?: string; qty: string; coef: string; warehouse: string }
export interface ProdOrder { id: number; dim_id: string; code: string; name: string; date: string; due_date: string; status: string; note: string; lines: ProdLine[]; opening_wip: number; cost: number; finished: number; runs: number }
export interface WipLine { kind: string; code: string; name?: string; account: string; material: number; labor: number; machine: number; overhead: number }
export interface WipView { lines: WipLine[]; checks: { account: string; detail: number; opening: number }[] }
export interface OutRow { k: string; code: string; qty: string; coef: string; warehouse: string }
export interface OrderForm { code: string; name: string; date: string; due: string; note: string }
export interface WipRow extends WipLine { k: string }

export const ORDER_STATUS: Record<string, string> = { open: "Đang thực hiện", done: "Đã hoàn thành", cancelled: "Đã hủy" };
export const WIP_KIND: Record<string, string> = { cost_object: "Đối tượng THCP, lệnh SX", project: "Công trình, vụ việc", contract: "Hợp đồng" };
const blankOut = (): OutRow => ({ k: uid(), code: "", qty: "", coef: "", warehouse: "" });

export function checkOutputs(rows: OutRow[], required: boolean): { rows?: OutRow[]; error?: string } {
  const ls = rows.filter((o) => o.code || o.qty.trim() || o.coef.trim());
  if (required && !ls.length) return { error: "Cần ít nhất một thành phẩm." };
  const seen = new Set<string>();
  for (const [i, o] of ls.entries()) {
    const n = i + 1;
    if (!o.code) return { error: `Dòng ${n}: chọn thành phẩm.` };
    if (seen.has(o.code.toUpperCase())) return { error: `Thành phẩm ${o.code} bị lặp.` };
    seen.add(o.code.toUpperCase());
    if (!(Number(qtyToApi(o.qty)) > 0)) return { error: `Dòng ${n}: số lượng phải lớn hơn 0.` };
    if (o.coef.trim() && !(Number(qtyToApi(o.coef)) > 0)) return { error: `Dòng ${n}: hệ số phải lớn hơn 0.` };
  }
  return { rows: ls };
}

export function buildOrder(f: OrderForm, rows: OutRow[], isNew: boolean): { body?: object; error?: string } {
  if (isNew && !f.code.trim()) return { error: "Nhập số lệnh sản xuất." };
  if (isNew && /\s/.test(f.code.trim())) return { error: "Số lệnh không có khoảng trắng." };
  if (!f.name.trim()) return { error: "Nhập diễn giải lệnh." };
  if (!/^\d{4}-\d{2}-\d{2}$/.test(f.date)) return { error: "Chọn ngày lệnh." };
  if (f.due && f.due < f.date) return { error: "Ngày dự kiến hoàn thành không được trước ngày lệnh." };
  const c = checkOutputs(rows, true);
  if (c.error) return { error: c.error };
  return {
    body: {
      code: isNew ? f.code.trim() : "", name: f.name.trim(), date: f.date, due_date: f.due, note: f.note.trim(),
      lines: c.rows!.map((o) => ({ item: o.code, qty: qtyToApi(o.qty), coef: o.coef.trim() ? qtyToApi(o.coef) : "", warehouse: o.warehouse })),
    },
  };
}

export const outputsFromOrder = (o: ProdOrder): OutRow[] =>
  o.lines.map((l) => ({ k: uid(), code: l.item, qty: qtyShow(l.qty), coef: l.coef ? qtyShow(l.coef) : "", warehouse: l.warehouse }));

export function buildWip(rows: WipRow[]): { body?: object; error?: string } {
  const ls = rows.filter((r) => r.code || r.material || r.labor || r.machine || r.overhead);
  const seen = new Set<string>();
  for (const [i, r] of ls.entries()) {
    const n = i + 1;
    if (!r.code) return { error: `Dòng ${n}: chọn đối tượng.` };
    if ([r.material, r.labor, r.machine, r.overhead].some((v) => v < 0)) return { error: `Dòng ${n}: số tiền không được âm.` };
    const key = `${r.kind}|${r.code.toUpperCase()}|${r.account || "154"}`;
    if (seen.has(key)) return { error: `Dòng ${n}: đối tượng ${r.code} trên TK ${r.account || "154"} bị lặp.` };
    seen.add(key);
  }
  return { body: { lines: ls.map(({ k: _k, name: _n, ...l }) => ({ ...l, account: l.account || "154" })) } };
}

function OutputsGrid({ rows, setRows, result }: { rows: OutRow[]; setRows: (r: OutRow[]) => void; result?: JobOut[] }) {
  const { items, warehouses } = useStockCatalog();
  const itemPick = useMemo(() => items.filter((i) => i.active).map((i) => ({ value: i.code, code: i.code, name: i.name, hint: i.unit })), [items]);
  const set = (k: string, p: Partial<OutRow>) => setRows(rows.map((o) => (o.k === k ? { ...o, ...p } : o)));
  return (
    <>
      <table className="grid edit">
        <thead><tr><th>Thành phẩm</th><th className="u-w-100">Số lượng</th><th className="u-w-80">Hệ số</th><th className="u-w-170">Kho nhập</th>{result && <><th className="u-w-120">Giá thành</th><th className="u-w-100">Đơn giá</th></>}<th className="u-w-36" /></tr></thead>
        <tbody>{rows.map((o, i) => {
          const r = result?.find((x) => x.code.toUpperCase() === o.code.toUpperCase());
          return (
            <tr key={o.k}>
              <td><Picker items={itemPick} value={o.code} placeholder="Chọn thành phẩm" onChange={(v) => set(o.k, { code: v })} /></td>
              <td><input className="num" aria-label={`Số lượng thành phẩm ${i + 1}`} value={o.qty} onChange={(e) => set(o.k, { qty: e.target.value })} /></td>
              <td><input className="num" aria-label={`Hệ số thành phẩm ${i + 1}`} value={o.coef} placeholder="1" onChange={(e) => set(o.k, { coef: e.target.value })} /></td>
              <td><select aria-label={`Kho nhập thành phẩm ${i + 1}`} value={o.warehouse} onChange={(e) => set(o.k, { warehouse: e.target.value })}><option value="">Không nhập kho</option>{warehouses.filter((w) => w.active).map((w) => <option key={w.code} value={w.code}>{w.code} {w.name}</option>)}</select></td>
              {result && <><td className="num">{r ? moneyZ(r.total) : ""}</td><td className="num">{r ? moneyZ(r.unit) : ""}</td></>}
              <td><button className="iconbtn small" aria-label="Xóa dòng" title="Xóa dòng" onClick={() => setRows(rows.length > 1 ? rows.filter((x) => x.k !== o.k) : [blankOut()])}><Icon name="trash" size={14} /></button></td>
            </tr>
          );
        })}</tbody>
      </table>
      <button className="btn ghost small" onClick={() => setRows([...rows, blankOut()])}><Icon name="plus" size={14} /> Thêm thành phẩm</button>
    </>
  );
}

export function JobRunDialog({ kind, code, name, date, outputs, onClose, onDone }: { kind: string; code: string; name: string; date: string; outputs?: OutRow[]; onClose: () => void; onDone: (t: string) => void }) {
  const { leafAccounts } = useApp();
  const fin = useMemo(() => leafAccounts.filter((a) => /^(632|155)/.test(a.code)).map((a) => ({ value: a.code, code: a.code, name: a.name })), [leafAccounts]);
  const [f, setF] = useState({ date, wip: 0, acct: kind === "cost_object" ? (fin.find((a) => a.code.startsWith("155"))?.value ?? "") : "", wipAcc: "", qty: "", memo: "" });
  const [outs, setOuts] = useState<OutRow[]>(outputs?.length ? outputs : [blankOut()]);
  const [pv, setPv] = useState<JobRun | null>(null);
  const [err, setErr] = useState("");
  const draft = () => {
    const c = checkOutputs(outs, false);
    if (c.error) return c.error;
    const ls = c.rows!.map((o) => ({ code: o.code, qty: qtyToApi(o.qty), coef: o.coef.trim() ? qtyToApi(o.coef) : null, warehouse: o.warehouse || null }));
    return { kind, code, date: f.date, wip_close: f.wip, acct_wip: f.wipAcc || null, acct_finished: f.acct || null, qty: !ls.length && f.qty ? qtyToApi(f.qty) : null, memo: f.memo, outputs: ls };
  };
  const body = () => { const b = draft(); if (typeof b === "string") { setErr(b); return null; } return b; };
  const preview = async () => { setErr(""); const b = body(); if (!b) return; try { setPv(await api.post<JobRun>("/jobcost/preview", b)); } catch (e) { setErr(errText(e)); } };
  const post = async () => {
    setErr(""); const b = body(); if (!b) return;
    const stocked = b.outputs.filter((o) => o.warehouse).length;
    if (stocked && !(await askConfirm("Ghi sổ giá thành", `Kết chuyển giá thành ${code} và lập ${stocked} phiếu nhập kho thành phẩm theo giá thành?`))) return;
    try { if (!(await confirmPairs("POST", "/jobcost/runs", b))) return; const r = await api.post<JobRun>("/jobcost/runs", b, uid()); onDone(`Đã kết chuyển giá thành ${code}${r.voucher_no ? `, chứng từ ${r.voucher_no}` : ""}${stocked ? `, nhập kho ${stocked} thành phẩm` : ""}.`); } catch (e) { setErr(errText(e)); }
  };
  const reset = (fn: () => void) => { fn(); setPv(null); };
  return (
    <Modal wide title={`Tính giá thành ${code} ${name}`} onClose={onClose} footer={<><div className="spacer" /><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn" onClick={() => void preview()}>Tính thử</button>{pv && <button className="btn primary" onClick={() => void post()}>Ghi sổ</button>}</>}>
      {err && <div className="alert err" role="alert">{err}</div>}
      <div className="form2">
        <label>Ngày chốt</label><DateInput aria-label="Ngày chốt" value={f.date} onChange={(e) => reset(() => setF({ ...f, date: e.target.value }))} />
        <label>Dở dang cuối kỳ</label><input className="num" aria-label="Dở dang cuối kỳ" value={f.wip ? moneyZ(f.wip) : ""} placeholder="0: kết chuyển toàn bộ" onChange={(e) => reset(() => setF({ ...f, wip: parseMoney(e.target.value) }))} />
        <label>TK dở dang</label><Picker label="TK dở dang" items={leafAccounts.filter((a) => a.code.startsWith("154")).map((a) => ({ value: a.code, code: a.code, name: a.name }))} value={f.wipAcc} onChange={(v) => reset(() => setF({ ...f, wipAcc: v }))} placeholder="154 (mặc định)" />
        <label>TK nhận giá thành</label><Picker items={fin} value={f.acct} onChange={(v) => reset(() => setF({ ...f, acct: v }))} placeholder="632 (mặc định)" />
        <label>Số lượng hoàn thành</label><input className="num" aria-label="Số lượng hoàn thành" value={f.qty} placeholder="Khi không khai thành phẩm" onChange={(e) => reset(() => setF({ ...f, qty: e.target.value }))} />
        <label>Diễn giải</label><input aria-label="Diễn giải" value={f.memo} onChange={(e) => setF({ ...f, memo: e.target.value })} />
      </div>
      <h3 className="u-m-10-0-4 u-fs-3">Thành phẩm (không bắt buộc)</h3>
      <OutputsGrid rows={outs} setRows={(r) => reset(() => setOuts(r))} result={pv?.outputs} />
      {pv && <table className="grid compact u-mt-10"><tbody>
        {pv.lines.map((l) => <tr key={l.account}><td>Chi phí TK {l.account}</td><td className="num">{moneyZ(l.amount)}</td></tr>)}
        <tr><td>Chi phí kỳ này</td><td className="num">{moneyZ(pv.pool)}</td></tr>
        <tr><td>Dở dang trước khi kết chuyển (gồm dở dang đầu kỳ)</td><td className="num">{moneyZ(pv.wip_balance)}</td></tr>
        <tr><td><b>Giá thành hoàn thành</b></td><td className="num"><b>{moneyZ(pv.finished)}</b></td></tr>
        {pv.unit_cost ? <tr><td>Giá thành đơn vị</td><td className="num">{moneyZ(pv.unit_cost)}</td></tr> : null}
      </tbody></table>}
      {pv && <PostingPreview path="/jobcost/runs" body={draft()} />}
      <p className="muted small">Giá thành hoàn thành chia cho thành phẩm theo số lượng nhân hệ số. Thành phẩm có kho nhập thì lập phiếu nhập kho Nợ TK kho của mặt hàng, Có TK dở dang; phần còn lại chuyển sang TK nhận giá thành.</p>
    </Modal>
  );
}

function OrderDialog({ order, onClose, onSaved }: { order: ProdOrder | null; onClose: () => void; onSaved: () => void }) {
  const { bump } = useApp();
  const [o, setO] = useState(order);
  const [f, setF] = useState<OrderForm>(() => ({ code: o?.code ?? "", name: o?.name ?? "", date: o?.date ?? isoToday(), due: o?.due_date ?? "", note: o?.note ?? "" }));
  const [rows, setRows] = useState<OutRow[]>(() => (o ? outputsFromOrder(o) : [blankOut()]));
  const [err, setErr] = useState("");
  const [ok, setOk] = useState("");
  const [cost, setCost] = useState(false);
  const ro = !!o && o.status !== "open";
  const done = (r: ProdOrder, t: string) => { setO(r); setOk(t); setErr(""); onSaved(); bump(); };
  const save = async () => {
    const b = buildOrder(f, rows, !o);
    if (b.error) return setErr(b.error);
    try {
      const r = o ? await api.put<ProdOrder>(`/production-orders/${o.id}`, b.body) : await api.post<ProdOrder>("/production-orders", b.body, uid());
      done(r, o ? "Đã cất lệnh." : `Đã lập lệnh ${r.code}. Khi xuất kho cho lệnh, chọn lệnh này ở ô Lệnh sản xuất của phiếu xuất.`);
    } catch (e) { setErr(errText(e)); }
  };
  const status = async (s: string, label: string) => {
    if (!o) return;
    if (s === "cancelled" && !(await askConfirm("Hủy lệnh sản xuất", `Hủy lệnh ${o.code}? Đối tượng THCP của lệnh sẽ ngừng theo dõi.`, { ok: "Hủy lệnh", danger: true }))) return;
    try { done(await api.put<ProdOrder>(`/production-orders/${o.id}/status`, { status: s }), label); } catch (e) { setErr(errText(e)); }
  };
  return (
    <Modal wide title={o ? `Lệnh sản xuất ${o.code}` : "Lập lệnh sản xuất"} onClose={onClose} footer={<>
      {o?.status === "open" && <button className="btn ghost danger" onClick={() => void status("cancelled", "Đã hủy lệnh.")}>Hủy lệnh</button>}
      {o && o.status !== "open" && <button className="btn ghost" onClick={() => void status("open", "Đã mở lại lệnh.")}>Mở lại</button>}
      <div className="spacer" /><button className="btn ghost" onClick={onClose}>Đóng</button>
      {o && o.status !== "cancelled" && <button className="btn" onClick={() => setCost(true)}>Tính giá thành</button>}
      {o?.status === "open" && <button className="btn" onClick={() => void status("done", "Đã chuyển lệnh sang Đã hoàn thành.")}>Hoàn thành</button>}
      {!ro && <button className="btn primary" onClick={() => void save()}>Cất</button>}</>}>
      {err && <div className="alert err" role="alert">{err}</div>}
      {ok && <div className="alert ok">{ok}</div>}
      {o && <div className="balstrip">
        <span>Trạng thái: <b>{ORDER_STATUS[o.status] ?? o.status}</b></span>
        <span>Dở dang đầu kỳ: <b>{moneyZ(o.opening_wip)}</b></span>
        <span>Chi phí đã tập hợp: <b>{moneyZ(o.cost)}</b></span>
        <span>Giá thành đã kết chuyển: <b>{moneyZ(o.finished)}</b> ({o.runs} lần tính)</span>
      </div>}
      <div className="form2">
        <label>Số lệnh (*)</label><input aria-label="Số lệnh" disabled={!!o} value={f.code} placeholder="VD: LSX001" onChange={(e) => setF({ ...f, code: e.target.value })} />
        <label>Diễn giải (*)</label><input aria-label="Diễn giải lệnh" disabled={ro} value={f.name} onChange={(e) => setF({ ...f, name: e.target.value })} />
        <label>Ngày lệnh</label><DateInput aria-label="Ngày lệnh" disabled={ro} value={f.date} onChange={(e) => setF({ ...f, date: e.target.value })} />
        <label>Dự kiến hoàn thành</label><DateInput aria-label="Ngày dự kiến hoàn thành" disabled={ro} value={f.due} onChange={(e) => setF({ ...f, due: e.target.value })} />
        <label>Ghi chú</label><input aria-label="Ghi chú lệnh" disabled={ro} value={f.note} onChange={(e) => setF({ ...f, note: e.target.value })} />
      </div>
      <h3 className="u-m-10-0-4 u-fs-3">Thành phẩm cần sản xuất</h3>
      {ro ? <table className="grid compact"><thead><tr><th>Thành phẩm</th><th className="num">Số lượng</th><th className="num">Hệ số</th><th>Kho nhập</th></tr></thead>
        <tbody>{o!.lines.map((l) => <tr key={l.item}><td>{l.item} {l.item_name}</td><td className="num">{qtyShow(l.qty)}</td><td className="num">{l.coef ? qtyShow(l.coef) : "1"}</td><td>{l.warehouse}</td></tr>)}</tbody></table>
        : <OutputsGrid rows={rows} setRows={setRows} />}
      <p className="muted small">Lệnh sản xuất là một đối tượng tập hợp chi phí cùng mã. Chi phí nguyên vật liệu gắn lệnh qua phiếu xuất kho, chi phí nhân công và sản xuất chung gắn lệnh ở tab Thống kê của chứng từ. Tính giá thành chia giá thành cho thành phẩm theo số lượng nhân hệ số và nhập kho thành phẩm có kho nhập.</p>
      {cost && o && <JobRunDialog kind="cost_object" code={o.code} name={o.name} date={o.due_date && o.due_date < isoToday() ? o.due_date : isoToday()} outputs={outputsFromOrder(o)}
        onClose={() => setCost(false)} onDone={(t) => { setCost(false); setOk(t); onSaved(); bump(); void api.get<ProdOrder>(`/production-orders/${o.id}`).then(setO, () => undefined); }} />}
    </Modal>
  );
}

export function ProductionOrdersScreen() {
  const [st, setSt] = useState("open");
  const [edit, setEdit] = useState<ProdOrder | "new" | null>(null);
  const list = useLoad(() => api.get<ProdOrder[]>("/production-orders", st ? { status: st } : {}), [st]);
  const cols: Col<ProdOrder>[] = [
    { key: "c", title: "Số lệnh", width: 110, render: (o) => o.code },
    { key: "d", title: "Ngày", width: 95, render: (o) => dmy(o.date) },
    { key: "n", title: "Diễn giải", render: (o) => o.name },
    { key: "l", title: "Thành phẩm", render: (o) => o.lines.map((l) => `${l.item} ${qtyShow(l.qty)}`).join(", ") },
    { key: "h", title: "Dự kiến xong", width: 105, render: (o) => (o.due_date ? dmy(o.due_date) : "") },
    { key: "w", title: "Dở dang đầu kỳ", width: 120, align: "right", render: (o) => moneyZ(o.opening_wip), sum: (o) => o.opening_wip },
    { key: "p", title: "Chi phí", width: 120, align: "right", render: (o) => moneyZ(o.cost), sum: (o) => o.cost },
    { key: "f", title: "Giá thành đã kết chuyển", width: 150, align: "right", render: (o) => moneyZ(o.finished), sum: (o) => o.finished },
    { key: "s", title: "Trạng thái", width: 120, render: (o) => ORDER_STATUS[o.status] ?? o.status },
  ];
  return (
    <div className="listpage">
      <div className="toolbar">
        <b>Lệnh sản xuất</b>
        <select aria-label="Lọc trạng thái lệnh" value={st} onChange={(e) => setSt(e.target.value)}><option value="">Tất cả</option>{Object.entries(ORDER_STATUS).map(([v, l]) => <option key={v} value={v}>{l}</option>)}</select>
        <div className="spacer" /><button className="btn primary" onClick={() => setEdit("new")}><Icon name="plus" size={15} /> Lập lệnh</button>
      </div>
      <DataTable cols={cols} rows={list.data ?? []} rowKey={(o) => String(o.id)} onOpen={setEdit} loading={list.loading} error={list.error} sumLabel="Cộng" empty="Chưa có lệnh sản xuất nào ở trạng thái này." />
      {edit && <OrderDialog order={edit === "new" ? null : edit} onClose={() => setEdit(null)} onSaved={list.reload} />}
    </div>
  );
}

interface DimLite { id: string; kind: string; code: string; name: string; active: boolean }

export function OpeningWipScreen({ canEdit }: { canEdit: boolean }) {
  const { bump } = useApp();
  const dims = useLoad(() => api.get<DimLite[]>("/dimensions").catch(() => [] as DimLite[]), []).data ?? [];
  const [rows, setRows] = useState<WipRow[] | null>(null);
  const [checks, setChecks] = useState<WipView["checks"]>([]);
  const [msg, setMsg] = useState<{ ok: boolean; t: string } | null>(null);
  const load = useLoad(() => api.get<WipView>("/opening/wip").then((v) => { setRows(v.lines.map((l) => ({ ...l, k: uid() }))); setChecks(v.checks); return v; }), []);
  const blank = (): WipRow => ({ k: uid(), kind: "cost_object", code: "", account: "154", material: 0, labor: 0, machine: 0, overhead: 0 });
  const rs = rows ?? [];
  const set = (k: string, p: Partial<WipRow>) => setRows(rs.map((r) => (r.k === k ? { ...r, ...p } : r)));
  const pick = (kind: string) => dims.filter((d) => d.kind === kind && d.active).map((d) => ({ value: d.code, code: d.code, name: d.name }));
  const tot = (r: WipRow) => r.material + r.labor + r.machine + r.overhead;
  const save = async () => {
    const b = buildWip(rs);
    if (b.error) return setMsg({ ok: false, t: b.error });
    let reason: string | null = null;
    if (load.data?.lines.length && !rs.some((r) => tot(r) > 0)) {
      reason = await askReason("Xóa chi phí dở dang đầu kỳ", "Toàn bộ chi phí dở dang đầu kỳ theo đối tượng sẽ bị xóa. Lý do xóa");
      if (!reason) return;
    }
    try { const v = await api.put<WipView>("/opening/wip", reason ? { ...b.body, reason } : b.body); setRows(v.lines.map((l) => ({ ...l, k: uid() }))); setChecks(v.checks); bump(); setMsg({ ok: true, t: "Đã ghi chi phí dở dang đầu kỳ." }); } catch (e) { setMsg({ ok: false, t: errText(e) }); }
  };
  const money = (r: WipRow, f: "material" | "labor" | "machine" | "overhead", label: string) => (
    <td><input className="num" aria-label={`${label} ${r.code}`} disabled={!canEdit} value={r[f] ? moneyZ(r[f]) : ""} onChange={(e) => set(r.k, { [f]: parseMoney(e.target.value) })} /></td>
  );
  if (load.error) return <div className="alert err">{load.error}</div>;
  return (
    <div className="listpage">
      {msg && <div className={`alert ${msg.ok ? "ok" : "err"}`}>{msg.t}</div>}
      <table className="grid edit" style={{ margin: "0 12px", width: "calc(100% - 24px)" }}>
        <thead><tr><th className="u-w-190">Loại đối tượng</th><th>Đối tượng</th><th className="u-w-80">TK dở dang</th><th className="u-w-120">NVL trực tiếp</th><th className="u-w-120">Nhân công</th><th className="u-w-120">Máy thi công</th><th className="u-w-120">Sản xuất chung</th><th className="u-w-120">Cộng</th><th className="u-w-36" /></tr></thead>
        <tbody>
          {rs.map((r) => (
            <tr key={r.k}>
              <td><select aria-label="Loại đối tượng" disabled={!canEdit} value={r.kind} onChange={(e) => set(r.k, { kind: e.target.value, code: "" })}>{Object.entries(WIP_KIND).map(([v, l]) => <option key={v} value={v}>{l}</option>)}</select></td>
              <td><Picker items={pick(r.kind)} value={r.code} placeholder="Chọn đối tượng" onChange={(v) => set(r.k, { code: v })} /></td>
              <td><input aria-label={`TK dở dang ${r.code}`} disabled={!canEdit} value={r.account} onChange={(e) => set(r.k, { account: e.target.value.trim() })} /></td>
              {money(r, "material", "NVL trực tiếp")}{money(r, "labor", "Nhân công")}{money(r, "machine", "Máy thi công")}{money(r, "overhead", "Sản xuất chung")}
              <td className="num">{moneyZ(tot(r))}</td>
              <td>{canEdit && <button className="iconbtn small" aria-label="Xóa dòng" title="Xóa dòng" onClick={() => setRows(rs.filter((x) => x.k !== r.k))}><Icon name="trash" size={14} /></button>}</td>
            </tr>
          ))}
          {rows && rs.length === 0 && <tr className="emptyrow"><td colSpan={9}>Chưa có chi phí dở dang đầu kỳ theo đối tượng.</td></tr>}
        </tbody>
        <tfoot><tr><td colSpan={7}>Cộng</td><td className="num">{moneyZ(rs.reduce((s, r) => s + tot(r), 0))}</td><td /></tr></tfoot>
      </table>
      {canEdit && <div className="toolbar"><button className="btn ghost small" onClick={() => setRows([...rs, blank()])}><Icon name="plus" size={14} /> Thêm dòng</button><div className="spacer" /><Act note={<>Chi phí dở dang đầu kỳ theo đối tượng: <b>{moneyZ(rs.reduce((s, r) => s + tot(r), 0))}</b></>}><button className="btn primary" onClick={() => void save()}>Ghi dở dang đầu kỳ</button></Act></div>}
      {checks.length > 0 && <div className="balstrip">{checks.map((c) => (
        <span key={c.account} className={c.detail === c.opening ? "okc" : "errc"}>TK {c.account}: chi tiết <b>{moneyZ(c.detail)}</b>, số dư đầu kỳ <b>{moneyZ(c.opening)}</b>{c.detail !== c.opening ? `, lệch ${moneyZ(c.detail - c.opening)}` : ", khớp"}</span>
      ))}</div>}
      <p className="muted small u-m-4-12">Số dư đầu kỳ của TK 154 nhập ở tab Tài khoản; tab này chia số dư đó cho từng lệnh sản xuất, công trình, hợp đồng để tính giá thành theo đối tượng. Đối tượng đã tính giá thành thì không sửa được dở dang đầu kỳ.</p>
    </div>
  );
}
