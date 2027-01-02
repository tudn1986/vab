import { useAccWarn } from "../accwarn";
import { useEffect, useMemo, useRef, useState } from "react";
import { api, errText } from "../api";
import { accountPick } from "../accpick";
import { Modal } from "../components/Modal";
import { Picker, type PickItem } from "../components/Picker";
import { DEFAULT_ACCOUNT_SLOTS, draftVat, sellerOf, LINE_SUGGEST, parseDefaultAccounts, useStockCatalog, type DefaultAccounts } from "../components/TradeForm";
import { dmy, moneyZ, uid } from "../format";
import { useApp, useLoad } from "../store";
import { basePrice, baseQty } from "../units";
import type { TradeDraft, TradeIn, TradeView, VatRate } from "../types";
import { useVatRates } from "../vat";
import type { InboxRow } from "./Inbox";
import { applyAnswer, cellOf, fillCount, filledOf, needsPick, relatedText, type FormLine } from "../suggest";

export interface BatchDefaults { warehouse: string; account: string }
export interface BatchPlan { body: TradeIn | null; stop: string; look: string[] }
const pctOf = (rates: VatRate[], code: string) => Number(rates.find((r) => r.code === code)?.percent ?? 0);

export function planBatch(d: TradeDraft, def: BatchDefaults, rates: VatRate[], mustPick = false): BatchPlan {
  const no = (stop: string): BatchPlan => ({ body: null, stop, look: d.warnings });
  if (d.kind === "sale") return no("Hóa đơn bán ra.");
  if (d.decrease) return no("Hóa đơn giảm: lập ở Trả lại, giảm giá hàng mua.");
  if (d.currency && d.currency !== "VND") return no(`Hóa đơn ${d.currency}: lập từng chứng từ để nhập tỷ giá.`);
  if (!d.partner) return no(`Chưa có nhà cung cấp mã số thuế ${d.partner_tax_code || d.seller_tax_code} trong danh mục.`);
  if (!d.date) return no("Hóa đơn không ghi ngày.");
  if (!d.lines.length) return no("Hóa đơn không có dòng hàng.");
  let edited = false;
  const lines: TradeIn["lines"] = [];
  const docType = d.answer?.doc_type?.prefill ? d.answer.doc_type.options[0]?.value ?? "" : "";
  const base = d.lines.map((l, i): FormLine => ({ k: String(i), item: l.item ?? "", desc: l.description, wh: l.warehouse ?? "", qty: l.qty ?? "", price: Number(l.unit_price) || 0, amount: l.amount, disc: l.discount ?? 0,
    account: l.account ?? "", vat: l.vat_code, vatAmt: l.vat_amount, dep: "", exp: "", prj: "", ctr: "", co: "", st: "", direct: docType === "domestic_direct", transit: false, cu: "", cf: 1, sn: i + 1 }));
  const filled = d.answer ? applyAnswer(base, d.answer) : base;
  const keep = !!d.suggest && d.suggest !== "off";
  for (const [i, x] of d.lines.entries()) {
    const f = filled[i];
    const l = { ...x, item: f.item || null, warehouse: f.wh || null, account: f.account || null };
    const mode = cellOf(f, "mode");
    const wh = l.item && !f.direct ? l.warehouse || def.warehouse : null;
    const account = l.item && !f.direct ? null : l.account || def.account || null;
    if (!(l.amount > 0)) return no(`Dòng ${i + 1}: số tiền phải lớn hơn 0.`);
    if (l.item && !f.direct && !wh) return no(`Dòng ${i + 1} (${l.description}): chọn kho nhập mặc định.`);
    if (l.item && !(Number(l.qty) > 0)) return no(`Dòng ${i + 1} (${l.description}): thiếu số lượng.`);
    if (!l.item && !account && mustPick) return no(`Dòng ${i + 1} (${l.description}): chưa có mã hàng hoặc TK; lập riêng một lần để VAB học, hoặc chọn TK chi phí mặc định.`);
    const v = draftVat(d, l.vat_code, l.vat_amount);
    const own = v.vatAmt !== null && v.vatAmt !== Math.round(((l.amount - (l.discount ?? 0)) * pctOf(rates, v.vat)) / 100);
    if (own) edited = true;
    lines.push({
      item: l.item, warehouse: wh, qty: l.item ? (f.cf !== 1 ? baseQty(Number(l.qty), f.cf) : l.qty) : keep && Number(l.qty) > 0 ? l.qty : null,
      unit_price: Number(l.unit_price) > 0 ? (l.item && f.cf !== 1 ? String(Math.round(basePrice(Number(l.unit_price), f.cf) * 10000) / 10000) : l.unit_price) : null, mode: l.item ? (mode as "stock") : null,
      account, amount: l.amount, vat_code: v.vat, vat_amount: own ? v.vatAmt : null, description: l.description,
      ...(l.discount ? { discount: l.discount } : {}), ...(keep && !l.item && l.unit ? { unit: l.unit } : {}), ...(keep ? { seller: sellerOf(d, x) } : {}),
      ...(f.dep || f.exp ? { dims: { department: f.dep || null, expense_item: f.exp || null } } : {}),
      ...(filledOf(f).length ? { filled: filledOf(f) } : {}),
    });
  }
  const net = lines.reduce((s, l) => s + l.amount - (l.discount ?? 0), 0);
  const vat = lines.reduce((s, l) => s + (l.vat_amount ?? Math.round(((l.amount - (l.discount ?? 0)) * pctOf(rates, l.vat_code ?? "")) / 100)), 0);
  const look: string[] = [];
  const blank = lines.filter((l) => !l.item && !l.account).length;
  if (blank) look.push(`${blank} dòng chưa có mã hàng hoặc TK: ghi tạm vào TK chờ xử lý, hoặc chọn TK chi phí mặc định ở trên.`);
  if (d.total_gross != null && net + vat !== d.total_gross) look.push(`Cộng các dòng ${moneyZ(net + vat)}, hóa đơn ghi ${moneyZ(d.total_gross)}.`);
  const items = lines.filter((l) => l.item).length;
  const direct = items > 0 && items === lines.length && lines.every((l) => l.mode === "direct");
  const n = fillCount(filled).unseen;
  if (n) look.push(`VAB điền ${n} ô theo các phiếu đã lập, chưa ai xem.`);
  if (d.answer?.related.length) look.push(...d.answer.related.filter((r) => r.kind !== "cancelled").slice(0, 2).map((r) => relatedText(r, dmy)));
  const open = d.answer ? d.answer.lines.filter((l) => l.fields.some((f) => needsPick(filled[l.line_no - 1], f) && f.field !== "warehouse")).length : 0;
  if (open) look.push(`${open} dòng có ô cần chọn.`);
  look.push(...d.warnings);
  return {
    stop: "", look,
    body: {
      date: d.date, partner: d.partner, settlement: "credit", memo: d.memo || "Mua hàng", lines,
      invoice: { form_no: d.form_no || "1", series: d.series.trim().toUpperCase(), number: d.number.trim(), date: d.date },
      vat_reason: edited ? "Theo số thuế trên hóa đơn của người bán" : null, settlement_account: null, currency: null, exchange_rate: null, rate_reason: "",
      doc_type: !items ? "service" : direct ? "domestic_direct" : items === lines.length && !lines.some((l) => l.mode === "direct") ? "domestic_stock" : null, invoice_mode: "with",
    },
  };
}

interface Row { r: InboxRow; idem: string; draft?: TradeDraft; err?: string; done?: string; fail?: string }

export function InboxBatchDialog({ rows, draftFor, onClose }: {
  rows: InboxRow[]; draftFor: (r: InboxRow, note: (s: string) => void) => Promise<TradeDraft>; onClose: (made: boolean) => void;
}) {
  const { leafAccounts, bump } = useApp();
  const { warehouses } = useStockCatalog();
  const whPick: PickItem[] = useMemo(() => warehouses.filter((w) => w.active).map((w) => ({ value: w.code, code: w.code, name: w.name })), [warehouses]);
  const accPick = useMemo(() => accountPick(leafAccounts, LINE_SUGGEST.purchase), [leafAccounts]);
  const defAcc = useLoad(() => api.get<{ value: string }>("/settings/default-accounts").then((x) => parseDefaultAccounts(x.value)).catch(() => ({} as DefaultAccounts)), []).data;
  const [def, setDef] = useState<BatchDefaults>({ warehouse: "", account: "" });
  const [list, setList] = useState<Row[]>(() => rows.map((r) => ({ r, idem: uid() })));
  const [off, setOff] = useState<Record<string, boolean>>({});
  const [note, setNote] = useState("");
  const aw = useAccWarn();
  const [busy, setBusy] = useState(true);
  const live = useRef(true);
  const rates = useVatRates(list.map((x) => x.draft?.date ?? "").filter(Boolean));
  useEffect(() => { if (defAcc?.purchase_service) setDef((d) => (d.account ? d : { ...d, account: defAcc.purchase_service! })); }, [defAcc]);
  useEffect(() => { if (whPick.length === 1) setDef((d) => (d.warehouse ? d : { ...d, warehouse: whPick[0].value })); }, [whPick]);
  const patch = (idem: string, p: Partial<Row>) => setList((l) => l.map((x) => (x.idem === idem ? { ...x, ...p } : x)));
  useEffect(() => {
    live.current = true;
    void (async () => {
      for (const [i, x] of list.entries()) {
        if (!live.current) return;
        if (x.draft) continue;
        setNote(`Đang đọc hóa đơn ${i + 1}/${list.length}…`);
        try { patch(x.idem, { draft: await draftFor(x.r, (s) => live.current && setNote(s)) }); } catch (e) { patch(x.idem, { err: errText(e) }); }
      }
      if (live.current) { setNote(""); setBusy(false); }
    })();
    return () => { live.current = false; };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  const plans = list.map((x) => ({ x, p: x.draft ? planBatch(x.draft, def, rates(x.draft.date ?? ""), aw.mustPick) : null }));
  const on = ({ x, p }: (typeof plans)[number]) => !!p?.body && !x.done && (off[x.idem] === undefined ? !p.look.length && (x.draft?.suggest ?? "off") === "off" : !off[x.idem]);
  const ready = plans.filter(({ x, p }) => p?.body && !x.done && !p.look.length);
  const todo = plans.filter(on);
  const made = list.filter((x) => x.done).length;
  const failed = list.filter((x) => x.fail).length;
  const run = async () => {
    setBusy(true);
    for (const [i, { x, p }] of todo.entries()) {
      setNote(`Đang lập chứng từ ${i + 1}/${todo.length}…`);
      try {
        const t = await api.post<TradeView>("/trade/purchases", p!.body, x.idem);
        patch(x.idem, { done: t.voucher_no, fail: undefined });
      } catch (e) { patch(x.idem, { fail: errText(e) }); }
    }
    setNote(""); setBusy(false); bump();
  };
  return (
    <Modal wide="xl" title="Lập loạt chứng từ mua từ hóa đơn" onClose={() => onClose(made > 0)}
      footer={<><button className="btn ghost" disabled={busy && todo.length > 0 && note.startsWith("Đang lập")} onClick={() => onClose(made > 0)}>Đóng</button><span className="spacer" /><button className="btn primary" disabled={busy || !todo.length} onClick={() => void run()}>Lập và ghi sổ {todo.length} chứng từ</button></>}>
      {note && <div className="alert ok" role="status">{note}</div>}
      {!note && made > 0 && <div className="alert ok" role="status">Đã lập {made} chứng từ mua.{failed ? ` ${failed} hóa đơn chưa lập được, xem lý do ở từng dòng.` : ""}</div>}
      <div className="form2">
        <label>Kho nhập mặc định</label><Picker label="Kho nhập mặc định" items={whPick} value={def.warehouse} onChange={(v) => setDef({ ...def, warehouse: v })} placeholder="Cho dòng hàng chưa biết kho" />
        <label>Chọn hóa đơn</label><div><button type="button" className="btn small" disabled={busy || !ready.length} onClick={() => setOff({ ...off, ...Object.fromEntries(ready.map(({ x }) => [x.idem, false])) })}>Chọn {ready.length} hóa đơn không có gì cần xem</button> <button type="button" className="btn small" disabled={busy || !todo.length} onClick={() => setOff(Object.fromEntries(plans.map(({ x }) => [x.idem, true])))}>Bỏ chọn hết</button></div>
        <label>TK chi phí mặc định</label><Picker label="TK chi phí mặc định" items={accPick} value={def.account} onChange={(v) => setDef({ ...def, account: v })} placeholder="Cho dòng chưa có mã hàng và TK" />
      </div>
      <div className="gridwrap" style={{ marginTop: 12, maxHeight: 420, overflow: "auto" }}>
        <table className="grid">
          <thead><tr><th className="u-w-34" /><th className="u-w-95">Ngày</th><th className="u-w-150">Hóa đơn</th><th>Người bán</th><th className="u-w-125 u-ta-right">Tổng thanh toán</th><th className="u-w-130">Ghi vào</th><th style={{ width: 330 }}>Tình trạng</th></tr></thead>
          <tbody>
            {plans.map((q) => {
              const { x, p } = q;
              const where = p?.body ? [...new Set(p.body.lines.map((l) => (l.item ? `${l.item} (${l.warehouse})` : `TK ${l.account || aw.modes.debit}`)))].slice(0, 3).join(", ") : "";
              return (
                <tr key={x.idem}>
                  <td className="center"><input type="checkbox" aria-label={`Chọn hóa đơn ${x.r.series} ${x.r.number}`} checked={on(q)} disabled={busy || !p?.body || !!x.done} onChange={(e) => setOff({ ...off, [x.idem]: !e.target.checked })} /></td>
                  <td>{dmy(x.r.issue_date)}</td><td>{x.r.series} {x.r.number}</td><td>{x.r.party_name}<div className="small muted">{x.r.party_tax_code}</div></td>
                  <td className="u-ta-right">{moneyZ(x.r.gross_amount ?? 0)}</td><td className="small">{where}</td>
                  <td className="small wrapcell">
                    {x.done ? <span className="badge posted">{x.done}</span>
                      : x.fail ? <span className="err">{x.fail}</span>
                      : x.err ? <span className="err">Không đọc được: {x.err}</span>
                      : !p ? <span className="muted">Đang đọc…</span>
                      : p.stop ? <span className="warn">{p.stop}</span>
                      : p.look.length ? <span className="warn">Cần xem: {p.look.join(" ")}</span> : <span className="muted">Sẵn sàng</span>}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
      <p className="muted small">Mỗi hóa đơn thành một chứng từ mua, ghi sổ theo ngày hóa đơn, chưa thanh toán (Có 331), mã hàng và tài khoản theo lần lập trước của cùng người bán. Hóa đơn cần xem lại không được chọn sẵn. Hàng về khác ngày hóa đơn, hoặc trả tiền ngay, thì lập từng chứng từ. {DEFAULT_ACCOUNT_SLOTS[1].label} khai ở Danh mục, Tài khoản ngầm định được điền sẵn.</p>
    </Modal>
  );
}
