import { linkKey } from "../a11y";
import { MoneyInput } from "../components/MoneyInput";
import { DateInput } from "../components/DateInput";
import { useEffect, useMemo, useState } from "react";
import { api, ApiError, errText } from "../api";
import { askConfirm, askReason, askWide } from "../components/Ask";
import { DataTable, type Col } from "../components/DataTable";
import { Icon } from "../components/Icons";
import { Modal } from "../components/Modal";
import { Picker, type PickItem } from "../components/Picker";
import { initRange, RangeBar, type Range } from "../components/RangeBar";
import { qtyShow, qtyToApi, useStockCatalog } from "../components/TradeForm";
import { dmy, isoToday, money, moneyZ, uid } from "../format";
import { useApp, useLoad } from "../store";
import type { TradeView } from "../types";
import { useVatRates, VatOptions } from "../vat";
import { partnerPick } from "./Adjust";

export type OrderKind = "quote" | "sales_order" | "purchase_order";
export const ORDER_KIND: Record<OrderKind, string> = { quote: "Báo giá", sales_order: "Đơn bán hàng", purchase_order: "Đơn mua hàng" };
const STATUS: Record<string, [string, string]> = { draft: ["Nháp", "draft"], confirmed: ["Đã chốt", "approved"], closed: ["Đã đóng", "posted"], cancelled: ["Đã hủy", "cancelled"] };
const FULFIL: Record<string, string> = { "n/a": "", none: "Chưa thực hiện", partial: "Thực hiện một phần", complete: "Đã thực hiện đủ" };

export interface OrderLineView { line_no: number; description: string; item: string | null; unit: string; qty: string; unit_price: number; amount: number; vat_code: string; vat_amount: number; fulfilled_qty: string | null; remaining_qty: string | null }
export interface OrderView {
  id: number; kind: OrderKind; order_no: string; date: string; due_date: string | null; partner: string; partner_name: string; status: string;
  memo: string; terms: string; net_amount: number; vat_amount: number; gross_amount: number; source_no: string | null; converted_to: string | null;
  cancel_reason: string; created_by: string; lines: OrderLineView[];
  documents: { voucher_id: string; voucher_no: string; date: string; invoice_no: string; net_amount: number; vat_amount: number; active: boolean }[];
  fulfilled_net: number; fulfilment: string; overdue: boolean;
 returned_net?: number;
 version?: number;
 warnings?: { code: string; message: string }[];
}

interface OLine { k: string; item: string; desc: string; qty: string; price: number; vat: string }
const blank = (): OLine => ({ k: uid(), item: "", desc: "", qty: "1", price: 0, vat: "10" });

export const lineAmount = (qty: string, price: number) => Math.round((Number(qtyToApi(qty)) || 0) * price);

export function buildOrder(kind: OrderKind, f: { date: string; due: string; partner: string; memo: string; terms: string }, lines: OLine[]) {
  if (!f.partner) return kind === "purchase_order" ? "Chọn nhà cung cấp." : "Chọn khách hàng.";
  if (f.due && f.due < f.date) return "Ngày giao hoặc hạn hiệu lực không được trước ngày lập.";
  const used = lines.filter((l) => l.item || l.desc.trim() || l.price);
  if (!used.length) return "Nhập ít nhất một dòng hàng.";
  for (const [i, l] of used.entries()) {
    if (!l.item && !l.desc.trim()) return `Dòng ${i + 1}: chọn mặt hàng hoặc ghi diễn giải.`;
    if (!(Number(qtyToApi(l.qty)) > 0)) return `Dòng ${i + 1}: số lượng phải lớn hơn 0.`;
    if (l.price < 0) return `Dòng ${i + 1}: đơn giá không được âm.`;
  }
  return {
    kind, date: f.date, due_date: f.due || null, partner: f.partner, memo: f.memo.trim(), terms: f.terms.trim(),
    lines: used.map((l) => ({ description: l.desc.trim(), item: l.item || null, qty: qtyToApi(l.qty), unit_price: l.price, vat_code: l.vat || null })),
  };
}

function OrderEditor({ kind, id, onClose }: { kind: OrderKind; id?: number; onClose: () => void }) {
  const { objects, bump, openTrade } = useApp();
  const cat = useStockCatalog();
  const partners = useMemo(() => partnerPick(objects, kind === "purchase_order" ? "supplier" : "customer"), [objects, kind]);
  const itemPick: PickItem[] = useMemo(() => cat.items.filter((i) => i.active).map((i) => ({ value: i.code, code: i.code, name: i.name, hint: i.unit })), [cat.items]);
  const [view, setView] = useState<OrderView | null>(null);
  const [f, setF] = useState({ date: isoToday(), due: "", partner: "", memo: "", terms: "" });
  const [lines, setLines] = useState<OLine[]>([blank()]);
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const [stale, setStale] = useState(false);
  const [link, setLink] = useState("");
  const show = (v: OrderView) => {
    setView(v);
    setF({ date: v.date, due: v.due_date ?? "", partner: v.partner, memo: v.memo, terms: v.terms });
    setLines(v.lines.map((l) => ({ k: uid(), item: l.item ?? "", desc: l.description, qty: qtyShow(l.qty), price: l.unit_price, vat: l.vat_code })));
  };
  useEffect(() => { if (id) api.get<OrderView>(`/orders/${id}`).then(show, (e) => setErr(errText(e))); }, [id]);
  const k = view?.kind ?? kind;
  const draft = !view || view.status === "draft";
  const tradeKind = k === "purchase_order" ? "purchase" : "sale";
  const docs = useLoad(() => (view && view.status === "confirmed" && k !== "quote"
    ? api.get<TradeView[]>("/trade/documents", { kind: tradeKind, from: view.date, to: `${new Date().getFullYear() + 1}-12-31` }) : Promise.resolve([] as TradeView[])), [view?.id, view?.status]);
  const linkable = (docs.data ?? []).filter((d) => d.active && d.partner === view?.partner && !view?.documents.some((x) => x.voucher_id === d.voucher_id));
  const rates = useVatRates([f.date], true)(f.date);
  const pct = (c: string) => Number(rates.find((r) => r.code === c)?.percent ?? 0);
  const net = lines.reduce((s, l) => s + lineAmount(l.qty, l.price), 0);
  const vat = lines.reduce((s, l) => s + Math.round((lineAmount(l.qty, l.price) * pct(l.vat)) / 100), 0);
  const setLine = (key: string, p: Partial<OLine>) => setLines((ls) => ls.map((l) => (l.k === key ? { ...l, ...p } : l)));

  const run = async (fn: () => Promise<OrderView | null>, close = false) => {
    setBusy(true); setErr(""); setStale(false);
    try {
      const v = await fn();
      bump();
      if (close || !v) onClose(); else show(v);
    } catch (e) { setErr(errText(e)); setStale(e instanceof ApiError && e.code === "version_conflict"); } finally { setBusy(false); }
  };
  const reload = () => view && void run(() => api.get<OrderView>(`/orders/${view.id}`));
  const save = () => {
    const b = buildOrder(k, f, lines);
    if (typeof b === "string") { setErr(b); return; }
    void run(() => (view ? api.put<OrderView>(`/orders/${view.id}`, { ...b, expected_version: view.version ?? null }) : api.post<OrderView>("/orders", b)));
  };
  const act = (a: "confirm" | "close" | "convert") => view && void run(() => api.post<OrderView>(`/orders/${view.id}/${a}`));
  const cancel = async () => {
    if (!view) return;
    const reason = await askReason(`Hủy ${ORDER_KIND[k].toLowerCase()} ${view.order_no}`, "Chỉ hủy được khi không còn chứng từ hiệu lực gắn vào.", { ok: "Hủy" });
    if (reason) void run(() => api.post<OrderView>(`/orders/${view.id}/cancel`, { reason }));
  };
  const del = async () => {
    if (!view || !(await askConfirm("Xóa bản nháp", `Xóa ${ORDER_KIND[k].toLowerCase()} nháp ${view.order_no}?`, { ok: "Xóa", danger: true }))) return;
    void run(async () => { await api.del(`/orders/${view.id}`); return null; }, true);
  };
  const st = view ? STATUS[view.status] : STATUS.draft;
  const title = <>{ORDER_KIND[k]} {view && <>{view.order_no} <span className={"badge " + st[1]}>{st[0]}</span></>}</>;
  return (
    <Modal wide title={title} onClose={onClose} footer={<>
      {view && draft && <button className="btn danger" disabled={busy} onClick={() => void del()}>Xóa nháp</button>}
      {view && (view.status === "draft" || view.status === "confirmed") && <button className="btn ghost" disabled={busy} onClick={() => void cancel()}>Hủy đơn</button>}
      <span className="spacer" />
      {view?.status === "confirmed" && k === "quote" && !view.converted_to && <button className="btn" disabled={busy} onClick={() => act("convert")}>Lập đơn bán hàng</button>}
      {view?.status === "confirmed" && k !== "quote" && <button className="btn" disabled={busy} onClick={() => openTrade({ kind: tradeKind })}>{k === "purchase_order" ? "Lập chứng từ mua hàng" : "Lập chứng từ bán hàng"}</button>}
      {view?.status === "confirmed" && <button className="btn" disabled={busy} onClick={() => act("close")}>Đóng đơn</button>}
      {draft && <button className="btn" data-save="" disabled={busy} onClick={save}>Lưu nháp</button>}
      {view && draft && <button className="btn primary" data-nosave="" disabled={busy} onClick={() => act("confirm")}>Chốt</button>}
      <button className="btn ghost" onClick={onClose}>Đóng</button>
    </>}>
      {err && <div className="alert err" role="alert">{err} {stale && <button type="button" className="btn small" onClick={reload}>Xem bản mới</button>}</div>}
      {!!view?.warnings?.length && <div className="alert warn">{view.warnings.map((w) => <div key={w.message}>{w.message}</div>)}</div>}
      {view?.overdue && <div className="alert warn">Đã quá ngày giao dự kiến mà chưa thực hiện đủ.</div>}
      <div className="form2">
        <label>{k === "purchase_order" ? "Nhà cung cấp (*)" : "Khách hàng (*)"}</label>
        {draft ? <Picker items={partners} value={f.partner} onChange={(v) => setF({ ...f, partner: v })} placeholder="Gõ mã hoặc tên" /> : <input readOnly value={`${view?.partner} - ${view?.partner_name}`} />}
        <label>Ngày lập</label><DateInput aria-label="Ngày lập" readOnly={!draft} value={f.date} onChange={(e) => setF({ ...f, date: e.target.value })} />
        <label>{k === "quote" ? "Hiệu lực đến" : "Ngày giao dự kiến"}</label><DateInput aria-label="Hạn" readOnly={!draft} value={f.due} onChange={(e) => setF({ ...f, due: e.target.value })} />
        <label>Diễn giải</label><input aria-label="Diễn giải" readOnly={!draft} value={f.memo} onChange={(e) => setF({ ...f, memo: e.target.value })} />
        <label>Điều khoản</label><textarea aria-label="Điều khoản" readOnly={!draft} rows={2} value={f.terms} onChange={(e) => setF({ ...f, terms: e.target.value })} placeholder="Thanh toán, giao hàng, bảo hành" />
      </div>
      <div className="gridwrap vgrid u-mt-12">
        <table className="grid edit">
          <thead><tr>
            <th className="center u-w-32">#</th><th className="u-w-130">Mã hàng</th><th>Diễn giải</th>
            <th className="u-w-85 u-ta-right">Số lượng</th><th className="u-w-115 u-ta-right">Đơn giá</th>
            <th className="u-w-125 u-ta-right">Thành tiền</th><th className="u-w-85">% thuế</th>
            {view && k !== "quote" && <th className="u-w-90 u-ta-right">Còn lại</th>}
            {draft && <th className="u-w-32" />}
          </tr></thead>
          <tbody>
            {lines.map((l, i) => (
              <tr key={l.k}>
                <td className="center muted">{i + 1}</td>
                <td>{draft ? <Picker items={itemPick} value={l.item} placeholder="Dịch vụ" onChange={(v) => setLine(l.k, { item: v, desc: l.desc || (cat.items.find((x) => x.code === v)?.name ?? "") })} /> : l.item}</td>
                <td><input aria-label={`Diễn giải dòng ${i + 1}`} readOnly={!draft} value={l.desc} onChange={(e) => setLine(l.k, { desc: e.target.value })} /></td>
                <td><input className="num" aria-label={`Số lượng dòng ${i + 1}`} readOnly={!draft} value={l.qty} onChange={(e) => setLine(l.k, { qty: e.target.value })} /></td>
                <td><MoneyInput className="num" aria-label={`Đơn giá dòng ${i + 1}`} readOnly={!draft} value={l.price} onValue={(n) => setLine(l.k, { price: n })} /></td>
                <td className="num">{moneyZ(lineAmount(l.qty, l.price))}</td>
                <td><select aria-label={`Thuế suất dòng ${i + 1}`} disabled={!draft} value={l.vat} onChange={(e) => setLine(l.k, { vat: e.target.value })}>
                  <option value="">Không tính</option>
                  <VatOptions rates={rates} value={l.vat} />
                </select></td>
                {view && k !== "quote" && <td className="num">{qtyShow(view.lines[i]?.remaining_qty ?? "")}</td>}
                {draft && <td className="center">{lines.length > 1 && <button className="iconbtn small" aria-label="Xóa dòng" title="Xóa dòng" onClick={() => setLines((ls) => ls.filter((x) => x.k !== l.k))}><Icon name="trash" size={15} /></button>}</td>}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      <div className="gridbtns">
        {draft && <button className="btn" onClick={() => setLines((ls) => [...ls, blank()])}><Icon name="plus" size={15} /> Thêm dòng</button>}
        <span className="spacer" />
        <span>Tiền hàng {moneyZ(view && !draft ? view.net_amount : net)} · Thuế {moneyZ(view && !draft ? view.vat_amount : vat)} · <b>Tổng {moneyZ(view && !draft ? view.gross_amount : net + vat)}</b></span>
      </div>
      {view && k !== "quote" && view.status !== "draft" && (
        <>
          <div className="vsection">Chứng từ {k === "purchase_order" ? "mua" : "bán"} đã gắn · {FULFIL[view.fulfilment] ?? view.fulfilment} ({moneyZ(view.fulfilled_net)} / {moneyZ(view.net_amount)})</div>
          {view.documents.map((d) => (
            <div key={d.voucher_id} className="frow">
              <span className="u-w-130">{d.voucher_no}</span><span className="muted u-w-100">{dmy(d.date)}</span>
              <span className="u-w-130">{moneyZ(d.net_amount)}</span>{!d.active && <span className="badge cancelled">Đã hủy</span>}
              {(view.status === "confirmed" || view.status === "cancelled") && <button className="iconbtn small" aria-label="Gỡ khỏi đơn" title="Gỡ khỏi đơn" onClick={async () => { if (await askWide("Gỡ khỏi đơn", `Gỡ chứng từ ${d.voucher_no}, ${moneyZ(d.net_amount)} khỏi đơn ${view.order_no}. Chứng từ vẫn giữ nguyên trên sổ, chỉ không tính vào phần đã thực hiện của đơn.`, { ok: "Gỡ khỏi đơn" })) void run(() => api.del<OrderView>(`/orders/${view.id}/documents/${d.voucher_id}`)); }}><Icon name="close" size={14} /></button>}
            </div>
          ))}
          {!!view.returned_net && <p className="muted small">Đã trừ {moneyZ(view.returned_net)} tiền hàng trả lại khỏi phần đã thực hiện.</p>}
          {view.status === "confirmed" && (
            <div className="frow">
              <select aria-label="Chứng từ để gắn" value={link} onChange={(e) => setLink(e.target.value)} style={{ width: 360 }}>
                <option value="">{linkable.length ? "Chọn chứng từ của đối tượng này để gắn" : "Không có chứng từ nào để gắn"}</option>
                {linkable.map((d) => <option key={d.voucher_id} value={d.voucher_id}>{d.voucher_no} · {dmy(d.date)} · {moneyZ(d.net_amount)}</option>)}
              </select>
              <button className="btn" disabled={!link || busy} onClick={() => { const v = link; setLink(""); void run(() => api.post<OrderView>(`/orders/${view.id}/documents`, { voucher_id: v })); }}>Gắn vào đơn</button>
            </div>
          )}
        </>
      )}
      {view?.cancel_reason && <p className="muted small">Lý do hủy: {view.cancel_reason}</p>}
    </Modal>
  );
}

export function OrdersList({ kind }: { kind: OrderKind }) {
  const [range, setRange] = useState<Range>(initRange("year"));
  const [st, setSt] = useState("");
  const [open, setOpen] = useState<{ id?: number } | null>(null);
  const { data, error, loading } = useLoad(() => api.get<OrderView[]>("/orders", { kind, status: st, from: range.from, to: range.to }), [kind, st, range.from, range.to]);
  const rows = data ?? [];
  const cols: Col<OrderView>[] = [
    { key: "d", title: "Ngày", width: 100, render: (r) => dmy(r.date) },
    { key: "no", title: "Số", width: 120, render: (r) => <a className="link" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => setOpen({ id: r.id })}>{r.order_no}</a> },
    { key: "p", title: kind === "purchase_order" ? "Nhà cung cấp" : "Khách hàng", render: (r) => <>{r.partner} <span className="muted">{r.partner_name}</span></> },
    { key: "due", title: kind === "quote" ? "Hiệu lực đến" : "Ngày giao", width: 105, render: (r) => (r.due_date ? <span className={r.overdue ? "bad" : ""}>{dmy(r.due_date)}</span> : "") },
    { key: "g", title: "Tổng tiền", width: 130, align: "right", render: (r) => money(r.gross_amount), sum: (r) => (r.status === "cancelled" ? 0 : r.gross_amount) },
    { key: "f", title: kind === "quote" ? "Đơn bán" : "Thực hiện", width: 150, render: (r) => (kind === "quote" ? r.converted_to ?? "" : FULFIL[r.fulfilment] ?? r.fulfilment) },
    { key: "st", title: "Trạng thái", width: 100, render: (r) => <span className={"badge " + (STATUS[r.status]?.[1] ?? "")}>{STATUS[r.status]?.[0] ?? r.status}</span> },
  ];
  return (
    <div className="listpage">
      <div className="toolbar">
        <RangeBar value={range} onChange={setRange} />
        <select value={st} onChange={(e) => setSt(e.target.value)} title="Trạng thái">
          <option value="">Tất cả trạng thái</option>
          {Object.entries(STATUS).map(([v, [l]]) => <option key={v} value={v}>{l}</option>)}
        </select>
        <div className="spacer" />
        <button className="btn primary" onClick={() => setOpen({})}><Icon name="plus" size={15} /> {ORDER_KIND[kind]}</button>
      </div>
      <DataTable cols={cols} rows={rows} rowKey={(r) => String(r.id)} onOpen={(r) => setOpen({ id: r.id })} loading={loading} error={error} empty={`Chưa có ${ORDER_KIND[kind].toLowerCase()} trong kỳ.`} />
      {open && <OrderEditor kind={kind} id={open.id} onClose={() => setOpen(null)} />}
    </div>
  );
}
