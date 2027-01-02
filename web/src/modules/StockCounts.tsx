import { useAccWarn } from "../accwarn";
import { useMemo, useState } from "react";
import { linkKey } from "../a11y";
import { api, errText } from "../api";
import { askReason } from "../components/Ask";
import { DataTable } from "../components/DataTable";
import { DateInput } from "../components/DateInput";
import { Icon } from "../components/Icons";
import { Modal } from "../components/Modal";
import { MoneyInput } from "../components/MoneyInput";
import { Picker } from "../components/Picker";
import { RowMenu } from "../components/RowMenu";
import { toast } from "../components/Toast";
import { qtyNum, qtyShow, qtyToApi, useStockCatalog } from "../components/TradeForm";
import { dmy, isoToday, money, moneyZ, uid } from "../format";
import { printHtml } from "../print";
import type { CountLine, CountMember, StockCount } from "../stockdoc";
import { countHtml } from "../stockprint";
import { useApp, useLoad } from "../store";
import type { Stocktake } from "../types";
import { printUnitOf, usePrintHeader, vnoCell } from "./Books";

export const COUNT_STATUS: Record<string, string> = { draft: "Chưa xử lý", processed: "Đã xử lý chênh lệch", cancelled: "Đã hủy" };

export interface CountRow { k: string; item: string; name: string; unit: string; account: string; book: string; bookAmt: number; counted: string; poor: string; lost: string; gain: number; note: string; added?: boolean }
const rowOf = (l: CountLine, fresh: boolean): CountRow => ({
  k: uid(), item: l.item, name: l.item_name, unit: l.unit, account: l.inventory_account, book: l.book_qty, bookAmt: l.book_amount, counted: fresh ? "" : qtyShow(l.counted_qty) || "0",
  poor: qtyShow(l.poor_qty === "0" ? "" : l.poor_qty), lost: qtyShow(l.lost_qty === "0" ? "" : l.lost_qty), gain: l.gain_amount ?? 0, note: l.note,
});
export const diffOf = (r: CountRow) => Math.round((qtyNum(r.counted) - (Number(r.book) || 0)) * 1e4) / 1e4;
export const gainOf = (r: CountRow) => { const b = Number(r.book) || 0, d = diffOf(r); return d > 0 && b > 0 ? Math.round((r.bookAmt / b) * d) : 0; };

export function checkCount(rows: CountRow[]): string {
  if (!rows.length) return "Biên bản chưa có mặt hàng nào. Bấm Lấy số tồn sổ sách.";
  const seen = new Set<string>();
  for (const r of rows) {
    if (!r.item) return "Có dòng thêm chưa chọn mặt hàng.";
    const key = `${r.item}|${r.account}`;
    if (seen.has(key)) return `${r.item} có hai dòng. Gộp số đếm vào một dòng.`;
    seen.add(key);
    if (!/^\d+(\.\d{1,4})?$/.test(qtyToApi(r.counted))) return `${r.item}: chưa có số đếm thực tế (không còn hàng thì ghi 0).`;
    if (qtyNum(r.poor) + qtyNum(r.lost) > qtyNum(r.counted)) return `${r.item}: hàng kém và mất phẩm chất không được nhiều hơn số đếm.`;
    if (diffOf(r) > 0 && !r.gain && !gainOf(r)) return `${r.item} thừa mà sổ sách không có đơn giá: nhập giá trị phần thừa.`;
  }
  return "";
}

function CountForm({ source, onClose }: { source: StockCount | null; onClose: () => void }) {
  const { bump } = useApp();
  const cat = useStockCatalog();
  const header = usePrintHeader();
  const whPick = useMemo(() => cat.warehouses.filter((w) => w.active).map((w) => ({ value: w.code, code: w.code, name: w.name })), [cat.warehouses]);
  const itemPick = useMemo(() => cat.items.filter((i) => i.active).map((i) => ({ value: i.code, code: i.code, name: i.name, hint: i.unit })), [cat.items]);
  const [h, setH] = useState({ no: source?.doc_no ?? "", date: source?.date ?? isoToday(), wh: source?.warehouse ?? "", purpose: source?.purpose ?? "", conclusion: source?.conclusion ?? "" });
  const [mem, setMem] = useState<(CountMember & { k: string })[]>(() => (source?.members.length ? source.members : [{ name: "", title: "", role: "Trưởng ban" }, { name: "", title: "", role: "Ủy viên" }]).map((m) => ({ ...m, k: uid() })));
  const [rows, setRows] = useState<CountRow[] | null>(() => source?.lines.map((l) => rowOf(l, false)) ?? null);
  const [only, setOnly] = useState(false);
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const wh = h.wh || whPick[0]?.value || "";
  const edit = (k: string, p: Partial<CountRow>) => setRows((rs) => rs && rs.map((r) => (r.k === k ? { ...r, ...p } : r)));
  const load = async () => {
    setErr("");
    try {
      const sheet = await api.get<CountLine[]>("/stock/counts/sheet", { date: h.date, warehouse: wh });
      const bad = sheet.filter((l) => l.error);
      if (bad.length) setErr(`Chưa có giá trị sổ sách của ${bad.map((l) => l.item).join(", ")}: ${bad[0].error}`);
      setRows((old) => {
        const kept = new Map((old ?? []).map((r) => [`${r.item}|${r.account}`, r]));
        const fresh = sheet.map((l) => { const n = rowOf(l, true), o = kept.get(`${n.item}|${n.account}`); kept.delete(`${n.item}|${n.account}`); return o ? { ...o, book: n.book, bookAmt: n.bookAmt } : n; });
        return [...fresh, ...[...kept.values()].map((r) => ({ ...r, book: "0", bookAmt: 0 }))];
      });
    } catch (e) { setErr(errText(e)); }
  };
  const fill = () => setRows((rs) => rs && rs.map((r) => (r.counted.trim() ? r : { ...r, counted: qtyShow(r.book) || "0" })));
  const save = async (process: boolean) => {
    const e1 = checkCount(rows ?? []);
    if (e1) { setErr(e1); return; }
    setBusy(true); setErr("");
    const body = {
      doc_no: h.no.trim() || null, date: h.date, warehouse: wh, purpose: h.purpose.trim(), conclusion: h.conclusion.trim(), version: source?.version ?? null,
      members: mem.filter((m) => m.name.trim()).map(({ name, title, role }) => ({ name: name.trim(), title: title.trim(), role: role.trim() })),
      lines: (rows ?? []).map((r) => ({ item: r.item, inventory_account: r.account || null, counted_qty: qtyToApi(r.counted), poor_qty: qtyToApi(r.poor), lost_qty: qtyToApi(r.lost), gain_amount: diffOf(r) > 0 ? r.gain || null : null, note: r.note.trim() })),
    };
    let saved: StockCount | null = null;
    try {
      saved = source ? await api.put<StockCount>(`/stock/counts/${source.id}`, body) : await api.post<StockCount>("/stock/counts", body);
      if (process) await api.post(`/stock/counts/${saved.id}/process`, {});
      toast(process ? `Đã xử lý chênh lệch của biên bản ${saved.doc_no}.` : `Đã cất biên bản ${saved.doc_no}.`);
      bump(); onClose();
    } catch (e) {
      if (saved) { bump(); toast(`Đã cất biên bản ${saved.doc_no} nhưng chưa xử lý được: ${errText(e)}`, "err"); onClose(); } else setErr(errText(e));
    } finally { setBusy(false); }
  };
  const blankSheet = () => {
    const lines = (rows ?? []).map((r, i): CountLine => ({ line_no: i + 1, item: r.item, item_name: r.name, unit: r.unit, inventory_account: r.account, book_qty: "", book_amount: 0, counted_qty: "", poor_qty: "", lost_qty: "", diff_qty: "", diff_amount: 0, gain_amount: null, note: "", move_id: null }));
    printHtml("Phiếu đếm kho", countHtml({ id: 0, doc_no: h.no || "........", date: h.date, warehouse: wh, warehouse_name: whPick.find((w) => w.value === wh)?.name ?? "", status: "draft", purpose: h.purpose, conclusion: "", members: mem.filter((m) => m.name.trim()), lines, version: 0, surplus_lines: 0, shortage_lines: 0, loss_value: 0, loss_uncosted: 0, loss_resolved: 0, gain_value: 0, gain_resolved: 0, resolutions: [], cancel_reason: "" }, printUnitOf(header)));
  };
  const shown = (rows ?? []).filter((r) => !only || (r.counted.trim() !== "" && diffOf(r) !== 0));
  const diffs = (rows ?? []).filter((r) => r.counted.trim() !== "" && diffOf(r) !== 0).length;
  const left = (rows ?? []).filter((r) => !r.counted.trim()).length;
  return (
    <Modal wide="xl" title={source ? `Biên bản kiểm kê ${source.doc_no}` : "Biên bản kiểm kê kho"} onClose={onClose}
      footer={<><span className="muted small u-mr-auto">{rows ? `${rows.length} dòng, ${diffs} dòng chênh lệch${left ? `, còn ${left} dòng chưa đếm` : ""}` : ""}</span><button className="btn ghost" onClick={onClose}>Đóng</button>
        <button className="btn" disabled={!rows?.length} onClick={blankSheet} title="In danh sách mặt hàng để trống số lượng, cho người đi đếm">In phiếu đếm</button>
        <button className="btn" data-save="" disabled={!rows || busy} onClick={() => void save(false)}>Cất nháp</button><button className="btn primary" data-nosave="" disabled={!rows || busy} onClick={() => void save(true)}>Cất và xử lý chênh lệch</button></>}>
      {err && <div className="alert err" role="alert">{err}</div>}
      <div className="form4">
        <label>Kho (*)</label><Picker items={whPick} value={wh} onChange={(v) => { setH({ ...h, wh: v }); setRows(null); }} />
        <label>Số biên bản</label><input aria-label="Số biên bản" value={h.no} onChange={(e) => setH({ ...h, no: e.target.value })} placeholder="Tự cấp khi cất" />
        <label>Ngày kiểm kê</label><DateInput aria-label="Ngày kiểm kê" value={h.date} onChange={(e) => setH({ ...h, date: e.target.value })} />
        <label>Mục đích</label><input aria-label="Mục đích" value={h.purpose} onChange={(e) => setH({ ...h, purpose: e.target.value })} placeholder="Kiểm kê cuối kỳ, bàn giao thủ kho…" />
      </div>
      <details className="u-mt-10"><summary>Ban kiểm kê ({mem.filter((m) => m.name.trim()).length} người)</summary>
        <table className="grid edit compact u-w-100pc u-mt-6"><thead><tr><th>Họ tên</th><th>Chức vụ</th><th>Vai trò</th><th className="u-w-32" /></tr></thead>
          <tbody>{mem.map((m, i) => { const s = (p: Partial<CountMember>) => setMem((x) => x.map((y) => (y.k === m.k ? { ...y, ...p } : y))); return (
            <tr key={m.k}><td><input aria-label={`Họ tên ${i + 1}`} value={m.name} onChange={(e) => s({ name: e.target.value })} /></td><td><input aria-label={`Chức vụ ${i + 1}`} value={m.title} onChange={(e) => s({ title: e.target.value })} /></td><td><input aria-label={`Vai trò ${i + 1}`} value={m.role} onChange={(e) => s({ role: e.target.value })} /></td>
              <td><button className="iconbtn small" aria-label="Xóa người" onClick={() => setMem((x) => x.filter((y) => y.k !== m.k))}><Icon name="trash" size={15} /></button></td></tr>); })}</tbody></table>
        <button className="btn small u-mt-6" onClick={() => setMem((x) => [...x, { k: uid(), name: "", title: "", role: "Ủy viên" }])}>Thêm người</button>
      </details>
      <div className="slipfoot">
        <button className="btn" disabled={!wh} onClick={() => void load()}>{rows ? "Lấy lại số tồn sổ sách" : "Lấy số tồn sổ sách"}</button>
        {rows && <><button className="btn" disabled={!left} onClick={fill}>Dòng chưa đếm lấy bằng sổ sách</button>
          <button className="btn" onClick={() => setRows([...rows, { k: uid(), item: "", name: "", unit: "", account: "", book: "0", bookAmt: 0, counted: "", poor: "", lost: "", gain: 0, note: "", added: true }])}><Icon name="plus" size={15} /> Hàng ngoài sổ</button>
          <label className="chk"><input type="checkbox" checked={only} onChange={(e) => setOnly(e.target.checked)} /> Chỉ xem dòng chênh lệch</label></>}
      </div>
      {rows && <div className="slipgrid"><table className="grid edit compact u-w-100pc">
        <thead><tr><th className="u-w-120">Mã hàng</th><th>Tên hàng</th><th className="u-w-50">ĐVT</th><th style={{ width: 55 }}>TK</th><th className="num u-w-80">SL sổ sách</th><th className="num u-w-90">SL thực tế</th><th className="num" style={{ width: 75 }}>Chênh lệch</th><th className="num u-w-85">Kém phẩm chất</th><th className="num u-w-85">Mất phẩm chất</th><th className="num u-w-120">Giá trị thừa</th><th>Nguyên nhân, ghi chú</th></tr></thead>
        <tbody>{shown.map((r) => { const d = r.counted.trim() ? diffOf(r) : 0; return (
          <tr key={r.k}>
            <td>{r.added ? <Picker items={itemPick} value={r.item} placeholder="Mã hàng" onChange={(v) => { const i = cat.items.find((x) => x.code === v); edit(r.k, { item: v, name: i?.name ?? "", unit: i?.unit ?? "", account: i?.inventory_account ?? "" }); }} /> : r.item}</td>
            <td>{r.name}</td><td>{r.unit}</td><td>{r.account}</td><td className="num">{qtyShow(r.book)}</td>
            <td><input className="num" aria-label={`Số đếm ${r.item}`} value={r.counted} onChange={(e) => edit(r.k, { counted: e.target.value, gain: 0 })} /></td>
            <td className={"num" + (d < 0 ? " bad" : "")}>{d ? qtyShow(String(d)) : ""}</td>
            <td><input className="num" aria-label={`Kém phẩm chất ${r.item}`} value={r.poor} onChange={(e) => edit(r.k, { poor: e.target.value })} /></td><td><input className="num" aria-label={`Mất phẩm chất ${r.item}`} value={r.lost} onChange={(e) => edit(r.k, { lost: e.target.value })} /></td>
            <td>{d > 0 && <MoneyInput className="num" aria-label={`Giá trị thừa ${r.item}`} value={r.gain || gainOf(r)} onValue={(n) => edit(r.k, { gain: n })} />}</td>
            <td><input aria-label={`Ghi chú ${r.item}`} value={r.note} onChange={(e) => edit(r.k, { note: e.target.value })} /></td>
          </tr>); })}
          {!shown.length && <tr><td colSpan={11} className="muted">{only ? "Không có dòng chênh lệch." : "Kho không có hàng theo sổ sách vào ngày này. Thêm hàng ngoài sổ nếu đếm thấy."}</td></tr>}</tbody></table></div>}
      <div className="form2 u-mt-10"><label>Kết luận</label><textarea aria-label="Kết luận" rows={2} value={h.conclusion} onChange={(e) => setH({ ...h, conclusion: e.target.value })} /></div>
      <p className="muted small u-mb-0">Xử lý chênh lệch: phần thiếu xuất kho Nợ 1381 (giá vốn ghi khi tính giá xuất), phần thừa nhập kho Có 3381. Sau khi có quyết định, bấm Ghi quyết định xử lý để kết chuyển 1381, 3381.</p>
    </Modal>
  );
}

export const RESOLVE: { side: "loss" | "gain"; label: string; acc: string }[] = [
  { side: "loss", label: "Bắt bồi thường", acc: "1388" }, { side: "loss", label: "Trừ vào lương", acc: "334" }, { side: "loss", label: "Hao hụt tính vào giá vốn", acc: "632" }, { side: "loss", label: "Tổn thất tính vào chi phí khác", acc: "811" },
  { side: "gain", label: "Ghi thu nhập khác", acc: "711" }, { side: "gain", label: "Ghi giảm giá vốn", acc: "632" }, { side: "gain", label: "Phải trả chủ hàng", acc: "3388" },
];

function ResolveDialog({ c, onClose }: { c: StockCount; onClose: () => void }) {
  const { bump, leafAccounts, objects } = useApp();
  const loss = c.loss_value - c.loss_resolved, gain = c.gain_value - c.gain_resolved;
  const leaf = (p: string) => leafAccounts.find((a) => a.code === p)?.code ?? leafAccounts.find((a) => a.code.startsWith(p))?.code ?? "";
  const mk = (i: number, amount: number) => ({ k: uid(), how: i, account: leaf(RESOLVE[i].acc), amount, obj: "", memo: "" });
  const [ls, setLs] = useState(() => [...(loss > 0 ? [mk(0, loss)] : []), ...(gain > 0 ? [mk(4, gain)] : [])]);
  const [date, setDate] = useState(isoToday() < c.date ? c.date : isoToday());
  const [dec, setDec] = useState("");
  const [err, setErr] = useState("");
  const set = (k: string, p: Partial<(typeof ls)[number]>) => setLs((x) => x.map((l) => (l.k === k ? { ...l, ...p } : l)));
  const aw = useAccWarn();
  const accs = leafAccounts.map((a) => ({ value: a.code, code: a.code, name: a.name }));
  const objs = objects.filter((o) => o.active).map((o) => ({ value: o.code, code: o.code, name: o.name }));
  const save = async () => {
    setErr("");
    try {
      await api.post(`/stock/counts/${c.id}/resolutions`, { date, decision: dec.trim(), lines: ls.map((l) => ({ side: RESOLVE[l.how].side, account: l.account, amount: l.amount, object_code: l.obj || null, memo: l.memo.trim() || RESOLVE[l.how].label })) });
      bump(); toast("Đã ghi quyết định xử lý chênh lệch kiểm kê."); onClose();
    } catch (e) { setErr(errText(e)); }
  };
  return (
    <Modal wide="xl" title={`Quyết định xử lý, biên bản ${c.doc_no}`} onClose={onClose} footer={<><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" disabled={!ls.length} onClick={() => void save()}>Ghi sổ</button></>}>
      {err && <div className="alert err" role="alert">{err}</div>}
      <div className="stockkpis"><div>Thiếu chờ xử lý (1381)<b>{moneyZ(loss)}</b></div><div>Thừa chờ xử lý (3381)<b>{moneyZ(gain)}</b></div></div>
      {c.loss_uncosted > 0 && <div className="alert warn">Còn {c.loss_uncosted} dòng thiếu chưa có giá xuất. Chạy Tính giá xuất kho trước để biết đủ giá trị thiếu.</div>}
      <div className="form4"><label>Ngày ghi sổ</label><DateInput aria-label="Ngày xử lý" value={date} onChange={(e) => setDate(e.target.value)} /><label>Quyết định số</label><input aria-label="Quyết định" value={dec} onChange={(e) => setDec(e.target.value)} placeholder="Số, ngày quyết định" /></div>
      <div className="slipgrid"><table className="grid edit u-w-100pc"><thead><tr><th>Cách xử lý</th><th className="u-w-120">Tài khoản</th><th className="u-w-170">Đối tượng</th><th className="num u-w-140">Số tiền</th><th>Diễn giải</th><th className="u-w-32" /></tr></thead>
        <tbody>{ls.map((l, i) => <tr key={l.k}>
          <td><select aria-label={`Cách xử lý ${i + 1}`} value={l.how} onChange={(e) => { const n = Number(e.target.value); set(l.k, { how: n, account: leaf(RESOLVE[n].acc) }); }}>{RESOLVE.map((r, n) => ((r.side === "loss" ? loss : gain) > 0 ? <option key={r.label + r.side} value={n}>{r.side === "loss" ? "Thiếu: " : "Thừa: "}{r.label}</option> : null))}</select></td>
          <td><Picker label={`TK xử lý dòng ${i + 1}`} items={accs} value={l.account} placeholder={aw.blankHint(RESOLVE[l.how].side === "loss" ? "debit" : "credit")} warn={aw.cell({ line: i + 1, fields: ["debit", "credit"], code: l.account, side: RESOLVE[l.how].side === "loss" ? "debit" : "credit", what: "tài khoản xử lý" })} onChange={(v) => set(l.k, { account: v })} /></td><td><Picker items={objs} value={l.obj} placeholder="Nếu TK cần" onChange={(v) => set(l.k, { obj: v })} /></td>
          <td><MoneyInput className="num" aria-label={`Số tiền ${i + 1}`} value={l.amount} onValue={(n) => set(l.k, { amount: n })} /></td><td><input aria-label={`Diễn giải ${i + 1}`} value={l.memo} onChange={(e) => set(l.k, { memo: e.target.value })} placeholder={RESOLVE[l.how].label} /></td>
          <td><button className="iconbtn small" aria-label="Xóa dòng" onClick={() => setLs(ls.filter((x) => x.k !== l.k))}><Icon name="trash" size={15} /></button></td></tr>)}</tbody></table></div>
      <div className="gridbtns"><button className="btn" onClick={() => setLs([...ls, mk(loss > 0 ? 2 : 4, 0)])}><Icon name="plus" size={15} /> Thêm dòng</button></div>
      {!!c.resolutions.length && <><h4>Đã xử lý</h4><table className="grid compact"><tbody>{c.resolutions.map((r) => <tr key={r.id}><td>{dmy(r.date)}</td><td>{r.decision}</td><td>{vnoCell(r)}</td><td className="num">{money(r.loss_amount || r.gain_amount)}</td></tr>)}</tbody></table></>}
    </Modal>
  );
}

export function StockCountsView() {
  const { bump } = useApp();
  const header = usePrintHeader();
  const { data, error, loading } = useLoad(() => api.get<StockCount[]>("/stock/counts"), []);
  const old = useLoad(() => api.get<Stocktake[]>("/stock/stocktakes"), []);
  const [form, setForm] = useState<{ source: StockCount | null } | null>(null);
  const [res, setRes] = useState<StockCount | null>(null);
  const act = (f: () => Promise<unknown>) => () => void f().then((x) => { if (x !== false) bump(); }, (e) => toast(errText(e), "err"));
  const why = async (title: string, msg: string, ok: string, path: string) => { const reason = await askReason(title, msg, { ok }); if (!reason) return false; await api.post(path, { reason }); return true; };
  const waiting = (c: StockCount) => c.status === "processed" && (c.loss_value - c.loss_resolved > 0 || c.gain_value - c.gain_resolved > 0 || c.loss_uncosted > 0);
  const lastRes = (c: StockCount) => c.resolutions[c.resolutions.length - 1];
  const dead = (c: StockCount) => (c.status === "cancelled" ? "biên bản đã hủy" : undefined);
  const print = (c: StockCount) => { if (!printHtml(`Biên bản kiểm kê ${c.doc_no}`, countHtml(c, printUnitOf(header)))) toast("Trình duyệt chặn cửa sổ in.", "err"); };
  return (
    <div className="listpage">
      <div className="toolbar"><span className="muted small">Lập biên bản, đếm và cất nháp; đủ số thì xử lý chênh lệch vào sổ kho; có quyết định thì ghi xử lý 1381, 3381.</span><div className="spacer" /><button className="btn primary" onClick={() => setForm({ source: null })}><Icon name="plus" size={15} /> Lập biên bản kiểm kê</button></div>
      <DataTable<StockCount> rows={data ?? []} rowKey={(r) => String(r.id)} loading={loading} error={error} empty="Chưa có biên bản kiểm kê nào." rowClass={(r) => (r.status === "cancelled" ? "muted" : "")} onOpen={(r) => (r.status === "draft" ? setForm({ source: r }) : print(r))}
        cols={[
          { key: "d", title: "Ngày", width: 95, render: (r) => dmy(r.date) },
          { key: "n", title: "Số biên bản", width: 125, render: (r) => <a className="link" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => (r.status === "draft" ? setForm({ source: r }) : print(r))}>{r.doc_no}</a>, text: (r) => r.doc_no },
          { key: "w", title: "Kho", width: 170, render: (r) => `${r.warehouse} ${r.warehouse_name}` }, { key: "p", title: "Mục đích", render: (r) => r.purpose }, { key: "l", title: "Mặt hàng", width: 75, align: "right", render: (r) => r.lines.length },
          { key: "x", title: "Thừa, thiếu", width: 95, align: "right", render: (r) => `${r.surplus_lines}, ${r.shortage_lines}` },
          { key: "lo", title: "Thiếu chờ xử lý", width: 125, align: "right", render: (r) => (r.status !== "processed" ? "" : r.loss_uncosted ? <span className="muted small">chờ tính giá</span> : money(r.loss_value - r.loss_resolved)), sum: (r) => (r.status === "processed" ? r.loss_value - r.loss_resolved : 0) },
          { key: "ga", title: "Thừa chờ xử lý", width: 125, align: "right", render: (r) => (r.status === "processed" ? money(r.gain_value - r.gain_resolved) : ""), sum: (r) => (r.status === "processed" ? r.gain_value - r.gain_resolved : 0) },
          { key: "s", title: "Trạng thái", width: 150, render: (r) => <span className={`badge ${r.status === "processed" ? (waiting(r) ? "submitted" : "posted") : r.status}`}>{r.status === "processed" && waiting(r) ? "Chờ quyết định xử lý" : COUNT_STATUS[r.status]}</span> },
          { key: "m", title: "", width: 44, noExport: true, noSort: true, render: (r) => <RowMenu label={`biên bản ${r.doc_no}`} items={[
            { label: "Sửa", run: () => setForm({ source: r }), disabled: dead(r) ?? (r.status === "processed" ? "mở lại biên bản trước" : undefined) },
            { label: "Xử lý chênh lệch", run: act(() => api.post(`/stock/counts/${r.id}/process`, {})), disabled: dead(r) ?? (r.status === "processed" ? "đã xử lý" : undefined) },
            { label: "Ghi quyết định xử lý", run: () => setRes(r), disabled: waiting(r) ? undefined : "không còn số chờ xử lý" },
            { label: "Hủy quyết định gần nhất", run: act(() => why("Hủy quyết định xử lý", "Bút toán xử lý 1381, 3381 của quyết định gần nhất được hủy.", "Hủy quyết định", `/stock/counts/${r.id}/resolutions/${lastRes(r)?.id}/cancel`)), disabled: lastRes(r) ? undefined : "chưa có quyết định" },
            { label: "Mở lại biên bản", run: act(() => why(`Mở lại biên bản ${r.doc_no}`, "Các phiếu nhập thừa, xuất thiếu đã sinh ra được hủy; biên bản về trạng thái chưa xử lý.", "Mở lại", `/stock/counts/${r.id}/reopen`)), disabled: r.status === "processed" ? (r.resolutions.length ? "hủy quyết định xử lý trước" : undefined) : "chưa xử lý" },
            { label: "In biên bản 05-VT", run: () => print(r) },
            { label: "Hủy biên bản", danger: true, run: act(() => why(`Hủy biên bản ${r.doc_no}`, "Biên bản chưa xử lý, hủy không ảnh hưởng tồn kho.", "Hủy biên bản", `/stock/counts/${r.id}/cancel`)), disabled: r.status === "draft" ? undefined : dead(r) ?? "mở lại biên bản trước" },
          ]} /> },
        ]} />
      {!!old.data?.length && <div className="panel"><div className="panelhead">Kiểm kê từng mặt hàng lập trước đây</div>
        <DataTable<Stocktake> rows={old.data} rowKey={(r) => String(r.id)} cols={[
          { key: "d", title: "Ngày", width: 100, render: (r) => dmy(r.date) }, { key: "i", title: "Mã hàng", width: 110, render: (r) => r.item }, { key: "w", title: "Kho", width: 80, render: (r) => r.warehouse }, { key: "b", title: "SL sổ sách", width: 100, align: "right", render: (r) => qtyShow(r.book_qty) },
          { key: "c", title: "SL thực tế", width: 100, align: "right", render: (r) => qtyShow(r.counted_qty) }, { key: "x", title: "Chênh lệch", width: 100, align: "right", render: (r) => <span className={Number(r.diff_qty) < 0 ? "bad" : ""}>{qtyShow(r.diff_qty)}</span> }, { key: "a", title: "Giá trị", width: 120, align: "right", render: (r) => money(r.amount ?? 0) },
          { key: "m", title: "Diễn giải", render: (r) => r.memo }, { key: "z", title: "", width: 60, noExport: true, render: (r) => <button className="btn ghost small" onClick={act(() => why("Hủy biên bản kiểm kê", "Các phiếu nhập, xuất sinh ra từ biên bản cũng bị hủy theo.", "Hủy biên bản", `/stock/stocktakes/${r.id}/cancel`))}>Hủy</button> },
        ]} /></div>}
      {form && <CountForm source={form.source} onClose={() => setForm(null)} />}
      {res && <ResolveDialog c={res} onClose={() => setRes(null)} />}
    </div>
  );
}
