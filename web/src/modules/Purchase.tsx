import { RowCancel } from "../components/RowCancel";
import { toast } from "../components/Toast";
import { ReportMeta, RhTitle } from "../components/ReportHead";
import { BackBar, DrillCheck, useDrillTo } from "../components/Drill";
import { parseHash, rangeFrom, rangeParams, useReportParams } from "../drill";
import { PostingPreview } from "../components/PostingPreview";
import { confirmPairs } from "../pairs";
import { linkKey } from "../a11y";
import { useOpenRow, vnoCell } from "./Books";
import { MoneyInput } from "../components/MoneyInput";
import { DateInput } from "../components/DateInput";
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { api, errText } from "../api";
import { CutNotice } from "../components/CutNotice";
import { askReason } from "../components/Ask";
import { DataTable, type Col } from "../components/DataTable";
import { Icon } from "../components/Icons";
import { Modal } from "../components/Modal";
import { Picker, type PickItem } from "../components/Picker";
import { initRange, RangeBar, type Range } from "../components/RangeBar";
import { qtyNum, qtyShow, qtyToApi, useStockCatalog } from "../components/TradeForm";
import { decShow, dmy, fxConvert, isoToday, minorParse, minorText, money, moneyZ, parseMoney, rateParse, rateText, uid } from "../format";
import { useApp, useLoad } from "../store";
import type {
  AccObject, CostAllocate, InvoiceCandidate, InvoiceCandidateLine, InvoiceReceiptIn, InvoiceReceiptLineIn, InvoiceReceiptLineView, InvoiceReceiptView,
  ObjectKind, OrderProgressRow, PayableInvoiceRow, PurchaseByBuyerRow, PurchaseCostAlloc, PurchaseCostIn, PurchaseCostReconRow, PurchaseCostView,
  PurchaseDetailRow, TradeView, TransitArrivalIn, TransitArrivalLineView, TransitArrivalView, TransitOpenRow, VatRate,
} from "../types";
import { rateFor, toVnd, useCurrencies, useRateTables } from "../fx";
import { useVatRates, vatLabel, VatOptions } from "../vat";

const SETTLE_SHORT: Record<string, string> = { credit: "Chưa thanh toán", cash: "Tiền mặt", bank: "Tiền gửi" };
const SETTLE_NOW: [string, string][] = [["credit", "Chưa thanh toán (ghi Có TK 331)"], ["cash", "Trả ngay bằng tiền mặt"], ["bank", "Trả ngay bằng tiền gửi"]];
const ALLOC_LABEL: Record<string, string> = { value: "Theo giá trị", qty: "Theo số lượng", manual: "Nhập tay" };
export const pctOf = (rates: VatRate[], code: string) => Number(rates.find((r) => r.code === code)?.percent ?? 0);
const badge = (active: boolean) => <span className={"badge " + (active ? "posted" : "cancelled")}>{active ? "Đã ghi sổ" : "Đã hủy"}</span>;
const byDateDesc = <T extends { date: string; voucher_no: string }>(rs: T[]) => [...rs].sort((a, b) => b.date.localeCompare(a.date) || b.voucher_no.localeCompare(a.voucher_no));

export function rolePick(objects: AccObject[], role: ObjectKind): PickItem[] {
  return objects
    .filter((o) => o.active && (o.kind === role || o.roles?.some((r) => r.role === role && r.active)))
    .map((o) => ({ value: o.code, code: o.code, name: o.name, hint: o.tax_code || undefined }));
}

function ReportHead({ title, sub }: { title: string; sub: string }) {
  const { company } = useApp();
  return <div className="reporthead"><ReportMeta /><div className="rh-company">{company}</div><RhTitle>{title}</RhTitle><div className="rh-sub">{sub}</div></div>;
}

const SETTLE_BASE: Record<string, string> = { cash: "111", bank: "112", credit: "331" };
function SettleRow({ value, acc, onChange }: { value: string; acc: string; onChange: (v: string, acc: string) => void }) {
  const { leafAccounts } = useApp();
  const cashPick = useMemo(() => leafAccounts.filter((a) => a.code.startsWith(SETTLE_BASE[value] ?? "331")).map((a) => ({ value: a.code, code: a.code, name: a.name })), [leafAccounts, value]);
  return (
    <div className="settlebar">
      {SETTLE_NOW.map(([v, l]) => <label key={v} className="chk"><input type="radio" name="settle102" checked={value === v} onChange={() => onChange(v, "")} /> {l}</label>)}
      <span className="chk" title="Bỏ trống thì VAB ghi vào tài khoản mặc định">{value === "credit" ? "TK công nợ" : "TK tiền"} <Picker label={value === "credit" ? "TK công nợ" : "TK tiền"} items={cashPick} value={acc} onChange={(a) => onChange(value, a)} placeholder={SETTLE_BASE[value]} width={110} /></span>
    </div>
  );
}

async function cancelDoc(path: string, no: string, msg: string, bump: () => void, setErr: (s: string) => void) {
  const reason = await askReason(`Hủy chứng từ ${no}`, msg, { ok: "Hủy chứng từ" });
  if (!reason) return;
  setErr("");
  try {
    await api.post(path, { reason });
    bump();
  } catch (e) {
    setErr(errText(e));
  }
}

export interface RecvInit { partner?: string; form_no?: string; series?: string; number?: string; date?: string; note?: string }
export interface RecvLine { vat: string; vatAmt: number | null; nonDed: boolean }
export interface RecvForm { date: string; partner: string; form_no: string; series: string; number: string; invDate: string; settlement: string; settleAcc: string; memo: string; vatReason: string; rate?: string }
export const recvKey = (voucherId: string, lineNo: number) => `${voucherId}#${lineNo}`;
const recvDefault = (l: InvoiceCandidateLine): RecvLine => ({ vat: l.suggested_vat_code || "10", vatAmt: null, nonDed: false });

export const recvBase = (l: InvoiceCandidateLine, c: InvoiceCandidate, rate: string | undefined, minor: number) => {
  const r = c.currency && rate?.trim() ? rateParse(rate) : "";
  return r && l.original != null && Number(r) !== Number(c.exchange_rate) ? fxConvert(l.original, minor, r) : l.amount;
};

export function buildInvoiceReceipt(f: RecvForm, picked: InvoiceCandidate[], edit: Record<string, RecvLine>, rates: VatRate[], minorOf: (c: string) => number = () => 2): InvoiceReceiptIn | string {
  if (!f.partner) return "Chọn nhà cung cấp.";
  if (!picked.length) return "Đánh dấu ít nhất một chứng từ mua cần nhận hóa đơn.";
  if (!f.form_no.trim() || !f.series.trim() || !f.number.trim()) return "Nhập đủ mẫu số, ký hiệu và số hóa đơn.";
  if (!f.invDate) return "Nhập ngày hóa đơn.";
  const late = picked.reduce((m, c) => (c.date > m ? c.date : m), "");
  if (f.date < late) return `Ngày nhận hóa đơn không được trước ngày chứng từ gốc muộn nhất (${dmy(late)}).`;
  const cur = picked[0].currency ?? "";
  if (picked.some((c) => (c.currency ?? "") !== cur)) return "Một hóa đơn chỉ nhận cho các chứng từ cùng loại tiền. Bỏ chọn chứng từ khác loại tiền.";
  const rate = cur && f.rate?.trim() ? rateParse(f.rate) : "";
  if (rate && !(Number(rate) > 0)) return "Tỷ giá trên hóa đơn không hợp lệ.";
  if (cur && !rate && picked.some((c) => c.exchange_rate !== picked[0].exchange_rate)) return "Các chứng từ gốc có tỷ giá khác nhau: nhập tỷ giá ghi trên hóa đơn.";
  const lines: InvoiceReceiptLineIn[] = [];
  let edited = false;
  for (const c of picked) {
    for (const l of c.lines) {
      const e = edit[recvKey(c.voucher_id, l.line_no)] ?? recvDefault(l);
      const calc = Math.round((recvBase(l, c, f.rate, minorOf(cur)) * pctOf(rates, e.vat)) / 100);
      const own = e.vatAmt !== null && e.vatAmt !== calc;
      if (own) edited = true;
      lines.push({ voucher_id: c.voucher_id, line_no: l.line_no, vat_code: e.vat, vat_amount: own ? e.vatAmt : null, non_deductible: e.nonDed ? true : null });
    }
  }
  if (edited && !f.vatReason.trim()) return "Tiền thuế đã sửa khác số tính theo thuế suất. Nhập lý do sửa tiền thuế.";
  return {
    date: f.date, partner: f.partner,
    invoice: { form_no: f.form_no.trim(), series: f.series.trim().toUpperCase(), number: f.number.trim(), date: f.invDate, kind: "" },
    sources: picked.map((c) => c.voucher_id), lines,
    vat_reason: edited ? f.vatReason.trim() : null,
    settlement: f.settlement, settlement_account: f.settleAcc || null,
    memo: f.memo.trim(),
    ...(rate ? { exchange_rate: rate } : {}),
  };
}

export function InvoiceReceiptDialog({ init, onClose }: { init?: RecvInit; onClose: () => void }) {
  const { objects, bump } = useApp();
  const sups = useMemo(() => rolePick(objects, "supplier"), [objects]);
  const [f, setF] = useState<RecvForm>(() => ({
    date: isoToday(), partner: init?.partner ?? "", form_no: init?.form_no || "1", series: init?.series ?? "", number: init?.number ?? "",
    invDate: init?.date || isoToday(), settlement: "credit", settleAcc: "", memo: "", vatReason: "", rate: "",
  }));
  const { minorOf } = useCurrencies();
  const rates = useVatRates([f.invDate], true)(f.invDate);
  const [range, setRange] = useState<Range>(initRange("year"));
  const cands = useLoad(
    () => (f.partner ? api.get<InvoiceCandidate[]>("/trade/invoice-receipts/candidates", { partner: f.partner, from: range.from, to: range.to }) : Promise.resolve([] as InvoiceCandidate[])),
    [f.partner, range.from, range.to],
  );
  const [checked, setChecked] = useState<Set<string>>(new Set());
  const [edit, setEdit] = useState<Record<string, RecvLine>>({});
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const [idem] = useState(uid);
  useEffect(() => setChecked(new Set()), [f.partner]);
  const list = cands.data ?? [];
  const picked = list.filter((c) => checked.has(c.voucher_id));
  const rows = picked.flatMap((c) => c.lines.map((l) => ({ c, l, k: recvKey(c.voucher_id, l.line_no), base: recvBase(l, c, f.rate, minorOf(c.currency ?? "")) })));
  const fcur = picked.length && picked.every((c) => (c.currency ?? "") === (picked[0].currency ?? "")) ? picked[0].currency ?? "" : "";
  const srcRate = picked.length && picked.every((c) => c.exchange_rate === picked[0].exchange_rate) ? picked[0].exchange_rate : "";
  const cur = (k: string, l: InvoiceCandidateLine) => edit[k] ?? recvDefault(l);
  const calc = (amount: number, code: string) => Math.round((amount * pctOf(rates, code)) / 100);
  const vatOf = (r: { k: string; l: InvoiceCandidateLine; base: number }) => { const e = cur(r.k, r.l); return e.vatAmt ?? calc(r.base, e.vat); };
  const setLine = (k: string, l: InvoiceCandidateLine, p: Partial<RecvLine>) =>
    setEdit((e) => ({ ...e, [k]: { ...(e[k] ?? recvDefault(l)), ...p, ...("vat" in p ? { vatAmt: null } : {}) } }));
  const toggle = (id: string) => setChecked((s) => { const n = new Set(s); if (n.has(id)) n.delete(id); else n.add(id); return n; });
  const net = rows.reduce((s, r) => s + r.base, 0);
  const vat = rows.reduce((s, r) => s + vatOf(r), 0);
  const edited = rows.some((r) => { const e = cur(r.k, r.l); return e.vatAmt !== null && e.vatAmt !== calc(r.base, e.vat); });
  const set = (p: Partial<RecvForm>) => setF((x) => ({ ...x, ...p }));
  const save = async () => {
    const b = buildInvoiceReceipt(f, picked, edit, rates, minorOf);
    if (typeof b === "string") { setErr(b); return; }
    setBusy(true);
    setErr("");
    try {
      if (!(await confirmPairs("POST", "/trade/invoice-receipts", b))) return;
      const r = await api.post<InvoiceReceiptView>("/trade/invoice-receipts", b, idem);
      toast(`Đã nhận hóa đơn, chứng từ ${r.voucher_no ?? ""}.`);
      bump();
      onClose();
    } catch (e) {
      setErr(errText(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <Modal wide title="Nhận hóa đơn mua hàng" onClose={onClose}
      footer={<><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" disabled={busy} onClick={save}>Cất và ghi sổ</button></>}>
      {err && <div className="alert err" role="alert">{err}</div>}
      {init?.note && <div className="alert warn">{init.note}</div>}
      <SettleRow value={f.settlement} acc={f.settleAcc} onChange={(v, a) => set({ settlement: v, settleAcc: a })} />
      <div className="form2">
        <label>Nhà cung cấp (*)</label><Picker items={sups} value={f.partner} onChange={(v) => set({ partner: v })} placeholder="Gõ mã hoặc tên" />
        <label>Ngày nhận hóa đơn</label><DateInput aria-label="Ngày nhận hóa đơn" value={f.date} onChange={(e) => set({ date: e.target.value })} />
        <label>Mẫu số, ký hiệu</label>
        <div className="frow u-m-0">
          <input aria-label="Mẫu số" className="u-w-50" value={f.form_no} onChange={(e) => set({ form_no: e.target.value })} />
          <input aria-label="Ký hiệu hóa đơn" className="u-w-110" placeholder="C26TAA" value={f.series} onChange={(e) => set({ series: e.target.value })} />
        </div>
        <label>Số, ngày hóa đơn</label>
        <div className="frow u-m-0">
          <input aria-label="Số hóa đơn" className="u-w-120" placeholder="0000123" value={f.number} onChange={(e) => set({ number: e.target.value })} />
          <DateInput aria-label="Ngày hóa đơn" value={f.invDate} onChange={(e) => set({ invDate: e.target.value })} />
        </div>
        <label>Diễn giải</label><input aria-label="Diễn giải" value={f.memo} onChange={(e) => set({ memo: e.target.value })} placeholder="Bỏ trống: VAB ghi Nhận hóa đơn ... cho các chứng từ đã chọn" />
      </div>
      <div className="vsection u-mt-12">Chứng từ mua chưa có hóa đơn</div>
      <div className="toolbar u-p-0"><RangeBar value={range} onChange={setRange} /></div>
      <div className="gridwrap">
        <table className="grid">
          <thead><tr><th className="u-w-34" /><th style={{ width: 105 }}>Ngày</th><th className="u-w-130">Số chứng từ</th><th>Hàng hóa, dịch vụ</th><th className="u-w-130 u-ta-right">Tiền hàng</th></tr></thead>
          <tbody>
            {list.map((c) => (
              <tr key={c.voucher_id}>
                <td className="center"><input type="checkbox" aria-label={`Chọn ${c.voucher_no}`} checked={checked.has(c.voucher_id)} onChange={() => toggle(c.voucher_id)} /></td>
                <td>{dmy(c.date)}</td><td>{c.voucher_no}</td><td>{c.lines.map((l) => l.description || l.item).join("; ")}</td>
                <td className="u-ta-right">{money(c.net_amount)}{c.currency ? <div className="small muted">{minorText(c.lines.reduce((s, l) => s + (l.original ?? 0), 0), minorOf(c.currency))} {c.currency}, tỷ giá {rateText(c.exchange_rate)}</div> : null}</td>
              </tr>
            ))}
            {!cands.loading && !list.length && (
              <tr className="emptyrow"><td colSpan={5}>{f.partner ? "Không có chứng từ mua chưa có hóa đơn của nhà cung cấp này trong khoảng ngày." : "Chọn nhà cung cấp để xem các chứng từ mua chưa có hóa đơn."}</td></tr>
            )}
          </tbody>
        </table>
        {cands.error && <div className="gridnote err">{cands.error}</div>}
      </div>
      {fcur && (
        <div className="frow u-mt-8"><label>Tỷ giá {fcur} trên hóa đơn</label><input className="num u-w-120" aria-label="Tỷ giá trên hóa đơn" value={f.rate} placeholder={srcRate ? rateText(srcRate) : "Nhập tỷ giá"} onChange={(e) => set({ rate: e.target.value })} />
          <span className="muted small u-ml-8">Bỏ trống: theo tỷ giá chứng từ gốc. Giá nhập kho và công nợ tiền hàng giữ theo ngày nhận hàng; tỷ giá này chỉ dùng cho tiền thuế và bảng kê.</span></div>
      )}
      {rows.length > 0 && (
        <div className="gridwrap vgrid u-mt-12">
          <table className="grid edit">
            <thead><tr>
              <th className="u-w-115">Chứng từ</th><th>Diễn giải</th><th className="u-w-90">Mã hàng</th><th className="u-w-70 u-ta-right">SL</th>
              <th className="u-w-70">TK</th><th className="u-w-120 u-ta-right">Tiền hàng</th><th className="u-w-90">% thuế</th>
              <th className="u-w-120 u-ta-right" title="Sửa được theo số trên hóa đơn">Tiền thuế</th>
              <th className="center u-w-60" title="Thuế GTGT đầu vào không được khấu trừ: ghi vào TK của dòng gốc">Không KT</th>
            </tr></thead>
            <tbody>
              {rows.map((r) => {
                const { c, l, k, base } = r;
                const e = cur(k, l);
                return (
                  <tr key={k}>
                    <td>{c.voucher_no}</td><td>{l.description}</td><td>{l.item}</td><td className="u-ta-right">{qtyShow(l.qty)}</td><td>{l.account}</td>
                    <td className="u-ta-right">{moneyZ(base)}{c.currency && l.original != null ? <div className="small muted">{minorText(l.original, minorOf(c.currency))} {c.currency}</div> : null}</td>
                    <td><select aria-label={`Thuế suất ${c.voucher_no} dòng ${l.line_no}`} value={e.vat} onChange={(ev) => setLine(k, l, { vat: ev.target.value })}>
                      <VatOptions rates={rates} value={e.vat} />
                    </select></td>
                    <td><input className={"num" + (e.vatAmt !== null && e.vatAmt !== calc(base, e.vat) ? " edited" : "")} aria-label={`Tiền thuế ${c.voucher_no} dòng ${l.line_no}`} value={moneyZ(vatOf(r))} onChange={(ev) => setLine(k, l, { vatAmt: parseMoney(ev.target.value) })} /></td>
                    <td className="center"><input type="checkbox" aria-label={`Không được khấu trừ ${c.voucher_no} dòng ${l.line_no}`} checked={e.nonDed} onChange={(ev) => setLine(k, l, { nonDed: ev.target.checked })} /></td>
                  </tr>
                );
              })}
            </tbody>
            <tfoot><tr><td>Cộng</td><td /><td /><td /><td /><td className="u-ta-right">{moneyZ(net)}</td><td /><td className="u-ta-right">{moneyZ(vat)}</td><td /></tr></tfoot>
          </table>
        </div>
      )}
      <div className="gridbtns"><span className="spacer" /><span>Tiền hàng {moneyZ(net)} · Thuế GTGT {moneyZ(vat)} · <b>Tổng thanh toán {moneyZ(net + vat)}</b></span></div>
      {edited && (
        <div className="frow"><label>Lý do sửa tiền thuế</label><input className="grow" aria-label="Lý do sửa tiền thuế" maxLength={200} value={f.vatReason} onChange={(e) => set({ vatReason: e.target.value })} placeholder="Ví dụ: Theo số thuế trên hóa đơn của người bán" /></div>
      )}
      <PostingPreview path="/trade/invoice-receipts" body={buildInvoiceReceipt(f, picked, edit, rates, minorOf)} />
      <p className="muted small">Tiền hàng lấy từ chứng từ gốc (sau chiết khấu), không ghi sổ lại. VAB ghi Nợ 1331 (1332 với dòng tài sản), Có 331 hoặc TK tiền theo ngày nhận hóa đơn; hóa đơn vào bảng kê mua vào của kỳ đó. Chứng từ gốc giữ nguyên.</p>
    </Modal>
  );
}

function InvoiceReceiptViewDialog({ r, onClose }: { r: InvoiceReceiptView; onClose: () => void }) {
  const cols: Col<InvoiceReceiptLineView>[] = [
    { key: "src", title: "Chứng từ gốc", width: 120, render: (l) => l.source_voucher_no },
    { key: "d", title: "Diễn giải", render: (l) => l.description },
    { key: "i", title: "Mã hàng", width: 90, render: (l) => l.item },
    { key: "a", title: "TK", width: 70, render: (l) => l.account },
    { key: "n", title: "Tiền hàng", width: 120, align: "right", render: (l) => money(l.amount), sum: (l) => l.amount },
    { key: "v", title: "% thuế", width: 70, render: (l) => vatLabel(l.vat_code) },
    { key: "t", title: "Tiền thuế", width: 110, align: "right", render: (l) => money(l.vat_amount), sum: (l) => l.vat_amount },
    { key: "nd", title: "Không KT", width: 80, render: (l) => (l.non_deductible ? "Có" : "") },
  ];
  return (
    <Modal wide title={`Nhận hóa đơn ${r.voucher_no}`} onClose={onClose} footer={<button className="btn primary" onClick={onClose}>Đóng</button>}>
      <div className="balstrip">
        <span>Ngày {dmy(r.date)}</span><span>{r.partner} {r.partner_name}</span>
        <span>Hóa đơn {r.form_no} {r.series} số {r.number}, ngày {dmy(r.invoice_date)}</span>{r.currency ? <span>{r.currency}, tỷ giá {rateText(r.exchange_rate)}</span> : null}<span>{SETTLE_SHORT[r.settlement] ?? r.settlement}</span>{badge(r.active)}
      </div>
      <DataTable cols={cols} rows={r.lines} rowKey={(l) => recvKey(l.source_voucher_id, l.line_no)} exportTitle={`Nhận hóa đơn ${r.voucher_no}`} />
    </Modal>
  );
}

export function InvoiceReceiptList() {
  const { bump } = useApp();
  const [range, setRange] = useState<Range>(initRange("year"));
  const [adding, setAdding] = useState(false);
  const [open, setOpen] = useState<InvoiceReceiptView | null>(null);
  const [err, setErr] = useState("");
  const { data, error, loading } = useLoad(() => api.get<InvoiceReceiptView[]>("/trade/invoice-receipts", { from: range.from, to: range.to }), [range.from, range.to]);
  const rows = byDateDesc(data ?? []);
  const cols: Col<InvoiceReceiptView>[] = [
    { key: "d", title: "Ngày hạch toán", width: 115, render: (r) => dmy(r.date) },
    { key: "no", title: "Số chứng từ", width: 130, render: (r) => <a className="link" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => setOpen(r)}>{r.voucher_no}</a>, text: (r) => r.voucher_no },
    { key: "inv", title: "Hóa đơn", width: 160, render: (r) => `${r.series} ${r.number}` },
    { key: "id", title: "Ngày hóa đơn", width: 110, render: (r) => dmy(r.invoice_date) },
    { key: "p", title: "Nhà cung cấp", render: (r) => <>{r.partner} <span className="muted">{r.partner_name}</span></> },
    { key: "src", title: "Chứng từ mua", width: 170, render: (r) => r.source_nos.join(", ") },
    { key: "n", title: "Tiền hàng", width: 120, align: "right", render: (r) => money(r.net_amount), sum: (r) => (r.active ? r.net_amount : 0) },
    { key: "v", title: "Thuế GTGT", width: 110, align: "right", render: (r) => money(r.vat_amount), sum: (r) => (r.active ? r.vat_amount : 0) },
    { key: "g", title: "Tổng tiền", width: 125, align: "right", render: (r) => money(r.gross_amount), sum: (r) => (r.active ? r.gross_amount : 0) },
    { key: "s", title: "Thanh toán", width: 115, render: (r) => SETTLE_SHORT[r.settlement] ?? r.settlement },
    { key: "st", title: "Trạng thái", width: 100, render: (r) => badge(r.active), text: (r) => (r.active ? "Đã ghi sổ" : "Đã hủy") },
    { key: "x", title: "", width: 60, noExport: true, render: (r) => (r.active ? <RowCancel what="Hủy chứng từ" onClick={() => void cancelDoc(`/trade/invoice-receipts/${r.voucher_id}/cancel`, r.voucher_no, "Lõi VAB lập bút toán đảo đúng ngày chứng từ; các chứng từ mua gốc trở lại chưa có hóa đơn.", bump, setErr)} /> : null) },
  ];
  return (
    <div className="listpage">
      <div className="toolbar">
        <RangeBar value={range} onChange={setRange} />
        <div className="spacer" />
        <button className="btn primary" onClick={() => setAdding(true)}><Icon name="plus" size={15} /> Nhận hóa đơn</button>
      </div>
      {err && <div className="alert err" role="alert">{err}</div>}
      <DataTable cols={cols} rows={rows} rowKey={(r) => r.voucher_id} onOpen={setOpen} loading={loading} error={error} empty="Chưa có chứng từ nhận hóa đơn trong kỳ. Hàng về trước, hóa đơn về sau: bấm Nhận hóa đơn." />
      <div className="reportfoot muted small">Hàng về trước, hóa đơn về sau: lập chứng từ mua không kèm hóa đơn khi hàng về; khi có hóa đơn thì nhận hóa đơn ở đây cho một hay nhiều chứng từ đó.</div>
      {adding && <InvoiceReceiptDialog onClose={() => setAdding(false)} />}
      {open && <InvoiceReceiptViewDialog r={open} onClose={() => setOpen(null)} />}
    </div>
  );
}

export interface ArrLine { qty: string; wh: string; acc: string }

export function buildTransitArrival(date: string, memo: string, rows: TransitOpenRow[], lines: Record<number, ArrLine>): TransitArrivalIn | string {
  if (!rows.length) return "Chọn dòng hàng đi đường cần nhập kho.";
  const out: TransitArrivalIn["lines"] = [];
  for (const r of rows) {
    const l = lines[r.move_id];
    const q = qtyNum(l?.qty ?? "");
    const who = `${r.voucher_no}, ${r.item}`;
    if (!l || !(q > 0)) return `${who}: số lượng về phải lớn hơn 0.`;
    if (q > (Number(r.remaining_qty) || 0) + 1e-9) return `${who}: số lượng về không được quá số còn đi đường (${qtyShow(r.remaining_qty)}).`;
    if (!l.wh) return `${who}: chọn kho nhận.`;
    out.push({ receipt_move_id: r.move_id, qty: qtyToApi(l.qty), warehouse: l.wh, inventory_account: l.acc || null });
  }
  return { date, memo: memo.trim(), lines: out };
}

const TRANSIT_COLS: Col<TransitOpenRow>[] = [
  { key: "d", title: "Ngày", width: 95, render: (r) => dmy(r.date) },
  { key: "no", title: "Số chứng từ", width: 115, render: (r) => vnoCell(r), text: (r) => r.voucher_no ?? "" },
  { key: "p", title: "Nhà cung cấp", width: 180, render: (r) => <>{r.partner} <span className="muted">{r.partner_name}</span></> },
  { key: "i", title: "Mã hàng", width: 90, render: (r) => r.item },
  { key: "n", title: "Tên hàng", render: (r) => r.item_name },
  { key: "u", title: "ĐVT", width: 60, render: (r) => r.unit },
  { key: "w", title: "Kho", width: 70, render: (r) => r.warehouse },
  { key: "a", title: "TK", width: 60, render: (r) => r.account },
  { key: "q", title: "SL mua", width: 80, align: "right", render: (r) => qtyShow(r.qty) },
  { key: "aq", title: "SL đã về", width: 80, align: "right", render: (r) => qtyShow(r.arrived_qty) },
  { key: "rq", title: "SL còn đi đường", width: 95, align: "right", render: (r) => <b>{qtyShow(r.remaining_qty)}</b> },
  { key: "v", title: "Giá trị", width: 120, align: "right", render: (r) => money(r.value), sum: (r) => r.value },
  { key: "av", title: "Đã về", width: 115, align: "right", render: (r) => money(r.arrived_value), sum: (r) => r.arrived_value },
  { key: "rv", title: "Còn đi đường", width: 120, align: "right", render: (r) => money(r.remaining_value), sum: (r) => r.remaining_value },
];

function TransitArrivalDialog({ rows, onClose }: { rows: TransitOpenRow[]; onClose: () => void }) {
  const { leafAccounts, bump } = useApp();
  const { warehouses } = useStockCatalog();
  const whPick: PickItem[] = useMemo(() => warehouses.filter((w) => w.active).map((w) => ({ value: w.code, code: w.code, name: w.name })), [warehouses]);
  const accPick: PickItem[] = useMemo(() => leafAccounts.filter((a) => /^15[2-8]/.test(a.code)).map((a) => ({ value: a.code, code: a.code, name: a.name })), [leafAccounts]);
  const [date, setDate] = useState(isoToday());
  const [memo, setMemo] = useState("");
  const [lines, setLines] = useState<Record<number, ArrLine>>(() => Object.fromEntries(rows.map((r) => [r.move_id, { qty: qtyShow(r.remaining_qty), wh: "", acc: "" }])));
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const [idem] = useState(uid);
  useEffect(() => {
    if (!whPick.length) return;
    setLines((ls) => {
      const n: Record<number, ArrLine> = { ...ls };
      for (const r of rows) if (n[r.move_id] && !n[r.move_id].wh) n[r.move_id] = { ...n[r.move_id], wh: whPick.find((w) => w.value !== r.warehouse)?.value ?? "" };
      return n;
    });
  }, [whPick, rows]);
  const setLine = (id: number, p: Partial<ArrLine>) => setLines((ls) => ({ ...ls, [id]: { ...ls[id], ...p } }));
  const est = (r: TransitOpenRow) => {
    const q = qtyNum(lines[r.move_id]?.qty ?? "");
    const rem = Number(r.remaining_qty) || 0;
    if (!(rem > 0)) return 0;
    return q >= rem ? r.remaining_value : Math.round((r.remaining_value * q) / rem);
  };
  const save = async () => {
    const b = buildTransitArrival(date, memo, rows, lines);
    if (typeof b === "string") { setErr(b); return; }
    setBusy(true);
    setErr("");
    try {
      if (!(await confirmPairs("POST", "/trade/transit-arrivals", b))) return;
      const r = await api.post<TransitArrivalView>("/trade/transit-arrivals", b, idem);
      toast(`Đã nhập kho hàng đi đường, chứng từ ${r.voucher_no ?? ""}.`);
      bump();
      onClose();
    } catch (e) {
      setErr(errText(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <Modal wide title="Nhập kho hàng đi đường" onClose={onClose}
      footer={<><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" disabled={busy} onClick={save}>Cất và ghi sổ</button></>}>
      {err && <div className="alert err" role="alert">{err}</div>}
      <div className="form2">
        <label>Ngày nhập kho</label><DateInput aria-label="Ngày nhập kho" value={date} onChange={(e) => setDate(e.target.value)} />
        <label>Diễn giải</label><input aria-label="Diễn giải" value={memo} onChange={(e) => setMemo(e.target.value)} placeholder="Nhập kho hàng mua đi đường" />
      </div>
      <div className="gridwrap vgrid u-mt-12">
        <table className="grid edit">
          <thead><tr>
            <th className="u-w-110">Chứng từ mua</th><th className="u-w-90">Mã hàng</th><th>Tên hàng</th><th className="u-w-60">ĐVT</th>
            <th className="u-w-90 u-ta-right">Còn đi đường</th><th className="u-w-95 u-ta-right">SL về</th>
            <th className="u-w-110">Kho nhận</th><th className="u-w-110" title="Bỏ trống: TK kho của mặt hàng">TK kho nhận</th>
            <th className="u-w-120 u-ta-right">Giá trị (ước tính)</th>
          </tr></thead>
          <tbody>
            {rows.map((r) => {
              const l = lines[r.move_id];
              return (
                <tr key={r.move_id}>
                  <td>{r.voucher_no}</td><td>{r.item}</td><td>{r.item_name}</td><td>{r.unit}</td>
                  <td className="u-ta-right">{qtyShow(r.remaining_qty)}</td>
                  <td><input className="num" aria-label={`Số lượng về ${r.voucher_no} ${r.item}`} value={l?.qty ?? ""} onChange={(e) => setLine(r.move_id, { qty: e.target.value })} /></td>
                  <td><Picker items={whPick} value={l?.wh ?? ""} onChange={(v) => setLine(r.move_id, { wh: v })} invalid={!l?.wh} /></td>
                  <td><Picker items={accPick} value={l?.acc ?? ""} onChange={(v) => setLine(r.move_id, { acc: v })} placeholder="TK mặt hàng" /></td>
                  <td className="u-ta-right">{moneyZ(est(r))}</td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
      <PostingPreview path="/trade/transit-arrivals" body={buildTransitArrival(date, memo, rows, lines)} />
      <p className="muted small">Nợ TK kho nhận, Có 151. Giá trị = giá trị còn lại của dòng đi đường × số lượng về / số lượng còn lại (gồm chi phí mua hàng đã phân bổ); lần về cuối nhận phần còn lại. Lõi tính chính xác khi ghi.</p>
    </Modal>
  );
}

function TransitArrivalViewDialog({ r, onClose }: { r: TransitArrivalView; onClose: () => void }) {
  const cols: Col<TransitArrivalLineView>[] = [
    { key: "src", title: "Chứng từ mua", width: 120, render: (l) => l.source_voucher_no },
    { key: "i", title: "Mã hàng", width: 100, render: (l) => l.item },
    { key: "q", title: "Số lượng", width: 90, align: "right", render: (l) => qtyShow(l.qty) },
    { key: "f", title: "TK Có", width: 70, render: (l) => l.from_account },
    { key: "w", title: "Kho nhận", width: 90, render: (l) => l.warehouse },
    { key: "a", title: "TK Nợ", width: 70, render: (l) => l.account },
    { key: "m", title: "Giá trị", width: 130, align: "right", render: (l) => money(l.amount), sum: (l) => l.amount },
  ];
  return (
    <Modal wide title={`Nhập kho hàng đi đường ${r.voucher_no}`} onClose={onClose} footer={<button className="btn primary" onClick={onClose}>Đóng</button>}>
      <div className="balstrip"><span>Ngày {dmy(r.date)}</span><span>{r.memo}</span>{badge(r.active)}</div>
      <DataTable cols={cols} rows={r.lines} rowKey={(l) => String(l.line_no)} exportTitle={`Nhập kho hàng đi đường ${r.voucher_no}`} />
    </Modal>
  );
}

export function TransitScreen() {
  const { objects, bump } = useApp();
  const sups = useMemo(() => rolePick(objects, "supplier"), [objects]);
  const [view, setView] = useState<"open" | "arrivals">("open");
  const [asOf, setAsOf] = useState(isoToday());
  const [partner, setPartner] = useState("");
  const [range, setRange] = useState<Range>(initRange("year"));
  const [checked, setChecked] = useState<Set<string>>(new Set());
  const [arrive, setArrive] = useState<TransitOpenRow[] | null>(null);
  const [open, setOpen] = useState<TransitArrivalView | null>(null);
  const [err, setErr] = useState("");
  const openRows = useLoad(() => (view === "open" ? api.get<TransitOpenRow[]>("/trade/transit-open", { as_of: asOf, partner }) : Promise.resolve([] as TransitOpenRow[])), [view, asOf, partner]);
  const arrivals = useLoad(() => (view === "arrivals" ? api.get<TransitArrivalView[]>("/trade/transit-arrivals", { from: range.from, to: range.to }) : Promise.resolve([] as TransitArrivalView[])), [view, range.from, range.to]);
  useEffect(() => setChecked(new Set()), [asOf, partner, view]);
  const rows = openRows.data ?? [];
  const picked = rows.filter((r) => checked.has(String(r.move_id)));
  const arrCols: Col<TransitArrivalView>[] = [
    { key: "d", title: "Ngày", width: 100, render: (r) => dmy(r.date) },
    { key: "no", title: "Số chứng từ", width: 130, render: (r) => <a className="link" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => setOpen(r)}>{r.voucher_no}</a>, text: (r) => r.voucher_no },
    { key: "m", title: "Diễn giải", render: (r) => r.memo },
    { key: "src", title: "Chứng từ mua", width: 180, render: (r) => [...new Set(r.lines.map((l) => l.source_voucher_no))].join(", ") },
    { key: "i", title: "Mặt hàng", width: 160, render: (r) => [...new Set(r.lines.map((l) => l.item))].join(", ") },
    { key: "a", title: "Giá trị", width: 130, align: "right", render: (r) => money(r.amount), sum: (r) => (r.active ? r.amount : 0) },
    { key: "st", title: "Trạng thái", width: 100, render: (r) => badge(r.active), text: (r) => (r.active ? "Đã ghi sổ" : "Đã hủy") },
    { key: "x", title: "", width: 60, noExport: true, render: (r) => (r.active ? <RowCancel what="Hủy chứng từ" onClick={() => void cancelDoc(`/trade/transit-arrivals/${r.voucher_id}/cancel`, r.voucher_no, "Lõi VAB đảo bút toán và bỏ hai phiếu kho. Chỉ hủy được lần về sau cùng của mỗi dòng đi đường, khi hàng về chưa bị xuất.", bump, setErr)} /> : null) },
  ];
  return (
    <div className="listpage">
      <div className="toolbar">
        <select aria-label="Cách xem" value={view} onChange={(e) => setView(e.target.value as "open" | "arrivals")}>
          <option value="open">Hàng còn đi đường</option>
          <option value="arrivals">Các lần nhập kho hàng về</option>
        </select>
        {view === "open" ? (
          <>
            <label className="tlabel">Đến ngày</label><DateInput aria-label="Đến ngày" value={asOf} onChange={(e) => setAsOf(e.target.value)} />
            <label className="tlabel">Nhà cung cấp</label><Picker items={sups} value={partner} onChange={setPartner} placeholder="Tất cả" width={140} />
          </>
        ) : <RangeBar value={range} onChange={setRange} />}
        <div className="spacer" />
        {view === "open" && <button className="btn primary" disabled={!picked.length} onClick={() => setArrive(picked)} title="Đánh dấu các dòng hàng đã về rồi bấm"><Icon name="plus" size={15} /> Nhập kho hàng về</button>}
      </div>
      {err && <div className="alert err" role="alert">{err}</div>}
      {view === "open"
        ? <DataTable cols={TRANSIT_COLS} rows={rows} rowKey={(r) => String(r.move_id)} checkable checked={checked} onCheck={setChecked} loading={openRows.loading} error={openRows.error} empty="Không có hàng mua đang đi đường đến ngày này." exportTitle="Hàng mua đang đi đường" />
        : <DataTable cols={arrCols} rows={byDateDesc(arrivals.data ?? [])} rowKey={(r) => r.voucher_id} onOpen={setOpen} loading={arrivals.loading} error={arrivals.error} empty="Chưa có lần nhập kho hàng đi đường trong kỳ." />}
      <div className="reportfoot muted small">Hóa đơn về trước, hàng về sau: trên chứng từ mua chọn cách ghi dòng "Hàng đi đường (TK 151)"; khi hàng về, đánh dấu dòng ở đây và bấm Nhập kho hàng về (về một phần được).</div>
      {arrive && <TransitArrivalDialog rows={arrive} onClose={() => setArrive(null)} />}
      {open && <TransitArrivalViewDialog r={open} onClose={() => setOpen(null)} />}
    </div>
  );
}

export interface CostForm {
  date: string; partner: string; description: string; amount: number; hasInv: boolean; series: string; number: string; invDate: string;
  vat: string; vatAmt: number | null; nonDed: boolean; vatReason: string; settlement: string; settleAcc: string; allocate: CostAllocate; memo: string;
  cur?: string; rate?: string; rateReason?: string; orig?: string;
}
const costBlank = (): CostForm => ({
  date: isoToday(), partner: "", description: "", amount: 0, hasInv: false, series: "", number: "", invDate: isoToday(), vat: "10", vatAmt: null,
  nonDed: false, vatReason: "", settlement: "credit", settleAcc: "", allocate: "value", memo: "",
});

export function buildPurchaseCost(f: CostForm, targets: { voucher_id: string; amount: number }[], rates: VatRate[], fx?: { rate: string; differs: boolean; minor: number }): PurchaseCostIn | string {
  if (!f.partner) return "Chọn nhà cung cấp chi phí.";
  if (f.cur && !(Number(fx?.rate) > 0)) return `Chưa có tỷ giá ${f.cur} ở ngày chứng từ: nhập tỷ giá.`;
  if (f.cur && f.hasInv) return "Chi phí ngoại tệ không kèm hóa đơn GTGT ở đây. Có hóa đơn GTGT thì chọn VND, ghi số đồng theo tỷ giá trên hóa đơn.";
  if (f.cur && fx?.differs && !f.rateReason?.trim()) return "Tỷ giá khác bảng tỷ giá: nhập lý do.";
  if (!(f.amount > 0)) return "Số tiền chi phí phải lớn hơn 0.";
  if (!targets.length) return "Chọn ít nhất một chứng từ mua nhận phân bổ.";
  if (f.allocate === "manual") {
    if (targets.some((t) => !(t.amount > 0))) return "Nhập số phân bổ cho từng chứng từ đã chọn.";
    const s = targets.reduce((a, t) => a + t.amount, 0);
    if (s !== f.amount) return `Tổng số nhập cho các chứng từ (${moneyZ(s)}) phải bằng số chi phí (${moneyZ(f.amount)}).`;
  }
  if (f.hasInv && (!f.series.trim() || !f.number.trim())) return "Nhập ký hiệu và số hóa đơn chi phí, hoặc bỏ chọn Có hóa đơn.";
  const calc = Math.round((f.amount * pctOf(rates, f.vat)) / 100);
  const edited = f.hasInv && f.vatAmt !== null && f.vatAmt !== calc;
  if (edited && !f.vatReason.trim()) return "Tiền thuế đã sửa khác số tính theo thuế suất. Nhập lý do sửa tiền thuế.";
  return {
    date: f.date, partner: f.partner, description: f.description.trim() || "Chi phí mua hàng", amount: f.amount,
    invoice: f.hasInv ? { form_no: "1", series: f.series.trim().toUpperCase(), number: f.number.trim(), date: f.invDate || f.date, kind: "" } : null,
    vat_code: f.hasInv ? f.vat : null, vat_amount: edited ? f.vatAmt : null, non_deductible: f.hasInv && f.nonDed ? true : null,
    vat_reason: edited ? f.vatReason.trim() : null,
    settlement: f.settlement, settlement_account: f.settleAcc || null,
    allocate: f.allocate, targets: targets.map((t) => ({ voucher_id: t.voucher_id, amount: f.allocate === "manual" ? t.amount : null })),
    memo: f.memo.trim(),
    ...(f.cur ? { currency: f.cur, exchange_rate: fx?.rate ?? null, rate_reason: fx?.differs ? f.rateReason?.trim() ?? "" : "", original: minorParse(f.orig ?? "", fx?.minor ?? 2) } : {}),
  };
}

const ALLOC_COLS: Col<PurchaseCostAlloc>[] = [
  { key: "no", title: "Chứng từ mua", width: 120, render: (a) => a.target_voucher_no },
  { key: "i", title: "Mã hàng", width: 100, render: (a) => a.item },
  { key: "w", title: "Kho", width: 70, render: (a) => a.warehouse },
  { key: "acc", title: "TK kho", width: 70, render: (a) => a.account },
  { key: "q", title: "Số lượng", width: 90, align: "right", render: (a) => qtyShow(a.qty) },
  { key: "v", title: "Giá trị nhập kho", width: 130, align: "right", render: (a) => money(a.value), sum: (a) => a.value },
  { key: "a", title: "Chi phí phân bổ", width: 130, align: "right", render: (a) => money(a.amount), sum: (a) => a.amount },
];

export function PurchaseCostDialog({ onClose }: { onClose: () => void }) {
  const { objects, bump } = useApp();
  const sups = useMemo(() => rolePick(objects, "supplier"), [objects]);
  const names = useMemo(() => new Map(objects.map((o) => [o.code, o.name])), [objects]);
  const [form, setF] = useState<CostForm>(costBlank);
  const { on: fxOn, list: curs, minorOf } = useCurrencies();
  const fx = { ...rateFor(useRateTables([form.cur ?? ""]), form.cur ?? "", form.date, form.rate ?? ""), minor: minorOf(form.cur ?? "") };
  const f: CostForm = form.cur ? { ...form, amount: toVnd(form.orig ?? "", fx.minor, fx.rate) } : form;
  const rates = useVatRates([f.invDate || f.date], true)(f.invDate || f.date);
  const [srcPartner, setSrcPartner] = useState("");
  const [range, setRange] = useState<Range>(initRange("year"));
  const docs = useLoad(() => api.get<TradeView[]>("/trade/documents", { kind: "purchase", from: range.from, to: range.to }), [range.from, range.to]);
  const [sel, setSel] = useState<Record<string, number>>({});
  const [preview, setPreview] = useState<{ sig: string; v: PurchaseCostView } | null>(null);
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const [idem] = useState(uid);
  const set = (p: Partial<CostForm>) => setF((x) => ({ ...x, ...p }));
  const cand = (docs.data ?? [])
    .filter((d) => d.active && d.kind === "purchase" && d.stock_moves.length > 0 && d.date <= f.date && (!srcPartner || d.partner === srcPartner))
    .sort((a, b) => a.date.localeCompare(b.date) || a.voucher_no.localeCompare(b.voucher_no));
  const targets = Object.entries(sel).map(([voucher_id, amount]) => ({ voucher_id, amount }));
  const toggle = (id: string) => setSel((s) => { const n = { ...s }; if (id in n) delete n[id]; else n[id] = 0; return n; });
  const calc = Math.round((f.amount * pctOf(rates, f.vat)) / 100);
  const vatShown = f.vatAmt ?? calc;
  const vatEdited = f.hasInv && f.vatAmt !== null && f.vatAmt !== calc;
  const built = buildPurchaseCost(f, targets, rates, fx);
  const sig = typeof built === "string" ? "" : JSON.stringify(built);
  const manualSum = targets.reduce((a, t) => a + t.amount, 0);
  const doPreview = async () => {
    if (typeof built === "string") { setErr(built); return; }
    setErr("");
    try {
      setPreview({ sig, v: await api.post<PurchaseCostView>("/trade/purchase-costs/preview", built) });
    } catch (e) {
      setErr(errText(e));
    }
  };
  const save = async () => {
    if (typeof built === "string") { setErr(built); return; }
    setBusy(true);
    setErr("");
    try {
      if (!(await confirmPairs("POST", "/trade/purchase-costs", built))) return;
      const r = await api.post<PurchaseCostView>("/trade/purchase-costs", built, idem);
      toast(`Đã ghi chi phí mua hàng, chứng từ ${r.voucher_no ?? ""}.`);
      bump();
      onClose();
    } catch (e) {
      setErr(errText(e));
    } finally {
      setBusy(false);
    }
  };
  const shown = preview && preview.sig === sig ? preview.v : null;
  return (
    <Modal wide title="Chứng từ chi phí mua hàng" onClose={onClose}
      footer={<><button className="btn ghost" onClick={onClose}>Đóng</button><span className="spacer" /><button className="btn" onClick={() => void doPreview()}>Xem phân bổ</button><button className="btn primary" disabled={busy} onClick={save}>Cất và ghi sổ</button></>}>
      {err && <div className="alert err" role="alert">{err}</div>}
      <SettleRow value={f.settlement} acc={f.settleAcc} onChange={(v, a) => set({ settlement: v, settleAcc: a })} />
      <div className="form2">
        <label>Nhà cung cấp chi phí (*)</label><Picker items={sups} value={f.partner} onChange={(v) => set({ partner: v })} placeholder="Nhà vận chuyển, bốc xếp" />
        <label>Ngày chứng từ</label><DateInput aria-label="Ngày chứng từ" value={f.date} onChange={(e) => set({ date: e.target.value })} />
        <label>Diễn giải</label><input aria-label="Diễn giải chi phí" value={f.description} onChange={(e) => set({ description: e.target.value })} placeholder="Cước vận chuyển, bốc xếp, bảo hiểm" />
        {fxOn && <><label>Loại tiền, tỷ giá</label>
          <div className="frow u-m-0">
            <select aria-label="Loại tiền chi phí" value={f.cur ?? ""} onChange={(e) => set({ cur: e.target.value, rate: "", rateReason: "", ...(e.target.value ? { hasInv: false } : { amount: 0 }) })}><option value="">VND</option>{curs.map((c) => <option key={c.code} value={c.code}>{c.code}</option>)}</select>
            {f.cur && <input className="num u-w-110" aria-label="Tỷ giá chi phí" value={f.rate || rateText(fx.table)} onChange={(e) => set({ rate: e.target.value })} />}
            {f.cur && fx.differs && <input className="grow" aria-label="Lý do tỷ giá chi phí" placeholder="Lý do tỷ giá khác bảng tỷ giá" maxLength={200} value={f.rateReason} onChange={(e) => set({ rateReason: e.target.value })} />}
          </div></>}
        <label>Số tiền chưa thuế (*)</label>
        {f.cur ? <div className="frow u-m-0"><input className="num u-w-130" aria-label={`Số tiền chi phí ${f.cur}`} value={f.orig ?? ""} onChange={(e) => set({ orig: e.target.value })} /><span className="muted u-ml-8">{f.cur} = {moneyZ(f.amount)} đồng</span></div>
          : <MoneyInput className="num" aria-label="Số tiền chi phí" value={f.amount} onValue={(n) => set({ amount: n, vatAmt: null })} />}
        <label>Hóa đơn</label>
        <div className="frow u-m-0">
          <label className="chk"><input type="checkbox" checked={f.hasInv} disabled={!!f.cur} onChange={(e) => set({ hasInv: e.target.checked })} /> Có hóa đơn</label>
          {f.hasInv && (
            <>
              <input aria-label="Ký hiệu hóa đơn chi phí" className="u-w-100" placeholder="Ký hiệu" value={f.series} onChange={(e) => set({ series: e.target.value })} />
              <input aria-label="Số hóa đơn chi phí" className="u-w-110" placeholder="Số" value={f.number} onChange={(e) => set({ number: e.target.value })} />
              <DateInput aria-label="Ngày hóa đơn chi phí" value={f.invDate} onChange={(e) => set({ invDate: e.target.value })} />
            </>
          )}
        </div>
        {f.hasInv && (
          <>
            <label>Thuế GTGT</label>
            <div className="frow u-m-0">
              <select aria-label="Thuế suất chi phí" value={f.vat} onChange={(e) => set({ vat: e.target.value, vatAmt: null })}><VatOptions rates={rates} value={f.vat} /></select>
              <MoneyInput className={"num" + (vatEdited ? " edited" : "")} aria-label="Tiền thuế chi phí" style={{ width: 130 }} zero value={vatShown} onValue={(n) => set({ vatAmt: n })} />
              <label className="chk" title="Thuế không được khấu trừ cộng vào giá trị phân bổ"><input type="checkbox" checked={f.nonDed} onChange={(e) => set({ nonDed: e.target.checked })} /> Không được khấu trừ</label>
            </div>
          </>
        )}
        {vatEdited && <><label>Lý do sửa thuế</label><input aria-label="Lý do sửa tiền thuế" maxLength={200} value={f.vatReason} onChange={(e) => set({ vatReason: e.target.value })} placeholder="Theo số thuế trên hóa đơn" /></>}
        <label>Tiêu thức phân bổ</label>
        <select aria-label="Tiêu thức phân bổ" value={f.allocate} onChange={(e) => set({ allocate: e.target.value as CostAllocate })}>
          <option value="value">Theo giá trị nhập kho</option>
          <option value="qty">Theo số lượng</option>
          <option value="manual">Nhập tay số cho từng chứng từ</option>
        </select>
      </div>
      <div className="vsection u-mt-12">Chứng từ mua nhận phân bổ</div>
      <div className="toolbar u-p-0">
        <RangeBar value={range} onChange={setRange} />
        <label className="tlabel">NCC hàng</label><Picker items={sups} value={srcPartner} onChange={setSrcPartner} placeholder="Tất cả" width={130} />
      </div>
      <div className="gridwrap">
        <table className="grid edit">
          <thead><tr>
            <th className="u-w-34" /><th className="u-w-100">Ngày</th><th className="u-w-120">Số chứng từ</th><th>Nhà cung cấp</th><th className="u-w-110">Số hóa đơn</th>
            <th className="u-w-125 u-ta-right">Tiền hàng</th>{f.allocate === "manual" && <th className="u-w-130 u-ta-right">Số phân bổ</th>}
          </tr></thead>
          <tbody>
            {cand.map((d) => (
              <tr key={d.voucher_id}>
                <td className="center"><input type="checkbox" aria-label={`Chọn ${d.voucher_no}`} checked={d.voucher_id in sel} onChange={() => toggle(d.voucher_id)} /></td>
                <td>{dmy(d.date)}</td><td>{d.voucher_no}</td><td>{d.partner} <span className="muted">{names.get(d.partner) ?? ""}</span></td><td>{d.invoice_no}</td>
                <td className="u-ta-right">{money(d.net_amount)}</td>
                {f.allocate === "manual" && <td>{d.voucher_id in sel ? <input className="num" aria-label={`Phân bổ ${d.voucher_no}`} value={sel[d.voucher_id] ? moneyZ(sel[d.voucher_id]) : ""} onChange={(e) => setSel((s) => ({ ...s, [d.voucher_id]: parseMoney(e.target.value) }))} /> : null}</td>}
              </tr>
            ))}
            {!docs.loading && !cand.length && <tr className="emptyrow"><td colSpan={f.allocate === "manual" ? 7 : 6}>Không có chứng từ mua có dòng nhập kho hoặc đi đường trong khoảng ngày (không sau ngày chứng từ chi phí).</td></tr>}
          </tbody>
        </table>
        {docs.error && <div className="gridnote err">{docs.error}</div>}
      </div>
      <div className="gridbtns">
        <span className="muted small">Đã chọn {targets.length} chứng từ.{f.allocate === "manual" ? ` Đã nhập ${moneyZ(manualSum)} / ${moneyZ(f.amount)}.` : ""} Dòng không qua kho không nhận phân bổ.</span>
      </div>
      {shown && (
        <>
          <div className="vsection u-mt-8">Bảng phân bổ ({ALLOC_LABEL[shown.allocate] ?? shown.allocate})</div>
          <DataTable cols={ALLOC_COLS} rows={shown.allocations} rowKey={(a, i) => `${a.target_move_id}-${i}`} noExport />
        </>
      )}
      <PostingPreview path="/trade/purchase-costs" body={built} />
      <p className="muted small">Nợ TK kho của từng dòng hàng (151 với hàng đi đường), Có 331 của nhà cung cấp chi phí hoặc TK tiền; có hóa đơn thì Nợ 1331 và hóa đơn vào bảng kê mua vào. Sổ kho nhận phiếu điều chỉnh giá trị ngày chứng từ chi phí; phần lẻ dồn vào dòng có giá trị lớn nhất.</p>
    </Modal>
  );
}

function PurchaseCostViewDialog({ r, onClose }: { r: PurchaseCostView; onClose: () => void }) {
  return (
    <Modal wide title={`Chi phí mua hàng ${r.voucher_no}`} onClose={onClose} footer={<button className="btn primary" onClick={onClose}>Đóng</button>}>
      <div className="balstrip">
        <span>Ngày {dmy(r.date)}</span><span>{r.partner} {r.partner_name}</span><span>{r.description}</span>
        <span>Số tiền <b>{moneyZ(r.amount)}</b>{r.vat_amount ? `, thuế ${moneyZ(r.vat_amount)}` : ""}</span><span>{ALLOC_LABEL[r.allocate] ?? r.allocate}</span>{badge(r.active)}
      </div>
      <DataTable cols={ALLOC_COLS} rows={r.allocations} rowKey={(a, i) => `${a.target_move_id}-${i}`} exportTitle={`Phân bổ chi phí mua hàng ${r.voucher_no}`} />
    </Modal>
  );
}

export function PurchaseCostList() {
  const { bump } = useApp();
  const { minorOf } = useCurrencies();
  const [range, setRange] = useState<Range>(initRange("year"));
  const [adding, setAdding] = useState(false);
  const [open, setOpen] = useState<PurchaseCostView | null>(null);
  const [err, setErr] = useState("");
  const { data, error, loading } = useLoad(() => api.get<PurchaseCostView[]>("/trade/purchase-costs", { from: range.from, to: range.to }), [range.from, range.to]);
  const show = async (r: PurchaseCostView) => {
    setErr("");
    try { setOpen(r.allocations?.length ? r : await api.get<PurchaseCostView>(`/trade/purchase-costs/${r.voucher_id}`)); } catch (e) { setErr(errText(e)); }
  };
  const cols: Col<PurchaseCostView>[] = [
    { key: "d", title: "Ngày", width: 100, render: (r) => dmy(r.date) },
    { key: "no", title: "Số chứng từ", width: 130, render: (r) => <a className="link" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => void show(r)}>{r.voucher_no}</a>, text: (r) => r.voucher_no },
    { key: "p", title: "Nhà cung cấp", width: 200, render: (r) => <>{r.partner} <span className="muted">{r.partner_name}</span></> },
    { key: "m", title: "Diễn giải", render: (r) => <>{r.description}{r.origin_no ? <div className="small muted">Phí trước thông quan của {r.origin_no}</div> : null}</>, text: (r) => r.description + (r.origin_no ? ` (phí trước thông quan của ${r.origin_no})` : "") },
    { key: "i", title: "Hóa đơn", width: 110, render: (r) => r.invoice_no },
    { key: "al", title: "Tiêu thức", width: 110, render: (r) => ALLOC_LABEL[r.allocate] ?? r.allocate },
    { key: "a", title: "Số tiền", width: 120, align: "right", render: (r) => <>{money(r.amount)}{r.currency ? <div className="small muted">{minorText(r.original, minorOf(r.currency))} {r.currency}</div> : null}</>, sum: (r) => (r.active ? r.amount : 0) },
    { key: "v", title: "Thuế GTGT", width: 105, align: "right", render: (r) => money(r.vat_amount), sum: (r) => (r.active ? r.vat_amount : 0) },
    { key: "x1", title: "Đã phân bổ", width: 120, align: "right", render: (r) => money(r.allocated), sum: (r) => (r.active ? r.allocated : 0) },
    { key: "s", title: "Thanh toán", width: 110, render: (r) => SETTLE_SHORT[r.settlement] ?? r.settlement },
    { key: "st", title: "Trạng thái", width: 100, render: (r) => badge(r.active), text: (r) => (r.active ? "Đã ghi sổ" : "Đã hủy") },
    { key: "x", title: "", width: 60, noExport: true, render: (r) => (r.active && !r.origin_no ? <RowCancel what="Hủy chứng từ" onClick={() => void cancelDoc(`/trade/purchase-costs/${r.voucher_id}/cancel`, r.voucher_no, "Lõi VAB đảo bút toán và bỏ các phiếu điều chỉnh giá trị kho của chứng từ này.", bump, setErr)} /> : null) },
  ];
  return (
    <div className="listpage">
      <div className="toolbar">
        <RangeBar value={range} onChange={setRange} />
        <div className="spacer" />
        <button className="btn primary" onClick={() => setAdding(true)}><Icon name="plus" size={15} /> Chi phí mua hàng</button>
      </div>
      {err && <div className="alert err" role="alert">{err}</div>}
      <DataTable cols={cols} rows={byDateDesc(data ?? [])} rowKey={(r) => r.voucher_id} onOpen={(r) => void show(r)} loading={loading} error={error} empty="Chưa có chứng từ chi phí mua hàng trong kỳ." />
      <div className="reportfoot muted small">Chi phí vận chuyển, bốc xếp, bảo hiểm về sau cho một hay nhiều chứng từ mua: tính vào giá gốc hàng nhập kho tại ngày chứng từ chi phí (VAS 02), không sửa kỳ đã khóa.</div>
      {adding && <PurchaseCostDialog onClose={() => setAdding(false)} />}
      {open && <PurchaseCostViewDialog r={open} onClose={() => setOpen(null)} />}
    </div>
  );
}

export const PURCHASE_REPORTS: [string, string][] = [
  ["detail", "Sổ chi tiết mua hàng"],
  ["buyer", "Tổng hợp mua hàng theo nhân viên mua hàng"],
  ["payable", "Chi tiết công nợ phải trả theo hóa đơn"],
  ["orders", "Tình hình thực hiện đơn mua hàng"],
  ["transit", "Hàng mua đang đi đường"],
  ["costrec", "Đối chiếu chi phí mua hàng"],
];
const DETAIL_KIND: Record<string, string> = { purchase: "Mua hàng", purchase_return: "Trả lại", purchase_discount: "Giảm giá" };
const ORDER_ST: Record<string, string> = { draft: "Nháp", confirmed: "Đã chốt", closed: "Đã đóng", cancelled: "Đã hủy" };
const nz = (q: string) => (Number(q) ? qtyShow(q) : "");
const who = (code: string, name: string) => <>{code} <span className="muted">{name}</span></>;

const DETAIL_COLS: Col<PurchaseDetailRow>[] = [
  { key: "d", title: "Ngày hạch toán", width: 95, render: (r) => dmy(r.date) },
  { key: "no", title: "Số chứng từ", width: 110, render: (r) => vnoCell(r), text: (r) => r.voucher_no ?? "" },
  { key: "k", title: "Loại", width: 80, render: (r) => DETAIL_KIND[r.kind] ?? r.kind },
  { key: "id", title: "Ngày HĐ", width: 90, render: (r) => dmy(r.invoice_date) },
  { key: "in", title: "Số HĐ", width: 90, render: (r) => r.invoice_no },
  { key: "p", title: "Nhà cung cấp", width: 170, render: (r) => who(r.partner, r.partner_name) },
  { key: "i", title: "Mã hàng", width: 85, render: (r) => r.item },
  { key: "n", title: "Tên hàng", render: (r) => r.item_name },
  { key: "u", title: "ĐVT", width: 55, render: (r) => r.unit },
  { key: "q", title: "SL mua", width: 75, align: "right", render: (r) => nz(r.qty) },
  { key: "pr", title: "Đơn giá", width: 95, align: "right", render: (r) => decShow(Number(r.unit_price)) },
  { key: "a", title: "Giá trị mua", width: 115, align: "right", render: (r) => money(r.amount), sum: (r) => r.amount },
  { key: "ck", title: "Chiết khấu", width: 100, align: "right", render: (r) => money(r.discount), sum: (r) => r.discount },
  { key: "rq", title: "SL trả lại", width: 75, align: "right", render: (r) => nz(r.return_qty) },
  { key: "ra", title: "Giá trị trả lại", width: 110, align: "right", render: (r) => money(r.return_amount), sum: (r) => r.return_amount },
  { key: "gg", title: "Giảm giá", width: 100, align: "right", render: (r) => money(r.reduction), sum: (r) => r.reduction },
  { key: "v", title: "Thuế GTGT", width: 100, align: "right", render: (r) => money(r.vat_amount), sum: (r) => r.vat_amount },
];
const isBuyerTotal = (r: PurchaseByBuyerRow) => !r.item && !r.item_name;
const BUYER_COLS: Col<PurchaseByBuyerRow>[] = [
  { key: "b", title: "Mã nhân viên", width: 110, render: (r) => r.buyer || "(chưa gán)" },
  { key: "bn", title: "Tên nhân viên", width: 170, render: (r) => r.buyer_name },
  { key: "i", title: "Mã hàng", width: 95, render: (r) => isBuyerTotal(r) ? <b>Cộng</b> : r.item, text: (r) => (isBuyerTotal(r) ? "Cộng" : r.item) },
  { key: "n", title: "Tên hàng", render: (r) => r.item_name },
  { key: "u", title: "ĐVT", width: 55, render: (r) => r.unit },
  { key: "q", title: "Số lượng", width: 85, align: "right", render: (r) => (r.item ? nz(r.qty) : "") },
  { key: "a", title: "Giá trị mua", width: 120, align: "right", render: (r) => money(r.amount), sum: (r) => (!isBuyerTotal(r) ? 0 : r.amount) },
  { key: "ck", title: "Chiết khấu", width: 105, align: "right", render: (r) => money(r.discount), sum: (r) => (!isBuyerTotal(r) ? 0 : r.discount) },
  { key: "ra", title: "Trả lại", width: 105, align: "right", render: (r) => money(r.return_amount), sum: (r) => (!isBuyerTotal(r) ? 0 : r.return_amount) },
  { key: "gg", title: "Giảm giá", width: 105, align: "right", render: (r) => money(r.reduction), sum: (r) => (!isBuyerTotal(r) ? 0 : r.reduction) },
  { key: "net", title: "Giá trị thuần", width: 125, align: "right", render: (r) => money(r.net), sum: (r) => (!isBuyerTotal(r) ? 0 : r.net) },
];
const PAYABLE_COLS: Col<PayableInvoiceRow>[] = [
  { key: "p", title: "Nhà cung cấp", width: 200, render: (r) => who(r.partner, r.partner_name) },
  { key: "d", title: "Ngày chứng từ", width: 100, render: (r) => dmy(r.date) },
  { key: "no", title: "Số chứng từ", width: 120, render: (r) => vnoCell(r), text: (r) => r.voucher_no ?? "" },
  { key: "in", title: "Số hóa đơn", render: (r) => r.invoice_no },
  { key: "due", title: "Hạn thanh toán", width: 110, render: (r) => dmy(r.due_date) },
  { key: "a", title: "Giá trị", width: 125, align: "right", render: (r) => money(r.amount), sum: (r) => r.amount },
  { key: "pd", title: "Đã trả", width: 120, align: "right", render: (r) => money(r.paid), sum: (r) => r.paid },
  { key: "o", title: "Còn nợ", width: 125, align: "right", render: (r) => money(r.open), sum: (r) => r.open },
  { key: "od", title: "Số ngày quá hạn", width: 100, align: "right", render: (r) => (r.overdue_days > 0 ? r.overdue_days : "") },
];
const ORDER_COLS: Col<OrderProgressRow>[] = [
  { key: "o", title: "Số đơn", width: 100, render: (r) => r.order_no },
  { key: "d", title: "Ngày đơn", width: 90, render: (r) => dmy(r.date) },
  { key: "due", title: "Ngày giao", width: 90, render: (r) => dmy(r.due_date) },
  { key: "p", title: "Nhà cung cấp", width: 160, render: (r) => who(r.partner, r.partner_name) },
  { key: "s", title: "Trạng thái", width: 80, render: (r) => ORDER_ST[r.status] ?? r.status },
  { key: "i", title: "Mã hàng", width: 85, render: (r) => r.item },
  { key: "n", title: "Diễn giải", render: (r) => r.description },
  { key: "u", title: "ĐVT", width: 55, render: (r) => r.unit },
  { key: "q", title: "SL đặt", width: 75, align: "right", render: (r) => qtyShow(r.qty) },
  { key: "a", title: "Giá trị đặt", width: 115, align: "right", render: (r) => money(r.amount), sum: (r) => r.amount },
  { key: "rq", title: "SL đã nhận", width: 80, align: "right", render: (r) => qtyShow(r.received_qty) },
  { key: "ra", title: "Giá trị đã nhận", width: 115, align: "right", render: (r) => money(r.received_amount), sum: (r) => r.received_amount },
  { key: "lq", title: "SL còn lại", width: 80, align: "right", render: (r) => qtyShow(r.remaining_qty) },
  { key: "la", title: "Giá trị còn lại", width: 115, align: "right", render: (r) => money(r.remaining_amount), sum: (r) => r.remaining_amount },
  { key: "od", title: "Quá hạn", width: 80, render: (r) => (r.overdue ? <span className="badge cancelled">Quá hạn</span> : ""), text: (r) => (r.overdue ? "Quá hạn" : "") },
];
const RECON_COLS: Col<PurchaseCostReconRow>[] = [
  { key: "k", title: "Loại", width: 140, render: (r) => (r.kind === "cost" ? "Chứng từ chi phí" : "Chứng từ mua") },
  { key: "d", title: "Ngày", width: 95, render: (r) => dmy(r.date) },
  { key: "no", title: "Số chứng từ", width: 125, render: (r) => vnoCell(r), text: (r) => r.voucher_no ?? "" },
  { key: "p", title: "Nhà cung cấp", render: (r) => r.partner },
  { key: "a", title: "Số tiền", width: 130, align: "right", render: (r) => money(r.amount), sum: (r) => (r.kind === "cost" ? r.amount : 0) },
  { key: "al", title: "Đã phân bổ", width: 130, align: "right", render: (r) => money(r.allocated), sum: (r) => (r.kind === "cost" ? r.allocated : 0) },
  { key: "df", title: "Chênh lệch", width: 120, align: "right", render: (r) => (r.difference ? <b>{moneyZ(r.difference)}</b> : ""), sum: (r) => (r.kind === "cost" ? r.difference : 0), text: (r) => String(r.difference || "") },
];

function RptTable<T>({ title, sub, path, q, cols, rowKey, rowClass, empty, foot, onOpen, openCol, canOpen, openTitle, check }: {
  title: string; sub: string; path: string; q: Record<string, string | undefined>; cols: Col<T>[]; rowKey: (r: T, i: number) => string;
  rowClass?: (r: T) => string; empty: string; foot?: string;
  onOpen?: (r: T) => void; openCol?: string; canOpen?: (r: T) => boolean; openTitle?: string;  check?: (rows: T[]) => ReactNode;
}) {
  const d = useLoad(() => api.page<T>(path, q), [path, JSON.stringify(q)]);
  const shown = d.data?.rows ?? [];
  const cut = (d.data?.total ?? 0) > shown.length;
  return (
    <>
      <ReportHead title={title} sub={sub} />
      {!d.loading && <CutNotice shown={shown.length} total={d.data?.total} />}
      {d.data && !d.loading && !cut && check?.(shown)}
      <DataTable cols={cols} onOpen={onOpen} openCol={openCol} canOpen={canOpen} openTitle={openTitle} rows={shown} rowKey={rowKey} rowClass={rowClass} loading={d.loading} error={d.error} empty={empty} exportTitle={title} />
      {foot && <div className="reportfoot muted small">{foot}</div>}
    </>
  );
}

export function PurchaseReports({ view, setView }: { view: string; setView: (v: string) => void }) {
  const { objects } = useApp();
  const { items } = useStockCatalog();
  const sups = useMemo(() => rolePick(objects, "supplier"), [objects]);
  const staff = useMemo(() => rolePick(objects, "employee"), [objects]);
  const itemPick: PickItem[] = useMemo(() => items.filter((i) => i.active).map((i) => ({ value: i.code, code: i.code, name: i.name, hint: i.unit })), [items]);
  const [f, setF] = useReportParams("purchase");
  const range = rangeFrom(f, initRange("year"));
  const setRange = (r: Range) => setF(rangeParams(r));
  const asOf = f.as_of || isoToday(), partner = f.partner ?? "", item = f.item ?? "", buyer = f.buyer ?? "";
  const setAsOf = (x: string) => x && setF({ as_of: x }), setPartner = (x: string) => setF({ partner: x }), setItem = (x: string) => setF({ item: x }), setBuyer = (x: string) => setF({ buyer: x });
  const openRow = useOpenRow();
  const openVno = (r: { voucher_no?: string | null; voucher_id?: string | null; voucher_type?: string | null }) => void openRow({ voucher_no: r.voucher_no ?? null, voucher_id: r.voucher_id, voucher_type: r.voucher_type });
  const hasVno = (r: { voucher_no?: string | null }) => !!r.voucher_no;
  const here = useRef(parseHash(location.hash)).current;
  const detail = useDrillTo("Tổng hợp mua hàng theo nhân viên")(here.mod === "buy" ? "buy" : "reports", here.mod === "buy" ? "reports" : "purchase");
  const openBuyer = detail && ((r: PurchaseByBuyerRow) => detail({ view: "detail", ...rangeParams(range), buyer: r.buyer, item: r.item }, { name: `Giá trị thuần của ${r.buyer}${r.item ? `, mặt hàng ${r.item}` : ""}`, value: r.net }));
  const tradeLines = useDrillTo("Tình hình thực hiện đơn mua hàng")("reports", "mgmt");
  const openOrder = tradeLines && ((r: OrderProgressRow) => tradeLines({ view: "lines", kind: "purchase", order: r.order_no, ...(r.item ? { item: r.item } : {}), from: r.date, to: isoToday() }, { name: `Giá trị đã nhận của đơn ${r.order_no}${r.item ? `, mặt hàng ${r.item}` : ""}`, value: r.received_amount }));
  const v = PURCHASE_REPORTS.some(([k]) => k === view) ? view : "detail";
  const title = (PURCHASE_REPORTS.find(([k]) => k === v)?.[1] ?? "").toUpperCase();
  const dated = v === "payable" || v === "transit";
  const period = dated ? `Đến ngày ${dmy(asOf)}` : `Từ ${dmy(range.from)} đến ${dmy(range.to)}`;
  const filt = [partner && `Nhà cung cấp ${partner}`, v === "detail" && item && `Mặt hàng ${item}`, (v === "detail" || v === "buyer") && buyer && `Nhân viên ${buyer}`].filter(Boolean).join(" · ");
  const sub = filt ? `${period} · ${filt}` : period;
  const p = partner || undefined;
  return (
    <div className="listpage">
      <BackBar />
      <div className="toolbar">
        <select aria-label="Báo cáo mua hàng" value={v} onChange={(e) => setView(e.target.value)}>
          {PURCHASE_REPORTS.map(([k, l]) => <option key={k} value={k}>{l}</option>)}
        </select>
        {dated ? <><label className="tlabel">Đến ngày</label><DateInput aria-label="Đến ngày" value={asOf} onChange={(e) => setAsOf(e.target.value)} /></> : <RangeBar value={range} onChange={setRange} />}
        {v !== "buyer" && v !== "costrec" && <><label className="tlabel">NCC</label><Picker items={sups} value={partner} onChange={setPartner} placeholder="Tất cả" width={120} /></>}
        {v === "detail" && <><label className="tlabel">Mặt hàng</label><Picker items={itemPick} value={item} onChange={setItem} placeholder="Tất cả" width={120} /></>}
        {(v === "detail" || v === "buyer") && <><label className="tlabel">NV mua hàng</label><Picker items={staff} value={buyer} onChange={setBuyer} placeholder="Tất cả" width={120} /></>}
        <div className="spacer" />
        <button className="iconbtn" aria-label="In, hoặc chọn Lưu dưới dạng PDF trong hộp In" title="In, hoặc chọn Lưu dưới dạng PDF trong hộp In" onClick={() => window.print()}><Icon name="print" /></button>
      </div>
      {v === "detail" && <RptTable title={title} sub={sub} path="/reports/purchase/detail" q={{ from: range.from, to: range.to, partner: p, item: item || undefined, buyer: buyer || undefined }} cols={DETAIL_COLS} rowKey={(r, i) => `${r.voucher_no}-${i}`} onOpen={openVno} canOpen={hasVno} check={(rows) => <DrillCheck p={f} value={rows.reduce((t, r) => t + r.amount - r.discount - r.return_amount - r.reduction, 0)} />} empty="Không có phát sinh mua hàng, trả lại, giảm giá trong kỳ." />}
      {v === "buyer" && <RptTable title={title} sub={sub} path="/reports/purchase/by-buyer" q={{ from: range.from, to: range.to, buyer: buyer || undefined }} cols={BUYER_COLS} rowKey={(r, i) => `${r.buyer}-${r.item}-${i}`} rowClass={(r) => (isBuyerTotal(r) ? "lvl1" : "")} onOpen={openBuyer} openCol="b" canOpen={(r) => !!r.buyer} openTitle="Xem sổ chi tiết mua hàng của nhân viên" empty="Không có chứng từ mua hàng gắn nhân viên mua hàng trong kỳ." foot="Giá trị thuần = giá trị mua − chiết khấu − trả lại − giảm giá. Dòng Cộng là tổng của từng nhân viên; dòng tổng cuối bảng cộng các dòng Cộng." />}
      {v === "payable" && <RptTable title={title} sub={sub} path="/reports/purchase/payable-invoices" q={{ as_of: asOf, partner: p }} cols={PAYABLE_COLS} rowKey={(r, i) => `${r.partner}-${r.voucher_no}-${i}`} onOpen={openVno} canOpen={hasVno} empty="Không có hóa đơn còn phải trả đến ngày này." foot="Đã trả tính theo trả tiền theo hóa đơn và đối trừ chứng từ; tiền trả không chỉ rõ hóa đơn trừ vào hóa đơn cũ nhất trước. Số ngày quá hạn tính đến ngày báo cáo." />}
      {v === "orders" && <RptTable title={title} sub={sub} path="/reports/purchase/order-progress" q={{ from: range.from, to: range.to, partner: p }} cols={ORDER_COLS} rowKey={(r, i) => `${r.order_no}-${r.line_no}-${i}`} onOpen={openOrder} openCol="o" canOpen={(r) => Number(r.received_qty) > 0} openTitle="Xem các chứng từ mua đã nhận theo đơn" empty="Không có đơn mua hàng trong kỳ." />}
      {v === "transit" && <RptTable title={title} sub={sub} path="/reports/purchase/transit" q={{ as_of: asOf, partner: p }} cols={TRANSIT_COLS} rowKey={(r) => String(r.move_id)} onOpen={openVno} canOpen={hasVno} empty="Không có hàng mua đang đi đường đến ngày này." foot="Số dư TK 151 theo từng dòng mua đi đường, gồm chi phí mua hàng đã phân bổ." />}
      {v === "costrec" && <RptTable title={title} sub={sub} path="/reports/purchase/cost-reconciliation" q={{ from: range.from, to: range.to }} cols={RECON_COLS} rowKey={(r, i) => `${r.kind}-${r.voucher_id}-${i}`} onOpen={openVno} canOpen={hasVno} empty="Không có chi phí mua hàng trong kỳ." foot="Chứng từ chi phí: số tiền, số đã phân bổ, chênh lệch (phải bằng 0). Chứng từ mua: Số tiền là chi phí trong chính chứng từ, Đã phân bổ là chi phí nhận từ chứng từ chi phí khác. Dòng tổng chỉ cộng chứng từ chi phí." />}
    </div>
  );
}
