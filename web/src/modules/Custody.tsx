import { ReportMeta, RhTitle } from "../components/ReportHead";
import { useMemo, useState } from "react";
import { linkKey } from "../a11y";
import { api, errText } from "../api";
import { askReason } from "../components/Ask";
import { DataTable, type Col } from "../components/DataTable";
import { DateInput } from "../components/DateInput";
import { Icon } from "../components/Icons";
import { Modal } from "../components/Modal";
import { MoneyInput } from "../components/MoneyInput";
import { Picker } from "../components/Picker";
import { initRange, RangeBar, type Range } from "../components/RangeBar";
import { RowMenu } from "../components/RowMenu";
import { toast } from "../components/Toast";
import { qtyShow, qtyToApi, useStockCatalog } from "../components/TradeForm";
import { dmy, isoToday, money, moneyZ, uid } from "../format";
import { esc, ngay, openPrintWindow, sigs, unitHead, writePrint, type PrintUnit } from "../print";
import { useApp, useLoad } from "../store";
import { printUnitOf, usePrintHeader } from "./Books";

export interface CLine { item: string; name: string; unit: string; lot_no: string; expiry: string | null; qty: string; value: number; disposal: string; note: string }
export interface CDoc { id: number; kind: "in" | "out"; purpose: string; doc_no: string; date: string; partner: string; partner_name: string; person: string; contract: string; place: string; memo: string; status: string; cancel_reason: string; version: number; created_by: string; lines: CLine[]; value: number }
export interface CBalance { purpose: string; partner: string; partner_name: string; item: string; name: string; unit: string; lot_no: string; expiry: string | null; opening_qty: string; opening_value: number; in_qty: string; in_value: number; out_qty: string; out_value: number; closing_qty: string; closing_value: number }
interface CEntry { doc_id: number; doc_no: string; date: string; kind: string; purpose: string; partner: string; partner_name: string; item: string; name: string; unit: string; lot_no: string; qty: string; value: number; disposal: string; left_qty: string; left_value: number; memo: string }

export const PURPOSE: Record<string, string> = { keep: "Giữ hộ", process: "Nhận gia công", consign: "Nhận bán hộ, ký gửi" };
export const DISPOSAL: Record<string, string> = { returned: "Trả lại chủ hàng", used: "Đưa vào gia công", sold: "Đã bán hộ", lost: "Mất, hỏng" };
const TITLE = { in: "Phiếu nhận hàng giữ hộ", out: "Phiếu xuất hàng giữ hộ" };

interface FLine { k: string; item: string; name: string; unit: string; lot: string; hsd: string; qty: string; value: number; disposal: string; note: string }
interface Form { kind: "in" | "out"; purpose: string; no: string; date: string; partner: string; person: string; contract: string; place: string; memo: string; lines: FLine[] }
const blank = (): FLine => ({ k: uid(), item: "", name: "", unit: "", lot: "", hsd: "", qty: "", value: 0, disposal: "returned", note: "" });

export function buildCustody(f: Form, version?: number): { body?: object; error?: string } {
  if (!f.partner) return { error: "Chọn chủ hàng." };
  if (!f.date) return { error: "Chọn ngày phiếu." };
  const used = f.lines.filter((l) => l.item || l.name.trim() || l.qty.trim());
  if (!used.length) return { error: "Phiếu chưa có dòng hàng nào." };
  for (const [i, l] of used.entries()) {
    if (!l.item && !l.name.trim()) return { error: `Dòng ${i + 1}: nhập tên hàng hoặc chọn mã hàng.` };
    if (!(Number(qtyToApi(l.qty)) > 0)) return { error: `Dòng ${i + 1}: số lượng phải lớn hơn 0.` };
    if (l.hsd && !l.lot.trim()) return { error: `Dòng ${i + 1}: có hạn dùng thì phải có số lô.` };
  }
  return {
    body: {
      kind: f.kind, purpose: f.purpose, doc_no: f.no.trim() || null, date: f.date, partner: f.partner, person: f.person.trim(), contract: f.contract.trim(), place: f.place.trim(), memo: f.memo.trim(), version: version ?? null,
      lines: used.map((l) => ({ item: l.item, name: l.name.trim(), unit: l.unit.trim(), lot_no: l.lot.trim(), expiry: l.hsd || null, qty: qtyToApi(l.qty), value: f.kind === "in" ? l.value : 0, disposal: f.kind === "out" ? l.disposal : "", note: l.note.trim() })),
    },
  };
}

export function custodyHtml(d: CDoc, u: PrintUnit): string {
  const rows = d.lines.map((l, i) => `<tr><td class="c">${i + 1}</td><td>${esc(l.name)}${l.lot_no ? ` (lô ${esc(l.lot_no)}${l.expiry ? `, HSD ${dmy(l.expiry)}` : ""})` : ""}</td><td class="c">${esc(l.item)}</td><td class="c">${esc(l.unit)}</td><td class="n">${esc(qtyShow(l.qty))}</td><td class="n">${l.value ? money(l.value) : ""}</td><td>${esc([d.kind === "out" ? DISPOSAL[l.disposal] : "", l.note].filter(Boolean).join(", "))}</td></tr>`).join("");
  return `${unitHead(u, "")}
<h1>${TITLE[d.kind].toUpperCase()}</h1><div class="c i">${ngay(d.date)}</div><div class="c">Số: ${esc(d.doc_no)}</div>
<div class="row">Chủ hàng: <b>${esc(d.partner_name)}</b> (${esc(d.partner)})</div><div class="row">Hình thức: ${esc(PURPOSE[d.purpose])}${d.contract ? `. Theo hợp đồng số ${esc(d.contract)}` : ""}${d.place ? `. Nơi để hàng: ${esc(d.place)}` : ""}</div>
<div class="row">Người giao, nhận: <span class="dot">${esc(d.person)}</span></div><div class="row">Lý do: <span class="dot">${esc(d.memo)}</span></div>
<table class="l"><thead><tr><th>STT</th><th>Tên hàng</th><th>Mã</th><th>ĐVT</th><th>Số lượng</th><th>Giá trị</th><th>Ghi chú</th></tr></thead><tbody>${rows}
<tr><td></td><td><b>Cộng</b></td><td></td><td></td><td></td><td class="n"><b>${money(d.value)}</b></td><td></td></tr></tbody></table>
<div class="row i">Hàng thuộc sở hữu của chủ hàng, không ghi vào hàng tồn kho của đơn vị.</div>
${sigs([["Người lập phiếu", "(Ký, họ tên)"], [d.kind === "in" ? "Người giao hàng" : "Người nhận hàng", "(Ký, họ tên)"], ["Thủ kho", "(Ký, họ tên)", u.storekeeper], ["Kế toán trưởng", "(Ký, họ tên)", u.chief]])}`;
}

const keyOf = (r: { item: string; name: string; unit: string; lot_no: string }) => [r.item || r.name.toLowerCase(), r.unit, r.lot_no].join("|");

function CustodyDialog({ kind, source, onClose }: { kind: "in" | "out"; source?: CDoc; onClose: () => void }) {
  const { objects, bump } = useApp();
  const { items } = useStockCatalog();
  const [f, setF] = useState<Form>(() => ({
    kind, purpose: source?.purpose ?? "keep", no: source?.doc_no ?? "", date: source?.date ?? isoToday(), partner: source?.partner ?? "", person: source?.person ?? "", contract: source?.contract ?? "", place: source?.place ?? "", memo: source?.memo ?? "",
    lines: source ? source.lines.map((l) => ({ k: uid(), item: l.item, name: l.name, unit: l.unit, lot: l.lot_no, hsd: l.expiry ?? "", qty: qtyShow(l.qty), value: l.value, disposal: l.disposal || "returned", note: l.note })) : [blank(), blank()],
  }));
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const [key] = useState(uid);
  const set = (p: Partial<Form>) => setF((x) => ({ ...x, ...p }));
  const line = (k: string, p: Partial<FLine>) => setF((x) => ({ ...x, lines: x.lines.map((l) => (l.k === k ? { ...l, ...p } : l)) }));
  const itemPick = useMemo(() => items.filter((i) => i.active).map((i) => ({ value: i.code, code: i.code, name: i.name, hint: i.unit })), [items]);
  const held = useLoad(() => (kind === "out" && f.date ? api.get<CBalance[]>("/custody/balance", { from: f.date, to: f.date }).catch(() => [] as CBalance[]) : Promise.resolve([] as CBalance[])), [kind, f.date]).data ?? [];
  const mine = held.filter((b) => b.partner === f.partner && b.purpose === f.purpose && Number(b.closing_qty) > 0);
  const add = (b: CBalance) => setF((x) => ({ ...x, lines: [...x.lines.filter((l) => l.item || l.name.trim() || l.qty.trim()), { ...blank(), item: b.item, name: b.name, unit: b.unit, lot: b.lot_no, hsd: b.expiry ?? "", qty: qtyShow(b.closing_qty) }] }));
  const inForm = new Set(f.lines.map((l) => keyOf({ item: l.item, name: l.name, unit: l.unit, lot_no: l.lot })));
  const save = async () => {
    const b = buildCustody(f, source?.version);
    if (b.error) { setErr(b.error); return; }
    setBusy(true); setErr("");
    try { const d = source ? await api.put<CDoc>(`/custody/docs/${source.id}`, b.body!) : await api.post<CDoc>("/custody/docs", b.body!, key); bump(); toast(`Đã cất phiếu ${d.doc_no}.`); onClose(); }
    catch (e) { setErr(errText(e)); } finally { setBusy(false); }
  };
  return (
    <Modal wide="xl" title={source ? `Sửa phiếu ${source.doc_no}` : TITLE[kind]} onClose={onClose} footer={<><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" disabled={busy} onClick={() => void save()}>Cất</button></>}>
      {err && <div className="alert err" role="alert">{err}</div>}
      <div className="form4 sliphead">
        <label>Hình thức</label><select aria-label="Hình thức" value={f.purpose} onChange={(e) => set({ purpose: e.target.value })}>{Object.entries(PURPOSE).map(([k, t]) => <option key={k} value={k}>{t}</option>)}</select>
        <label>Số phiếu</label><input aria-label="Số phiếu" value={f.no} placeholder="Tự cấp khi cất" onChange={(e) => set({ no: e.target.value })} />
        <label>Ngày</label><DateInput aria-label="Ngày phiếu" value={f.date} onChange={(e) => set({ date: e.target.value })} />
        <label>Chủ hàng (*)</label><Picker items={objects.filter((o) => o.active).map((o) => ({ value: o.code, code: o.code, name: o.name, hint: o.tax_code }))} value={f.partner} label="Chủ hàng" placeholder="Mã đối tượng" onChange={(v) => set({ partner: v })} />
        <label>Hợp đồng số</label><input aria-label="Hợp đồng số" value={f.contract} onChange={(e) => set({ contract: e.target.value })} />
        <label>{kind === "in" ? "Người giao" : "Người nhận"}</label><input aria-label="Người giao nhận" value={f.person} onChange={(e) => set({ person: e.target.value })} />
        <label>Nơi để hàng</label><input aria-label="Nơi để hàng" value={f.place} onChange={(e) => set({ place: e.target.value })} />
        <label>Diễn giải</label><input className="full" aria-label="Diễn giải" value={f.memo} onChange={(e) => set({ memo: e.target.value })} />
      </div>
      {kind === "out" && f.partner && (mine.length ? <div className="gridbtns u-fwr-wrap"><span className="muted small">Đang giữ của {f.partner}:</span>{mine.map((b) => <button key={keyOf(b)} className="btn small" disabled={inForm.has(keyOf(b))} onClick={() => add(b)}>{b.name}{b.lot_no ? ` lô ${b.lot_no}` : ""}: {qtyShow(b.closing_qty)} {b.unit}</button>)}</div>
        : <p className="muted small">Không giữ hàng nào của chủ hàng này theo hình thức đã chọn đến ngày {dmy(f.date)}.</p>)}
      <div className="slipgrid"><table className="grid edit"><thead><tr><th className="u-w-32">#</th><th className="u-w-130">Mã hàng</th><th style={{ minWidth: 160 }}>Tên hàng</th><th className="u-w-80">ĐVT</th><th className="u-w-95">Số lô</th><th className="u-w-120">Hạn dùng</th><th className="u-w-90 u-ta-right">Số lượng</th>
        {kind === "in" ? <th className="u-w-130 u-ta-right">Giá trị</th> : <th className="u-w-150">Lý do xuất</th>}<th className="u-w-140">Ghi chú</th><th className="u-w-32" /></tr></thead>
        <tbody>{f.lines.map((l, i) => (
          <tr key={l.k}><td className="center muted">{i + 1}</td>
            <td><Picker label={`Mã hàng dòng ${i + 1}`} items={itemPick} value={l.item} placeholder="Nếu có mã" onChange={(v) => { const it = items.find((x) => x.code === v); line(l.k, { item: v, ...(it ? { name: it.name, unit: it.unit } : {}) }); }} /></td>
            <td><input aria-label={`Tên hàng dòng ${i + 1}`} value={l.name} onChange={(e) => line(l.k, { name: e.target.value })} /></td>
            <td><input aria-label={`Đơn vị tính dòng ${i + 1}`} value={l.unit} readOnly={!!l.item} onChange={(e) => line(l.k, { unit: e.target.value })} /></td>
            <td><input aria-label={`Số lô dòng ${i + 1}`} value={l.lot} onChange={(e) => line(l.k, { lot: e.target.value })} /></td>
            <td><DateInput aria-label={`Hạn dùng dòng ${i + 1}`} value={l.hsd} onChange={(e) => line(l.k, { hsd: e.target.value })} /></td>
            <td><input className="num" aria-label={`Số lượng dòng ${i + 1}`} value={l.qty} onChange={(e) => line(l.k, { qty: e.target.value })} /></td>
            <td>{kind === "in" ? <MoneyInput className="num" aria-label={`Giá trị dòng ${i + 1}`} value={l.value} onValue={(n) => line(l.k, { value: n })} /> : <select aria-label={`Lý do xuất dòng ${i + 1}`} value={l.disposal} onChange={(e) => line(l.k, { disposal: e.target.value })}>{Object.entries(DISPOSAL).map(([k, t]) => <option key={k} value={k}>{t}</option>)}</select>}</td>
            <td><input aria-label={`Ghi chú dòng ${i + 1}`} value={l.note} onChange={(e) => line(l.k, { note: e.target.value })} /></td>
            <td className="center">{f.lines.length > 1 && <button className="iconbtn small" aria-label="Xóa dòng" onClick={() => set({ lines: f.lines.filter((x) => x.k !== l.k) })}><Icon name="trash" size={15} /></button>}</td></tr>))}</tbody></table></div>
      <div className="slipfoot"><button className="btn" onClick={() => set({ lines: [...f.lines, blank()] })}><Icon name="plus" size={15} /> Thêm dòng</button></div>
      <p className="muted small u-mb-0">{kind === "in" ? "Không ghi sổ cái. Giá trị ghi theo hợp đồng hoặc hóa đơn của chủ hàng, để thuyết minh và làm căn cứ bồi thường khi mất, hỏng." : "Không ghi sổ cái. Giá trị xuất VAB tính theo bình quân của số đang giữ. Tiền công giữ hộ, gia công, hoa hồng bán hộ lập ở Bán hàng; hàng mất phải bồi thường ghi ở Tổng hợp: Nợ 1388 khi người làm mất đền, Nợ 811 khi đơn vị chịu, Có 3388."}</p>
    </Modal>
  );
}

const VIEWS = [["docs", "Phiếu nhận, phiếu xuất"], ["balance", "Nhận, xuất, còn giữ"], ["entries", "Sổ chi tiết hàng giữ hộ"]] as const;
export function CustodyScreen() {
  const { bump, dataRev } = useApp();
  const header = usePrintHeader();
  const [v, setV] = useState<(typeof VIEWS)[number][0]>("docs");
  const [range, setRange] = useState<Range>(initRange("year"));
  const [purpose, setPurpose] = useState("");
  const [partner, setPartner] = useState("");
  const [only, setOnly] = useState<CBalance | null>(null);
  const [dlg, setDlg] = useState<{ kind: "in" | "out"; source?: CDoc } | null>(null);
  const q = { from: range.from, to: range.to };
  const docs = useLoad(() => (v === "docs" ? api.get<CDoc[]>("/custody/docs", q) : Promise.resolve([])), [v, range.from, range.to, dataRev]);
  const bal = useLoad(() => (v === "balance" ? api.get<CBalance[]>("/custody/balance", q) : Promise.resolve([])), [v, range.from, range.to, dataRev]);
  const ent = useLoad(() => (v === "entries" ? api.get<CEntry[]>("/custody/entries", q) : Promise.resolve([])), [v, range.from, range.to, dataRev]);
  const all: { partner: string; partner_name: string }[] = v === "docs" ? docs.data ?? [] : v === "balance" ? bal.data ?? [] : ent.data ?? [];
  const owners = [...new Map(all.map((r) => [r.partner, r.partner_name])).entries()].sort();
  const keep = (r: { purpose: string; partner: string }) => (!purpose || r.purpose === purpose) && (!partner || r.partner === partner);
  const same = (r: CEntry) => !only || (r.purpose === only.purpose && r.partner === only.partner && keyOf(r) === keyOf(only));
  const print = (d: CDoc) => { const w = openPrintWindow(); if (w) writePrint(w, `${TITLE[d.kind]} ${d.doc_no}`, custodyHtml(d, printUnitOf(header))); };
  const cancel = async (d: CDoc) => {
    const reason = await askReason(`Hủy phiếu ${d.doc_no}`, "Phiếu hủy không tính vào số còn giữ, vẫn nằm trong danh sách để tra cứu.", { ok: "Hủy phiếu" });
    if (!reason) return;
    try { await api.post(`/custody/docs/${d.id}/cancel`, { reason }); bump(); toast(`Đã hủy phiếu ${d.doc_no}.`); } catch (e) { toast(errText(e), "err"); }
  };
  const openEntry = (id: number) => void api.get<CDoc>(`/custody/docs/${id}`).then((d) => setDlg({ kind: d.kind, source: d }), (e) => toast(errText(e), "err"));
  const dcols: Col<CDoc>[] = [
    { key: "d", title: "Ngày", width: 92, render: (r) => dmy(r.date) }, { key: "n", title: "Số phiếu", width: 120, render: (r) => (r.status === "cancelled" ? r.doc_no : <a className="link" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => setDlg({ kind: r.kind, source: r })}>{r.doc_no}</a>), text: (r) => r.doc_no },
    { key: "k", title: "Phiếu", width: 70, render: (r) => (r.kind === "in" ? "Nhận" : "Xuất") }, { key: "p", title: "Hình thức", width: 140, render: (r) => PURPOSE[r.purpose] },
    { key: "o", title: "Chủ hàng", width: 190, render: (r) => `${r.partner} ${r.partner_name}` }, { key: "l", title: "Hàng", render: (r) => r.lines.map((l) => `${l.name}: ${qtyShow(l.qty)} ${l.unit}`).join("; ") },
    { key: "v", title: "Giá trị", width: 120, align: "right", render: (r) => money(r.value) }, { key: "c", title: "Hợp đồng", width: 110, render: (r) => r.contract },
    { key: "s", title: "Trạng thái", width: 90, render: (r) => <span className={`badge ${r.status}`} title={r.cancel_reason}>{r.status === "cancelled" ? "Đã hủy" : "Đã cất"}</span>, text: (r) => (r.status === "cancelled" ? "Đã hủy" : "Đã cất") },
    { key: "x", title: "", width: 44, noExport: true, noSort: true, render: (r) => <RowMenu label={`phiếu ${r.doc_no}`} items={[{ label: "Sửa", run: () => setDlg({ kind: r.kind, source: r }), disabled: r.status === "cancelled" ? "phiếu đã hủy" : undefined }, { label: "In phiếu", run: () => print(r) }, { label: "Hủy phiếu", danger: true, run: () => void cancel(r), disabled: r.status === "cancelled" ? "phiếu đã hủy" : undefined }]} /> },
  ];
  const bcols: Col<CBalance>[] = [
    { key: "o", title: "Chủ hàng", width: 180, render: (r) => `${r.partner} ${r.partner_name}` }, { key: "p", title: "Hình thức", width: 130, render: (r) => PURPOSE[r.purpose] }, { key: "n", title: "Tên hàng", render: (r) => (r.item ? `${r.item} ${r.name}` : r.name) },
    { key: "l", title: "Số lô", width: 90, render: (r) => r.lot_no }, { key: "u", title: "ĐVT", width: 60, render: (r) => r.unit },
    { key: "oq", title: "SL đầu kỳ", width: 80, align: "right", render: (r) => qtyShow(r.opening_qty) }, { key: "iq", title: "SL nhận", width: 80, align: "right", render: (r) => qtyShow(r.in_qty) }, { key: "xq", title: "SL xuất", width: 80, align: "right", render: (r) => qtyShow(r.out_qty) },
    { key: "cq", title: "SL còn giữ", width: 90, align: "right", render: (r) => <b>{qtyShow(r.closing_qty)}</b>, text: (r) => qtyShow(r.closing_qty) },
    { key: "oa", title: "Giá trị đầu kỳ", width: 115, align: "right", render: (r) => money(r.opening_value), sum: (r) => r.opening_value }, { key: "ia", title: "Giá trị nhận", width: 115, align: "right", render: (r) => money(r.in_value), sum: (r) => r.in_value },
    { key: "xa", title: "Giá trị xuất", width: 115, align: "right", render: (r) => money(r.out_value), sum: (r) => r.out_value }, { key: "ca", title: "Giá trị còn giữ", width: 120, align: "right", render: (r) => money(r.closing_value), sum: (r) => r.closing_value },
  ];
  const ecols: Col<CEntry>[] = [
    { key: "d", title: "Ngày", width: 92, render: (r) => dmy(r.date) }, { key: "n", title: "Số phiếu", width: 120, render: (r) => <a className="link" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => openEntry(r.doc_id)}>{r.doc_no}</a>, text: (r) => r.doc_no },
    { key: "o", title: "Chủ hàng", width: 170, render: (r) => `${r.partner} ${r.partner_name}` }, { key: "h", title: "Tên hàng", render: (r) => r.name + (r.lot_no ? ` (lô ${r.lot_no})` : "") }, { key: "u", title: "ĐVT", width: 60, render: (r) => r.unit },
    { key: "i", title: "SL nhận", width: 80, align: "right", render: (r) => (r.kind === "in" ? qtyShow(r.qty) : "") }, { key: "x", title: "SL xuất", width: 80, align: "right", render: (r) => (r.kind === "out" ? qtyShow(r.qty) : "") },
    { key: "l", title: "SL còn giữ", width: 90, align: "right", render: (r) => qtyShow(r.left_qty) }, { key: "v", title: "Giá trị", width: 110, align: "right", render: (r) => money(r.value) }, { key: "w", title: "Giá trị còn giữ", width: 120, align: "right", render: (r) => moneyZ(r.left_value) },
    { key: "m", title: "Diễn giải", width: 190, render: (r) => [r.disposal ? DISPOSAL[r.disposal] : "", r.memo].filter(Boolean).join(", ") },
  ];
  const foot = `Từ ${dmy(range.from)} đến ${dmy(range.to)}. Hàng không thuộc sở hữu của đơn vị`;
  return (
    <div className="listpage">
      <div className="toolbar">
        <select aria-label="Cách xem hàng giữ hộ" value={v} onChange={(e) => { setOnly(null); setV(e.target.value as typeof v); }} className="u-fw-600">{VIEWS.map(([k, t]) => <option key={k} value={k}>{t}</option>)}</select>
        <RangeBar value={range} onChange={setRange} />
        <select aria-label="Lọc hình thức" value={purpose} onChange={(e) => setPurpose(e.target.value)}><option value="">Mọi hình thức</option>{Object.entries(PURPOSE).map(([k, t]) => <option key={k} value={k}>{t}</option>)}</select>
        <select aria-label="Lọc chủ hàng" value={partner} onChange={(e) => setPartner(e.target.value)}><option value="">Mọi chủ hàng</option>{owners.map(([c, n]) => <option key={c} value={c}>{c} {n}</option>)}</select>
        <div className="spacer" />
        {v !== "docs" && <button className="iconbtn" aria-label="In" title="In" onClick={() => window.print()}><Icon name="print" /></button>}
        <button className="btn" onClick={() => setDlg({ kind: "out" })}><Icon name="plus" size={15} /> Xuất hàng</button>
        <button className="btn primary" onClick={() => setDlg({ kind: "in" })}><Icon name="plus" size={15} /> Nhận hàng</button>
      </div>
      {v !== "docs" && <div className="reporthead"><ReportMeta /><RhTitle>{v === "balance" ? "BẢNG THEO DÕI HÀNG NHẬN GIỮ HỘ, GIA CÔNG, BÁN HỘ" : "SỔ CHI TIẾT HÀNG NHẬN GIỮ HỘ, GIA CÔNG, BÁN HỘ"}</RhTitle><div className="rh-sub">{foot}</div></div>}
      {v === "entries" && only && <div className="alert info noprint" role="status">Chỉ xem {only.name} của {only.partner_name || only.partner}, còn giữ {qtyShow(only.closing_qty)} {only.unit}. <button type="button" className="btn small" onClick={() => { setOnly(null); setV("balance"); }}>← Quay lại bảng còn giữ</button> <button type="button" className="btn small" onClick={() => setOnly(null)}>Xem đủ</button></div>}
      {v === "docs" && <DataTable cols={dcols} rows={(docs.data ?? []).filter(keep)} rowKey={(r) => String(r.id)} loading={docs.loading} error={docs.error} exportTitle="Phiếu hàng giữ hộ" rowClass={(r) => (r.status === "cancelled" ? "muted" : "")} onOpen={(r) => r.status !== "cancelled" && setDlg({ kind: r.kind, source: r })} empty="Chưa có phiếu nào trong kỳ. Bấm Nhận hàng khi nhận hàng của khách để giữ hộ, gia công hoặc bán hộ." />}
      {v === "balance" && <DataTable cols={bcols} rows={(bal.data ?? []).filter(keep)} rowKey={(r) => [r.purpose, r.partner, keyOf(r)].join("|")} onOpen={(r) => { setOnly(r); setV("entries"); }} openCol="n" openTitle="Xem các phiếu nhận, xuất" loading={bal.loading} error={bal.error} exportTitle="Hàng nhận giữ hộ" empty="Không giữ hàng nào trong kỳ." />}
      {v === "entries" && <DataTable cols={ecols} rows={(ent.data ?? []).filter((r) => keep(r) && same(r))} onOpen={(r) => openEntry(r.doc_id)} rowKey={(r) => `${r.doc_id}|${keyOf(r)}|${r.qty}`} loading={ent.loading} error={ent.error} exportTitle="Sổ chi tiết hàng giữ hộ" empty="Không có phát sinh trong kỳ." />}
      {dlg && <CustodyDialog kind={dlg.kind} source={dlg.source} onClose={() => setDlg(null)} />}
    </div>
  );
}
