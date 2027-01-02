import { useExt } from "./CatalogMore";
import { RowCancel } from "../components/RowCancel";
import { toast } from "../components/Toast";
import { useAccWarn } from "../accwarn";
import { CellText } from "../components/CellText";
import { accountPick, vatInPick } from "../accpick";
import { MoneyInput } from "../components/MoneyInput";
import { vnoCell } from "./Books";
import { DateInput } from "../components/DateInput";
import { Fragment, useMemo, useState } from "react";
import { focusNewRow } from "../a11y";
import { missIssues, NO_MARK, type Issue, type Mark } from "../formcheck";
import { docSo } from "../print";
import { useModern } from "../skin";
import { api, errText } from "../api";
import { askReason } from "../components/Ask";
import { DataTable, type Col } from "../components/DataTable";
import { Icon } from "../components/Icons";
import { Modal } from "../components/Modal";
import { Picker, type PickItem } from "../components/Picker";
import { initRange, RangeBar, type Range } from "../components/RangeBar";
import { dmy, isoToday, money, moneyZ, parseDec, uid } from "../format";
import { useApp, useLoad } from "../store";
import type { AccObject, Currency, StockItem, TradeIn, TradeView, Warehouse } from "../types";
import { LotDialog, type LotPick } from "../components/StockSlip";
import { fxConvert, minorParse, minorText, rateOn, rateParse, rateText } from "../format";
import { useVatRates, VatOptions } from "../vat";
import { PostingPreview } from "../components/PostingPreview";
import { confirmPairs } from "../pairs";

export type Side = "sale" | "purchase";
export interface AdjustView {
  voucher_id: string; voucher_no: string; kind: string; date: string; partner: string; original_invoice_no: string; invoice_no: string;
  net_amount: number; vat_amount: number; gross_amount: number; settlement: string; active: boolean;
  currency?: string; warnings?: { code: string; message: string }[];
}

export const ADJUST_KINDS: Record<Side, [string, string][]> = {
  sale: [["sale_return", "Trả lại hàng bán"], ["sale_discount", "Giảm giá hàng bán"]],
  purchase: [["purchase_return", "Trả lại hàng mua"], ["purchase_discount", "Giảm giá hàng mua"]],
};
const KIND_LABEL: Record<string, string> = Object.fromEntries([...ADJUST_KINDS.sale, ...ADJUST_KINDS.purchase]);
const SETTLE_ADJ: Record<string, string> = { credit: "Trừ công nợ", cash: "Tiền mặt", bank: "Tiền gửi" };

export function partnerPick(objects: AccObject[], role: "customer" | "supplier"): PickItem[] {
  return objects
    .filter((o) => o.active && (o.kind === role || o.roles?.some((r) => r.role === role && r.active)))
    .map((o) => ({ value: o.code, code: o.code, name: o.name, hint: o.tax_code }));
}

interface ALine { k: string; desc: string; amount: number; vat: string; account: string; item?: string; wh?: string; qty?: string; cost?: number; lot?: string; stockAcc?: string; cogsAcc?: string; vatAcc?: string;
 vatAmt?: number;
 orig?: string; origRaw?: number;
 lots?: LotPick[] }
const blank = (): ALine => ({ k: uid(), desc: "", amount: 0, vat: "10", account: "", item: "", wh: "", qty: "", cost: 0, lot: "" });
type AForm = { kind: string; date: string; partner: string; origNo: string; origSeries: string; origDate: string; settlement: string; settleAcc?: string; memo: string; invNo?: string; invSeries?: string; invDate?: string;
  vatReason?: string; cur?: string; rate?: string; minor?: number; srcId?: string };

export const origDateOf = (f: { date: string; origNo: string; origDate: string }) => (f.origNo.trim() && f.origDate ? f.origDate : f.date);

export function adjustIssues(side: Side, f: AForm, lines: ALine[], mustPick = false, noOf: (l: ALine, i: number) => number = (_l, i) => i + 1, specific: (item: string) => boolean = () => false): Issue[] {
  const bad: Issue[] = [];
  if (!f.partner) bad.push({ f: "partner", msg: side === "sale" ? "Chọn khách hàng." : "Chọn nhà cung cấp." });
  const used = lines.filter((l) => l.amount || l.desc.trim());
  if (!used.length) bad.push({ msg: "Nhập ít nhất một dòng.", name: "chưa có dòng nào", tab: "lines" });
  for (const [i, l] of used.entries()) {
    const n = noOf(l, i), at = (c: string, msg: string) => { bad.push({ msg: `Dòng ${n}: ${msg}`, k: l.k, n, c, tab: "lines" }); };
    if (!(l.amount > 0)) at("amount", "số tiền phải lớn hơn 0.");
    if (f.cur && !((minorParse(l.orig ?? "", f.minor ?? 2) ?? 0) > 0)) at("orig", `chứng từ ${f.cur} cần số nguyên tệ của dòng.`);
    if (f.kind === "purchase_return" && l.item && specific(l.item) && !l.lots?.length) at("item", "mặt hàng tính giá đích danh, bấm Chọn lô để chọn lô trả lại.");
    if (mustPick && side === "purchase" && !l.account.trim() && !(l.item && (f.kind === "purchase_return" || f.kind === "purchase_discount"))) at("account", "chọn tài khoản đã ghi Nợ khi mua (156, 152, 642…).");
    if (l.item) {
      if (f.kind === "sale_discount") at("item", "chỉ hàng bán bị trả lại, hàng mua trả lại hoặc giảm giá hàng mua mới ghi theo mặt hàng.");
      else if (!l.wh) at("wh", `chọn kho ${f.kind === "sale_return" ? "nhập lại" : f.kind === "purchase_discount" ? "của hàng được giảm giá" : "xuất trả"}.`);
      if (f.kind !== "sale_discount" && f.kind !== "purchase_discount" && !(parseDec(l.qty ?? "") > 0)) at("qty", "nhập số lượng hàng trả lại.");
    }
  }
  return bad;
}

export function buildAdjust(side: Side, f: AForm, lines: ALine[], mustPick = false, specific: (item: string) => boolean = () => false) {
  const bad = adjustIssues(side, f, lines, mustPick, undefined, specific)[0];
  if (bad) return bad.msg;
  const used = lines.filter((l) => l.amount || l.desc.trim());
  const inv = f.invNo?.trim() ? { form_no: "1", series: (f.invSeries ?? "").trim().toUpperCase(), number: f.invNo.trim(), date: f.invDate || f.date, kind: "" } : null;
  const orig = f.origNo.trim() ? { form_no: "1", series: f.origSeries.trim(), number: f.origNo.trim(), date: f.origDate || f.date, kind: "" } : null;
  return {
    date: f.date, kind: f.kind, partner: f.partner, original_invoice: orig, invoice: inv, settlement: f.settlement, settlement_account: f.settleAcc || null, memo: f.memo.trim(),
    ...(f.vatReason?.trim() ? { vat_reason: f.vatReason.trim() } : {}),
    ...(f.cur ? { currency: f.cur, exchange_rate: rateParse(f.rate ?? "") || null } : {}),
    ...(f.srcId ? { source_voucher_id: f.srcId } : {}),
    lines: used.map((l) => ({
      description: l.desc.trim(), amount: l.amount, vat_code: l.vat || null, account: l.account.trim() || null,
      ...(side === "purchase" && l.vatAcc ? { vat_account: l.vatAcc } : {}),
      ...(l.vat && l.vatAmt ? { vat_amount: l.vatAmt } : {}),
      ...(f.cur ? { original: minorParse(l.orig ?? "", f.minor ?? 2) } : {}),
      ...(l.item && f.kind === "purchase_return" && l.lots?.length ? { lots: l.lots } : {}),
      ...(l.item && f.kind === "sale_return" ? { item: l.item, warehouse: l.wh, qty: String(parseDec(l.qty ?? "")), cost: l.cost ? l.cost : null, ...(l.stockAcc ? { stock_account: l.stockAcc } : {}), ...(l.cogsAcc ? { cogs_account: l.cogsAcc } : {}), ...(l.lot?.trim() ? { lot_no: l.lot.trim() } : {}) } : {}),
      ...(l.item && f.kind === "purchase_return" ? { item: l.item, warehouse: l.wh, qty: String(parseDec(l.qty ?? "")), ...(l.lot?.trim() ? { lot_no: l.lot.trim() } : {}) } : {}),
      ...(l.item && f.kind === "purchase_discount" ? { item: l.item, warehouse: l.wh } : {}),
    })),
  };
}

export interface PickRow {
  key: string; vno: string; date: string; inv: { series: string; number: string; date: string } | null;
  desc: string; item: string; wh: string; mode: string; account: string; vat: string; base: number; qty: number;
  orig?: number; cur?: string; rate?: string;
}

export function lineFromPurchase(kind: string, r: PickRow, val: number): ALine | string {
  const stock = !!r.item && r.mode !== "direct";
  let amount: number;
  if (!r.item) {
    if (val > r.base) return `${r.vno}: số tiền lớn hơn giá trị dòng đã mua (${moneyZ(r.base)}).`;
    amount = val;
  } else if (kind === "purchase_return") {
    if (val > r.qty) return `${r.vno}: số lượng trả lại lớn hơn số đã mua (${r.qty}).`;
    amount = r.qty ? Math.round((r.base * val) / r.qty) : 0;
  } else {
    amount = Math.round(val * r.qty);
    if (amount > r.base) return `${r.vno}: tiền giảm lớn hơn giá trị dòng đã mua (${moneyZ(r.base)}).`;
  }
  return {
    k: uid(), desc: `${r.desc} (${r.vno})`, amount, vat: r.vat,
    ...(r.cur && r.orig && r.base ? { origRaw: Math.round((r.orig * amount) / r.base) } : {}),
    account: stock ? (r.mode === "transit" ? r.account : "") : r.account,
    item: stock ? r.item : "", wh: stock ? r.wh : "", qty: stock && kind === "purchase_return" ? String(val).replace(".", ",") : "", cost: 0,
  };
}

function PurchasePick({ partner, kind, onClose, onPick }: { partner: string; kind: string; onClose: () => void; onPick: (ls: ALine[], orig: PickRow["inv"], src: { id: string; cur: string; rate: string }) => void }) {
  const [range, setRange] = useState<Range>(initRange("year"));
  const [rows, setRows] = useState<PickRow[] | null>(null);
  const [vals, setVals] = useState<Record<string, string>>({});
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const fetchRows = async () => {
    setBusy(true); setErr("");
    try {
      const docs = (await api.get<TradeView[]>("/trade/documents", { from: range.from, to: range.to, kind: "purchase" }))
        .filter((d) => d.kind === "purchase" && d.active && d.partner === partner).slice(0, 100);
      const out: PickRow[] = [];
      for (const d of docs) {
        const x = await api.get<TradeIn>(`/trade/documents/${d.voucher_id}/input`).catch(() => null);
        if (!x) continue;
        x.lines.forEach((l, i) => out.push({
          key: `${d.voucher_id}#${i}`, vno: d.voucher_no, date: d.date,
          inv: x.invoice ? { series: x.invoice.series, number: x.invoice.number, date: x.invoice.date } : null,
          desc: l.description ?? "", item: l.item ?? "", wh: l.warehouse ?? "", mode: l.mode ?? "stock", account: l.account ?? "",
          vat: l.vat_code ?? "", base: l.amount - (l.discount ?? 0), qty: Number(l.qty ?? 0) || 0,
          ...(x.currency ? { cur: x.currency, rate: x.exchange_rate ?? "", orig: (l.original ?? 0) } : {}),
        }));
      }
      setRows(out); setVals({});
    } catch (e) { setErr(errText(e)); } finally { setBusy(false); }
  };
  const apply = () => {
    const picked = (rows ?? []).filter((r) => parseDec(vals[r.key] ?? "") > 0);
    if (!picked.length) { setErr(kind === "purchase_return" ? "Nhập số lượng trả lại cho ít nhất một dòng." : "Nhập đơn giá giảm cho ít nhất một dòng."); return; }
    const ls: ALine[] = [];
    for (const r of picked) {
      const l = lineFromPurchase(kind, r, parseDec(vals[r.key] ?? ""));
      if (typeof l === "string") { setErr(l); return; }
      ls.push(l);
    }
    const invs = [...new Set(picked.map((r) => (r.inv ? `${r.inv.series}|${r.inv.number}|${r.inv.date}` : "")))];
    if (new Set(picked.map((r) => r.cur ?? "")).size > 1) { setErr("Các dòng chọn khác loại tiền: lập mỗi loại tiền một phiếu."); return; }
    const ids = [...new Set(picked.map((r) => r.key.split("#")[0]))];
    onPick(ls, invs.length === 1 && picked[0].inv ? picked[0].inv : null, { id: ids.length === 1 ? ids[0] : "", cur: picked[0].cur ?? "", rate: picked[0].rate ?? "" });
  };
  const valLabel = (r: PickRow) => (!r.item ? "Số tiền" : kind === "purchase_return" ? "SL trả" : "Đơn giá giảm");
  return (
    <Modal wide title="Lấy từ chứng từ mua hàng" onClose={onClose}
      footer={<><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" disabled={!rows?.length} onClick={apply}>Đồng ý</button></>}>
      {err && <div className="alert err" role="alert">{err}</div>}
      <div className="toolbar">
        <RangeBar value={range} onChange={setRange} />
        <button className="btn" disabled={busy} onClick={() => void fetchRows()}>{busy ? "Đang lấy…" : "Lấy dữ liệu"}</button>
        <span className="muted small">Nhà cung cấp {partner}</span>
      </div>
      {rows && (
        <div className="gridwrap vgrid">
          <table className="grid edit">
            <thead><tr><th className="u-w-110">Chứng từ</th><th className="u-w-95">Ngày</th><th className="u-w-110">Số hóa đơn</th><th>Diễn giải</th><th className="u-w-100">Mã hàng</th>
              <th className="u-w-80 u-ta-right">SL mua</th><th className="u-w-120 u-ta-right">Giá trị</th><th className="u-w-120 u-ta-right">Trả lại, giảm</th></tr></thead>
            <tbody>
              {rows.map((r) => (
                <tr key={r.key}>
                  <td>{r.vno}</td><td>{dmy(r.date)}</td><td>{r.inv?.number ?? ""}</td><td>{r.desc}</td><td>{r.item || "—"}{r.mode === "direct" && r.item ? " (dùng ngay)" : ""}</td>
                  <td className="u-ta-right">{r.item ? String(r.qty).replace(".", ",") : ""}</td><td className="u-ta-right">{moneyZ(r.base)}</td>
                  <td><input className="num" aria-label={`${valLabel(r)} ${r.vno} ${r.desc}`} placeholder={valLabel(r)} value={vals[r.key] ?? ""} onChange={(e) => setVals({ ...vals, [r.key]: e.target.value })} /></td>
                </tr>
              ))}
              {!rows.length && <tr><td colSpan={8} className="muted">Không có chứng từ mua của nhà cung cấp trong khoảng ngày này.</td></tr>}
            </tbody>
          </table>
        </div>
      )}
      <p className="muted small">Trả lại: nhập số lượng trả, VAB tính tiền theo giá mua gốc. Giảm giá: nhập đơn giá giảm, VAB nhân số lượng đã mua. Dòng không có mã hàng: nhập số tiền.</p>
    </Modal>
  );
}

function AdjustDialog(p: { side: Side; onClose: () => void }) {
  const [gen, setGen] = useState(0);
  return <AdjustBody key={gen} {...p} restart={() => setGen((n) => n + 1)} />;
}

function AdjustBody({ side, onClose, restart }: { side: Side; onClose: () => void; restart: () => void }) {
  const M = useModern();
  const { me, objects, leafAccounts, bump } = useApp();
  const partners = useMemo(() => partnerPick(objects, side === "sale" ? "customer" : "supplier"), [objects, side]);
  const accPick = useMemo(() => accountPick(leafAccounts, side === "sale" ? /^(511|521)/ : /^(15|6|2)/), [leafAccounts, side]);
  const [f, setF] = useState<AForm>({ kind: ADJUST_KINDS[side][0][0], date: isoToday(), partner: "", origNo: "", origSeries: "", origDate: "", settlement: "credit", memo: "", invNo: "", invSeries: "", invDate: "" });
  const stockCat = useLoad(() => Promise.all([api.get<StockItem[]>("/stock/items"), api.get<Warehouse[]>("/stock/warehouses")]), []);
  const itemPick: PickItem[] = useMemo(() => (stockCat.data?.[0] ?? []).filter((x) => x.active).map((x) => ({ value: x.code, code: x.code, name: x.name, hint: x.unit })), [stockCat.data]);
  const whPick: PickItem[] = useMemo(() => (stockCat.data?.[1] ?? []).filter((x) => x.active).map((x) => ({ value: x.code, code: x.code, name: x.name })), [stockCat.data]);
  const itemExt = useExt("item");
  const itemAcc = (l: ALine, item: string): Partial<ALine> => {
    const key = f.kind === "sale_return" ? "return_account" : f.kind === "sale_discount" ? "discount_account" : "";
    if (!key) return {};
    const of = (c?: string) => (c && itemExt.map.get(c)?.[key]) || "";
    return !l.account || l.account === of(l.item) ? { account: of(item) } : {};
  };
  const restock = f.kind === "sale_return" || f.kind === "purchase_return";
  const stockSide = side === "purchase";
  const [inStock, setInStock] = useState(true);
  const [invOpt, setInvOpt] = useState<"seller" | "none">("seller");
  const [picking, setPicking] = useState(false);
  const itemCol = (restock || f.kind === "purchase_discount") && (!stockSide || inStock);
  const costCol = f.kind === "sale_return";
  const [lines, setLines] = useState<ALine[]>([blank()]);
  const [err, setErr] = useState("");
  const curs = useLoad(async () => {
    const c = await api.get<{ foreign_enabled: boolean }>("/company").catch(() => null);
    return c?.foreign_enabled ? await api.get<Currency[]>("/currencies").catch(() => [] as Currency[]) : [];
  }, []).data;
  const foreign = (curs ?? []).filter((c) => c.active && c.code !== "VND");
  const minor = f.minor ?? 2;
  const inDong = (orig: string, rate: string) => fxConvert(minorParse(orig, minor) ?? 0, minor, rateParse(rate));
  const setRate = (rate: string) => {
    setF((x) => ({ ...x, rate }));
    setLines((ls) => ls.map((l) => (l.orig ? { ...l, amount: inDong(l.orig, rate) } : l)));
  };
  const setCur = async (cur: string) => {
    const m = (curs ?? []).find((c) => c.code === cur)?.minor_units ?? 2;
    setF((x) => ({ ...x, cur, minor: m, rate: "" }));
    if (!cur) return;
    const table = await api.get<{ date: string; rate: string }[]>("/exchange-rates", { currency: cur }).catch(() => []);
    const r = rateOn(table, f.date);
    if (r) setRate(rateText(r));
  };
  const [lotFor, setLotFor] = useState("");
  const [tried, setTried] = useState(0);
  const [touched, setTouched] = useState(false);
  const [busy, setBusy] = useState(false);
  const idem = useState(uid)[0];
  const rates = useVatRates([origDateOf(f)], true)(origDateOf(f));
  const pct = (c: string) => Number(rates.find((r) => r.code === c)?.percent ?? 0);
  const computedVat = (l: ALine) => Math.round((l.amount * pct(l.vat)) / 100);
  const expiredRate = (c: string) => !!rates.find((r) => r.code === c)?.valid_to;
  const net = lines.reduce((s, l) => s + l.amount, 0);
  const vat = lines.reduce((s, l) => s + (l.vat && l.vatAmt ? l.vatAmt : computedVat(l)), 0);
  const vatTyped = lines.some((l) => l.vat && l.vatAmt && l.vatAmt !== computedVat(l));
  const aw = useAccWarn();
  const setLine = (k: string, p: Partial<ALine>) => setLines((ls) => ls.map((l) => (l.k === k ? { ...l, ...p } : l)));
  const sent = (): [AForm, ALine[]] => [stockSide && invOpt === "none" ? { ...f, invNo: "" } : f, stockSide && !inStock ? lines.map((l) => ({ ...l, item: "" })) : lines];
  const specific = (code: string) => (stockCat.data?.[0] ?? []).find((x) => x.code === code)?.method === "specific";
  const built = () => buildAdjust(side, ...sent(), aw.mustPick, specific);
  const check = (): Issue[] => [...missIssues(), ...adjustIssues(side, ...sent(), aw.mustPick, (l) => lines.findIndex((x) => x.k === l.k) + 1, specific)];
  const usedLines = lines.filter((l) => l.amount || l.desc.trim());
  const noOf = (k: string) => usedLines.findIndex((l) => l.k === k) + 1;
  const [showAcc, setShowAcc] = useState(false);
  const settleBase = f.settlement === "cash" ? "111" : f.settlement === "bank" ? "112" : side === "sale" ? "131" : "331";
  const vatPick: PickItem[] = vatInPick(leafAccounts);
  const byPrefix = (...ps: string[]): PickItem[] => leafAccounts.filter((a) => ps.some((p) => a.code.startsWith(p))).map((a) => ({ value: a.code, code: a.code, name: a.name }));
  const itemOf = (c?: string) => (c ? (stockCat.data?.[0] ?? []).find((x) => x.code === c) : undefined);
  const save = async () => {
    if (M && check().length) { setErr(""); setTried((n) => n + 1); return; }
    const b = built();
    if (typeof b === "string") { setErr(b); return; }
    setTried(0);
    setBusy(true); setErr("");
    try {
      if (!(await confirmPairs("POST", "/trade/adjustments", b))) return;
      const r = await api.post<{ voucher_no?: string | null; warnings?: { message: string }[] }>("/trade/adjustments", b, idem);
      toast(`Đã ghi sổ chứng từ ${r?.voucher_no ?? ""}.`);
      for (const w of r?.warnings ?? []) toast(w.message, "err");
      bump();
      onClose();
    } catch (e) { setErr(errText(e)); } finally { setBusy(false); }
  };

  const bar = (
    <>
        {ADJUST_KINDS[side].map(([v, l]) => <label key={v} className="chk"><input type="radio" name="adjkind" checked={f.kind === v} onChange={() => setF({ ...f, kind: v })} /> {l}</label>)}
        {foreign.length > 0 && <label className="chk">Loại tiền
          <select aria-label="Loại tiền" value={f.cur ?? ""} onChange={(e) => void setCur(e.target.value)}>
            <option value="">VND</option>
            {foreign.map((c) => <option key={c.code} value={c.code}>{c.code}</option>)}
          </select>
        </label>}
        {f.cur && <label className="chk" title="Có chứng từ gốc thì dùng đúng tỷ giá của chứng từ gốc">Tỷ giá <input className="num u-w-110" aria-label="Tỷ giá" value={f.rate ?? ""} onChange={(e) => setRate(e.target.value)} /></label>}
        {stockSide && <label className="chk" title="Bỏ tích khi hàng đã mua không qua kho (dùng ngay, ghi chi phí)"><input type="checkbox" checked={inStock} onChange={(e) => setInStock(e.target.checked)} /> {f.kind === "purchase_return" ? "Trả lại hàng trong kho" : "Giảm giá trị hàng nhập kho"}</label>}
        <span className="spacer" />
        <label className="chk">Thanh toán
          <select aria-label="Thanh toán" value={f.settlement} onChange={(e) => setF({ ...f, settlement: e.target.value, settleAcc: "" })}>
            <option value="credit">Trừ vào công nợ ({side === "sale" ? "131" : "331"})</option>
            <option value="cash">{side === "sale" ? "Trả lại khách bằng tiền mặt" : "Nhận lại tiền mặt"}</option>
            <option value="bank">{side === "sale" ? "Trả lại khách qua ngân hàng" : "Nhận lại qua ngân hàng"}</option>
          </select>
        </label>
        <span className="chk" title="Bỏ trống: tài khoản ngầm định, hoặc tài khoản chi tiết duy nhất">TK <Picker label="TK thanh toán" items={byPrefix(settleBase)} value={f.settleAcc ?? ""} warn={aw.cell({ fields: ["settle"], code: f.settleAcc || settleBase })} onChange={(v) => setF({ ...f, settleAcc: v })} placeholder={settleBase} width={110} /></span>
    </>
  );
  const ctl = {
    partner: <Picker items={partners} value={f.partner} onChange={(v) => setF({ ...f, partner: v, srcId: undefined })} autoFocus={!!M} placeholder="Gõ mã hoặc tên" />,
    pick: stockSide && <button className="btn small" disabled={!f.partner} title={f.partner ? "Chọn dòng của chứng từ mua gốc" : "Chọn nhà cung cấp trước"} onClick={() => setPicking(true)}>Lấy từ chứng từ mua</button>,
    date: <DateInput aria-label="Ngày hạch toán" value={f.date} onChange={(e) => setF({ ...f, date: e.target.value })} />,
    origSeries: <input aria-label="Ký hiệu hóa đơn gốc" className="u-w-100" placeholder="Ký hiệu" value={f.origSeries} onChange={(e) => setF({ ...f, origSeries: e.target.value, srcId: undefined })} />,
    origNo: <input aria-label="Số hóa đơn gốc" className="u-w-120" placeholder="Số hóa đơn" value={f.origNo} onChange={(e) => setF({ ...f, origNo: e.target.value, srcId: undefined })} />,
    origDate: <DateInput aria-label="Ngày hóa đơn gốc" value={f.origDate} onChange={(e) => setF({ ...f, origDate: e.target.value })} />,
    memo: <input aria-label="Diễn giải" value={f.memo} onChange={(e) => setF({ ...f, memo: e.target.value })} placeholder={KIND_LABEL[f.kind]} />,
    invSeries: <input aria-label="Ký hiệu hóa đơn điều chỉnh" className="u-w-100" placeholder="Ký hiệu" value={f.invSeries} onChange={(e) => setF({ ...f, invSeries: e.target.value })} />,
    invNo: <input aria-label="Số hóa đơn điều chỉnh" className="u-w-120" placeholder="Số hóa đơn" value={f.invNo} onChange={(e) => setF({ ...f, invNo: e.target.value })} />,
    invDate: <DateInput aria-label="Ngày hóa đơn điều chỉnh" value={f.invDate} onChange={(e) => setF({ ...f, invDate: e.target.value })} />,
  };
  const span = 7 + (f.cur ? 1 : 0) + (itemCol ? 2 + (restock ? 2 : 0) + (costCol ? 1 : 0) : 0);
  const grid = (m: Mark) => (
        <table className="grid edit">
        <thead><tr>
          <th className="center u-w-32">#</th><th>Diễn giải dòng</th>
          <th className="u-w-150">{side === "sale" ? "TK giảm trừ (mặc định 521)" : "TK ghi giảm (*)"}</th>
          {itemCol && <><th className="u-w-130">Mặt hàng</th><th className="u-w-100">Kho</th>{restock && <><th className="u-w-80 u-ta-right">Số lượng</th><th className="u-w-95">Số lô</th></>}{costCol && <th className="u-w-120 u-ta-right">Giá vốn</th>}</>}
          {f.cur && <th className="u-w-120 u-ta-right">Nguyên tệ ({f.cur})</th>}
          <th className="u-w-140 u-ta-right">Số tiền chưa thuế</th><th className="u-w-90">% thuế</th><th className="u-w-120 u-ta-right" title="Bỏ trống: tính theo thuế suất. Nhập đúng số trên hóa đơn điều chỉnh nếu khác.">Tiền thuế</th><th className="u-w-32" />
        </tr></thead>
        <tbody>
          {lines.map((l, i) => (
            <Fragment key={l.k}><tr data-k={l.k}>
              <td {...m.td(l.k, "#", "center muted")}>{i + 1}</td>
              <td><input aria-label={`Diễn giải dòng ${i + 1}`} value={l.desc} onChange={(e) => setLine(l.k, { desc: e.target.value })} /></td>
              <td {...m.td(l.k, "account")}><Picker label={`TK dòng ${i + 1}`} items={accPick} value={l.account} warn={noOf(l.k) ? aw.cell({ line: noOf(l.k), fields: ["account", "debit", "credit"], code: l.account, item: l.item, side: side === "purchase" && !l.item ? "credit" : undefined, what: "tài khoản đã ghi khi mua" }) : ""} onChange={(v) => setLine(l.k, { account: v })} placeholder={side === "sale" ? "521" : l.item ? itemOf(l.item)?.inventory_account ?? "156" : aw.blankHint("credit")} /></td>
              {itemCol && (
                <>
                  <td {...m.td(l.k, "item")}><Picker items={itemPick} value={l.item ?? ""} onChange={(v) => setLine(l.k, { item: v, wh: l.wh || (whPick.length === 1 ? whPick[0].value : ""), ...itemAcc(l, v) })} placeholder="Mã hàng" /></td>
                  <td {...m.td(l.k, "wh")}><Picker items={whPick} value={l.wh ?? ""} onChange={(v) => setLine(l.k, { wh: v })} placeholder="Kho" /></td>
                  {restock && <td {...m.td(l.k, "qty")}><input className="num" aria-label={`Số lượng dòng ${i + 1}`} value={l.qty ?? ""} onChange={(e) => setLine(l.k, { qty: e.target.value })} /></td>}
                  {restock && <td>{f.kind === "purchase_return" && l.item && specific(l.item)
                    ? <button type="button" className="btn small" disabled={!l.wh} title={l.wh ? "Chọn lô nhập trả lại" : "Chọn kho trước"} onClick={() => setLotFor(l.k)}>Chọn lô{l.lots?.length ? ` (${l.lots.length})` : ""}</button>
                    : <input aria-label={`Số lô dòng ${i + 1}`} value={l.lot ?? ""} maxLength={60} onChange={(e) => setLine(l.k, { lot: e.target.value })} />}</td>}
                  {costCol && <td><MoneyInput className="num" aria-label={`Giá vốn dòng ${i + 1}`} placeholder="Tự tính" title="Bỏ trống thì lấy giá nhập bình quân của mặt hàng" value={l.cost} onValue={(n) => setLine(l.k, { cost: n })} /></td>}
                </>
              )}
              {f.cur && <td {...m.td(l.k, "orig")}><input className="num" aria-label={`Nguyên tệ dòng ${i + 1}`} value={l.orig ?? ""} onChange={(e) => setLine(l.k, { orig: e.target.value, amount: inDong(e.target.value, f.rate ?? "") })} /></td>}
              <td {...m.td(l.k, "amount")}><MoneyInput className="num" aria-label={`Số tiền dòng ${i + 1}`} value={l.amount} onValue={(n) => setLine(l.k, { amount: n })} /></td>
              <td><select aria-label={`Thuế suất dòng ${i + 1}`} value={l.vat} onChange={(e) => setLine(l.k, { vat: e.target.value })}>
                <option value="">Không thuế</option>
                <VatOptions rates={rates} value={l.vat} />
              </select>{expiredRate(l.vat) && <div className="warn small">Mức thuế ngoài thời hạn: kiểm tra căn cứ pháp lý.</div>}</td>
              <td>{l.vat ? <MoneyInput className="num" aria-label={`Tiền thuế dòng ${i + 1}`} placeholder={moneyZ(computedVat(l))} value={l.vatAmt ?? 0} onValue={(n) => setLine(l.k, { vatAmt: n })} /> : null}</td>
              <td className="center">{lines.length > 1 && <button className="iconbtn small" aria-label="Xóa dòng" title="Xóa dòng" onClick={() => { setTouched(true); setLines((ls) => ls.filter((x) => x.k !== l.k)); }}><Icon name="trash" size={15} /></button>}</td>
            </tr>{m.under(l.k, span)}</Fragment>
          ))}
        </tbody>
        {M && <tfoot><tr><td /><td colSpan={span - 5}>Cộng {lines.length} dòng</td><td className="u-ta-right">{moneyZ(net)}</td><td /><td /><td /></tr></tfoot>}
      </table>
  );
  const accPart = (
    <>
        {(costCol || side === "purchase") && (
          <table className="grid edit">
            <thead><tr><th className="center u-w-32">#</th><th>Dòng</th>{costCol && <><th className="u-w-140" title="Bỏ trống là TK kho của thẻ mặt hàng">TK kho nhận</th><th className="u-w-140" title="Bỏ trống là TK giá vốn của thẻ mặt hàng">TK giá vốn ghi giảm</th></>}{side === "purchase" && <th className="u-w-140" title="Bỏ trống: 1332 với tài sản, 1331 với phần còn lại. Lúc mua thuế không được khấu trừ thì chọn lại TK đã ghi thuế (6427, 811...)">TK thuế đầu vào</th>}</tr></thead>
            <tbody>{lines.map((l, i) => (
              <tr key={l.k}>
                <td className="center muted">{i + 1}</td><td className="muted"><CellText>{l.item || l.desc || "—"}</CellText></td>
                {costCol && <><td>{l.item ? <Picker label={`Dòng ${i + 1}, TK kho nhận`} warn={aw.cell({ line: noOf(l.k), fields: ["stock"], code: l.stockAcc || (itemOf(l.item)?.inventory_account ?? "") })} items={byPrefix("152", "153", "155", "156", "157", "158")} value={l.stockAcc ?? ""} onChange={(v) => setLine(l.k, { stockAcc: v })} placeholder={itemOf(l.item)?.inventory_account ?? ""} /> : "—"}</td>
                  <td>{l.item ? <Picker label={`Dòng ${i + 1}, TK giá vốn`} warn={aw.cell({ line: noOf(l.k), fields: ["cogs"], code: l.cogsAcc || (itemOf(l.item)?.cogs_account ?? "632") })} items={byPrefix("632", "154", "157", "621", "627", "641", "642")} value={l.cogsAcc ?? ""} onChange={(v) => setLine(l.k, { cogsAcc: v })} placeholder={itemOf(l.item)?.cogs_account ?? "632"} /> : "—"}</td></>}
                {side === "purchase" && <td>{l.vat ? <Picker label={`Dòng ${i + 1}, TK thuế đầu vào`} warn={aw.cell({ line: noOf(l.k), fields: ["vat"], code: l.vatAcc || (/^(21|241)/.test(l.account) ? "1332" : "1331") })} items={vatPick} value={l.vatAcc ?? ""} onChange={(v) => setLine(l.k, { vatAcc: v })} placeholder={/^(21|241)/.test(l.account) ? "1332" : "1331"} /> : "—"}</td>}
              </tr>
            ))}</tbody>
          </table>
        )}
        <PostingPreview path="/trade/adjustments" body={built()} onFindings={aw.setFound} />
    </>
  );
  const help = (
    <>
      {!f.origNo.trim() && !f.srcId && <span>Chưa ghi hóa đơn gốc: VAB không đối chiếu số lượng, số tiền đã {side === "sale" ? "bán" : "mua"}. </span>}
      {vatTyped && <label className="chk">Lý do sửa thuế <input aria-label="Lý do sửa thuế" value={f.vatReason ?? ""} onChange={(e) => setF({ ...f, vatReason: e.target.value })} /></label>}
      {restock
        ? "Dòng có mặt hàng: hàng khách trả được nhập lại kho (Nợ TK kho / Có TK giá vốn). Giá vốn bỏ trống thì lấy giá nhập bình quân. Dòng không chọn mặt hàng chỉ ghi giá trị."
        : side === "sale" ? "Giảm giá chỉ ghi giá trị, không đổi số lượng trong kho." : "Giảm giá hàng mua: dòng chọn mặt hàng và kho thì VAB ghi giảm giá trị hàng trong kho (phiếu điều chỉnh giá trị trên thẻ kho), TK ghi giảm bỏ trống là TK kho của mặt hàng. Dòng không chọn mặt hàng chỉ ghi giá trị vào TK đã chọn."} Thuế tính tạm theo thuế suất; máy chủ tính lại khi ghi.
    </>
  );
  const lotLine = lines.find((l) => l.k === lotFor);
  const dlgs = <>
    {picking && (
        <PurchasePick partner={f.partner} kind={f.kind} onClose={() => setPicking(false)} onPick={(ls, orig, src) => {
          setTouched(true);
          const m = (curs ?? []).find((c) => c.code === src.cur)?.minor_units ?? 2;
          const added = ls.map(({ origRaw, ...l }) => (origRaw ? { ...l, orig: minorText(origRaw, m) } : l));
          setLines((old) => [...old.filter((l) => l.amount || l.desc.trim()), ...added]);
          const first = !lines.some((l) => l.amount || l.desc.trim());
          setF((x) => ({
            ...x,
            ...(orig && !x.origNo.trim() ? { origSeries: orig.series, origNo: orig.number, origDate: orig.date } : {}),
            ...(src.cur ? { cur: src.cur, minor: m, rate: rateText(src.rate) } : {}),
            srcId: src.id && (first || x.srcId === src.id) ? src.id : undefined,
          }));
          if (ls.some((l) => l.item)) setInStock(true);
          setPicking(false);
        }} />
    )}
    {lotLine?.item && lotLine.wh && (
      <LotDialog item={lotLine.item} warehouse={lotLine.wh} qty={lotLine.qty ?? ""} value={lotLine.lots ?? []} onClose={() => setLotFor("")} onPick={(lots) => { setTouched(true); setLine(lotLine.k, { lots }); }} />
    )}
  </>;

  if (M) {
    const add = () => { const l = blank(); setLines((ls) => [...ls, l]); setShowAcc(false); focusNewRow(l.k); };
    const canAdd = !M.lockOf(me, ["objects"], 2);
    const noInv = stockSide && invOpt === "none";
    return (
      <M.Form vm={{
        cls: "m-adjust", name: KIND_LABEL[f.kind], no: "(số tự động)", state: "Chưa cất", tools: ctl.pick, dialogs: dlgs, top: bar,
        fields: [
          { f: "partner", label: side === "sale" ? "Khách hàng" : "Nhà cung cấp", col: 1, req: true, node: <>{ctl.partner}<input className="grow" readOnly tabIndex={-1} aria-label="Tên đối tượng" placeholder="Tên" value={objects.find((o) => o.code === f.partner)?.name ?? ""} /></>, add: canAdd ? { text: "Thêm ở Danh mục", hash: `#/catalog/${side === "sale" ? "customer" : "supplier"}` } : undefined },
          { f: "memo", label: "Diễn giải", col: 1, node: ctl.memo },
          ...(stockSide ? [{ f: "invOpt", label: "Hóa đơn", col: 1 as const, node: <select aria-label="Hóa đơn" value={invOpt} onChange={(e) => setInvOpt(e.target.value as "seller" | "none")}><option value="seller">Người bán xuất hóa đơn điều chỉnh</option><option value="none">Không có hóa đơn</option></select> }] : []),
          { f: "date", label: "Ngày hạch toán", col: 2, req: true, node: ctl.date },
          { f: "orig", label: "Hóa đơn gốc", title: "Ký hiệu, số hóa đơn gốc", col: 2, node: <>{ctl.origSeries}{ctl.origNo}</> },
          { f: "origDate", label: "Ngày HĐ gốc", title: "Ngày hóa đơn gốc", col: 2, node: ctl.origDate },
          ...(noInv ? [] : [
            { f: "inv", label: "HĐ điều chỉnh", title: "Ký hiệu, số hóa đơn điều chỉnh", col: 2 as const, node: <>{ctl.invSeries}{ctl.invNo}</> },
            { f: "invDate", label: "Ngày HĐ đ.chỉnh", name: "Ngày hóa đơn điều chỉnh", title: "Ngày hóa đơn điều chỉnh", col: 2 as const, node: ctl.invDate },
          ]),
        ],
        sum: { label: "Tổng cộng", value: moneyZ(net + vat), words: net + vat > 0 ? docSo(net + vat) : undefined, rows: [["Tiền hàng", moneyZ(net)], ["Thuế GTGT", moneyZ(vat)]] },
        tabs: [{ id: "lines", label: "Hàng tiền" }, { id: "acc", label: "Hạch toán" }], tab: showAcc ? "acc" : "lines", setTab: (t) => setShowAcc(t === "acc"),
        panes: (m) => (
          <>
            <div className={"gridwrap vgrid" + (showAcc ? " m-hide" : "")} data-tab="lines">{grid(m)}</div>
            {showAcc && <div className="gridwrap vgrid" data-tab="acc">{accPart}</div>}
          </>
        ),
        actions: !showAcc && <button type="button" className="btn" onClick={add}><Icon name="plus" size={15} /> Thêm dòng</button>, below: <p className="muted small">{help}</p>,
        editing: true, dirty: touched, busy, check, tried, err, what: `${KIND_LABEL[f.kind]} mới`, leave: onClose, discard: { run: restart }, note: "Ghi sổ ngay khi cất, không có nháp",
        over: { addLine: add },
        foot: (
          <>
            {!showAcc && <button type="button" className="btn" onClick={() => setShowAcc(true)} title="Bút toán sẽ ghi, do VAB tính từ nội dung đang nhập">Xem bút toán</button>}
            <button type="button" className="btn primary" disabled={busy} onClick={() => void save()}>Cất và ghi sổ</button>
          </>
        ),
      }} />
    );
  }

  return (
    <Modal wide="xl" title={KIND_LABEL[f.kind]} onClose={onClose}
      footer={<><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" disabled={busy} onClick={save}>Cất và ghi sổ</button></>}>
      {err && <div className="alert err" role="alert">{err}</div>}
      <div className="settlebar">
        {bar}
      </div>
      <div className="form2">
        <label>{side === "sale" ? "Khách hàng (*)" : "Nhà cung cấp (*)"}</label>
        <div className="frow u-m-0">
          {ctl.partner}
          {ctl.pick}
        </div>
        <label>Ngày hạch toán</label>{ctl.date}
        <label>Hóa đơn gốc</label>
        <div className="frow u-m-0">
          {ctl.origSeries}
          {ctl.origNo}
          {ctl.origDate}
        </div>
        <label>Diễn giải</label>{ctl.memo}
        {stockSide && (
          <>
            <label>Hóa đơn</label>
            <div className="frow u-m-0">
              <label className="chk"><input type="radio" name="adjinv" checked={invOpt === "seller"} onChange={() => setInvOpt("seller")} /> Người bán xuất hóa đơn điều chỉnh</label>
              <label className="chk"><input type="radio" name="adjinv" checked={invOpt === "none"} onChange={() => setInvOpt("none")} /> Không có hóa đơn</label>
            </div>
          </>
        )}
        {!(stockSide && invOpt === "none") && <label>Hóa đơn điều chỉnh</label>}
        {!(stockSide && invOpt === "none") && <div className="frow u-m-0">
          {ctl.invSeries}
          {ctl.invNo}
          {ctl.invDate}
        </div>}
      </div>
      <div className="gridwrap vgrid u-mt-12">
        {grid(NO_MARK)}
      </div>
      <div className="gridbtns">
        <button className="btn" onClick={() => setLines((ls) => [...ls, blank()])}><Icon name="plus" size={15} /> Thêm dòng</button>
        <button className="btn" aria-expanded={showAcc} onClick={() => setShowAcc(!showAcc)}>{showAcc ? "Ẩn hạch toán" : "Hạch toán"}</button>
        <span className="spacer" />
        <span>Tiền hàng {moneyZ(net)} · Thuế {moneyZ(vat)} · <b>Tổng {moneyZ(net + vat)}</b></span>
      </div>
      {showAcc && <>
        {accPart}
      </>}
      <p className="muted small">{help}</p>
      {dlgs}
    </Modal>
  );
}

export function AdjustList({ side }: { side: Side }) {
  const { objects, bump } = useApp();
  const [range, setRange] = useState<Range>(initRange("year"));
  const [adding, setAdding] = useState(false);
  const [err, setErr] = useState("");
  const name = useMemo(() => new Map(objects.map((o) => [o.code, o.name])), [objects]);
  const kinds = ADJUST_KINDS[side].map(([v]) => v);
  const { data, error, loading } = useLoad(() => api.get<AdjustView[]>("/trade/adjustments", { from: range.from, to: range.to }), [range.from, range.to]);
  const rows = (data ?? []).filter((r) => kinds.includes(r.kind)).sort((a, b) => b.date.localeCompare(a.date) || b.voucher_no.localeCompare(a.voucher_no));
  const cancel = async (r: AdjustView) => {
    const reason = await askReason(`Hủy chứng từ ${r.voucher_no}`, "Lõi VAB lập bút toán đảo cho chứng từ này.", { ok: "Hủy chứng từ" });
    if (!reason) return;
    setErr("");
    try { await api.post(`/trade/adjustments/${r.voucher_id}/cancel`, { reason }); bump(); } catch (e) { setErr(errText(e)); }
  };
  const cols: Col<AdjustView>[] = [
    { key: "d", title: "Ngày", width: 100, render: (r) => dmy(r.date) },
    { key: "no", title: "Số chứng từ", width: 130, render: (r) => vnoCell(r), text: (r) => r.voucher_no ?? "" },
    { key: "k", title: "Loại", width: 150, render: (r) => KIND_LABEL[r.kind] ?? r.kind },
    { key: "p", title: side === "sale" ? "Khách hàng" : "Nhà cung cấp", render: (r) => <>{r.partner} <span className="muted">{name.get(r.partner) ?? ""}</span></> },
    { key: "o", title: "Hóa đơn gốc", width: 120, render: (r) => r.original_invoice_no },
    { key: "s", title: "Thanh toán", width: 110, render: (r) => SETTLE_ADJ[r.settlement] ?? r.settlement },
    { key: "n", title: "Tiền hàng", width: 120, align: "right", render: (r) => money(r.net_amount), sum: (r) => (r.active ? r.net_amount : 0) },
    { key: "v", title: "Thuế", width: 105, align: "right", render: (r) => money(r.vat_amount), sum: (r) => (r.active ? r.vat_amount : 0) },
    { key: "g", title: "Tổng", width: 120, align: "right", render: (r) => money(r.gross_amount), sum: (r) => (r.active ? r.gross_amount : 0) },
    { key: "st", title: "Trạng thái", width: 100, render: (r) => <><span className={"badge " + (r.active ? "posted" : "cancelled")}>{r.active ? "Đã ghi sổ" : "Đã hủy"}</span>{r.warnings?.length ? <span className="warn small" title={r.warnings.map((w) => w.message).join(" ")}> Cảnh báo</span> : null}</> },
    { key: "x", title: "", width: 60, render: (r) => (r.active ? <RowCancel what="Hủy chứng từ" onClick={() => void cancel(r)} /> : null) },
  ];
  const label = side === "sale" ? "Trả lại, giảm giá hàng bán" : "Trả lại, giảm giá hàng mua";
  return (
    <div className="listpage">
      <div className="toolbar">
        <RangeBar value={range} onChange={setRange} />
        <div className="spacer" />
        <button className="btn primary" onClick={() => setAdding(true)}><Icon name="plus" size={15} /> {label}</button>
      </div>
      {err && <div className="alert err">{err}</div>}
      <DataTable cols={cols} rows={rows} rowKey={(r) => r.voucher_id} loading={loading} error={error} empty={`Chưa có chứng từ ${label.toLowerCase()} trong kỳ.`} />
      {adding && <AdjustDialog side={side} onClose={() => setAdding(false)} />}
    </div>
  );
}

function otherTaxCode(a = "", b = "") {
  const key = (s: string) => { const d = s.replace(/\D/g, ""); return d.length === 13 ? d.slice(0, 10) : d; };
  return !!key(a) && !!key(b) && key(a) !== key(b);
}

export function OffsetDialog({ onClose, initCustomer = "" }: { onClose: () => void; initCustomer?: string }) {
  const { objects, leafAccounts, bump } = useApp();
  const accs = (p: string): PickItem[] => leafAccounts.filter((a) => a.code.startsWith(p)).map((a) => ({ value: a.code, code: a.code, name: a.name }));
  const custs = useMemo(() => partnerPick(objects, "customer"), [objects]);
  const sups = useMemo(() => partnerPick(objects, "supplier"), [objects]);
  const [f, setF] = useState({ date: isoToday(), customer: initCustomer, supplier: "", amount: 0, memo: "", payable_account: "", receivable_account: "" });
  const curs = useLoad(async () => {
    const c = await api.get<{ foreign_enabled: boolean }>("/company").catch(() => null);
    return c?.foreign_enabled ? await api.get<Currency[]>("/currencies").catch(() => [] as Currency[]) : [];
  }, []).data;
  const foreign = (curs ?? []).filter((c) => c.active && c.code !== "VND");
  const [cur, setCur] = useState("");
  const [orig, setOrig] = useState("");
  const original = minorParse(orig, foreign.find((c) => c.code === cur)?.minor_units ?? 2) ?? 0;
  const [err, setErr] = useState("");
  const [done, setDone] = useState("");
  const [busy, setBusy] = useState(false);
  const idem = useState(uid)[0];
  const [reason, setReason] = useState("");
  const taxOf = (code: string) => objects.find((o) => o.code === code)?.tax_code;
  const differs = otherTaxCode(taxOf(f.customer), taxOf(f.supplier));
  const save = async () => {
    if (!f.customer || !f.supplier) { setErr("Chọn khách hàng và nhà cung cấp."); return; }
    if (cur ? !(original > 0) : !(f.amount > 0)) { setErr("Số tiền bù trừ phải lớn hơn 0."); return; }
    if (differs && !reason.trim()) { setErr("Hai bên khác mã số thuế. Nhập số biên bản hoặc lý do cấn trừ ba bên."); return; }
    setBusy(true); setErr("");
    try {
      const v = await api.post<{ voucher: { voucher_no: string }; warnings?: { message: string }[] }>("/trade/offset", { ...f, memo: f.memo.trim(), payable_account: f.payable_account || null, receivable_account: f.receivable_account || null, ...(cur ? { amount: 0, currency: cur, original } : {}), ...(differs ? { three_party_reason: reason.trim() } : {}) }, idem);
      bump();
      setDone([`Đã ghi bù trừ ${cur ? `${orig} ${cur}` : moneyZ(f.amount)}, chứng từ ${v?.voucher?.voucher_no ?? ""}.`, ...(v?.warnings ?? []).map((w) => w.message)].join(" "));
    } catch (e) { setErr(errText(e)); } finally { setBusy(false); }
  };
  return (
    <Modal title="Bù trừ công nợ" onClose={onClose}
      footer={done ? <button className="btn primary" onClick={onClose}>Đóng</button> : <><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" data-nosave="" disabled={busy} onClick={save}>Ghi bù trừ</button></>}>
      {err && <div className="alert err" role="alert">{err}</div>}
      {done && <div className="alert ok" role="status">{done}</div>}
      <div className="form2">
        <label>Ngày</label><DateInput aria-label="Ngày" value={f.date} onChange={(e) => setF({ ...f, date: e.target.value })} />
        <label>Khách hàng (*)</label><Picker items={custs} value={f.customer} onChange={(v) => setF({ ...f, customer: v })} placeholder="Mã khách hàng" />
        <label>Nhà cung cấp (*)</label><Picker items={sups} value={f.supplier} onChange={(v) => setF({ ...f, supplier: v })} placeholder="Mã nhà cung cấp" />
        <label>TK Nợ (phải trả)</label><Picker label="TK Nợ" items={accs("331")} value={f.payable_account} onChange={(v) => setF({ ...f, payable_account: v })} placeholder="331" />
        <label>TK Có (phải thu)</label><Picker label="TK Có" items={accs("131")} value={f.receivable_account} onChange={(v) => setF({ ...f, receivable_account: v })} placeholder="131" />
        {foreign.length > 0 && <><label>Loại tiền</label><select aria-label="Loại tiền" value={cur} onChange={(e) => setCur(e.target.value)}><option value="">VND</option>{foreign.map((c) => <option key={c.code} value={c.code}>{c.code}</option>)}</select></>}
        <label>Số tiền (*)</label>{cur
          ? <input className="num" aria-label={`Số ${cur}`} value={orig} onChange={(e) => setOrig(e.target.value)} />
          : <MoneyInput className="num" aria-label="Số tiền" value={f.amount} onValue={(n) => setF({ ...f, amount: n })} />}
        <label>Diễn giải</label><input aria-label="Diễn giải" value={f.memo} onChange={(e) => setF({ ...f, memo: e.target.value })} placeholder="Bù trừ công nợ" />
        {differs && <><label>Lý do cấn trừ ba bên (*)</label><input aria-label="Lý do cấn trừ ba bên" value={reason} onChange={(e) => setReason(e.target.value)} placeholder="Hai bên khác mã số thuế: số biên bản, lý do" /></>}
      </div>
      <p className="muted small">Dùng khi một đơn vị vừa mua vừa bán với doanh nghiệp: ghi Nợ 331 / Có 131. Số bù trừ không được vượt số còn phải thu hoặc còn phải trả tại ngày đó.</p>
    </Modal>
  );
}
