import { modern } from "../skin";
import { MonthInput } from "../components/MonthInput";
import { Act } from "../components/Act";
import { SCREENS } from "../screens";
import { useAccWarn } from "../accwarn";
import { BackBar, CellLink, useDrillTo } from "../components/Drill";
import { useReportParams } from "../drill";
import { vnoCell } from "./Books";
import { CostAccounts, NO_ACC } from "../components/CostAccounts";
import { PostingPreview } from "../components/PostingPreview";
import { confirmPairs } from "../pairs";
import { DateInput } from "../components/DateInput";
import { useMemo, useState } from "react";
import { api, errText } from "../api";
import { askConfirm, askReason } from "../components/Ask";
import { DataTable, type Col } from "../components/DataTable";
import { FoldNote } from "../components/FoldNote";
import { Icon } from "../components/Icons";
import { Modal } from "../components/Modal";
import { Picker } from "../components/Picker";
import { qtyShow, qtyToApi, useStockCatalog } from "../components/TradeForm";
import { dmy, isoToday, moneyZ, parseMoney, uid } from "../format";
import { useApp, useLoad } from "../store";
import type { DimValue } from "./Catalog";
import { Page, type P } from "./Modules";
import { S37Screen } from "./S37";
import { JobRunDialog, ProductionOrdersScreen } from "./Production";
import { OverheadScreen } from "./Overhead";
import { StageCostScreen } from "./StageCost";

const Msg = ({ m }: { m: { ok: boolean; t: string } | null }) => (m ? <div className={`alert ${m.ok ? "ok" : "err"}`}>{m.t}</div> : null);
const lastMonth = () => { const d = new Date(); d.setDate(0); return d.toISOString().slice(0, 7); };
const ST: Record<string, string> = { posted: "Đã ghi sổ", cancelled: "Đã hủy", preview: "Xem trước", draft: "Nháp", completed: "Hoàn thành", open: "Đang làm" };

interface PLine { account: string; amount: number }
interface POut { code: string; coef: string; qty: string; warehouse?: string | null; total: number; unit: number }
export interface ProdCost { id: number; month: string; status: string; pool: number; wip_balance: number; wip_close: number; finished: number; total_cost: number; lines: PLine[]; outputs: POut[]; voucher_no?: string | null; acct_wip: string; acct_finished: string; warnings?: string[] }
export interface OutRow { k: string; code: string; qty: string; coef: string; warehouse: string }

export type ProdMethod = "simple" | "coef" | "ratio";
export const PROD_METHOD: Record<ProdMethod, string> = { simple: "Giản đơn", coef: "Hệ số", ratio: "Tỷ lệ" };

export function wipEstimate(x: { opening: number; nvl: number; others: number; qDone: number; qWip: number; pct: number; method: "nvl" | "equiv" }): number {
  if (!(x.qWip > 0) || !(x.qDone + x.qWip > 0)) return 0;
  const nvlPart = ((x.opening + x.nvl) * x.qWip) / (x.qDone + x.qWip);
  if (x.method === "nvl") return Math.max(0, Math.round(nvlPart));
  const eq = (x.qWip * Math.min(Math.max(x.pct, 0), 100)) / 100;
  const other = x.qDone + eq > 0 ? (x.others * eq) / (x.qDone + eq) : 0;
  return Math.max(0, Math.round(nvlPart + other));
}

export function buildProdCost(month: string, wipClose: number, outs: OutRow[], method: ProdMethod = "coef"): { body?: object; error?: string } {
  if (!/^\d{4}-\d{2}$/.test(month)) return { error: "Chọn tháng tính giá thành." };
  if (wipClose < 0) return { error: "Dở dang cuối kỳ không được âm." };
  const ls = outs.filter((o) => o.code || o.qty);
  if (!ls.length) return { error: "Cần ít nhất một thành phẩm." };
  const seen = new Set<string>();
  for (const [i, o] of ls.entries()) {
    if (!o.code) return { error: `Dòng ${i + 1}: chọn thành phẩm.` };
    if (seen.has(o.code)) return { error: `Thành phẩm ${o.code} bị lặp.` };
    seen.add(o.code);
    if (!(Number(qtyToApi(o.qty)) > 0)) return { error: `Dòng ${i + 1}: số lượng hoàn thành phải lớn hơn 0.` };
    if (method === "ratio" && !o.coef) return { error: `Dòng ${i + 1}: nhập giá thành kế hoạch đơn vị (phương pháp tỷ lệ).` };
    if (method !== "simple" && o.coef && !(Number(qtyToApi(o.coef)) > 0)) return { error: `Dòng ${i + 1}: ${method === "ratio" ? "giá thành kế hoạch" : "hệ số"} phải lớn hơn 0.` };
  }
  return { body: { month, wip_close: wipClose, outputs: ls.map((o) => ({ code: o.code, qty: qtyToApi(o.qty), coef: method !== "simple" && o.coef ? qtyToApi(o.coef) : null, warehouse: o.warehouse || null })) } };
}

export function ProdCostScreen() {
  const { bump } = useApp();
  const { items, warehouses } = useStockCatalog();
  const itemPick = useMemo(() => items.map((i) => ({ value: i.code, code: i.code, name: i.name })), [items]);
  const [month, setMonth] = useState(lastMonth());
  const [wip, setWip] = useState(0);
  const [outs, setOuts] = useState<OutRow[]>([{ k: uid(), code: "", qty: "", coef: "", warehouse: "" }]);
  const [pv, setPv] = useState<ProdCost | null>(null);
  const [msg, setMsg] = useState<{ ok: boolean; t: string } | null>(null);
  const [method, setMethod] = useState<ProdMethod>("simple");
  const [wipBase, setWipBase] = useState<ProdCost | null>(null);
  const [acc, setAcc] = useState(NO_ACC);
  const build = (w: number) => { const b = buildProdCost(month, w, outs, method); return b.body ? { body: { ...b.body, acct_wip: acc.wip || null, acct_finished: acc.fin || null } } : b; };
  const year = Number(month.slice(0, 4));
  const runs = useLoad(() => api.get<ProdCost[]>("/prodcost/runs", { year }), [year]);
  const qOf = (o: OutRow) => Number(qtyToApi(o.qty)) || 0;
  const qDone = outs.reduce((sum, o) => sum + qOf(o) * (method === "coef" && o.coef ? Number(qtyToApi(o.coef)) || 1 : 1), 0);
  const planTotal = method === "ratio" ? outs.reduce((sum, o) => sum + qOf(o) * (Number(qtyToApi(o.coef)) || 0), 0) : 0;
  const openWip = async () => {
    const b = build(0);
    if (b.error) return setMsg({ ok: false, t: b.error });
    try { setWipBase(await api.post<ProdCost>("/prodcost/preview", b.body)); } catch (e) { setMsg({ ok: false, t: errText(e) }); }
  };
  const setOut = (k: string, p: Partial<OutRow>) => { setOuts(outs.map((o) => (o.k === k ? { ...o, ...p } : o))); setPv(null); };
  const go = async (post: boolean) => {
    const b = build(wip);
    if (b.error) return setMsg({ ok: false, t: b.error });
    setMsg(null);
    try {
      if (!post) { setPv(await api.post<ProdCost>("/prodcost/preview", b.body)); return; }
      if (!(await askConfirm("Ghi sổ giá thành", `Kết chuyển chi phí và nhập kho thành phẩm tháng ${month}?`))) return;
      if (!(await confirmPairs("POST", "/prodcost/runs", b.body))) return;
      const r = await api.post<ProdCost>("/prodcost/runs", b.body, uid());
      setPv(null); runs.reload(); bump();
      setMsg({ ok: true, t: `Đã ghi sổ giá thành tháng ${r.month}${r.voucher_no ? `, chứng từ ${r.voucher_no}` : ""}.` });
    } catch (e) { setMsg({ ok: false, t: errText(e) }); }
  };
  const cancel = async (r: ProdCost) => {
    const reason = await askReason(`Hủy giá thành tháng ${r.month}`, "Phiếu nhập kho thành phẩm và bút toán kết chuyển sẽ bị hủy. Lý do hủy");
    if (!reason) return;
    try { await api.post(`/prodcost/runs/${r.id}/cancel`, { reason }); runs.reload(); bump(); setMsg({ ok: true, t: `Đã hủy giá thành tháng ${r.month}.` }); } catch (e) { setMsg({ ok: false, t: errText(e) }); }
  };
  const rcols: Col<ProdCost>[] = [
    { key: "m", title: "Tháng", width: 90, render: (r) => r.month },
    { key: "p", title: "Chi phí phát sinh", width: 140, align: "right", render: (r) => moneyZ(r.pool) },
    { key: "w", title: "Dở dang cuối kỳ", width: 130, align: "right", render: (r) => moneyZ(r.wip_close) },
    { key: "f", title: "Giá thành hoàn thành", width: 150, align: "right", render: (r) => moneyZ(r.finished) },
    { key: "o", title: "Thành phẩm", render: (r) => r.outputs.map((o) => `${o.code} ${qtyShow(o.qty)}`).join(", ") },
    { key: "v", title: "Chứng từ", width: 120, render: (r) => vnoCell(r), text: (r) => r.voucher_no ?? "" },
    { key: "s", title: "Trạng thái", width: 100, render: (r) => ST[r.status] ?? r.status },
    { key: "x", title: "", width: 60, render: (r) => (r.status === "posted" ? <button className="btn ghost small" onClick={() => void cancel(r)}>Hủy</button> : null) },
  ];
  return (
    <div className="listpage">
      <Msg m={msg} />
      <div className="toolbar">
        <label>Tháng</label><MonthInput value={month} onChange={(e) => { setMonth(e.target.value); setPv(null); }} />
        <label>Phương pháp</label>
        <select aria-label="Phương pháp tính giá thành" value={method} onChange={(e) => { const m = e.target.value as ProdMethod; setMethod(m); setOuts(outs.map((o) => ({ ...o, coef: "" }))); setPv(null); }}>
          {(Object.keys(PROD_METHOD) as ProdMethod[]).map((m) => <option key={m} value={m}>{PROD_METHOD[m]}</option>)}
        </select>
        <label>Dở dang cuối kỳ</label><input className="num u-w-140" value={wip ? moneyZ(wip) : ""} placeholder="0" onChange={(e) => { setWip(parseMoney(e.target.value)); setPv(null); }} />
        <button className="btn ghost small" onClick={() => void openWip()}>Đánh giá dở dang</button>
        <div className="spacer" />
        <Act note={pv ? `Kết chuyển chi phí và nhập kho thành phẩm tháng ${month.split("-").reverse().join("/")}` : "Tính thử, xem kết quả rồi mới ghi sổ"}><button className="btn" onClick={() => void go(false)}>Tính thử</button>
        {pv && <button className="btn primary" onClick={() => void go(true)}>Ghi sổ</button>}</Act>
      </div>
      <table className="grid edit" style={{ margin: "0 12px", width: "calc(100% - 24px)" }}>
        <thead><tr><th>Thành phẩm</th><th className="u-w-120">SL hoàn thành</th>{method !== "simple" && <th className="u-w-130">{method === "ratio" ? "Giá thành kế hoạch đơn vị" : "Hệ số"}</th>}<th className="u-w-180">Kho nhập</th><th className="u-w-120">Giá thành</th><th className="u-w-110">Đơn giá</th><th className="u-w-36" /></tr></thead>
        <tbody>
          {outs.map((o) => { const r = pv?.outputs.find((x) => x.code === o.code); return (
            <tr key={o.k}>
              <td><Picker items={itemPick} value={o.code} onChange={(v) => setOut(o.k, { code: v })} placeholder="Chọn thành phẩm" /></td>
              <td><input className="num" aria-label={`SL hoàn thành ${o.code}`} value={o.qty} onChange={(e) => setOut(o.k, { qty: e.target.value })} /></td>
              {method !== "simple" && <td><input className="num" aria-label={method === "ratio" ? "Giá thành kế hoạch đơn vị" : "Hệ số"} value={o.coef} placeholder={method === "ratio" ? "0" : "1"} onChange={(e) => setOut(o.k, { coef: e.target.value })} /></td>}
              <td><select aria-label={`Kho nhập ${o.code}`} value={o.warehouse} onChange={(e) => setOut(o.k, { warehouse: e.target.value })}><option value="">Kho mặc định</option>{warehouses.map((w) => <option key={w.code} value={w.code}>{w.code} {w.name}</option>)}</select></td>
              <td className="num">{r ? moneyZ(r.total) : ""}</td><td className="num">{r ? moneyZ(r.unit) : ""}</td>
              <td><button className="iconbtn small" aria-label="Xóa dòng" title="Xóa dòng" onClick={() => setOuts(outs.length > 1 ? outs.filter((x) => x.k !== o.k) : outs)}><Icon name="trash" size={14} /></button></td>
            </tr>); })}
        </tbody>
      </table>
      <div className="toolbar"><button className="btn ghost small" onClick={() => setOuts([...outs, { k: uid(), code: "", qty: "", coef: "", warehouse: "" }])}><Icon name="plus" size={14} /> Thêm thành phẩm</button><div className="spacer" /><CostAccounts value={acc} onChange={(v) => { setAcc(v); setPv(null); }} /></div>
      {pv?.warnings?.map((w) => <div key={w} className="alert warn">{w}</div>)}
      {pv && <div className="balstrip">
        <span>Chi phí phát sinh: <b>{moneyZ(pv.pool)}</b> ({pv.lines.map((l) => `${l.account}: ${moneyZ(l.amount)}`).join("; ")})</span>
        <span>Dở dang đầu và trong kỳ trên TK {pv.acct_wip}: <b>{moneyZ(pv.wip_balance)}</b></span>
        <span>Giá thành hoàn thành: <b>{moneyZ(pv.finished)}</b> chuyển sang TK {pv.acct_finished}</span>
        {method === "ratio" && planTotal > 0 && <span>Giá thành kế hoạch: <b>{moneyZ(Math.round(planTotal))}</b>, tỷ lệ thực tế trên kế hoạch: <b>{(pv.finished / planTotal * 100).toFixed(2).replace(".", ",")}%</b></span>}
      </div>}
      {pv && <div className="u-m-0-12"><PostingPreview path="/prodcost/runs" body={build(wip).body ?? "nhập đủ thành phẩm."} /></div>}
      {wipBase && <WipDialog base={wipBase} qDone={qDone} onClose={() => setWipBase(null)} onPick={(n) => { setWip(n); setPv(null); setWipBase(null); }} />}
      <p className="muted u-m-4-12">Giản đơn: giá thành chia theo số lượng. Hệ số: nhập hệ số quy đổi cho từng thành phẩm. Tỷ lệ: nhập giá thành kế hoạch đơn vị, giá thành thực tế bằng kế hoạch nhân tỷ lệ chung của cả nhóm. Chi phí 621, 622, 627 trong tháng được kết chuyển vào TK dở dang rồi phân bổ theo sản lượng quy đổi.</p>
      <DataTable cols={rcols} rows={runs.data ?? []} rowKey={(r) => String(r.id)} loading={runs.loading} error={runs.error} empty={`Chưa tính giá thành tháng nào năm ${year}.`} />
    </div>
  );
}

function WipDialog({ base, qDone, onClose, onPick }: { base: ProdCost; qDone: number; onClose: () => void; onPick: (n: number) => void }) {
  const [m, setM] = useState<"nvl" | "equiv">("nvl");
  const [qWip, setQWip] = useState("");
  const [pct, setPct] = useState("50");
  const nvl = base.lines.filter((l) => l.account.startsWith("621")).reduce((s, l) => s + l.amount, 0);
  const v = wipEstimate({ opening: base.wip_balance, nvl, others: base.pool - nvl, qDone, qWip: Number(qtyToApi(qWip)) || 0, pct: Number(qtyToApi(pct)) || 0, method: m });
  return (
    <Modal title="Đánh giá sản phẩm dở dang cuối kỳ" onClose={onClose} footer={<><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" disabled={!(Number(qtyToApi(qWip)) > 0)} onClick={() => onPick(v)}>Dùng số này</button></>}>
      <div className="form2">
        <label>Phương pháp</label>
        <select value={m} onChange={(e) => setM(e.target.value as "nvl" | "equiv")}><option value="nvl">Theo chi phí NVL trực tiếp</option><option value="equiv">Theo sản lượng ước tính tương đương</option></select>
        <label>SL dở dang cuối kỳ</label><input className="num" aria-label="Số lượng dở dang cuối kỳ" value={qWip} onChange={(e) => setQWip(e.target.value)} />
        {m === "equiv" && <><label>% hoàn thành</label><input className="num" aria-label="Phần trăm hoàn thành" value={pct} onChange={(e) => setPct(e.target.value)} /></>}
      </div>
      <div className="balstrip">
        <span>Dở dang đầu kỳ: <b>{moneyZ(base.wip_balance)}</b></span><span>NVL trực tiếp (621) trong kỳ: <b>{moneyZ(nvl)}</b></span>
        <span>Chi phí khác trong kỳ: <b>{moneyZ(base.pool - nvl)}</b></span><span>SL hoàn thành (quy đổi): <b>{String(qDone).replace(".", ",")}</b></span>
        <span>Dở dang cuối kỳ: <b>{moneyZ(v)}</b></span>
      </div>
      <p className="muted small">Dở dang đầu kỳ được coi là chi phí NVL. NVL bỏ vào ngay từ đầu quy trình sản xuất. Kế toán xem lại số trước khi ghi sổ.</p>
    </Modal>
  );
}

interface JobRow { code: string; name: string; active: boolean; material: number; labor: number; machine: number; overhead: number; direct_wip: number; total_cost: number; finished: number; wip_balance: number; revenue: number; margin: number; order_no?: string | null }
interface JobRun { id: number; kind: string; code: string; name: string; date: string; status: string; pool: number; wip_balance: number; wip_close: number; finished: number; unit_cost?: number | null; qty: string; voucher_no?: string | null; lines: PLine[] }
export const JOB_KINDS = [["project", "Công trình, vụ việc"], ["contract", "Hợp đồng, đơn hàng"], ["cost_object", "Đối tượng THCP, lệnh sản xuất"]] as const;

export function JobCostScreen() {
  const { bump } = useApp();
  const [p, setP] = useReportParams("jobcost");
  const kind = JOB_KINDS.some(([k]) => k === p.kind) ? p.kind : "project", to = p.to || isoToday();
  const setKind = (v: string) => setP({ kind: v }), setTo = (v: string) => v && setP({ to: v });
  const lines = useDrillTo("Giá thành công trình, hợp đồng")("reports", "lines");
  const open = (r: JobRow, account: string, name: string, value: number, more: Record<string, string> = {}) => lines && !!value && (() => lines(
    { account, [kind]: r.code, from: "2000-01-01", to, rk: "custom", turnover: "1", incurred: "1", ...more }, { name: `${name} của ${r.code}`, value }));
  const openCost = (r: JobRow) => open(r, "621,622,623,627,154", "Tổng chi phí", r.total_cost);
  const [run, setRun] = useState<JobRow | null>(null);
  const [msg, setMsg] = useState<{ ok: boolean; t: string } | null>(null);
  const sum = useLoad(() => api.get<{ rows: JobRow[] }>("/jobcost/summary", { kind, to }), [kind, to]);
  const runs = useLoad(() => api.get<JobRun[]>("/jobcost/runs", { kind }), [kind]);
  const cancel = async (r: JobRun) => {
    const reason = await askReason(`Hủy lần tính ${r.code}`, "Bút toán kết chuyển giá thành sẽ bị hủy. Lý do hủy");
    if (!reason) return;
    try { await api.post(`/jobcost/runs/${r.id}/cancel`, { reason }); runs.reload(); sum.reload(); bump(); setMsg({ ok: true, t: `Đã hủy lần tính ${r.code}.` }); } catch (e) { setMsg({ ok: false, t: errText(e) }); }
  };
  const cols: Col<JobRow>[] = [
    { key: "c", title: "Mã", width: 100, render: (r) => r.code },
    { key: "n", title: "Tên", render: (r) => r.name + (r.order_no ? ` (${r.order_no})` : "") },
    { key: "m", title: "NVL trực tiếp", width: 115, align: "right", render: (r) => <CellLink open={open(r, "621", "NVL trực tiếp", r.material)}>{moneyZ(r.material)}</CellLink>, text: (r) => moneyZ(r.material), sum: (r) => r.material },
    { key: "l", title: "Nhân công", width: 110, align: "right", render: (r) => <CellLink open={open(r, "622", "Nhân công", r.labor)}>{moneyZ(r.labor)}</CellLink>, text: (r) => moneyZ(r.labor), sum: (r) => r.labor },
    { key: "y", title: "Máy thi công", width: 110, align: "right", render: (r) => <CellLink open={open(r, "623", "Máy thi công", r.machine)}>{moneyZ(r.machine)}</CellLink>, text: (r) => moneyZ(r.machine), sum: (r) => r.machine },
    { key: "o", title: "Chi phí chung", width: 110, align: "right", render: (r) => <CellLink open={open(r, "627", "Chi phí chung", r.overhead)}>{moneyZ(r.overhead)}</CellLink>, text: (r) => moneyZ(r.overhead), sum: (r) => r.overhead },
    { key: "t", title: "Tổng chi phí", width: 120, align: "right", render: (r) => <CellLink open={openCost(r)}>{moneyZ(r.total_cost)}</CellLink>, text: (r) => moneyZ(r.total_cost), sum: (r) => r.total_cost },
    { key: "f", title: "Đã kết chuyển", width: 120, align: "right", render: (r) => moneyZ(r.finished), sum: (r) => r.finished },
    { key: "w", title: "Dở dang", width: 110, align: "right", render: (r) => <CellLink open={open(r, "154", "Dở dang", r.wip_balance, { incurred: "" })}>{moneyZ(r.wip_balance)}</CellLink>, text: (r) => moneyZ(r.wip_balance), sum: (r) => r.wip_balance },
    { key: "r", title: "Doanh thu", width: 115, align: "right", render: (r) => <CellLink open={open(r, "511,512", "Doanh thu", r.revenue, { side: "credit" })}>{moneyZ(r.revenue)}</CellLink>, text: (r) => moneyZ(r.revenue), sum: (r) => r.revenue },
    { key: "g", title: "Lãi lỗ", width: 110, align: "right", render: (r) => <span className={r.margin < 0 ? "bad" : ""}>{moneyZ(r.margin)}</span>, sum: (r) => r.margin },
    { key: "x", title: "", width: 110, noExport: true, noSort: true, render: (r) => <button className="btn small" title="Tính giá thành và kết chuyển đến ngày đang chọn" onClick={() => setRun(r)}>Tính giá thành</button>, text: () => "" },
  ];
  const rcols: Col<JobRun>[] = [
    { key: "d", title: "Ngày chốt", width: 100, render: (r) => dmy(r.date) },
    { key: "c", title: "Đối tượng", render: (r) => `${r.code} ${r.name}` },
    { key: "p", title: "Chi phí kỳ này", width: 130, align: "right", render: (r) => moneyZ(r.pool) },
    { key: "f", title: "Giá thành hoàn thành", width: 150, align: "right", render: (r) => moneyZ(r.finished) },
    { key: "u", title: "Đơn giá", width: 110, align: "right", render: (r) => (r.unit_cost ? moneyZ(r.unit_cost) : "") },
    { key: "v", title: "Chứng từ", width: 120, render: (r) => vnoCell(r), text: (r) => r.voucher_no ?? "" },
    { key: "s", title: "Trạng thái", width: 100, render: (r) => ST[r.status] ?? r.status },
    { key: "x", title: "", width: 60, render: (r) => (r.status === "posted" ? <button className="btn ghost small" onClick={() => void cancel(r)}>Hủy</button> : null) },
  ];
  return (
    <div className="listpage">
      <Msg m={msg} />
      <BackBar />
      <div className="toolbar">
        <select aria-label="Loại đối tượng tính giá thành" value={kind} onChange={(e) => setKind(e.target.value)}>{JOB_KINDS.map(([v, l]) => <option key={v} value={v}>{l}</option>)}</select>
        <label>Đến ngày</label><DateInput value={to} onChange={(e) => setTo(e.target.value)} />
        <div className="spacer" />{!modern() && <span className="muted">Nhấp đúp một dòng để xem các chứng từ chi phí. Bấm Tính giá thành để tính và kết chuyển.</span>}
      </div>
      {modern() && <p className="muted small u-m-4-12">Nhấp đúp một dòng để xem các chứng từ chi phí. Bấm Tính giá thành để tính và kết chuyển.</p>}
      <DataTable cols={cols} rows={sum.data?.rows ?? []} rowKey={(r) => r.code} onOpen={lines && ((r) => (openCost(r) || undefined)?.())} openCol="c" canOpen={(r) => !!r.total_cost} openTitle="Xem các chứng từ chi phí" loading={sum.loading} error={sum.error} sumLabel="Cộng" empty="Chưa có chi phí nào gắn công trình hoặc hợp đồng. Gắn mã ở cột khoản mục trên dòng chứng từ 621, 622, 623, 627." />
      <div className="setsec"><h3>Các lần tính giá thành</h3>
        <DataTable cols={rcols} rows={runs.data ?? []} rowKey={(r) => String(r.id)} loading={runs.loading} error={runs.error} empty="Chưa có lần tính nào." />
      </div>
      {run && <JobRunDialog kind={kind} code={run.code} name={run.name} date={to} onClose={() => setRun(null)} onDone={(t) => { setRun(null); setMsg({ ok: true, t }); runs.reload(); sum.reload(); bump(); }} />}
    </div>
  );
}

interface ALine { line_no: number; item: string; item_name: string; warehouse: string; qty: string; unit: string; weight: string; amount?: number | null; role: string }
interface Assembly { id: number; doc_no: string; kind: string; date: string; status: string; memo: string; inputs: ALine[]; outputs: ALine[]; extra_cost: number; total_cost?: number | null; voucher_no?: string | null; completed_date?: string | null; cancel_reason: string }
export interface ARow { k: string; item: string; warehouse: string; qty: string; weight: string }

export function buildAssembly(kind: string, date: string, memo: string, inputs: ARow[], outputs: ARow[], extra: number, extraAcct: string, transit = "", mustPick = false): { body?: object; error?: string } {
  const clean = (rs: ARow[], what: string): { item: string; warehouse: string; qty: string; weight: string | null }[] | string => {
    const ls = rs.filter((r) => r.item || r.qty);
    if (!ls.length) return `Cần ít nhất một dòng ${what}.`;
    for (const [i, r] of ls.entries()) {
      if (!r.item || !r.warehouse) return `${what} dòng ${i + 1}: chọn mã hàng và kho.`;
      if (!(Number(qtyToApi(r.qty)) > 0)) return `${what} dòng ${i + 1}: số lượng phải lớn hơn 0.`;
    }
    return ls.map((r) => ({ item: r.item, warehouse: r.warehouse, qty: qtyToApi(r.qty), weight: r.weight ? qtyToApi(r.weight) : null }));
  };
  const ins = clean(inputs, kind === "assemble" ? "Linh kiện" : "Hàng đem tháo");
  if (typeof ins === "string") return { error: ins };
  const outs = clean(outputs, kind === "assemble" ? "Thành phẩm lắp" : "Linh kiện thu được");
  if (typeof outs === "string") return { error: outs };
  if (extra > 0 && !extraAcct && mustPick) return { error: "Chọn TK đối ứng cho chi phí lắp ráp thêm." };
  return { body: { kind, date, memo, inputs: ins, outputs: outs, extra_cost: extra, extra_account: extra > 0 ? extraAcct || null : null, transit_account: transit || null } };
}

export function AssemblyScreen() {
  const [edit, setEdit] = useState<Assembly | "new" | null>(null);
  const list = useLoad(() => api.get<Assembly[]>("/assemblies"), []);
  const cols: Col<Assembly>[] = [
    { key: "n", title: "Số phiếu", width: 120, render: (a) => a.doc_no },
    { key: "d", title: "Ngày", width: 100, render: (a) => dmy(a.date) },
    { key: "k", title: "Loại", width: 90, render: (a) => (a.kind === "assemble" ? "Lắp ráp" : "Tháo dỡ") },
    { key: "i", title: "Hàng xuất", render: (a) => a.inputs.map((l) => `${l.item} ${qtyShow(l.qty)}`).join(", ") },
    { key: "o", title: "Hàng nhập", render: (a) => a.outputs.map((l) => `${l.item} ${qtyShow(l.qty)}`).join(", ") },
    { key: "c", title: "Giá trị", width: 120, align: "right", render: (a) => (a.total_cost != null ? moneyZ(a.total_cost) : "") },
    { key: "s", title: "Trạng thái", width: 110, render: (a) => ST[a.status] ?? a.status },
  ];
  return (
    <div className="listpage">
      <div className="toolbar"><b>Lệnh lắp ráp, tháo dỡ</b><div className="spacer" /><button className="btn primary" onClick={() => setEdit("new")}><Icon name="plus" size={15} /> Lập lệnh</button></div>
      <DataTable cols={cols} rows={list.data ?? []} rowKey={(a) => String(a.id)} onOpen={setEdit} loading={list.loading} error={list.error} empty="Chưa có lệnh lắp ráp hoặc tháo dỡ." />
      {edit && <AssemblyDialog a={edit === "new" ? null : edit} onClose={() => setEdit(null)} onSaved={list.reload} />}
    </div>
  );
}

function AssemblyDialog({ a: initial, onClose, onSaved }: { a: Assembly | null; onClose: () => void; onSaved: () => void }) {
  const { bump, leafAccounts } = useApp();
  const { items, warehouses } = useStockCatalog();
  const itemPick = useMemo(() => items.filter((i) => (i as { method?: string }).method !== "specific").map((i) => ({ value: i.code, code: i.code, name: i.name })), [items]);
  const accs = useMemo(() => leafAccounts.map((x) => ({ value: x.code, code: x.code, name: x.name })), [leafAccounts]);
  const [a, setA] = useState(initial);
  const toRow = (l: ALine): ARow => ({ k: uid(), item: l.item, warehouse: l.warehouse, qty: qtyShow(l.qty), weight: l.weight && l.weight !== "0" ? qtyShow(l.weight) : "" });
  const blank = (): ARow => ({ k: uid(), item: "", warehouse: warehouses[0]?.code ?? "", qty: "", weight: "" });
  const [f, setF] = useState(() => ({ kind: a?.kind ?? "assemble", date: a?.date ?? isoToday(), memo: a?.memo ?? "", extra: a?.extra_cost ?? 0, extraAcct: "", transit: "", ins: a ? a.inputs.map(toRow) : [blank()], outs: a ? a.outputs.map(toRow) : [blank()] }));
  const [err, setErr] = useState("");
  const ro = !!a;
  const aw = useAccWarn();
  const act = async (fn: () => Promise<Assembly>, ok: string) => { setErr(""); try { const r = await fn(); setA(r); onSaved(); bump(); setErr(""); return ok; } catch (e) { setErr(errText(e)); return ""; } };
  const save = async () => {
    const b = buildAssembly(f.kind, f.date, f.memo, f.ins, f.outs, f.extra, f.extraAcct, f.transit, aw.mustPick);
    if (b.error) return setErr(b.error);
    await act(() => api.post<Assembly>("/assemblies", b.body, uid()), "");
  };
  const complete = async () => { const p = `/assemblies/${a!.id}/complete`, b = { date: f.date }; if (await confirmPairs("POST", p, b)) await act(() => api.post<Assembly>(p, b), ""); };
  const reopen = async () => { const reason = await askReason("Mở lại lệnh", "Phiếu xuất, nhập kho đã sinh sẽ bị hủy. Lý do mở lại"); if (reason) await act(() => api.post<Assembly>(`/assemblies/${a!.id}/reopen`, { reason }), ""); };
  const cancel = async () => { const reason = await askReason("Hủy lệnh", "Lý do hủy"); if (reason) await act(() => api.post<Assembly>(`/assemblies/${a!.id}/cancel`, { reason }), ""); };
  const grid = (rows: ARow[], key: "ins" | "outs", title: string) => (
    <>
      <h3 className="u-m-10-0-4 u-fs-3">{title}</h3>
      <table className="grid edit"><thead><tr><th>Mã hàng</th><th className="u-w-170">Kho</th><th className="u-w-110">Số lượng</th>{key === "outs" && <th className="u-w-110">Tỷ trọng giá</th>}{a && <th className="u-w-120">Giá trị</th>}{!ro && <th className="u-w-36" />}</tr></thead>
        <tbody>{rows.map((r, i) => {
          const line = a ? (key === "ins" ? a.inputs : a.outputs)[i] : undefined;
          const set = (p: Partial<ARow>) => setF({ ...f, [key]: rows.map((x) => (x.k === r.k ? { ...x, ...p } : x)) });
          return (<tr key={r.k}>
            <td>{ro ? `${r.item} ${line?.item_name ?? ""}` : <Picker items={itemPick} value={r.item} onChange={(v) => set({ item: v })} />}</td>
            <td>{ro ? r.warehouse : <select aria-label="Kho" value={r.warehouse} onChange={(e) => set({ warehouse: e.target.value })}>{warehouses.map((w) => <option key={w.code} value={w.code}>{w.code} {w.name}</option>)}</select>}</td>
            <td><input className="num" disabled={ro} value={r.qty} onChange={(e) => set({ qty: e.target.value })} /></td>
            {key === "outs" && <td><input className="num" disabled={ro} value={r.weight} placeholder="Theo SL" onChange={(e) => set({ weight: e.target.value })} /></td>}
            {a && <td className="num">{line?.amount != null ? moneyZ(line.amount) : ""}</td>}
            {!ro && <td><button className="iconbtn small" onClick={() => rows.length > 1 && setF({ ...f, [key]: rows.filter((x) => x.k !== r.k) })}><Icon name="trash" size={14} /></button></td>}
          </tr>);
        })}</tbody></table>
      {!ro && <button className="btn ghost small" onClick={() => setF({ ...f, [key]: [...rows, blank()] })}><Icon name="plus" size={14} /> Thêm dòng</button>}
    </>
  );
  const asm = f.kind === "assemble";
  return (
    <Modal wide title={a ? `${a.kind === "assemble" ? "Lệnh lắp ráp" : "Lệnh tháo dỡ"} ${a.doc_no}` : "Lập lệnh lắp ráp, tháo dỡ"} onClose={onClose} footer={<>
      {a && a.status !== "cancelled" && a.status !== "completed" && <button className="btn ghost danger" onClick={() => void cancel()}>Hủy lệnh</button>}
      {a?.status === "completed" && <button className="btn ghost" onClick={() => void reopen()}>Mở lại</button>}
      <div className="spacer" /><button className="btn ghost" onClick={onClose}>Đóng</button>
      {!a && <button className="btn primary" onClick={() => void save()}>Cất</button>}
      {a && a.status !== "completed" && a.status !== "cancelled" && <button className="btn primary" data-nosave="" onClick={() => void complete()}>Hoàn thành, xuất nhập kho</button>}</>}>
      {err && <div className="alert err">{err}</div>}
      {a?.status === "completed" && <div className="alert ok">Đã hoàn thành ngày {dmy(a.completed_date ?? a.date)}{a.voucher_no ? `, chứng từ ${a.voucher_no}` : ""}. Giá trị {moneyZ(a.total_cost ?? 0)}.</div>}
      {a?.status === "cancelled" && <div className="alert warn">Đã hủy: {a.cancel_reason}</div>}
      <div className="form2">
        <label>Loại lệnh</label><select disabled={ro} value={f.kind} onChange={(e) => setF({ ...f, kind: e.target.value })}><option value="assemble">Lắp ráp (xuất linh kiện, nhập thành phẩm)</option><option value="disassemble">Tháo dỡ (xuất hàng, nhập linh kiện)</option></select>
        <label>Ngày</label><DateInput value={f.date} disabled={a?.status === "completed" || a?.status === "cancelled"} onChange={(e) => setF({ ...f, date: e.target.value })} />
        <label>Diễn giải</label><input disabled={ro} value={f.memo} onChange={(e) => setF({ ...f, memo: e.target.value })} />
        {asm && <><label>Chi phí lắp thêm</label><div className="u-d-flex u-g-8"><input className="num u-w-140" disabled={ro} value={f.extra ? moneyZ(f.extra) : ""} placeholder="0" onChange={(e) => setF({ ...f, extra: parseMoney(e.target.value) })} />{!ro && f.extra > 0 && <Picker label="TK đối ứng của chi phí thêm" warn={aw.cell({ fields: ["credit"], code: f.extraAcct, side: "credit", what: "TK ghi Có của chi phí thêm" })} items={accs} value={f.extraAcct} onChange={(v) => setF({ ...f, extraAcct: v })} placeholder="TK đối ứng (111, 331...)" />}</div></>}
      </div>
      {!ro && <div className="toolbar"><label>TK trung gian</label><Picker label="TK trung gian" items={accs.filter((x) => /^(154|15[5-8])/.test(x.code))} value={f.transit} placeholder="154" width={110} onChange={(v) => setF({ ...f, transit: v })} /><span className="muted small">Hàng xuất ghi Nợ TK này, hàng nhập ghi Có TK này.</span></div>}
      {grid(f.ins, "ins", asm ? "Linh kiện xuất dùng" : "Hàng đem tháo dỡ")}
      {grid(f.outs, "outs", asm ? "Thành phẩm lắp xong nhập kho" : "Linh kiện thu được nhập kho")}
      {a && a.status !== "completed" && a.status !== "cancelled" && <PostingPreview path={`/assemblies/${a.id}/complete`} body={{ date: f.date }} />}
      <p className="muted small">Giá trị hàng xuất tính theo phương pháp giá xuất kho của doanh nghiệp, hạch toán qua TK trung gian (mặc định 154) rồi phân bổ cho hàng nhập theo tỷ trọng (để trống thì theo số lượng).</p>
    </Modal>
  );
}

export type { DimValue };

export function CostingModule({ tab, setTab }: P) {
  const tabs = SCREENS.costing;
  const t = tabs.some((x) => x.id === tab) ? tab : "prod";
  return (
    <Page title="Giá thành" tabs={tabs} tab={t} setTab={setTab}>
      <FoldNote id="costing" label="Lưu ý về cách hạch toán giá thành" style={{ margin: "8px 12px" }}>Cách hạch toán giá thành trong VAB đang chờ kế toán trưởng xác nhận. Kiểm tra bút toán sinh ra trước khi khóa sổ.</FoldNote>
      {t === "prod" && <ProdCostScreen />}
      {t === "lsx" && <ProductionOrdersScreen />}
      {t === "stage" && <StageCostScreen />}
      {t === "overhead" && <OverheadScreen />}
      {t === "job" && <JobCostScreen />}
      {t === "asm" && <AssemblyScreen />}
      {t === "s37" && <S37Screen />}
    </Page>
  );
}
