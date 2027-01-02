import { useState } from "react";
import { api, errText } from "../api";
import { linkKey } from "../a11y";
import { DataTable, type Col } from "../components/DataTable";
import { DateInput } from "../components/DateInput";
import { Icon } from "../components/Icons";
import { Modal } from "../components/Modal";
import { Picker } from "../components/Picker";
import { StockSlipDialog } from "../components/StockSlip";
import { qtyNum, qtyShow, qtyToApi } from "../components/TradeForm";
import { toast } from "../components/Toast";
import { dmy, isoToday, uid } from "../format";
import { useApp, useLoad } from "../store";
import { StockDocDialog } from "./StockDocs";

export interface TransitLine { line: number; item: string; item_name: string; unit: string; lot_no: string; expiry: string | null; qty: string; received: string; returned: string; lost: string; remaining: string }
export interface Transit { id: number; doc_no: string; date: string; warehouse: string; transit_warehouse: string; final_warehouse: string; person: string; memo: string; days: number; done: boolean; lines: TransitLine[]; receipts: { id: number; doc_no: string; date: string; what: string }[] }
const WHAT: Record<string, string> = { received: "nhận", returned: "trả về", lost: "thiếu" };

export interface RecvRow { line: number; qty: string; lost: string }
export function buildReceive(t: Transit, rows: RecvRow[], h: { date: string; back: boolean; person: string; memo: string; account: string; obj: string }): { body?: object; error?: string } {
  if (!h.date || h.date < t.date) return { error: `Ngày nhận không được trước ngày chuyển đi ${dmy(t.date)}.` };
  const lines = [];
  for (const r of rows) {
    const l = t.lines.find((x) => x.line === r.line)!;
    const q = qtyNum(r.qty), m = h.back ? 0 : qtyNum(r.lost);
    if (q < 0 || m < 0) return { error: `Dòng ${r.line}: số lượng không được âm.` };
    if (q + m > Number(l.remaining) + 1e-9) return { error: `Dòng ${r.line}: ${l.item} chỉ còn ${qtyShow(l.remaining)} đang chuyển.` };
    if (q || m) lines.push({ line: r.line, qty: q ? qtyToApi(r.qty) : "", lost: m ? qtyToApi(r.lost) : "" });
  }
  if (!lines.length) return { error: "Nhập số thực nhận hoặc số thiếu của ít nhất một dòng." };
  return { body: { date: h.date, back: h.back, person: h.person.trim(), memo: h.memo.trim(), lost_account: h.account || null, object_code: h.obj || null, lines } };
}

function ReceiveDialog({ t, back, onClose }: { t: Transit; back: boolean; onClose: () => void }) {
  const { bump, leafAccounts, objects } = useApp();
  const open = t.lines.filter((l) => Number(l.remaining) > 0);
  const [rows, setRows] = useState<RecvRow[]>(() => open.map((l) => ({ line: l.line, qty: qtyShow(l.remaining), lost: "" })));
  const [h, setH] = useState({ date: isoToday(), back, person: "", memo: "", account: "", obj: "" });
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const [key] = useState(uid);
  const set = (line: number, p: Partial<RecvRow>) => setRows((rs) => rs.map((r) => (r.line === line ? { ...r, ...p } : r)));
  const rest = () => setRows((rs) => rs.map((r) => { const l = open.find((x) => x.line === r.line)!; const d = Math.round((Number(l.remaining) - qtyNum(r.qty)) * 1e4) / 1e4; return { ...r, lost: d > 0 ? qtyShow(String(d)) : "" }; }));
  const lost = rows.some((r) => qtyNum(r.lost) > 0);
  const save = async () => {
    const b = buildReceive(t, rows, h);
    if (b.error) { setErr(b.error); return; }
    setBusy(true); setErr("");
    try { await api.post(`/stock/transits/${t.id}/receive`, b.body, key); bump(); toast(back ? `Đã cho hàng của phiếu ${t.doc_no} quay về kho ${t.warehouse}.` : `Đã xác nhận nhận hàng của phiếu ${t.doc_no}.`); onClose(); }
    catch (e) { setErr(errText(e)); } finally { setBusy(false); }
  };
  return (
    <Modal wide="xl" title={back ? `Trả hàng về kho ${t.warehouse}: phiếu ${t.doc_no}` : `Kho ${t.final_warehouse} nhận hàng: phiếu ${t.doc_no}`} onClose={onClose}
      footer={<><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" data-nosave="" disabled={busy} onClick={() => void save()}>{back ? "Trả về kho xuất" : "Xác nhận đã nhận"}</button></>}>
      {err && <div className="alert err" role="alert">{err}</div>}
      <div className="form4">
        <label>{back ? "Ngày trả về" : "Ngày nhận"}</label><DateInput aria-label="Ngày nhận" value={h.date} onChange={(e) => setH({ ...h, date: e.target.value })} />
        <label>Người giao nhận</label><input aria-label="Người giao nhận" value={h.person} placeholder={t.person} onChange={(e) => setH({ ...h, person: e.target.value })} />
        <label>Diễn giải</label><input className="full" aria-label="Diễn giải" value={h.memo} onChange={(e) => setH({ ...h, memo: e.target.value })} placeholder={t.memo} />
        {lost && !back && <><label>TK ghi phần thiếu</label><Picker items={leafAccounts.map((a) => ({ value: a.code, code: a.code, name: a.name }))} value={h.account} label="TK ghi phần thiếu" placeholder="1381 chờ xử lý" onChange={(v) => setH({ ...h, account: v })} />
          <label>Đối tượng</label><Picker items={objects.filter((o) => o.active).map((o) => ({ value: o.code, code: o.code, name: o.name }))} value={h.obj} label="Đối tượng phần thiếu" placeholder="Khi TK theo dõi đối tượng" onChange={(v) => setH({ ...h, obj: v })} /></>}
      </div>
      <table className="grid edit u-mt-10">
        <thead><tr><th className="u-w-32">#</th><th className="u-w-110">Mã hàng</th><th>Tên hàng</th><th className="u-w-60">ĐVT</th><th className="u-w-110">Số lô</th><th className="num u-w-100">Đang chuyển</th><th className="num u-w-110">{back ? "Số trả về" : "Thực nhận"}</th>{!back && <th className="num u-w-100">Thiếu</th>}</tr></thead>
        <tbody>{open.map((l) => { const r = rows.find((x) => x.line === l.line)!; return (
          <tr key={l.line}><td className="center muted">{l.line}</td><td>{l.item}</td><td>{l.item_name}</td><td>{l.unit}</td><td>{l.lot_no}</td><td className="num">{qtyShow(l.remaining)}</td>
            <td><input className="num" aria-label={`Thực nhận dòng ${l.line}`} value={r.qty} onChange={(e) => set(l.line, { qty: e.target.value })} /></td>
            {!back && <td><input className="num" aria-label={`Thiếu dòng ${l.line}`} value={r.lost} onChange={(e) => set(l.line, { lost: e.target.value })} /></td>}</tr>); })}</tbody>
      </table>
      {!back && <div className="gridbtns"><button className="btn" onClick={rest}>Phần còn lại là thiếu</button><span className="muted small">Nhận chưa đủ mà để trống cột Thiếu thì phần còn lại vẫn đang chuyển, xác nhận tiếp ở lần sau.</span></div>}
      <p className="muted small u-mb-0">{back ? "VAB lập một phiếu chuyển từ kho trung chuyển về kho xuất." : "VAB lập phiếu chuyển từ kho trung chuyển vào kho nhận. Phần thiếu ghi phiếu xuất Nợ 1381, giá trị có khi tính giá xuất kho; nhận thừa thì lập phiếu nhập riêng, ghi Có 3381."}</p>
    </Modal>
  );
}

export function TransitScreen() {
  const [asOf, setAsOf] = useState(isoToday());
  const [all, setAll] = useState(false);
  const { dataRev } = useApp();
  const { data, error, loading } = useLoad(() => api.get<Transit[]>("/stock/transits", { as_of: asOf, all: all ? "1" : "" }), [asOf, all, dataRev]);
  const [recv, setRecv] = useState<{ t: Transit; back: boolean } | null>(null);
  const [view, setView] = useState<string | null>(null);
  const [create, setCreate] = useState(false);
  const cols: Col<Transit>[] = [
    { key: "d", title: "Ngày chuyển", width: 100, render: (r) => dmy(r.date) },
    { key: "n", title: "Số phiếu", width: 125, render: (r) => <a className="link" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => setView(`d${r.id}`)}>{r.doc_no}</a>, text: (r) => r.doc_no },
    { key: "w", title: "Kho xuất → kho nhận", width: 170, render: (r) => `${r.warehouse} → ${r.final_warehouse}` },
    { key: "l", title: "Hàng còn đang chuyển", render: (r) => r.lines.filter((l) => Number(l.remaining) > 0).map((l) => `${l.item}${l.lot_no ? ` lô ${l.lot_no}` : ""}: ${qtyShow(l.remaining)} ${l.unit}`).join("; ") || "Đã nhận đủ" },
    { key: "r", title: "Đã xác nhận", width: 220, render: (r) => r.receipts.map((x, i) => <span key={x.id}>{i ? "; " : ""}<a className="link" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => setView(`d${x.id}`)}>{x.doc_no}</a> ({WHAT[x.what]})</span>), text: (r) => r.receipts.map((x) => `${x.doc_no} (${WHAT[x.what]})`).join("; ") },
    { key: "p", title: "Người vận chuyển", width: 130, render: (r) => r.person },
    { key: "t", title: "Số ngày", width: 75, align: "right", render: (r) => (r.done ? "" : <span className={r.days > 7 ? "warn" : ""}>{r.days}</span>), text: (r) => String(r.done ? "" : r.days) },
    { key: "x", title: "", width: 190, noExport: true, noSort: true, render: (r) => (r.done ? null : <><button className="btn small" aria-label={`Nhận hàng phiếu ${r.doc_no}`} onClick={() => setRecv({ t: r, back: false })}>Nhận hàng</button> <button className="btn ghost small" aria-label={`Trả về phiếu ${r.doc_no}`} onClick={() => setRecv({ t: r, back: true })}>Trả về</button></>) },
  ];
  return (
    <div className="listpage">
      <div className="toolbar"><label className="tlabel">Đến ngày</label><DateInput aria-label="Đến ngày" value={asOf} onChange={(e) => setAsOf(e.target.value)} />
        <label className="chk"><input type="checkbox" checked={all} onChange={(e) => setAll(e.target.checked)} /> Cả phiếu đã nhận đủ</label>
        <div className="spacer" /><button className="btn primary" onClick={() => setCreate(true)}><Icon name="plus" size={15} /> Lập phiếu chuyển đi</button></div>
      <DataTable cols={cols} rows={data ?? []} rowKey={(r) => String(r.id)} loading={loading} error={error} exportTitle="Hàng đang chuyển kho" onOpen={(r) => setView(`d${r.id}`)}
        empty="Không có hàng đang chuyển kho. Lập phiếu chuyển kho với nghiệp vụ Chuyển đi, chờ kho nhận xác nhận." />
      {recv && <ReceiveDialog t={recv.t} back={recv.back} onClose={() => setRecv(null)} />}
      {view && <StockDocDialog docKey={view} onClose={() => setView(null)} />}
      {create && <StockSlipDialog kind="transfer" preset={{ reason: "CK_DI" }} onClose={() => setCreate(false)} />}
    </div>
  );
}
