import { Act } from "../components/Act";
import { CellLink, useDrillTo } from "../components/Drill";
import { useReportParams } from "../drill";
import { useState } from "react";
import { api, errText } from "../api";
import { askReason } from "../components/Ask";
import { BrokenItems } from "../components/BrokenItems";
import { DataTable } from "../components/DataTable";
import { DateInput } from "../components/DateInput";
import { Modal } from "../components/Modal";
import { initRange } from "../components/RangeBar";
import { qtyShow } from "../components/TradeForm";
import { dmy, money, moneyZ } from "../format";
import type { CostingLine, CostingRedo } from "../stockdoc";
import { useApp, useLoad } from "../store";
import type { CostingRun, CostingRunView, StockRecon } from "../types";
import { vnoCell } from "./Books";

export interface CostItem { item: string; name: string; unit: string; lines: number; qty: number; cost: number; debit: string; credit: string }
const joinAcc = (s: string, a: string) => (!a || s.split(", ").includes(a) ? s : s ? `${s}, ${a}` : a);
export function costItems(lines: CostingLine[]): CostItem[] {
  const m = new Map<string, CostItem>();
  for (const l of lines) {
    const x = m.get(l.item) ?? { item: l.item, name: l.item_name, unit: l.unit, lines: 0, qty: 0, cost: 0, debit: "", credit: "" };
    x.lines++; x.qty = Math.round((x.qty + (Number(l.qty) || 0)) * 1e4) / 1e4; x.cost += l.cost;
    x.debit = joinAcc(x.debit, l.debit_account); x.credit = joinAcc(x.credit, l.credit_account);
    m.set(l.item, x);
  }
  return [...m.values()].sort((a, b) => a.item.localeCompare(b.item));
}

function RedoDialog({ to: last, onClose, onDone }: { to: string; onClose: () => void; onDone: (msg: string) => void }) {
  const { bump } = useApp();
  const [from, setFrom] = useState(() => initRange("month").from);
  const [to, setTo] = useState(last);
  const [again, setAgain] = useState(true);
  const [reason, setReason] = useState("");
  const [r, setR] = useState<CostingRedo | null>(null);
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const call = async (preview: boolean) => {
    if (!preview && !reason.trim()) { setErr("Nhập lý do bỏ giá đã tính."); return; }
    setBusy(true); setErr("");
    try {
      const x = await api.post<CostingRedo>("/stock/costing/redo", { from, to: again ? to : null, reason: reason.trim(), preview });
      if (preview) setR(x);
      else { bump(); onDone(again ? `Đã tính lại giá từ ${dmy(from)} đến ${dmy(to)}: ${x.changes.length} dòng đổi giá, giá vốn từ ${moneyZ(x.old_total)} thành ${moneyZ(x.new_total)}.` : `Đã bỏ giá của ${x.moves_reset} dòng xuất từ ${dmy(from)}.`); onClose(); }
    } catch (e) { setErr(errText(e)); setR(null); } finally { setBusy(false); }
  };
  return (
    <Modal guard={false} wide title="Bỏ tính giá, tính lại giá xuất" onClose={onClose}
      footer={<><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn" disabled={busy} onClick={() => void call(true)}>Xem trước</button><button className="btn primary" data-nosave="" disabled={busy || !r} title={r ? "" : "Bấm Xem trước để biết số nào sẽ đổi"} onClick={() => void call(false)}>{again ? "Tính lại và ghi sổ" : "Bỏ tính giá"}</button></>}>
      {err && <div className="alert err" role="alert">{err}</div>}
      <p className="u-mt-0">Dùng khi có phiếu nhập hoặc xuất bổ sung, sửa vào ngày đã tính giá. VAB hủy các bút toán giá vốn từ ngày chọn rồi tính lại; nếu kỳ đã khóa hoặc thiếu hàng thì không thay đổi gì.</p>
      <div className="form2">
        <label>Từ ngày</label><DateInput aria-label="Tính lại từ ngày" value={from} onChange={(e) => { setFrom(e.target.value); setR(null); }} />
        <label>Việc làm</label><select aria-label="Việc làm" value={again ? "1" : ""} onChange={(e) => { setAgain(!!e.target.value); setR(null); }}><option value="1">Bỏ giá cũ và tính lại</option><option value="">Chỉ bỏ giá đã tính</option></select>
        {again && <><label>Tính đến ngày</label><DateInput aria-label="Tính lại đến ngày" value={to} onChange={(e) => { setTo(e.target.value); setR(null); }} /></>}
        <label>Lý do (*)</label><input aria-label="Lý do" value={reason} onChange={(e) => setReason(e.target.value)} placeholder="Ví dụ: bổ sung phiếu nhập ngày 05" />
      </div>
      {r && <>
        <div className="stockkpis"><div>Chứng từ giá vốn sẽ hủy<b>{r.vouchers_cancelled}</b></div><div>Dòng xuất bỏ giá<b>{r.moves_reset}</b></div>{again && <><div>Giá vốn cũ<b>{moneyZ(r.old_total)}</b></div><div>Giá vốn mới<b>{moneyZ(r.new_total)}</b></div></>}</div>
        {again && (r.changes.length ? <DataTable noExport filterRow={false} rows={r.changes} rowKey={(c, i) => `${c.doc_no}${c.item}${i}`} cols={[
          { key: "d", title: "Ngày", width: 90, render: (c) => dmy(c.date) }, { key: "n", title: "Số phiếu", width: 120, render: (c) => c.doc_no }, { key: "i", title: "Mã hàng", width: 100, render: (c) => c.item }, { key: "w", title: "Kho", width: 60, render: (c) => c.warehouse },
          { key: "q", title: "SL", width: 70, align: "right", render: (c) => qtyShow(c.qty) }, { key: "o", title: "Giá cũ", align: "right", render: (c) => money(c.old_cost), sum: (c) => c.old_cost },
          { key: "m", title: "Giá mới", align: "right", render: (c) => (c.new_cost === null ? "" : money(c.new_cost)), sum: (c) => c.new_cost ?? 0 }, { key: "x", title: "Chênh lệch", align: "right", render: (c) => (c.new_cost === null ? "" : moneyZ(c.new_cost - c.old_cost)), sum: (c) => (c.new_cost ?? c.old_cost) - c.old_cost },
        ]} /> : <p className="ok">Tính lại cho kết quả đúng như cũ, không dòng nào đổi giá.</p>)}
      </>}
    </Modal>
  );
}

export function CostingView() {
  const { bump } = useApp();
  const [p, setP] = useReportParams("costing");
  const to = p.to || initRange("month").to;
  const setTo = (v: string) => v && setP({ to: v });
  const drill = useDrillTo("Đối chiếu kho với sổ cái"), toLedger = drill("reports", "ledger"), toStock = drill("stock", "summary");
  const year = { from: `${to.slice(0, 4)}-01-01`, to, rk: "custom" };
  const openLedger = toLedger && ((r: StockRecon) => toLedger({ account: r.account, ...year }, { name: `Sổ cái ${r.account}`, value: r.ledger }));
  const openStock = toStock && ((r: StockRecon) => toStock({ account: r.account, ...year }, { name: `Giá trị tồn ở sổ kho của TK ${r.account}`, value: r.sub_ledger }));
  const [msg, setMsg] = useState("");
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const [picked, setPicked] = useState<Set<string>>(new Set());
  const [detail, setDetail] = useState(false);
  const [redo, setRedo] = useState(false);
  const plan = useLoad(() => api.get<CostingLine[]>("/stock/costing/lines", { to }), [to]);
  const runs = useLoad(() => api.get<CostingRunView[]>("/stock/costing/runs"), []);
  const recon = useLoad(() => api.get<StockRecon[]>("/stock/reconciliation", { as_of: to }), [to]);
  const lines = (plan.data ?? []).filter((l) => !l.error);
  const items = costItems(lines);
  const chosen = items.filter((i) => picked.has(i.item)).map((i) => i.item);
  const run = async () => {
    setBusy(true); setErr(""); setMsg("");
    try {
      const r = chosen.length ? await api.post<CostingRun>("/stock/costing/items", { to, items: chosen }) : await api.post<CostingRun>("/stock/costing", { to });
      const issues = r.issues_costed - r.transfers_costed;
      setMsg(r.issues_costed ? `Đã tính giá ${issues} dòng xuất, giá vốn ${moneyZ(r.total_cost - r.transfer_value)}${r.transfers_costed ? `, ${r.transfers_costed} dòng chuyển kho` : ""}.${r.pulled_in?.length ? ` Tính kèm ${r.pulled_in.join(", ")}, vì có hàng chuyển sang mặt hàng đã chọn.` : ""}` : "Không còn phiếu xuất nào chờ tính giá.");
      setPicked(new Set());
      bump();
    } catch (e) { setErr(errText(e)); } finally { setBusy(false); }
  };
  const cancel = async (r: CostingRunView) => {
    const reason = await askReason(`Hủy lần tính giá ${r.voucher_no}`, "Chỉ hủy được lần tính giá gần nhất. Muốn bỏ nhiều lần cùng lúc thì dùng Tính lại giá.", { ok: "Hủy lần tính giá" });
    if (!reason) return;
    try { await api.post(`/stock/costing/runs/${r.voucher_id}/cancel`, { reason }); bump(); } catch (e) { setErr(errText(e)); }
  };
  return (
    <div className="listpage">
      <div className="toolbar">
        <label className="tlabel">Tính đến ngày</label>
        <DateInput aria-label="Tính đến ngày" value={to} onChange={(e) => { setTo(e.target.value); setPicked(new Set()); }} />
        <Act note={lines.length ? <>Ghi giá vốn đến ngày {dmy(to)} cho {chosen.length ? `${chosen.length} mặt hàng đã chọn` : `mọi mặt hàng còn chờ (${lines.length} dòng)`}</> : "Không còn phiếu xuất nào chờ tính giá"}><button className="btn primary" disabled={busy || !lines.length} onClick={() => void run()}>{chosen.length ? `Tính giá ${chosen.length} mặt hàng` : "Tính giá xuất kho"}</button></Act>
        <button className="btn" onClick={() => setRedo(true)}>Bỏ tính giá, tính lại…</button>
        <div className="spacer" />
        <label className="chk"><input type="checkbox" checked={detail} onChange={(e) => setDetail(e.target.checked)} /> Xem từng dòng phiếu</label>
      </div>
      {err && <div className="alert err" role="alert">{err}</div>}
      {msg && <div className="alert ok">{msg}</div>}
      {plan.error && <div className="alert err" role="alert">{plan.error}</div>}
      <BrokenItems rows={plan.data ?? []} what="chưa tính giá được" />
      <div className="panel">
        <div className="panelhead">Phiếu chờ tính giá đến {dmy(to)}{chosen.length ? `, đang chọn ${chosen.length} mặt hàng` : ", đánh dấu để chỉ tính một số mặt hàng"}</div>
        {detail ? <DataTable<CostingLine> rows={lines} rowKey={(r) => String(r.move_id)} loading={plan.loading} empty="Không có phiếu xuất nào chờ tính giá." cols={[
          { key: "d", title: "Ngày", width: 95, render: (r) => dmy(r.date) }, { key: "n", title: "Số phiếu", width: 125, render: (r) => r.doc_no }, { key: "i", title: "Mã hàng", width: 110, render: (r) => r.item }, { key: "t", title: "Tên hàng", render: (r) => r.item_name },
          { key: "w", title: "Kho", width: 65, render: (r) => r.warehouse }, { key: "q", title: "Số lượng", width: 90, align: "right", render: (r) => qtyShow(r.qty) }, { key: "p", title: "Đơn giá", width: 110, align: "right", render: (r) => money(Number(r.qty) ? Math.round(r.cost / Number(r.qty)) : 0) },
          { key: "c", title: "Giá xuất", width: 125, align: "right", render: (r) => money(r.cost), sum: (r) => r.cost }, { key: "dr", title: "TK Nợ", width: 75, render: (r) => (r.debit_account === r.credit_account ? "" : r.debit_account) }, { key: "cr", title: "TK Có", width: 75, render: (r) => (r.debit_account === r.credit_account ? "" : r.credit_account) },
          { key: "k", title: "Loại", width: 90, render: (r) => (r.transfer ? "Chuyển kho" : "Xuất kho") },
        ]} /> : <DataTable<CostItem> rows={items} rowKey={(r) => r.item} loading={plan.loading} checkable checked={picked} onCheck={setPicked} empty="Không có phiếu xuất nào chờ tính giá." cols={[
          { key: "i", title: "Mã hàng", width: 130, render: (r) => r.item }, { key: "t", title: "Tên hàng", render: (r) => r.name }, { key: "u", title: "ĐVT", width: 60, render: (r) => r.unit }, { key: "n", title: "Số dòng phiếu", width: 110, align: "right", render: (r) => r.lines },
          { key: "q", title: "Số lượng xuất", width: 120, align: "right", render: (r) => qtyShow(String(r.qty)) }, { key: "c", title: "Giá xuất dự tính", width: 150, align: "right", render: (r) => money(r.cost), sum: (r) => r.cost },
          { key: "dr", title: "TK Nợ", width: 110, render: (r) => r.debit }, { key: "cr", title: "TK Có", width: 110, render: (r) => r.credit },
        ]} />}
      </div>
      <div className="panel">
        <div className="panelhead">Các lần đã tính giá</div>
        <DataTable<CostingRunView>
          cols={[
            { key: "d", title: "Ngày", width: 110, render: (r) => dmy(r.date) },
            { key: "no", title: "Chứng từ giá vốn", width: 160, render: (r) => vnoCell(r), text: (r) => r.voucher_no ?? "" },
            { key: "n", title: "Số phiếu xuất", width: 120, align: "right", render: (r) => String(r.issues) },
            { key: "c", title: "Giá vốn", align: "right", render: (r) => money(r.total_cost), sum: (r) => r.total_cost },
            { key: "x", title: "", width: 70, noExport: true, render: (r) => <button className="btn ghost small" onClick={() => void cancel(r)}>Hủy</button> },
          ]}
          rows={runs.data ?? []} rowKey={(r) => r.voucher_id} loading={runs.loading} error={runs.error} empty="Chưa tính giá lần nào." />
      </div>
      <div className="panel">
        <div className="panelhead">Đối chiếu kho với sổ cái đến {dmy(to)}</div>
        <DataTable<StockRecon>
          cols={[
            { key: "a", title: "Tài khoản kho", width: 120, render: (r) => r.account },
            { key: "l", title: "Sổ cái", align: "right", render: (r) => <CellLink open={openLedger && (() => openLedger(r))} title="Xem Sổ cái">{moneyZ(r.ledger)}</CellLink>, text: (r) => moneyZ(r.ledger) },
            { key: "s", title: "Sổ kho", align: "right", render: (r) => <CellLink open={openStock && (() => openStock(r))} title="Xem Tổng hợp tồn kho">{moneyZ(r.sub_ledger)}</CellLink>, text: (r) => moneyZ(r.sub_ledger) },
            { key: "d", title: "Chênh lệch", align: "right", render: (r) => <span className={r.difference ? "bad" : "ok"}>{moneyZ(r.difference)}</span> },
            { key: "u", title: "Phiếu xuất chưa tính giá", align: "right", render: (r) => String(r.uncosted_issues) },
          ]}
          rows={recon.data ?? []} rowKey={(r) => r.account} onOpen={openStock ?? openLedger} openCol="a" openTitle="Xem các mặt hàng của tài khoản kho" loading={recon.loading} error={recon.error} empty="Chưa có số liệu kho." />
      </div>
      {redo && <RedoDialog to={to} onClose={() => setRedo(false)} onDone={setMsg} />}
    </div>
  );
}
