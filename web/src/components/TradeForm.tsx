import { DateInput } from "./DateInput";
import { Fragment, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { api, errText } from "../api";
import { DECIMAL_HINT, decShow, dmy, fxConvert, isoToday, minorParse, minorText, money, moneyZ, parseDec, rateOn, rateParse, rateText, readDecimal, uid } from "../format";
import { askDuplicate, confirmLinkLoss, duplicateOf, openDocument, savedDiff, savedOf, unanswered, UNANSWERED, type SendReq } from "./TradeGuards";
import { useApp, useLoad, type TradeTarget } from "../store";
import { useModern } from "../skin";
import { missIssues, NO_MARK, digestDiff, type Digest, type Issue, type Mark } from "../formcheck";
import type { DraftLine, TradeCopyOut, Currency, StockCardLine, StockItem, TradeCostIn, TradeIn, TradeView, VoucherView, Warehouse } from "../types";
import { useVatRates, VatOptions } from "../vat";
import { PurchaseCostDialog } from "../modules/Purchase";
import { StockDocDialog } from "../modules/StockDocs";
import { IssueFromReceipts } from "./IssueFlow";
import { LinkedDocs, outText, useReceiptRows } from "./IssuePick";
import { Icon } from "./Icons";
import { focusDateMiss } from "../datemiss";
import { Picker, type PickItem } from "./Picker";
import { accountLevel, accountPick, vatInPick } from "../accpick";
import { askCancelReason, askConfirm, askReason } from "./Ask";
import { cancelledToast } from "../cancel";
import { flagErrorRow, focusNewRow, useDocTitle, useEscape, useLeaveGuard } from "../a11y";
import { usePane } from "../store";
import { InvoiceSide, OpenDebts, ReconPanel, readRecon, saveRecon } from "./Recon";
import { LotTab } from "./LotTab";
import { LoadErr, softEmpty } from "./LoadErr";
import { buildPre, PreCosts, preShares, preVnd, readPre, type PreCost } from "./PreCosts";
import { useRateTables } from "../fx";
import { TradeAccounts } from "./TradeAccounts";
import { TradeRead, type ReadRow } from "./TradeRead";
import { confirmPairs, type PairFinding } from "../pairs";
import { cellWarn, classWarn, missWarn, useAccModes, waitWarn } from "../accwarn";
import { CellText } from "./CellText";
import { MoneyInput } from "./MoneyInput";
import { toast } from "./Toast";
import { HistoryDialog } from "./History";
import { checkVoucherNo, RenumberDialog } from "./Renumber";
import { DueDateBox } from "./DueDate";
import { basePrice, baseQty, parseUnits } from "../units";
import { SuggestBar, SuggestBasis, SuggestRelated, SuggestRow } from "./Suggest";
import { useSuggest } from "./useSuggest";
import { applyAnswer, cellOf, diffOf, dropFills, fillCount, fillFrom, filledOf, patchOf, restoreOf, sameLines, seeAll, seeOne, totalsOf, touchLine, FIELD_NAME, type Fill, type SellerLine, type SugAnswer, type SugOption } from "../suggest";
import { CustomerDebtDialog, DiscountDialog, SupplierDebtDialog, allocateDiscount } from "./PurchaseTools";
import { printUnitOf, usePrintHeader } from "../modules/Books";
import { docSo, openPrintWindow, stockSlipHtml, writePrint } from "../print";

interface Line {
  k: string; item: string; desc: string; wh: string; qty: string; price: number; priceText?: string; amount: number; account: string; vat: string;
  vatAmt: number | null; nonDed: boolean; direct: boolean;
  dep: string; exp: string; prj: string; ctr: string; stockAcc: string;
  disc: number; orig: string; nk: number; ttdb: number; bvmt: number; nkVat: string; nkVatAmt: number | null;
  cu: string; cf: number;
  transit: boolean; co: string; st: string;
  src?: { code: string; name: string; unit: string };
  cbpg: number; nkPct: string; cpk: boolean;
  cbpgAcc: string;
  lot: string; hsd: string;
  cogsAcc: string; vatAcc: string;
  sn?: number; seller?: SellerLine; fill?: Fill; touched?: string[];
}

interface Cost { k: string; desc: string; amount: number; partner: string; alloc: "value" | "qty"; series: string; number: string; date: string; vat: string; vatAmt: number | null; acc: string }

interface DimValue { id: string; kind: string; code: string; name: string; active: boolean }
const DIM_COLS: [keyof Line, string, string][] = [
  ["dep", "department", "Phòng ban"], ["exp", "expense_item", "Khoản mục CP"],
  ["prj", "project", "Công trình, vụ việc"], ["ctr", "contract", "Hợp đồng"],
  ["co", "cost_object", "Đối tượng THCP"], ["st", "statistic", "Mã thống kê"],
];

export const SETTLE: Record<string, string> = { credit: "Chưa thanh toán", cash: "Tiền mặt", bank: "Tiền gửi" };
const SETTLE_ACC: Record<string, string> = { credit: "331", cash: "111", bank: "112" };
const SETTLE_LONG = (kind: string): [string, string][] => [
  ["credit", kind === "purchase" ? "Chưa thanh toán (ghi nợ TK 331)" : "Chưa thu tiền (ghi nợ TK 131)"],
  ["cash", kind === "purchase" ? "Trả ngay bằng tiền mặt" : "Thu ngay bằng tiền mặt"],
  ["bank", kind === "purchase" ? "Trả ngay bằng tiền gửi" : "Thu ngay bằng tiền gửi"],
];

export const DOC_TYPES: [string, string][] = [
  ["domestic_stock", "Mua hàng trong nước nhập kho"], ["domestic_direct", "Mua hàng trong nước không qua kho"],
  ["import_stock", "Mua hàng nhập khẩu nhập kho"], ["import_direct", "Mua hàng nhập khẩu không qua kho"], ["service", "Mua dịch vụ"],
];
export const docTypeName = (t?: string | null) => DOC_TYPES.find(([v]) => v === t)?.[1] ?? "";
export const INV_MODES: [string, string][] = [["with", "Nhận kèm hóa đơn"], ["later", "Không kèm hóa đơn (nhận sau)"], ["none", "Không có hóa đơn"]];
export const PAY_METHODS: [string, string][] = [["cash", "Tiền mặt"], ["unc", "Ủy nhiệm chi"], ["check_transfer", "Séc chuyển khoản"], ["check_cash", "Séc tiền mặt"]];
export const payMethodName = (m?: string | null, settle?: string) => PAY_METHODS.find(([v]) => v === m)?.[1] ?? (settle ? SETTLE[settle] ?? settle : "");

export function inferDocType(x: Pick<TradeIn, "lines" | "customs"> & { doc_type?: string | null }): string {
  if (x.doc_type) return x.doc_type;
  const items = x.lines.filter((l) => l.item);
  const imp = !!x.customs || x.lines.some((l) => (l.import_duty ?? 0) > 0 || (l.excise_duty ?? 0) > 0 || (l.env_duty ?? 0) > 0 || !!l.import_vat_code);
  if (!items.length) return imp ? "" : "service";
  const direct = items.filter((l) => l.mode === "direct").length;
  if (direct && direct < items.length) return "";
  if (imp) return direct ? "import_direct" : "import_stock";
  return direct ? "domestic_direct" : "domestic_stock";
}

const CBPG_KEY = "vab.cbpgAccount";
export const cbpgDefault = () => { try { return localStorage.getItem(CBPG_KEY) ?? ""; } catch { return ""; } };
const cbpgRemember = (a: string) => { try { if (a) localStorage.setItem(CBPG_KEY, a); } catch {  } };
export const cbpgAccountError = (a: string, isLeaf: (code: string) => boolean): string | null =>
  !a ? null : !isLeaf(a) ? `TK ${a} không có hoặc không phải TK chi tiết.` : null;

export const qtyToApi = (s: string) => readDecimal(s) ?? s.trim();
export const qtyNum = (s: string) => Number(qtyToApi(s)) || 0;
export const qtyShow = (s: string | null | undefined) => (s ? s.replace(".", ",") : "");

export const issuedWarn = (v: { issued?: { doc_no: string }[] } | null): string => (v?.issued?.length
  ? ` Chứng từ đã lập phiếu xuất kho ${v.issued.map((d) => d.doc_no || "(chưa có số)").join(", ")}: các phiếu xuất giữ nguyên, VAB chỉ gỡ liên kết với chứng từ này; nếu hàng đã xuất làm kho âm thì VAB từ chối.`
  : "");

export const itemMapRows = (seller: string, ls: { src?: { code: string; name: string; unit: string }; item: string; account: string }[]) => ls
  .filter((l) => !!l.src && !!(l.src.code.trim() || l.src.name.trim()) && !!(l.item || l.account))
  .map((l) => ({ seller_tax_code: seller, seller_item_code: l.src!.code, seller_item_name: l.src!.name, unit: l.src!.unit, item_code: l.item, account: l.account }));

export const draftVat = (draft: { doc_kind?: string; form_no: string }, code: string | null | undefined, amount: number | null | undefined) =>
  draft.doc_kind === "sales" || (draft.form_no || "").trim() === "2" ? { vat: "KCT", vatAmt: 0 } : { vat: code || "10", vatAmt: amount ?? null };

export const sellerOf = (draft: { doc_kind?: string; form_no: string }, d: DraftLine): SellerLine => {
  const v = draftVat(draft, d.vat_code, d.vat_amount);
  return { code: d.seller_item_code ?? "", name: d.description, unit: d.unit ?? "", qty: d.qty ?? "", unit_price: d.unit_price ?? "", amount: d.amount, discount: d.discount ?? 0, vat_code: v.vat, vat_amount: v.vatAmt };
};

export function useStockCatalog() {
  const items = useLoad(() => api.get<StockItem[]>("/stock/items").catch(softEmpty<StockItem[]>([])), []);
  const whs = useLoad(() => api.get<Warehouse[]>("/stock/warehouses").catch(softEmpty<Warehouse[]>([])), []);
  return { items: items.data ?? [], warehouses: whs.data ?? [], loading: items.loading || whs.loading, error: items.error || whs.error, reload: () => { items.reload(); whs.reload(); } };
}

export function itemPatch(d: Record<string, string>, l: { price: number; account: string; vat: string; wh: string }, o: { purchase: boolean; vatCodes: string[]; whCodes: string[]; accCodes: string[];  fromInvoice?: boolean }): Partial<Line> {
  const p: Partial<Line> = {};
  if (o.fromInvoice && o.purchase) return p;
  const price = Number(o.purchase ? d.purchase_price : d.sale_price);
  if (!l.price && price > 0) { p.price = price; p.priceText = undefined; }
  if (d.vat_rate && o.vatCodes.includes(d.vat_rate)) p.vat = d.vat_rate;
  if (!o.purchase && !l.account && d.revenue_account && o.accCodes.includes(d.revenue_account)) p.account = d.revenue_account;
  if (!l.wh && d.default_warehouse && o.whCodes.includes(d.default_warehouse)) p.wh = d.default_warehouse;
  return p;
}

export interface DefaultAccounts { sale_revenue?: string; sale_service?: string; purchase_service?: string; purchase_direct?: string; pending_debit?: string; pending_credit?: string; receivable?: string; payable?: string; cash?: string; bank?: string; sale_return?: string; sale_discount?: string; cost_wip?: string; cost_finished?: string; cost_cogs?: string; fx_gain?: string; fx_loss?: string }
export const DEFAULT_ACCOUNT_SLOTS: { key: keyof DefaultAccounts; label: string; hint: string }[] = [
  { key: "sale_revenue", label: "TK doanh thu bán hàng", hint: "Dòng bán chưa chọn TK và mặt hàng chưa khai TK doanh thu riêng (thường 5111)." },
  { key: "sale_service", label: "TK doanh thu dịch vụ", hint: "Dòng bán không có mã hàng, hoặc mặt hàng tính chất dịch vụ (thường 5113). Bỏ trống thì theo TK doanh thu bán hàng." },
  { key: "purchase_service", label: "TK chi phí mua dịch vụ", hint: "Dòng mua không có mã hàng, chưa chọn TK (thường 6427 hoặc 6277)." },
  { key: "purchase_direct", label: "TK chi phí hàng mua dùng ngay", hint: "Dòng mua hàng không qua kho, chưa chọn TK (thường 621 hoặc 1531)." },
  { key: "pending_debit", label: "TK chờ xử lý, vế Nợ", hint: "Nhận tạm số tiền của ô TK Nợ, TK chi phí bỏ trống khi quy tắc Bỏ trống tài khoản không đặt Chặn. Để trống là 1381. Nên mở riêng một tài khoản chi tiết để dễ rà cuối tháng." },
  { key: "pending_credit", label: "TK chờ xử lý, vế Có", hint: "Như trên cho ô TK Có, TK đối ứng bỏ trống. Để trống là 3381." },
  { key: "receivable", label: "TK phải thu khách hàng", hint: "Chứng từ bán chưa thu tiền. Cần khai khi 131 có nhiều tài khoản chi tiết." },
  { key: "payable", label: "TK phải trả người bán", hint: "Chứng từ mua chưa trả tiền, chi phí mua hàng. Cần khai khi 331 có nhiều tài khoản chi tiết." },
  { key: "cash", label: "TK tiền mặt", hint: "Mua, bán, trả lại thanh toán bằng tiền mặt mà chưa chọn quỹ." },
  { key: "bank", label: "TK tiền gửi", hint: "Mua, bán, trả lại thanh toán qua ngân hàng mà chưa chọn tài khoản." },
  { key: "sale_return", label: "TK hàng bán bị trả lại", hint: "Khi đã mở tài khoản chi tiết của 521 (thường 5213)." },
  { key: "sale_discount", label: "TK giảm giá hàng bán", hint: "Khi đã mở tài khoản chi tiết của 521 (thường 5212)." },
  { key: "cost_wip", label: "TK chi phí dở dang", hint: "Tính giá thành, lắp ráp, phân bổ chi phí chung khi 154 có nhiều tài khoản chi tiết." },
  { key: "cost_finished", label: "TK thành phẩm", hint: "Tính giá thành sản phẩm khi 155 có nhiều tài khoản chi tiết." },
  { key: "cost_cogs", label: "TK giá vốn của công trình, dịch vụ", hint: "Kết chuyển giá thành công trình, chi phí dưới công suất khi 632 có nhiều tài khoản chi tiết." },
  { key: "fx_gain", label: "TK lãi chênh lệch tỷ giá", hint: "Chênh lệch tỷ giá tự ghi khi 515 có nhiều tài khoản chi tiết." },
  { key: "fx_loss", label: "TK lỗ chênh lệch tỷ giá", hint: "Chênh lệch tỷ giá tự ghi khi 635 có nhiều tài khoản chi tiết." },
];
export function parseDefaultAccounts(v: string | undefined | null): DefaultAccounts {
  if (!v) return {};
  try {
    const o = JSON.parse(v) as Record<string, unknown>;
    const out: DefaultAccounts = {};
    for (const s of DEFAULT_ACCOUNT_SLOTS) { const x = o?.[s.key]; if (typeof x === "string" && x.trim()) out[s.key] = x.trim(); }
    return out;
  } catch { return {}; }
}
export const LINE_SUGGEST = { purchase: /^(15|2|335|6|8)/, sale: /^(51|71|3387)/ };
export function lineAccountLevel(code: string, purchase: boolean) { return accountLevel(code, purchase ? LINE_SUGGEST.purchase : LINE_SUGGEST.sale); }
export function lineAccount(account: string, purchase: boolean, direct: boolean, hasItem: boolean, d: DefaultAccounts, leaf: (c: string) => boolean): string {
  if (account) return account;
  const c = purchase ? (direct ? d.purchase_direct : hasItem ? undefined : d.purchase_service) : hasItem ? d.sale_revenue : d.sale_service ?? d.sale_revenue;
  return c && leaf(c) ? c : "";
}

export async function creditWarning(partner: string, date: string, adding: number): Promise<string> {
  try {
    const ext = await api.get<{ key: string; data: Record<string, string> }[]>("/catalog/ext/object");
    const limit = Number(ext.find((r) => r.key === partner)?.data?.credit_limit ?? 0);
    if (!(limit > 0)) return "";
    const d = await api.get<{ raises: { open: number }[]; settles: { open: number }[] }>("/partners/open-docs", { account: "131", object: partner, as_of: date });
    const owed = d.raises.reduce((a, x) => a + x.open, 0) - d.settles.reduce((a, x) => a + x.open, 0);
    const after = owed + adding;
    return after > limit ? `${partner} đang nợ ${money(owed)}, thêm chứng từ này thành ${money(after)}, vượt số nợ tối đa ${money(limit)} khai ở khách hàng.` : "";
  } catch { return ""; }
}

const COLS_KEY = "vab.trade.cols";
const colsSaved = () => { try { const v = localStorage.getItem(COLS_KEY); return v ? v === "1" : window.innerWidth >= 1500; } catch { return true; } };

export function TradeForm({ target }: { target: TradeTarget }) {
  const [gen, setGen] = useState(0);
  return <TradeBody key={gen} target={target} restart={() => setGen((n) => n + 1)} />;
}

function TradeBody({ target, restart }: { target: TradeTarget; restart: () => void }) {
  const M = useModern();
  const { me, objects, leafAccounts, accById, openTrade, openVoucher, bump, catalogError, reloadCatalog } = useApp();
  const purchase = target.kind === "purchase";
  const { items, warehouses, error: stockError, reload: reloadStock } = useStockCatalog();
  const dims = useLoad(() => api.get<DimValue[]>("/dimensions").catch(() => [] as DimValue[]), []).data ?? [];
  const itemExt = useLoad(() => api.get<{ key: string; data: Record<string, string> }[]>("/catalog/ext/item").catch(() => []), []).data ?? [];
  const defAcc = useLoad(() => api.get<{ value: string }>("/settings/default-accounts").then((r) => parseDefaultAccounts(r.value)).catch(() => ({} as DefaultAccounts)), []).data ?? {};

  const [view, setView] = useState<TradeView | null>(null);
  const [posting, setPosting] = useState<VoucherView | null>(null);
  const [viewIn, setViewIn] = useState<TradeIn | null>(null);
  const [issueFor, setIssueFor] = useState(false);
  const [openDoc, setOpenDoc] = useState<string | null>(null);
  const issueRows = useReceiptRows(target.kind === "purchase" && view?.active ? `v${view.voucher_id}` : null);
  const [date, setDate] = useState(isoToday());
  const [no, setNo] = useState("");
  const [noTouched, setNoTouched] = useState(false);
  const [renum, setRenum] = useState(false);
  const [partner, setPartner] = useState("");
  const [memo, setMemo] = useState("");
  const [settle, setSettle] = useState("credit");
  const [settleAcc, setSettleAcc] = useState("");
  const [settleObj, setSettleObj] = useState("");
  const [vatReason, setVatReason] = useState("");
  const [hasInv, setHasInv] = useState(true);
  const [inv, setInv] = useState({ form_no: "1", series: "", number: "", date: isoToday() });
  const [docType, setDocType] = useState<string>(purchase ? target.docType ?? "domestic_stock" : "");
  const [invMode, setInvMode] = useState("with");
  const [payMethod, setPayMethod] = useState("");
  const [customsRate, setCustomsRate] = useState("");
  const [isCost, setIsCost] = useState(false);
  const typed = purchase && !!docType;
  const imp = typed && docType.startsWith("import");
  const stockType = typed && docType.endsWith("_stock");
  const directType = typed && docType.endsWith("_direct");
  const svcType = typed && docType === "service";
  const title = purchase ? docTypeName(docType || view?.doc_type) || "Chứng từ mua hàng" : "Chứng từ bán hàng";
  const blank = (): Line => ({ k: uid(), item: "", desc: "", wh: "", qty: "", price: 0, amount: 0, account: "", vat: "10", vatAmt: null, nonDed: false, direct: directType, dep: "", exp: "", prj: "", ctr: "", stockAcc: "", disc: 0, orig: "", nk: 0, ttdb: 0, bvmt: 0, nkVat: "", nkVatAmt: null, cu: "", cf: 1, transit: false, co: "", st: "", cbpg: 0, nkPct: "", cpk: false, cbpgAcc: cbpgDefault(), lot: "", hsd: "", cogsAcc: "", vatAcc: "" });
  const [tab, setTab] = useState<"money" | "stats" | "lots" | "import" | "acc" | "costs">("money");
  const [foreignOn, setForeignOn] = useState(false);
  const [curs, setCurs] = useState<Currency[]>([]);
  const [cur, setCur] = useState("");
  const [cashDong, setCashDong] = useState(false);
  const [rate, setRate] = useState("");
  const [rateTouched, setRateTouched] = useState(false);
  const [rateReason, setRateReason] = useState("");
  const [tableRate, setTableRate] = useState<string | null>(null);
  const [hasCustoms, setHasCustoms] = useState(false);
  const [customs, setCustoms] = useState({ number: "", date: isoToday() });
  const [costs, setCosts] = useState<Cost[]>([]);
  const [pre, setPre] = useState<PreCost[]>([]);
  const [editing, setEditing] = useState(false);
  const [deliverer, setDeliverer] = useState("");
  const [buyer, setBuyer] = useState("");
  const [attachments, setAttachments] = useState("");
  const [reference, setReference] = useState("");
  const [more, setMore] = useState(false);
  const moreCount = [deliverer, buyer, attachments, reference].filter((x) => x.trim()).length;
  useEffect(() => { if (moreCount) setMore(true); }, [!!moreCount]); // eslint-disable-line react-hooks/exhaustive-deps
  const [debtBox, setDebtBox] = useState(false);
  const [discBox, setDiscBox] = useState(false);
  const printHeader = usePrintHeader();
  const [lines, setLines] = useState<Line[]>(() => [blank()]);
  const [err, setErr] = useState("");
  const [tried, setTried] = useState(0);
  const [compare, setCompare] = useState<ReturnType<typeof digestDiff> | null>(null);
  const [cols, setCols] = useState(colsSaved);
  const [at, setAt] = useState("");
  const [docFill, setDocFill] = useState<{ value: string; state: "new" | "seen" | "edited" } | null>(null);
  const docTouched = useRef(false);
  const docPrev = useRef("domestic_stock");
  const modes = useAccModes();
  const [found, setFound] = useState<PairFinding[]>([]);
  const [busy, setBusy] = useState(false);
  const [dirty, setDirty] = useState(false);
  const idem = useRef(uid());
  const [pending, setPending] = useState<SendReq | null>(null);
  const [other, setOther] = useState("");
  const editVer = useRef<number | null>(null);
  const [recon, setRecon] = useState(() => readRecon() || !!target.source);
  const { leafAccounts: reconAccs } = useApp();
  const readOnly = (!!target.id || !!view) && !editing;
  useEffect(() => {
    api.get<{ foreign_enabled: boolean }>("/company").then((c) => setForeignOn(!!c.foreign_enabled), () => setForeignOn(false));
    api.get<Currency[]>("/currencies").then(setCurs, () => setCurs([]));
  }, []);
  const minorOf = (code: string) => curs.find((c) => c.code === code)?.minor_units ?? 2;
  const curMinor = minorOf(cur);
  const preRates = useRateTables(pre.map((x) => x.cur));
  useEffect(() => {
    if (!cur) { setTableRate(null); return; }
    let live = true;
    api.get<{ date: string; rate: string }[]>("/exchange-rates", { currency: cur }).then((rs) => {
      if (!live) return;
      const r = rateOn(rs, date);
      setTableRate(r);
      if (!rateTouched) setRate(r ? rateText(r) : "");
    }, () => live && setTableRate(null));
    return () => { live = false; };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [cur, date]);
  const rateNum = rateParse(rate);
  const rateDiffers = !!cur && !!tableRate && !!rateNum && Number(rateNum) !== Number(tableRate);
  const fxOff = !!cur && !!rateNum && lines.some((l) => { const o = minorParse(l.orig, curMinor); return !!o && l.amount > 0 && Math.abs(l.amount - fxConvert(o, curMinor, rateNum)) > 1; });
  const needRateReason = rateDiffers || fxOff;
  useEffect(() => {
    if (!cur || !rateNum || readOnly) return;
    setLines((ls) => ls.map((l) => {
      const o = minorParse(l.orig, curMinor);
      return o ? { ...l, amount: fxConvert(o, curMinor, rateNum), vatAmt: null } : l;
    }));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [rateNum, cur, curMinor]);

  const load = async (id: string) => {
    try {
      const [t, v, x] = await Promise.all([api.get<TradeView>(`/trade/documents/${id}`), api.get<VoucherView>(`/vouchers/${id}`).catch(() => null), api.get<TradeIn>(`/trade/documents/${id}/input`).catch(() => null)]);
      setViewIn(x?.lines?.length ? x : null);
      setTab(x?.lines?.length ? "money" : "acc");
      setView(t);
      setPosting(v);
      setNo(t.voucher_no);
      setNoTouched(false);
      setDate(t.date);
      setPartner(t.partner);
      setSettle(t.settlement);
      setMemo(v?.voucher.memo ?? "");
      setCur(t.currency ?? "");
      setCashDong(!!v?.voucher.cash_functional);
      setDeliverer(t.deliverer ?? "");
      setBuyer(t.buyer ?? "");
      setAttachments(t.attachments ?? "");
      setReference(t.reference ?? "");
      if (t.kind === "purchase") {
        setDocType(t.doc_type ?? "");
        setInvMode(t.invoice_mode || (t.invoice_no ? "with" : "later"));
        setPayMethod(t.payment_method ?? "");
      }
      setEditing(false);
      setDirty(false);
      setTried(0);
      setPending(null);
      setOther("");
    } catch (e) {
      setErr(errText(e));
    }
  };
  useEffect(() => { if (target.id) void load(target.id); }, [target.id]);

  const draft = target.draft;
  useEffect(() => {
    if (!draft || target.id) return;
    if (draft.date) setDate(draft.date);
    if (draft.partner) setPartner(draft.partner);
    setMemo(draft.memo);
    setHasInv(true);
    setInv({ form_no: draft.form_no || "1", series: draft.series, number: draft.number, date: draft.date || isoToday() });
    const ls = draft.lines.map((d, i): Line => ({
      ...blank(), item: d.item ?? "", desc: d.description, wh: d.warehouse ?? "", qty: d.item || purchase ? qtyShow(d.qty) : "",
      price: Number(d.unit_price) || 0, amount: d.amount, disc: d.discount ?? 0, account: d.account ?? "", ...draftVat(draft, d.vat_code, d.vat_amount),
      ...(purchase ? { sn: i + 1, seller: sellerOf(draft, d) } : {}),
      src: { code: (d as { seller_item_code?: string }).seller_item_code ?? "", name: d.description, unit: (d as { unit?: string }).unit ?? "" },
    }));
    setLines(ls.length ? ls : [blank()]);
    setDirty(true);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [draft]);

  const role = purchase ? "supplier" : "customer";
  const partners = useMemo(() => objects.filter((o) => o.active && (o.kind === role || o.roles?.some((r) => r.role === role && r.active))), [objects, role]);
  const partnerItems: PickItem[] = useMemo(() => partners.map((o) => ({ value: o.code, code: o.code, name: o.name, hint: o.tax_code })), [partners]);
  const p = objects.find((o) => o.code === partner);
  const itemPick: PickItem[] = useMemo(() => items.filter((i) => i.active).map((i) => ({ value: i.code, code: i.code, name: i.name, hint: i.unit })), [items]);
  const whPick: PickItem[] = useMemo(() => warehouses.filter((w) => w.active).map((w) => ({ value: w.code, code: w.code, name: w.name })), [warehouses]);
  const accPick: PickItem[] = useMemo(() => accountPick(leafAccounts, purchase ? LINE_SUGGEST.purchase : LINE_SUGGEST.sale), [leafAccounts, purchase]);
  const cashPick: PickItem[] = useMemo(() => leafAccounts
    .filter((a) => a.code.startsWith(settle === "bank" ? "112" : "111"))
    .map((a) => ({ value: a.code, code: a.code, name: a.name })), [leafAccounts, settle]);
  const debtBase = purchase ? "331" : "131";
  const debtPick: PickItem[] = useMemo(() => {
    const row = (a: { code: string; name: string }, hint?: string) => ({ value: a.code, code: a.code, name: a.name, hint });
    return [...leafAccounts.filter((a) => a.code.startsWith(debtBase)).map((a) => row(a)),
      ...leafAccounts.filter((a) => /^(136|138|141|244|334|335|336|338|341|344)/.test(a.code)).map((a) => row(a, "công nợ khác"))];
  }, [leafAccounts, debtBase]);
  const creditPick: PickItem[] = useMemo(() => [...debtPick.filter((a) => !a.hint), ...leafAccounts.filter((a) => /^11[12]/.test(a.code)).map((a) => ({ value: a.code, code: a.code, name: a.name, hint: "trả ngay" })), ...debtPick.filter((a) => a.hint)], [debtPick, leafAccounts]);
  const otherDebt = settle === "credit" && !!settleAcc && !settleAcc.startsWith(debtBase);
  const objPick: PickItem[] = useMemo(() => objects.filter((o) => o.active).map((o) => ({ value: o.code, code: o.code, name: o.name })), [objects]);
  const cogsPick: PickItem[] = useMemo(() => accountPick(leafAccounts, /^(632|154|157|62|64)/, /^(11|13|33|51|911)/), [leafAccounts]);
  const costAccPick: PickItem[] = useMemo(() => leafAccounts.filter((a) => /^(331|111|112|136|138|141|154|242|335|336|338)/.test(a.code)).map((a) => ({ value: a.code, code: a.code, name: a.name })), [leafAccounts]);
  const vatPick: PickItem[] = useMemo(() => vatInPick(leafAccounts), [leafAccounts]);
  const dimPick = (kind: string): PickItem[] => dims.filter((d) => d.kind === kind && d.active).map((d) => ({ value: d.code, code: d.code, name: d.name }));
  const stockAccPick: PickItem[] = useMemo(() => leafAccounts.filter((a) => a.code.startsWith("15")).map((a) => ({ value: a.code, code: a.code, name: a.name })), [leafAccounts]);
  const taxAccPick: PickItem[] = useMemo(() => leafAccounts.filter((a) => a.code.startsWith("333")).map((a) => ({ value: a.code, code: a.code, name: a.name })), [leafAccounts]);
  const staffPick: PickItem[] = useMemo(() => objects.filter((o) => o.active && (o.kind === "employee" || o.roles?.some((r) => r.role === "employee" && r.active))).map((o) => ({ value: o.code, code: o.code, name: o.name })), [objects]);
  const ratesOn = useVatRates([inv.date, ...(hasCustoms ? [customs.date] : []), ...costs.map((c) => c.date)], true);
  const pct = (code: string, on: string) => Number(ratesOn(on).find((r) => r.code === code)?.percent ?? 0);
  const base = (l: Line) => Math.max(0, (l.amount || 0) - (l.disc || 0));
  const duties = (l: Line) => (l.nk || 0) + (l.ttdb || 0) + (l.bvmt || 0) + (l.cbpg || 0);
  const crNum = rateParse(customsRate);
  const preOf = (ps: PreCost[], ls: Line[]) => {
    const s = preShares(ps.map((x) => ({ vnd: preVnd(x, preRates, date, minorOf), alloc: x.alloc })), ls.map((l) => ({ stocked: !!l.item && !l.direct, value: base(l), qty: qtyNum(l.qty) * (l.cf || 1) })));
    return new Map(ls.map((l, i) => [l.k, s[i]]));
  };
  const preShare = preOf(pre, lines);
  const nkBase = (l: Line, share = preShare.get(l.k) ?? 0) => {
    const o = cur ? minorParse(l.orig, curMinor) : null;
    return (o && crNum ? fxConvert(o, curMinor, crNum) : base(l)) + share;
  };
  const changePre = (ps: PreCost[]) => {
    setPre(ps);
    const s = preOf(ps, lines);
    setLines((ls) => ls.map((l) => ({ ...l, ...(l.nkPct.trim() ? { nk: Math.round((nkBase(l, s.get(l.k) ?? 0) * parseDec(l.nkPct)) / 100) } : {}), nkVatAmt: null })));
    setDirty(true);
  };
  useEffect(() => {
    if (!readOnly && pre.some((x) => x.cur && x.orig && !x.rate)) changePre(pre);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [preRates]);
  const calcVat = (l: Line) => Math.round((base(l) * pct(l.vat, inv.date)) / 100);
  const calcNkVat = (l: Line) => (l.nkVat ? Math.round(((base(l) + (preShare.get(l.k) ?? 0) + duties(l)) * pct(l.nkVat, customs.date)) / 100) : 0);
  const nkVatOf = (l: Line) => (l.nkVat ? l.nkVatAmt ?? calcNkVat(l) : 0);
  const lineVat = (l: Line) => (l.vatAmt ?? calcVat(l));
  const itemOf = (c: string) => items.find((i) => i.code === c);
  const isLeaf = (c: string) => leafAccounts.some((a) => a.code === c);
  const accHint = (fallback: string, d: string | undefined) => (d && isLeaf(d) ? d : fallback);
  const itemDefaults = (code: string, l: Line): Partial<Line> => itemPatch(itemExt.find((r) => r.key === code)?.data ?? {}, l, {
    purchase, vatCodes: ratesOn(inv.date).map((r) => r.code), whCodes: whPick.map((w) => w.value), accCodes: accPick.map((a) => a.value), fromInvoice: !!l.seller,
  });
  const lotTracked = (c: string) => itemExt.find((r) => r.key === c)?.data?.lot_tracked === "1";
  const altUnits = (c: string) => parseUnits(itemExt.find((r) => r.key === c)?.data?.conversions, itemOf(c)?.unit ?? "");

  const setLine = (k: string, p: Partial<Line>) => {
    const was = lines.find((l) => l.k === k);
    if (was) {
      const lost = [("qty" in p || "price" in p) && !("amount" in p) && was.price > 0 && !!was.qty && was.amount !== Math.round(qtyNum(was.qty) * was.price) && was.amount > 0 && "thành tiền", was.vatAmt !== null && !("vatAmt" in p) && ["amount", "vat", "qty", "price", "disc", "orig"].some((x) => x in p) && "tiền thuế"].filter(Boolean).join(" và ");
      if (lost) toast(`Dòng ${lines.indexOf(was) + 1}: ${lost} gõ tay đã được tính lại theo số vừa sửa. Xem lại nếu cần giữ số trên hóa đơn.`, "info");
    }
    setLines((ls) => ls.map((l) => {
      if (l.k !== k) return l;
      const n = { ...l, ...p };
      if (("qty" in p || "price" in p) && !("amount" in p) && n.price > 0 && n.qty) n.amount = Math.round(qtyNum(n.qty) * n.price);
      if ("orig" in p && cur && rateNum) { const o = minorParse(n.orig, curMinor); n.amount = o ? fxConvert(o, curMinor, rateNum) : 0; }
      if (("amount" in p || "vat" in p || "qty" in p || "price" in p || "disc" in p || "orig" in p) && !("vatAmt" in p)) n.vatAmt = null;
      if (("amount" in p || "disc" in p || "nk" in p || "ttdb" in p || "bvmt" in p || "cbpg" in p || "nkVat" in p || "orig" in p) && !("nkVatAmt" in p)) n.nkVatAmt = null;
      return touchLine(l, n, p);
    }));
    setDirty(true);
  };
  const addLine = () => {
    const l = blank();
    setLines((ls) => [...ls, l]);
    setDirty(true);
    if (tab !== "money") setTab("money");
    focusNewRow(l.k, (tr) => (svcType ? tr.querySelector<HTMLElement>("input[data-desc]") : null));
  };
  const [pickGen, setPickGen] = useState(0);
  const toStock = async (k: string, p: Partial<Line>) => {
    const to = imp ? "import_stock" : "domestic_stock";
    if (docFill?.state !== "new" && !(await askConfirm("Nhập hàng vào kho", `${docTypeName(docType)} không ghi thẻ kho. Đổi loại chứng từ sang ${docTypeName(to)} để chọn mã hàng và kho? Các dòng đã nhập được giữ lại.`, { ok: "Đổi loại chứng từ" }))) { setPickGen((g) => g + 1); return; }
    changeDocType(to);
    setLine(k, p);
  };

  const changeDocType = (t: string) => {
    const toImp = t.startsWith("import"), toStock = t.endsWith("_stock"), toDirect = t.endsWith("_direct"), toSvc = t === "service";
    const dropped: string[] = [];
    if (!toImp && (hasCustoms || lines.some((l) => duties(l) > 0 || l.nkVat))) dropped.push("tờ khai và thuế nhập khẩu");
    if (!toStock && costs.length) dropped.push("chi phí mua hàng");
    if (!(toImp && toStock) && pre.length) dropped.push("phí trước thông quan");
    if (toSvc && lines.some((l) => l.item)) dropped.push("mã hàng của các dòng");
    if (toImp && hasInv) dropped.push("hóa đơn GTGT (nhập khẩu kê khai thuế theo tờ khai)");
    setDocType(t);
    setDocFill((f) => (f ? { ...f, state: f.value === t ? "seen" : "edited" } : f));
    docTouched.current = true;
    setLines((ls) => ls.map((l) => ({
      ...l,
      direct: toDirect, transit: toStock ? l.transit : false,
      ...(toDirect || toSvc ? { wh: "" } : {}),
      ...(toSvc ? { item: "", qty: l.seller ? l.qty : "", cu: "", cf: 1 } : {}),
      ...(toImp ? { vatAmt: null } : { nk: 0, ttdb: 0, bvmt: 0, cbpg: 0, nkVat: "", nkVatAmt: null, nkPct: "" }),
    })));
    if (!(toImp && toStock)) setPre([]);
    if (!toStock) { setCosts([]); if (tab === "lots") setTab("money"); }
    if (toImp) { setHasCustoms(true); setHasInv(false); setTab("import"); }
    else { setHasCustoms(false); setCustomsRate(""); setHasInv(invMode === "with"); if (tab === "import") setTab("money"); }
    if (dropped.length) toast(`Đã bỏ ${dropped.join(", ")} vì không thuộc loại ${docTypeName(t)}.`, "info");
    setDirty(true);
  };
  const changeInvMode = (m: string) => { setInvMode(m); setHasInv(m === "with"); setDirty(true); };
  const changePay = (m: string) => {
    setPayMethod(m === "credit" ? "" : m);
    setSettle(m === "credit" ? "credit" : m === "cash" ? "cash" : "bank");
    setSettleAcc("");
    setDirty(true);
  };
  const pickCredit = (v: string) => {
    if (v) {
      const s = v.startsWith("111") ? "cash" : v.startsWith("112") ? "bank" : "credit";
      if (s !== settle) { setSettle(s); setPayMethod(s === "credit" ? "" : s === "cash" ? "cash" : "unc"); setSettleObj(""); }
    }
    setSettleAcc(v);
    setDirty(true);
  };
  const payShown = settle === "credit" ? "credit" : payMethod || (settle === "cash" ? "cash" : "unc");

  const net = lines.reduce((s, l) => s + base(l), 0);
  const vat = hasInv ? lines.reduce((s, l) => s + (purchase && hasCustoms && l.nkVat ? 0 : lineVat(l)), 0) : 0;
  const dutyTotal = purchase ? lines.reduce((s, l) => s + duties(l), 0) : 0;
  const nkVatTotal = purchase && hasCustoms ? lines.reduce((s, l) => s + nkVatOf(l), 0) : 0;
  const preTotal = purchase ? pre.reduce((s, x) => s + preVnd(x, preRates, date, minorOf), 0) : 0;
  const costTotal = purchase ? costs.reduce((s, c) => s + (c.amount || 0), 0) : 0;
  const costVat = (c: Cost) => (c.number.trim() ? c.vatAmt ?? Math.round(((c.amount || 0) * pct(c.vat, c.date)) / 100) : 0);
  const costVatTotal = purchase ? costs.reduce((s, c) => s + costVat(c), 0) : 0;
  const vatEdited = (hasInv && lines.some((l) => l.vatAmt !== null && l.vatAmt !== calcVat(l)))
    || (hasCustoms && lines.some((l) => l.nkVat && l.nkVatAmt !== null && l.nkVatAmt !== calcNkVat(l)));
  const totalOrig = cur ? lines.reduce((s, l) => s + (minorParse(l.orig, curMinor) ?? 0), 0) : 0;
  const setCost = (k: string, x: Partial<Cost>) => { setCosts((cs) => cs.map((c) => (c.k === k ? { ...c, ...x, ...("amount" in x || "vat" in x ? { vatAmt: "vatAmt" in x ? x.vatAmt ?? null : null } : {}) } : c))); setDirty(true); };
  const addCost = () => { setCosts((cs) => [...cs, { k: uid(), desc: "", amount: 0, partner: "", alloc: "value", series: "", number: "", date, vat: "10", vatAmt: null, acc: "" }]); setDirty(true); };

  function fillForm(x: TradeIn, look = false) {
    const m = curs.find((c) => c.code === (x.currency ?? ""))?.minor_units ?? 2;
    setDate(x.date);
    setPartner(x.partner);
    setMemo(x.memo);
    setSettle(x.settlement || "credit");
    setSettleAcc(x.settlement_account ?? "");
    setSettleObj(x.settlement_object ?? "");
    setVatReason(x.vat_reason ?? "");
    setHasInv(!!x.invoice);
    if (x.invoice) setInv({ form_no: x.invoice.form_no, series: x.invoice.series, number: x.invoice.number, date: x.invoice.date });
    setCur(x.currency ?? "");
    setCashDong(!!x.cash_functional);
    setDeliverer(x.deliverer ?? "");
    setBuyer(x.buyer ?? "");
    setAttachments(x.attachments ?? "");
    setReference(x.reference ?? "");
    setRate(x.exchange_rate ? rateText(x.exchange_rate) : "");
    setRateTouched(!!x.exchange_rate);
    setRateReason(x.rate_reason ?? "");
    setHasCustoms(!!x.customs);
    if (x.customs) setCustoms({ number: x.customs.number, date: x.customs.date });
    if (purchase && !look) {
      const dt = inferDocType(x);
      setDocType(dt);
      setInvMode(x.invoice_mode || (x.invoice ? "with" : "later"));
      setPayMethod(x.payment_method ?? "");
      setCustomsRate(x.customs_rate ? rateText(x.customs_rate) : "");
    }
    setLines(x.lines.map((l): Line => ({
      ...blank(), item: l.item ?? "", desc: l.description ?? "", wh: l.warehouse ?? "", qty: qtyShow(l.qty),
      price: Number(l.unit_price) || 0, amount: l.amount, account: l.account ?? "", vat: l.vat_code || "10", vatAmt: l.vat_amount ?? null,
      nonDed: !!l.non_deductible, direct: l.mode === "direct", transit: l.mode === "transit", co: l.dims?.cost_object ?? "", st: l.dims?.statistic ?? "", dep: l.dims?.department ?? "", exp: l.dims?.expense_item ?? "",
      prj: l.dims?.project ?? "", ctr: l.dims?.contract ?? "", stockAcc: l.stock_account || (purchase && l.item && (l.mode ?? "stock") === "stock" ? l.account ?? "" : ""), disc: l.discount ?? 0,
      orig: l.original != null ? minorText(l.original, m) : "", nk: l.import_duty ?? 0, ttdb: l.excise_duty ?? 0, bvmt: l.env_duty ?? 0,
      nkVat: l.import_vat_code ?? "", nkVatAmt: l.import_vat_amount ?? null,
      cbpg: l.antidumping_duty ?? 0, cpk: !!l.unreasonable, cbpgAcc: l.antidumping_account ?? "", lot: l.lot_no ?? "", hsd: l.expiry ?? "", cogsAcc: l.cogs_account ?? "", vatAcc: l.vat_account ?? "",
      ...(l.seller ? { seller: l.seller } : {}), ...(l.filled?.length ? { fill: fillFrom(l.filled) } : {}),
    })));
    const df = x.lines[0]?.filled?.find((c) => c.field === "doc_type");
    setDocFill(df ? { value: df.value, state: df.state as "new" } : null);
    setCosts((x.costs ?? []).map((c): Cost => ({
      k: uid(), desc: c.description, amount: c.amount, partner: c.partner ?? "", alloc: c.allocate === "qty" ? "qty" : "value",
      series: c.invoice?.series ?? "", number: c.invoice?.number ?? "", date: c.invoice?.date ?? x.date, vat: c.vat_code || "10", vatAmt: c.vat_amount ?? null, acc: c.counter_account ?? "",
    })));
    setPre(readPre(x.pre_costs, minorOf));
  }

  useEffect(() => {
    if (viewIn && !editing) fillForm(viewIn, true);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [viewIn, editing, curs.length]);

  const [copySrc, setCopySrc] = useState<{ id: string; no: string; notes: string[] } | null>(null);
  const [history, setHistory] = useState(false);
  const copied = useRef(false);
  useEffect(() => {
    if (target.id || !target.copyFrom || copied.current || !curs.length) return;
    copied.current = true;
    api.get<TradeCopyOut>(`/trade/documents/${target.copyFrom}/copy`).then((c) => {
      fillForm(c.input);
      setCopySrc({ id: c.copied_from, no: c.copied_from_no, notes: c.notes });
      setDirty(true);
    }, (e) => setErr(errText(e)));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [target.id, target.copyFrom, curs.length]);

  async function startEdit() {
    if (!view) return;
    setBusy(true);
    setErr("");
    try {
      editVer.current = posting?.voucher.version ?? null;
      const x = await api.get<TradeIn>(`/trade/documents/${view.voucher_id}/input`);
      fillForm(x);
      idem.current = uid();
      setEditing(true);
      setCompare(null);
      setDirty(false);
    } catch (e) {
      setErr(errText(e));
    } finally {
      setBusy(false);
    }
  }

  const atLine = lines.find((l) => l.k === at) ?? lines[0];
  const onAnswer = (a: SugAnswer) => {
    const d = a.doc_type;
    if (d?.prefill && !docTouched.current && d.options[0] && (d.options[0].value !== docType || docFill)) {
      const t = d.options[0].value;
      if (!docFill) docPrev.current = docType;
      setDocType(t);
      setDocFill({ value: t, state: docFill?.value === t ? docFill.state : "new" });
      setLines((ls) => ls.map((l) => ({ ...l, direct: t.endsWith("_direct") })));
    } else if (!d?.prefill && docFill?.state === "new") {
      setDocType(docPrev.current);
      setDocFill(null);
      setLines((ls) => ls.map((l) => ({ ...l, direct: docPrev.current.endsWith("_direct") })));
    }
    setLines((ls) => applyAnswer(ls, a, { noItem: svcType && docTouched.current }));
  };
  const sug = useSuggest({ on: purchase && !target.id && !view && !!draft && (draft.suggest ?? "off") !== "off", source: target.source, lines, onAnswer, docMode: docTouched.current ? (svcType ? "none" : directType ? "direct" : "") : "" });
  const marks = fillCount(lines, docFill);
  const seeEverything = () => { setLines((ls) => seeAll(ls)); setDocFill((f) => (f?.state === "new" ? { ...f, state: "seen" } : f)); setDirty(true); };
  const dropAll = () => {
    setLines((ls) => dropFills(ls));
    if (docFill && docFill.state !== "edited") { setDocType(docPrev.current); setDocFill(null); docTouched.current = true; }
    setDirty(true);
  };
  const useOption = async (l: Line, field: string, o: SugOption) => {
    if (field === "item" && o.value && svcType) { void toStock(l.k, { item: o.value, direct: false }); return; }
    if (field === "mode") {
      if (o.value === "none") { setLine(l.k, { item: "", wh: "", cu: "", cf: 1, direct: false, transit: false }); return; }
      if (o.value === "direct" && typed && !directType) {
        const to = imp ? "import_direct" : "domestic_direct";
        if (await askConfirm("Hàng không qua kho", `Cách ghi này thuộc loại chứng từ ${docTypeName(to)}, áp cho mọi dòng của phiếu. Đổi loại chứng từ?`, { ok: "Đổi loại chứng từ" })) changeDocType(to);
        return;
      }
      if (o.value !== "direct" && (directType || svcType)) { void toStock(l.k, { direct: false, transit: o.value === "transit" }); return; }
    }
    const extra = field === "item" && o.value ? { direct: directType } : {};
    setLine(l.k, { ...(patchOf(l, field, o.value) as Partial<Line>), ...extra });
  };
  const applySame = async (l: Line) => {
    const list = sameLines(lines, sug.answer, l);
    if (!list.length) return;
    const text = list.map((x) => `Dòng ${lines.findIndex((y) => y.k === x.line.k) + 1} (${x.line.desc}): ${x.fields.map((f) => `${FIELD_NAME[f]} ${cellOf(x.line, f) || "trống"} thành ${cellOf(l, f) || "trống"}`).join(", ")}`).join(". ");
    if (!(await askConfirm("Áp cho các dòng giống", text, { ok: `Áp cho ${list.length} dòng` }))) return;
    for (const x of list) setLine(x.line.k, x.patch as Partial<Line>);
  };
  const rowOf = (l: Line, i: number) => (
    <SuggestRow n={i + 1} l={l} s={sug.answer?.lines.find((x) => x.line_no === l.sn)} diffs={diffOf(l, qtyToApi)} itemUnit={itemOf(l.item)?.unit ?? ""} units={altUnits(l.item).map((u) => u.unit)}
      same={sameLines(lines, sug.answer, l).length} onSee={(f) => { setLines((ls) => seeOne(ls, l.k, f)); setDirty(true); }} onPick={(f, o) => void useOption(l, f, o)}
      onRestore={() => l.seller && setLine(l.k, restoreOf(l.seller, qtyShow) as Partial<Line>)} onSame={() => void applySame(l)}
      onFactor={(k) => setLine(l.k, { cu: l.seller?.unit ?? "", cf: k })} onBasis={() => { setAt(l.k); setRecon(true); }} />
  );
  const [savedMarks, setSavedMarks] = useState("");
  const unseenSaved = view?.unseen_cells ?? 0, vid = view?.voucher_id;
  useEffect(() => {
    if (!vid || !unseenSaved || !purchase) { setSavedMarks(""); return; }
    let live = true;
    api.get<TradeIn>(`/trade/documents/${vid}/input`).then((x) => live && setSavedMarks(x.lines.flatMap((l, i) => (l.filled ?? []).filter((c) => c.state === "new").map((c) => `dòng ${i + 1} ${FIELD_NAME[c.field] ?? c.field}${c.field === "doc_type" ? ` ${docTypeName(c.value)}` : ` ${c.value}`}`)).slice(0, 8).join(", ")), () => undefined);
    return () => { live = false; };
  }, [vid, unseenSaved, purchase]);
  async function seeSaved() {
    if (!view) return;
    setBusy(true);
    try { await api.post(`/trade/documents/${view.voucher_id}/seen`, { cells: [] }); bump(); await load(view.voucher_id); toast(`Đã ghi nhận xem phiếu ${view.voucher_no}.`); } catch (e) { setErr(errText(e)); } finally { setBusy(false); }
  }

  const usedLines = lines.filter((l) => l.item || l.amount || l.desc);
  const noOf = (k: string) => usedLines.findIndex((l) => l.k === k) + 1;
  const isDirect = (l: Line): boolean => purchase && !!l.item && (typed ? directType : l.direct);
  const accWarn = (l: Pick<Line, "k" | "item" | "account"> & { direct: boolean }): string => {
    const line = lines.find((x) => x.k === l.k);
    if (!line || (purchase && line.item && !isDirect(line))) return "";
    const acc = lineAccount(line.account, purchase, isDirect(line), !!line.item, defAcc, isLeaf);
    if (!acc) return purchase && noOf(l.k) ? missWarn(modes, "debit", "TK chi phí") : "";
    return classWarn(modes, acc) || waitWarn(modes, acc);
  };
  const accWarns = readOnly ? 0 : usedLines.filter((l) => accWarn(l) || cellWarn(found, noOf(l.k), ["debit", "credit", "stock", "cogs", "vat"], "")).length;
  const vatOut = (l: Line) => !l.nonDed && !!l.vatAcc && !l.vatAcc.startsWith("133");
  const colsUsed = lines.some((l) => l.disc || (purchase && ((hasInv && (l.nonDed || vatOut(l))) || (!!l.item && (l.transit || (!typed && l.direct))))));
  const ext = !M || cols || colsUsed;
  const dedCol = hasInv && purchase && ext;
  const wayCol = purchase && (!typed || stockType) && ext;
  const colCount = (ext ? 10 : 9) + (purchase ? 2 : 0) + (dedCol ? 1 : 0) + (cur ? 1 : 0) + (!purchase || wayCol ? 1 : 0) + (hasInv ? 2 : 0);
  const accPh = (own: string | undefined, usual: string) => (own && isLeaf(own) ? own : !purchase ? usual : modes.missing === "block" ? `Ví dụ ${usual}` : `${modes.debit} (tạm)`);

  const debitCell = (l: Line, i: number) => {
    const label = `Dòng ${i + 1}, TK Nợ`, it = itemOf(l.item);
    if (!it || isDirect(l)) return <Picker label={label} items={accPick} value={l.account} onChange={(v) => setLine(l.k, { account: v })} placeholder={it ? accPh(defAcc.purchase_direct, "621") : accPh(defAcc.purchase_service, "6427")} warn={accWarn(l)} />;
    const own = it.inventory_account ?? "";
    const set = (v: string) => setLine(l.k, v.startsWith("151") ? { transit: true, account: v, stockAcc: "" } : l.transit && v ? { transit: false, account: "", stockAcc: v === own ? "" : v } : l.transit ? { account: "" } : { stockAcc: v === own ? "" : v });
    return <Picker label={label} items={stockAccPick} value={l.transit ? l.account : l.stockAcc} placeholder={l.transit ? "151" : own} onChange={set} warn={l.transit ? "" : cellWarn(found, noOf(l.k), ["stock"], l.stockAcc || own, l.item)} />;
  };

  const marksOf = (l: Line, first: boolean) => [...filledOf(l), ...(first && docFill ? [{ field: "doc_type", ...docFill }] : [])];

  const readRows = (): ReadRow[] => lines.map((l, i) => {
    const it = itemOf(l.item), own = !!l.item && !isDirect(l);
    const iss = own ? issueRows.find((r) => r.line === i + 1) : undefined;
    const acc = purchase && own ? (l.transit ? l.account || "151" : l.stockAcc || it?.inventory_account || "") : lineAccount(l.account, purchase, isDirect(l), !!l.item, defAcc, isLeaf);
    return {
      k: l.k, item: l.item, name: l.desc || it?.name || "", wh: own ? l.wh : "", acc, accNote: acc ? "" : "Theo tài khoản mặc định, xem ở thẻ Hạch toán", unit: l.item ? it?.unit ?? "" : "", qty: l.item ? l.qty : "", price: decShow(l.price), orig: l.orig,
      amount: l.amount, disc: l.disc, vat: hasInv && !(purchase && hasCustoms && l.nkVat) ? ratesOn(inv.date).find((x) => x.code === l.vat)?.name.replace(/^Thuế suất /, "") ?? l.vat : "", vatAmt: hasInv && !(purchase && hasCustoms && l.nkVat) ? lineVat(l) : 0,
      way: !l.item ? "" : l.transit ? "Hàng đi đường" : isDirect(l) ? "Dùng ngay" : purchase ? "Nhập kho" : "", stocked: own, cpk: l.cpk, lot: l.lot, hsd: dmy(l.hsd),
      dims: DIM_COLS.map(([key, kind]) => { const code = String(l[key] ?? ""); return { code, name: dims.find((d) => d.kind === kind && d.code === code)?.name ?? "" }; }),
      duties: { nk: l.nk, cbpg: l.cbpg, ttdb: l.ttdb, bvmt: l.bvmt, nkVat: l.nkVat, nkVatAmt: nkVatOf(l) },
      out: iss ? outText(iss) : "",
    };
  });

  function check(): Issue[] {
    const bad = missIssues();
    const stockOrLegacy = !typed || stockType;
    const add = (f: string, msg: string, x: Partial<Issue> = {}) => { bad.push({ f, msg, ...x }); };
    if (!partner) add("partner", purchase ? "Chưa chọn nhà cung cấp." : "Chưa chọn khách hàng.");
    const ls = usedLines;
    if (!ls.length) bad.push({ msg: "Chứng từ cần ít nhất một dòng hàng.", name: "chưa có dòng hàng nào", tab: "money" });
    for (const l of ls) {
      const n = lines.indexOf(l) + 1;
      const at = (c: string, msg: string, tab = "money") => { bad.push({ msg: `Dòng ${n}: ${msg}`, k: l.k, n, c, tab }); };
      const direct = isDirect(l);
      if (l.item) {
        if (!itemOf(l.item)) at("item", `mã hàng ${l.item} không có trong danh mục.`);
        if (!direct && !l.wh) at("wh", "chưa chọn kho.");
        if (!(qtyNum(l.qty) > 0)) at("qty", "số lượng phải lớn hơn 0.");
        if (!purchase && (itemOf(l.item) as { method?: string } | undefined)?.method === "specific") at("item", `${l.item} tính giá đích danh, lập phiếu xuất kho chọn lô (Kho, Xuất kho) rồi ghi hóa đơn bán không qua kho.`);
      }
      if (l.item && !direct && !l.lot.trim() && (l.hsd || lotTracked(l.item))) at("lot", l.hsd ? "có hạn dùng thì phải có số lô." : `${l.item} theo dõi theo số lô, nhập số lô ở thẻ Số lô.`, "lots");
      if (purchase && !l.item && l.wh) at("item", `đã chọn kho ${l.wh}, chọn thêm mã hàng để nhập kho; dòng dịch vụ, chi phí thì để trống kho.`);
      const acc = lineAccount(l.account, purchase, direct, !!l.item, defAcc, isLeaf);
      if (purchase && (!l.item || direct) && !acc && modes.missing === "block") at("account", `${direct ? "hàng dùng ngay, không qua kho" : "dòng không có mã hàng"} cần TK chi phí (ví dụ 621, 627, 6427, 1531).`);
      if (purchase && l.item && !direct && l.transit && stockOrLegacy && l.account && !l.account.startsWith("151")) at("account", "hàng đi đường ghi vào TK 151 hoặc TK con của 151.");
      if (l.account && !leafAccounts.some((a) => a.code === l.account)) at("account", `TK ${l.account} không có hoặc không phải TK chi tiết.`);
      if (!(l.amount > 0)) at("amount", "thành tiền phải lớn hơn 0.");
      else if (l.disc < 0 || l.disc >= l.amount) at("disc", "chiết khấu phải nhỏ hơn thành tiền.");
      if (cur && !((minorParse(l.orig, curMinor) ?? 0) > 0)) at("orig", `chứng từ ${cur} cần số nguyên tệ của dòng.`);
      if (purchase && l.nkVat && !hasCustoms) at("nkVat", "thuế GTGT hàng nhập khẩu cần số tờ khai hải quan.", "import");
      if (svcType && l.item) at("item", "Mua dịch vụ không chọn mã hàng tồn kho. Hàng hóa chọn loại Mua hàng nhập kho hoặc không qua kho.");
      if (l.cbpg < 0) at("cbpg", "thuế chống bán phá giá không được âm.", "import");
      const ce = l.cbpg > 0 ? cbpgAccountError(l.cbpgAcc, (code) => leafAccounts.some((a) => a.code === code)) : null;
      if (ce) at("cbpgAcc", ce, "import");
    }
    if (imp && !customs.number.trim()) add("customs", "Nhập số tờ khai hải quan của hàng nhập khẩu.");
    if (imp && customsRate.trim() && !crNum) add("customsRate", "Tỷ giá hải quan không hợp lệ.");
    if (typed && !imp && invMode === "with" && !hasInv) bad.push({ msg: "Đã chọn Nhận kèm hóa đơn: nhập thông tin hóa đơn." });
    if (cur && !rateNum) add("cur", `Chưa có tỷ giá ${cur} cho ngày ${dmy(date)}. Nhập tỷ giá.`, { sel: ".m-rate" });
    if (needRateReason && !rateReason.trim()) add("rateReason", rateDiffers ? "Tỷ giá khác bảng tỷ giá: nhập lý do." : "Thành tiền khác nguyên tệ × tỷ giá: sửa lại thành tiền hoặc nhập lý do.");
    if (hasCustoms && !imp && !customs.number.trim()) add("customs", "Nhập số tờ khai hải quan, hoặc bỏ chọn Hàng nhập khẩu.");
    const badNo = noTouched && no.trim() ? checkVoucherNo(no) : null;
    if (badNo) add("no", badNo);
    for (const [i, c] of costs.entries()) {
      const at = (col: string, msg: string) => { bad.push({ msg: `Chi phí ${i + 1}: ${msg}`, name: `chi phí ${i + 1}`, k: c.k, n: i + 1, c: col, tab: "costs" }); };
      if (!(c.amount > 0)) at("amount", "số tiền phải lớn hơn 0.");
      if (c.number.trim() && !c.series.trim()) at("series", "nhập ký hiệu hóa đơn.");
    }
    const preIn = purchase && pre.length ? buildPre(pre, preRates, date, minorOf) : [];
    const cost = (msg: string) => { bad.push({ msg, tab: "costs" }); };
    if (typeof preIn === "string") cost(preIn);
    else if (preIn.length && !hasCustoms) cost("Phí trước thông quan chỉ dùng cho hàng nhập khẩu có tờ khai hải quan.");
    else if (preIn.length && !ls.some((l) => l.item && !l.direct)) cost("Phí trước thông quan chỉ phân bổ được vào dòng có mã hàng nhập kho.");
    if (costs.length && (directType || svcType)) cost("Chứng từ không qua kho và mua dịch vụ không có chi phí mua hàng phân bổ.");
    else if (costs.length && !ls.some((l) => l.item && !(purchase && l.direct))) cost("Chi phí mua hàng chỉ phân bổ được vào dòng có mã hàng nhập kho.");
    if (hasInv) {
      if (partner && purchase && !p?.tax_code) add("partner", "Hóa đơn đầu vào cần mã số thuế người bán. Thêm mã số thuế cho nhà cung cấp ở Danh mục, hoặc bỏ chọn Nhận kèm hóa đơn.");
      if (!inv.series.trim() || !inv.number.trim() || !inv.form_no.trim()) add("inv", "Cần nhập đủ mẫu số, ký hiệu và số hóa đơn, hoặc bỏ chọn hóa đơn.", { sel: `[aria-label="${!inv.form_no.trim() ? "Mẫu số" : !inv.series.trim() ? "Ký hiệu" : "Số"} hóa đơn"]` });
      if (vatEdited && !vatReason.trim()) add("vatReason", "Tiền thuế đã sửa tay khác số tính theo thuế suất. Nhập lý do sửa tiền thuế.", { name: "Lý do sửa tiền thuế" });
    }
    return bad;
  }

  function build(quiet = false): TradeIn | string {
    const bad = check()[0];
    if (bad) {
      if (!quiet && bad.el?.closest("[data-more], .m-more")) setMore(true);
      if (!quiet && bad.tab && (bad.el || bad.tab === "lots")) setTab(bad.tab as typeof tab);
      return bad.msg;
    }
    const ls = usedLines;
    const pres = purchase && pre.length ? buildPre(pre, preRates, date, minorOf) : [];
    const preIn = typeof pres === "string" ? [] : pres;
    return {
      date, partner, settlement: settle, memo: memo.trim() || (purchase ? "Mua hàng" : "Bán hàng"),
      voucher_no: noTouched && no.trim() ? no.trim() : null,
      ...(purchase ? { deliverer: deliverer.trim(), buyer: buyer || null, attachments: attachments.trim(), reference: reference.trim() } : {}),
      ...(purchase ? {
        doc_type: typed ? docType : null,
        invoice_mode: typed && !imp ? invMode : null,
        payment_method: settle !== "credit" && payMethod ? payMethod : null,
        customs_rate: imp && crNum ? crNum : null,
      } : {}),
      invoice: hasInv ? { form_no: inv.form_no.trim(), series: inv.series.trim().toUpperCase(), number: inv.number.trim(), date: inv.date } : null,
      vat_reason: vatEdited || costs.some((c) => c.vatAmt !== null) ? vatReason.trim() || null : null,
      settlement_account: settleAcc || null,
      settlement_object: otherDebt && settleObj ? settleObj : null,
      currency: cur || null,
      ...(cur && settle !== "credit" && cashDong ? { cash_functional: true } : {}),
      exchange_rate: cur ? rateNum || null : null,
      rate_reason: needRateReason ? rateReason.trim() : "",
      customs: purchase && hasCustoms ? { form_no: "", series: "", number: customs.number.trim(), date: customs.date } : null,
      costs: purchase ? costs.map((c): TradeCostIn => ({
        description: c.desc.trim(), amount: c.amount, partner: c.partner || null, counter_account: c.acc || null, allocate: c.alloc,
        invoice: c.number.trim() ? { form_no: "1", series: c.series.trim().toUpperCase(), number: c.number.trim(), date: c.date } : null,
        vat_code: c.number.trim() ? c.vat : null, vat_amount: c.number.trim() && c.vatAmt !== null ? c.vatAmt : null,
      })) : [],
      ...(preIn.length ? { pre_costs: preIn } : {}),
      lines: ls.map((l) => {
        const direct = purchase && !!l.item && (typed ? directType : l.direct);
        const transit = purchase && !!l.item && !direct && (!typed || stockType) && l.transit;
        return {
          item: l.item || null, warehouse: l.item && !direct ? l.wh : null, qty: l.item ? (l.cf !== 1 ? baseQty(qtyNum(l.qty), l.cf) : qtyToApi(l.qty)) : l.seller && qtyNum(l.qty) > 0 ? qtyToApi(l.qty) : null,
          unit: l.item ? itemOf(l.item)?.unit ?? null : l.seller?.unit || null,
          unit_price: l.price > 0 ? String(Math.round(basePrice(l.price, l.cf) * 10000) / 10000) : null,
          mode: purchase && l.item ? (direct ? "direct" : transit ? "transit" : "stock") : null,
          account: purchase ? (!l.item || direct ? lineAccount(l.account, true, !!direct, !!l.item, defAcc, isLeaf) || null : transit ? l.account || null : null) : lineAccount(l.account, false, false, !!l.item, defAcc, isLeaf) || null,
          amount: l.amount, vat_code: hasInv && !(purchase && hasCustoms && l.nkVat) ? l.vat : null,
          vat_amount: hasInv && l.vatAmt !== null ? l.vatAmt : null,
          non_deductible: purchase && hasInv && l.nonDed ? true : null,
          description: (l.desc.trim() || itemOf(l.item)?.name || memo.trim()) + (l.item && l.cf !== 1 && l.cu && !l.seller ? ` (${l.qty} ${l.cu})` : ""),
          ...(l.seller ? { seller: l.seller } : {}),
          ...(marksOf(l, l === ls[0]).length ? { filled: marksOf(l, l === ls[0]) } : {}),
          dims: { department: l.dep || null, expense_item: l.exp || null, project: l.prj || null, contract: l.ctr || null, cost_object: l.co || null, statistic: l.st || null },
          stock_account: l.item && !direct && !transit && l.stockAcc ? l.stockAcc : null,
          cogs_account: !purchase && l.item && l.cogsAcc ? l.cogsAcc : null,
          vat_account: purchase && hasInv && !l.nonDed && l.vatAcc ? l.vatAcc : null,
          discount: l.disc > 0 ? l.disc : null,
          original: cur ? minorParse(l.orig, curMinor) : null,
          import_duty: purchase && l.nk > 0 ? l.nk : null,
          excise_duty: purchase && l.ttdb > 0 ? l.ttdb : null,
          env_duty: purchase && l.bvmt > 0 ? l.bvmt : null,
          import_vat_code: purchase && hasCustoms && l.nkVat ? l.nkVat : null,
          import_vat_amount: purchase && hasCustoms && l.nkVat && l.nkVatAmt !== null ? l.nkVatAmt : null,
          antidumping_duty: purchase && l.cbpg > 0 ? l.cbpg : null,
          antidumping_account: purchase && l.cbpg > 0 && l.cbpgAcc ? l.cbpgAcc : null,
          unreasonable: purchase && l.cpk ? true : null,
          lot_no: l.item && !direct ? l.lot.trim() : "", expiry: l.item && !direct && l.lot.trim() ? l.hsd || null : null,
        };
      }),
    };
  }

  const savePath: { method: "POST" | "PUT"; path: string } = editing && view
    ? { method: "PUT", path: `/trade/documents/${view.voucher_id}${editVer.current != null ? `?version=${editVer.current}` : ""}` }
    : { method: "POST", path: purchase ? "/trade/purchases" : "/trade/sales" };

  async function save() {
    if (pending) return send(pending);
    const b = build();
    if (typeof b === "string") {
      if (M) { setErr(""); setTried((n) => n + 1); } else { setErr(b); setTimeout(focusDateMiss, 0); }
      return;
    }
    setTried(0);
    if (!purchase && !editing && settle === "credit" && partner) {
      const total = lines.reduce((a, l) => a + l.amount - (l.disc || 0) + (hasInv ? lineVat(l) : 0), 0);
      const w = await creditWarning(partner, date, total);
      if (w && !(await askConfirm("Vượt số nợ tối đa", w, { ok: "Vẫn cất" }))) return;
    }
    setBusy(true);
    setErr("");
    try {
      if (editing && view && !(await confirmLinkLoss(view, b, net + vat))) return;
      if (!(await confirmPairs(savePath.method, savePath.path, b))) return;
      const from = !editing && copySrc ? `?copied_from=${encodeURIComponent(copySrc.id)}` : "";
      await send({ method: savePath.method, path: savePath.path + from, body: b });
    } catch (e) {
      setErr(errText(e));
    } finally {
      setBusy(false);
    }
  }

  async function send(req: SendReq): Promise<void> {
    const again = !!pending;
    setBusy(true);
    setErr("");
    setOther("");
    let t: TradeView;
    try {
      t = req.method === "PUT"
        ? await api.put<TradeView>(req.path, req.body)
        : await api.post<TradeView>(req.path, req.body, idem.current);
    } catch (e) {
      setBusy(false);
      if (unanswered(e)) { setPending(req); setErr(UNANSWERED); return; }
      setPending(null);
      const dup = duplicateOf(e);
      if (dup) {
        setOther(dup.id);
        const choice = dup.canAccept ? await askDuplicate(errText(e)) : null;
        if (choice === "open") await openOther(dup.id);
        else if (choice) return send({ ...req, body: { ...req.body, accept_duplicate: choice.reason } });
      }
      const saved = savedOf(e);
      if (saved) setOther(saved.voucher_id);
      setErr(again && req.method === "PUT" && /người khác sửa/.test(errText(e))
        ? "Lần cất trước có thể đã vào sổ, hoặc người khác sửa chứng từ. Tải lại để xem rồi sửa tiếp."
        : saved ? `${errText(e)} ${savedDiff(saved, req.body)}` : errText(e));
      return;
    }
    try {
      setPending(null);
      setCopySrc(null);
      setCompare(null);
      bump();
      if (!editing && draft && purchase && (draft.suggest ?? "off") === "off") {
        const rows = itemMapRows(draft.seller_tax_code, lines);
        if (rows.length) void api.post("/gdt/item-map", { rows }).catch(() => null);
      }
      await load(t.voucher_id);
      toast(`${purchase ? "Chứng từ mua hàng" : "Chứng từ bán hàng"} ${t.voucher_no ?? ""}: đã ghi sổ`);
      if (t.link_notes?.length) toast(t.link_notes.join(" "), "info");
      if (t.warnings?.length) toast(t.warnings.map((w) => w.message).join(" "), "info");
    } finally {
      setBusy(false);
    }
  }

  const saveRef = useRef(save);
  saveRef.current = save;

  async function unpost() {
    if (!view) return;
    const reason = await askReason("Bỏ ghi", `Bỏ ghi chứng từ ${view.voucher_no}: chứng từ ra khỏi sổ, báo cáo, bảng kê; phiếu kho kèm theo được bỏ. Chứng từ ở lại danh sách để sửa và ghi lại, giữ số.${issuedWarn(view)} Nhập lý do:`, { ok: "Bỏ ghi" });
    if (!reason) return;
    setBusy(true);
    setErr("");
    try {
      await api.post(`/trade/documents/${view.voucher_id}/unpost`, { reason });
      bump();
      toast(`Đã bỏ ghi ${view.voucher_no}.`);
      await load(view.voucher_id);
    } catch (e) {
      setErr(errText(e));
    } finally {
      setBusy(false);
    }
  }
  async function repost() {
    if (!view) return;
    setBusy(true);
    setErr("");
    try {
      await api.post(`/trade/documents/${view.voucher_id}/post`);
      bump();
      toast(`Đã ghi sổ lại ${view.voucher_no}.`);
      await load(view.voucher_id);
    } catch (e) {
      setErr(errText(e));
    } finally {
      setBusy(false);
    }
  }

  async function cancel() {
    if (!view) return;
    const month = view.date.length >= 7 ? `${view.date.slice(5, 7)}/${view.date.slice(0, 4)}` : view.date;
    const reason = await askCancelReason(`Hủy chứng từ ${view.voucher_no}?`,
      `Chứng từ ngày ${dmy(view.date)}, ${moneyZ(view.gross_amount)} đồng, sẽ ra khỏi danh sách, sổ và báo cáo tháng ${month}; phiếu kho kèm theo được bỏ. Nội dung còn trong nhật ký.${issuedWarn(view)}`);
    if (!reason) return;
    setBusy(true);
    try {
      await api.post(`/trade/documents/${view.voucher_id}/cancel`, { reason });
      bump();
      toast(cancelledToast(view.voucher_no));
      openTrade(null);
    } catch (e) {
      setErr(errText(e));
    } finally {
      setBusy(false);
    }
  }

  const applyDiscount = (total: number, basis: "value" | "qty"): string | null => {
    const r = allocateDiscount(lines.map((l) => ({ amount: l.amount || 0, qty: l.item ? qtyNum(l.qty) * (l.cf || 1) : 0 })), total, basis);
    if (typeof r === "string") return r;
    setLines((ls) => ls.map((l, i) => ({ ...l, disc: r[i] ?? 0, vatAmt: null })));
    setDirty(true);
    return null;
  };

  async function printReceipt() {
    if (!view) return;
    const w = openPrintWindow();
    if (!w) { setErr("Trình duyệt chặn cửa sổ in. Cho phép cửa sổ bật lên rồi bấm lại."); return; }
    try {
      const x = await api.get<TradeIn>(`/trade/documents/${view.voucher_id}/input`);
      const keys = [...new Set(x.lines.filter((l) => l.item && l.warehouse && l.mode !== "direct").map((l) => `${l.item}|${l.warehouse}`))];
      const cards = await Promise.all(keys.map((k) => { const [item, warehouse] = k.split("|"); return api.get<StockCardLine[]>("/stock/card", { item, warehouse }); }));
      const moves = cards.flat().filter((m) => m.voucher_id === view.voucher_id && m.kind === "receipt" && !m.adjust_of);
      const pname = p?.name ?? view.partner;
      const invNo = x.invoice?.number ?? view.invoice_no;
      const ref = (x.reference ?? "").trim() || (invNo ? `hóa đơn số ${invNo} ngày ${dmy(x.invoice?.date ?? view.date)}` : "");
      writePrint(w, `Phiếu nhập kho ${view.voucher_no}`, stockSlipHtml({
        kind: "receipt", no: view.voucher_no, date: view.date, memo: x.memo,
        warehouse: [...new Set(moves.map((m) => m.warehouse))].join(", "),
        person: (x.deliverer ?? "").trim() || pname,
        ref: ref ? `${ref} của ${pname}` : "",
        attachments: (x.attachments ?? "").trim(),
        counter: SETTLE_ACC[view.settlement] ?? "331",
        inventory: [...new Set(moves.map((m) => m.inventory_account ?? ""))].filter(Boolean).join(", "),
        lines: moves.map((m) => ({ code: m.item, name: itemOf(m.item)?.name ?? m.item, unit: itemOf(m.item)?.unit ?? "", qty: m.qty, amount: m.amount })),
      }, printUnitOf(printHeader)));
    } catch (e) {
      w.close();
      setErr(errText(e));
    }
  }

  async function printIssue() {
    if (!view) return;
    const w = openPrintWindow();
    if (!w) { setErr("Trình duyệt chặn cửa sổ in. Cho phép cửa sổ bật lên rồi bấm lại."); return; }
    try {
      const x = await api.get<TradeIn>(`/trade/documents/${view.voucher_id}/input`);
      const keys = [...new Set(x.lines.filter((l) => l.item && l.warehouse).map((l) => `${l.item}|${l.warehouse}`))];
      const cards = await Promise.all(keys.map((k) => { const [item, warehouse] = k.split("|"); return api.get<StockCardLine[]>("/stock/card", { item, warehouse }); }));
      const moves = cards.flat().filter((m) => m.voucher_id === view.voucher_id && m.kind === "issue");
      if (!moves.length) throw new Error("Chứng từ này không xuất kho mặt hàng nào.");
      const pname = p?.name ?? view.partner;
      const invNo = x.invoice?.number ?? view.invoice_no;
      const cogs = [...new Set(x.lines.map((l) => l.cogs_account ?? itemOf(l.item ?? "")?.cogs_account ?? ""))].filter(Boolean);
      writePrint(w, `Phiếu xuất kho ${view.voucher_no}`, stockSlipHtml({
        kind: "issue", no: view.voucher_no, date: view.date, memo: x.memo || `Xuất bán cho ${pname}`,
        warehouse: [...new Set(moves.map((m) => m.warehouse))].join(", "),
        person: pname, department: p?.address ?? "",
        ref: (x.reference ?? "").trim() || (invNo ? `hóa đơn số ${invNo} ngày ${dmy(x.invoice?.date ?? view.date)}` : ""),
        attachments: (x.attachments ?? "").trim(),
        counter: cogs.join(", ") || "632",
        inventory: [...new Set(moves.map((m) => m.inventory_account ?? ""))].filter(Boolean).join(", "),
        lines: moves.map((m) => ({ code: m.item, name: itemOf(m.item)?.name ?? m.item, unit: itemOf(m.item)?.unit ?? "", qty: m.qty.replace(/^-/, ""), amount: m.amount == null ? null : Math.abs(m.amount) })),
      }, printUnitOf(printHeader)));
    } catch (e) {
      w.close();
      setErr(errText(e));
    }
  }

  const whatName = view ? `${title} ${view.voucher_no}` : `Chứng từ ${purchase ? "mua" : "bán"} hàng mới`;
  const close = async () => {
    if (M) { await M.leaveForm({ what: whatName, dirty: !readOnly && dirty, leave: () => openTrade(null) }); return; }
    if (!readOnly && dirty && !(await askConfirm("Đóng chứng từ", view ? "Phần vừa sửa chưa được cất. Bỏ phần sửa và quay về xem chứng từ?" : "Dữ liệu chưa được cất. Vẫn đóng?", { ok: view ? "Bỏ thay đổi" : "Đóng, bỏ thay đổi", danger: true }))) return;
    if (!readOnly && dirty && view) { setErr(""); setDirty(false); void load(view.voucher_id); return; }
    openTrade(null);
  };
  const isTop = useEscape(() => { void close(); });
  useLeaveGuard(!readOnly && dirty);
  useEffect(() => { flagErrorRow(err); }, [err]);
  const { setGuard, company: coName } = useApp();
  const unsavedRef = useRef(false);
  unsavedRef.current = !readOnly && dirty;
  useEffect(() => setGuard("trade", () => unsavedRef.current), [setGuard]);
  const pane = usePane();
  useEffect(() => { pane?.setDirty(!readOnly && dirty); }, [pane, readOnly, dirty]);
  const tvid = view?.voucher_id, tvno = view?.voucher_no;
  useEffect(() => { if (tvid) pane?.identify(tvid, `${tvno} · ${title}`); }, [pane, tvid, tvno, title]);
  useDocTitle(`${view?.voucher_no ?? (no || "Chứng từ mới")} · ${title} · ${coName}`);

  useEffect(() => {
    const k = (e: KeyboardEvent) => {
      if (!isTop()) return;
      if (!readOnly && e.ctrlKey && e.key === "Enter") { e.preventDefault(); (document.activeElement as HTMLElement | null)?.blur?.(); setTimeout(() => void saveRef.current(), 0); }
      else if (!readOnly && e.ctrlKey && e.key.toLowerCase() === "s") { e.preventDefault(); toast("Chứng từ mua, bán ghi sổ ngay khi cất. Bấm Ctrl+Enter hoặc nút Cất và ghi sổ.", "info"); }
      else if (e.ctrlKey && !e.shiftKey && e.key.toLowerCase() === "s") e.preventDefault();
      else if (!readOnly && e.ctrlKey && e.key === "Insert") { e.preventDefault(); addLine(); }
    };
    window.addEventListener("keydown", k);
    return () => window.removeEventListener("keydown", k);
  });

  const viewRows = readOnly && viewIn ? readRows() : [];
  const viewDuty = viewRows.some((x) => x.duties.nk || x.duties.cbpg || x.duties.ttdb || x.duties.bvmt || x.duties.nkVat);
  const accCode = (id: string) => accById.get(id)?.code ?? id;
  useEffect(() => {
    if (target.id || view || noTouched) return;
    let live = true;
    api.get<{ voucher_no: string }>("/vouchers/next-no", { type: "PKT", date }).then((r) => live && setNo(r.voucher_no), () => live && setNo(""));
    return () => { live = false; };
  }, [target.id, view, noTouched, date]);

  const renumDlg = renum && view && posting && (
        <RenumberDialog id={view.voucher_id} current={view.voucher_no} version={posting.voucher.version} posted
          onClose={() => setRenum(false)}
          onDone={(v) => { const old = view.voucher_no; setRenum(false); bump(); void load(view.voucher_id); toast(`Đã đổi số chứng từ ${old} thành ${v.voucher.voucher_no}.`); }} />
      );
  const renumBtn = readOnly && view?.active && posting?.allowed_actions.includes("renumber") && <button className="btn small" title="Đổi số chứng từ đã ghi sổ (cần lý do; kỳ phải còn mở)" onClick={() => setRenum(true)}>Sửa số</button>;
  const badge = view && <span className={"badge " + (view.active ? "posted" : view.status === "draft" ? "unposted" : "cancelled")}>{view.active ? "Đã ghi sổ" : view.status === "draft" ? "Bỏ ghi" : "Đã hủy"}</span>;
  const notices = (
    <>
          <LoadErr what="danh mục tài khoản, đối tượng" error={catalogError} onRetry={() => void reloadCatalog()} />
          <LoadErr what="danh mục hàng, kho" error={stockError} onRetry={reloadStock} />
          {view?.status === "draft" && !editing && <div className="alert warn">Đã bỏ ghi: chứng từ không trên sổ, báo cáo, bảng kê và chưa có phiếu kho. Bấm Sửa để sửa rồi cất (cất là ghi sổ lại), hoặc Ghi sổ để ghi lại như cũ.</div>}
          {copySrc && <div className="alert info">Sao chép từ <button type="button" className="linkbtn" onClick={() => openTrade({ kind: target.kind, id: copySrc.id })}>{copySrc.no}</button>. Chưa lưu: bấm Cất mới có chứng từ và số mới.</div>}
          {copySrc?.notes.map((n) => <div key={n} className="alert warn">{n}</div>)}
          {history && view && <HistoryDialog id={view.voucher_id} no={view.voucher_no} onClose={() => setHistory(false)} />}
          {draft && !view && (
            <div className="alert warn">
              Lập từ hóa đơn điện tử {draft.series} số {draft.number} của {draft.partner_name || draft.seller_tax_code}
              {draft.total_gross != null && <> (tổng thanh toán {moneyZ(draft.total_gross)})</>}. Xem lại mã hàng, kho và tài khoản rồi mới cất.
              {!draft.partner && <> Chưa có nhà cung cấp mã số thuế {draft.partner_tax_code || draft.seller_tax_code} trong danh mục, cần thêm trước.</>}
              {draft.warnings.map((w, i) => <div key={i}>{w}</div>)}
            </div>
          )}
          {purchase && !readOnly && <SuggestRelated a={sug.answer} />}
          {purchase && readOnly && (view?.unseen_cells ?? 0) > 0 && (
            <div className="sugbar" role="status">
              <span className="sugcount">VAB điền sẵn, còn {view!.unseen_cells} ô chưa ai xem{savedMarks ? `: ${savedMarks}` : ""}</span>
              <button type="button" className="btn small" disabled={busy} onClick={() => void seeSaved()} title="Ghi nhận đã xem, không ghi lại phiếu; các ô này được tính làm căn cứ cho lần sau">Đã xem cả phiếu</button>
            </div>
          )}
    </>
  );
  const barKind = (
    <>
            {purchase && (
              <label className="chk">Loại
                <select aria-label="Loại chứng từ" className={docFill?.state === "new" ? "vabfill" : undefined} title={docFill?.state === "new" ? "VAB chọn theo cách ghi thống nhất của các lần trước" : undefined} value={docType} disabled={readOnly} onChange={(e) => changeDocType(e.target.value)}>
                  {!docType && <option value="">Chứng từ mua hàng (kiểu cũ, mỗi dòng tự chọn cách ghi)</option>}
                  {DOC_TYPES.map(([v, l]) => <option key={v} value={v}>{l}</option>)}
                </select>
              </label>
            )}
            {typed && !imp && (
              <label className="chk">Hóa đơn
                <select aria-label="Hình thức hóa đơn" value={invMode} disabled={readOnly} onChange={(e) => changeInvMode(e.target.value)}>
                  {INV_MODES.map(([v, l]) => <option key={v} value={v}>{l}</option>)}
                </select>
              </label>
            )}
    </>
  );
  const barPay = (
    <label className="chk">Thanh toán
                <select aria-label="Thanh toán" value={payShown} disabled={readOnly} onChange={(e) => changePay(e.target.value)}>
                  <option value="credit">Chưa thanh toán (nợ TK 331)</option>
                  {PAY_METHODS.map(([v, l]) => <option key={v} value={v}>Trả ngay: {l.toLowerCase()}{v === "cash" ? " (TK 111)" : " (TK 112)"}</option>)}
                </select>
              </label>
  );
  const barRest = (
    <>
            {!readOnly && settle !== "credit" && (
              <span className="chk" title="Bỏ trống thì lõi VAB ghi vào TK 111 hoặc 112">
                TK tiền <Picker items={cashPick} value={settleAcc} onChange={(v) => { setSettleAcc(v); setDirty(true); }} placeholder={settle === "bank" ? "112" : "111"} width={110} warn={cellWarn(found, 0, ["settle"], "")} />
              </span>
            )}
            {!readOnly && settle === "credit" && (
              <span className="chk" title={`Bỏ trống: tài khoản thuộc ${debtBase} của ${purchase ? "nhà cung cấp" : "khách hàng"}. Chọn 141, 138, 338… khi khoản này không phải công nợ của ${purchase ? "nhà cung cấp" : "khách hàng"}.`}>
                TK công nợ <Picker label="TK công nợ" items={debtPick} value={settleAcc} onChange={(v) => { setSettleAcc(v); setSettleObj(""); setDirty(true); }} placeholder={debtBase} width={110} warn={cellWarn(found, 0, ["settle"], "")} />
                {otherDebt && <Picker label="Đối tượng công nợ" items={objPick} value={settleObj} onChange={(v) => { setSettleObj(v); setDirty(true); }} placeholder="Đối tượng" width={140} />}
              </span>
            )}
            {view && readOnly && view.settlement_account && <span className="muted small">TK {view.settlement_account}</span>}
            {view && readOnly && settle === "credit" && <DueDateBox id={view.voucher_id} />}
            {imp && <span className="muted small" title="Thuế GTGT hàng nhập khẩu kê khai theo tờ khai hải quan">GTGT theo tờ khai</span>}
            {svcType && !readOnly && !editing && (
              <label className="chk" title="Dịch vụ (vận chuyển, bốc xếp, phí hải quan…) tính vào giá trị hàng đã mua: phân bổ vào các chứng từ mua hàng">
                <input type="checkbox" checked={isCost} onChange={(e) => setIsCost(e.target.checked)} /> Là chi phí mua hàng
              </label>
            )}
            {!readOnly && purchase && !typed && <label className="chk" title="Thuế nhập khẩu, thuế GTGT hàng nhập khẩu theo tờ khai hải quan"><input type="checkbox" checked={hasCustoms} onChange={(e) => { setHasCustoms(e.target.checked); if (e.target.checked) setTab("import"); setDirty(true); }} /> Hàng nhập khẩu</label>}
            {!readOnly && !typed && <label className="chk"><input type="checkbox" checked={hasInv} onChange={(e) => { setHasInv(e.target.checked); setDirty(true); }} /> {purchase ? "Nhận kèm hóa đơn" : "Lập kèm hóa đơn"}</label>}
    </>
  );
  const ctl = {
    partner: readOnly ? <input readOnly value={partner} className="u-w-140" /> : <Picker label={purchase ? "Nhà cung cấp" : "Khách hàng"} items={partnerItems} value={partner} onChange={(v) => { setPartner(v); setDirty(true); }} placeholder="Gõ mã hoặc tên" width={140} autoFocus />,
    name: <input className="grow" readOnly tabIndex={-1} value={p?.name ?? ""} placeholder="Tên" />,
    debt: purchase && partner && <button type="button" className="btn small" title="Số dư TK 331 và các chứng từ còn nợ của nhà cung cấp đến ngày chứng từ" onClick={() => setDebtBox(true)}>Công nợ NCC</button> || (!purchase && partner && <button type="button" className="btn small" title="Số dư TK 131 và các hóa đơn còn nợ của khách hàng đến ngày chứng từ" onClick={() => setDebtBox(true)}>Công nợ khách hàng</button>),
    address: <input className="grow" readOnly aria-label="Địa chỉ" title={p?.address ?? ""} tabIndex={-1} value={p?.address ?? ""} />,
    tax: <input className="taxcode" readOnly aria-label="Mã số thuế" tabIndex={-1} value={p?.tax_code ?? ""} />,
    memo: <input className="grow" value={memo} readOnly={readOnly} onChange={(e) => { setMemo(e.target.value); setDirty(true); }} placeholder={purchase ? "Ví dụ: Mua hàng của Công ty B" : "Ví dụ: Bán hàng cho Công ty A"} />,
    moreBtn: <button type="button" className="linkbtn" aria-expanded={more} onClick={() => setMore(!more)}>{more ? "Thu gọn" : readOnly ? "Xem" : "Thêm"} người giao, NV mua, kèm theo, tham chiếu{!more && moreCount ? ` (đã nhập ${moreCount})` : ""}</button>,
    deliverer: <input className="grow" aria-label="Người giao hàng" value={deliverer} readOnly={readOnly} onChange={(e) => { setDeliverer(e.target.value); setDirty(true); }} />,
    buyer: readOnly ? <input readOnly value={view?.buyer_name ? `${buyer} ${view.buyer_name}` : buyer} className="u-w-260" /> : <Picker label="NV mua hàng" items={staffPick} value={buyer} onChange={(v) => { setBuyer(v); setDirty(true); }} placeholder="Mã nhân viên" width={170} />,
    attachments: <input aria-label="Kèm theo" className="u-w-170" value={attachments} readOnly={readOnly} placeholder="Số chứng từ gốc" onChange={(e) => { setAttachments(e.target.value); setDirty(true); }} />,
    reference: <input aria-label="Tham chiếu" className="grow" value={reference} readOnly={readOnly} placeholder="Phiếu giao hàng, hợp đồng" onChange={(e) => { setReference(e.target.value); setDirty(true); }} />,
    date: <DateInput value={date} readOnly={readOnly} onChange={(e) => { if (inv.date === date) setInv({ ...inv, date: e.target.value }); setDate(e.target.value); setDirty(true); }} />,
    no: (<input id="tf-no" aria-label="Số chứng từ" className="grow" value={no} maxLength={20} readOnly={readOnly} placeholder="(số tự động)"
                title={readOnly ? undefined : "Gõ đè để đặt số tay; để nguyên là số kế tiếp theo quy tắc đánh số"}
                onChange={(e) => { setNo(e.target.value); setNoTouched(true); setDirty(true); }} />),
    invRead: <input readOnly style={{ minWidth: 240 }} value={view?.invoice_late ? `Hóa đơn nhận sau: số ${view.invoice_no}${view.invoice_receipt_no ? ` (${view.invoice_receipt_no})` : ""}` : view?.invoice_no || (view?.invoice_mode === "none" ? "Không có hóa đơn" : view?.doc_type?.startsWith("import") ? "Theo tờ khai hải quan" : "Không kèm hóa đơn")} />,
    invForm: <input aria-label="Mẫu số hóa đơn" title="Mẫu số" className="u-w-36" value={inv.form_no} onChange={(e) => { setInv({ ...inv, form_no: e.target.value }); setDirty(true); }} />,
    invSeries: <input aria-label="Ký hiệu hóa đơn" title="Ký hiệu" className="u-w-92" value={inv.series} placeholder="C26TAA" onChange={(e) => { setInv({ ...inv, series: e.target.value }); setDirty(true); }} />,
    invNo: <input className="grow" aria-label="Số hóa đơn" title="Số hóa đơn" value={inv.number} placeholder="0000123" onChange={(e) => { setInv({ ...inv, number: e.target.value }); setDirty(true); }} />,
    invDate: <DateInput value={inv.date} onChange={(e) => { setInv({ ...inv, date: e.target.value }); setDirty(true); }} />,
    customsNo: <input aria-label="Số tờ khai hải quan" className="u-w-130" value={customs.number} placeholder="Số tờ khai" onChange={(e) => { setCustoms({ ...customs, number: e.target.value }); setDirty(true); }} />,
    customsDate: <DateInput value={customs.date} onChange={(e) => { setCustoms({ ...customs, date: e.target.value }); setDirty(true); }} />,
    customsRate: <input aria-label="Tỷ giá hải quan" className="num u-w-130" value={customsRate} placeholder={cur ? "Theo tờ khai" : "Chứng từ VND"} onChange={(e) => { setCustomsRate(e.target.value); setDirty(true); }} title="Tỷ giá trên tờ khai; dùng để tính giá tính thuế nhập khẩu từ nguyên tệ" />,
    payRead: <input readOnly value={payMethodName(view?.payment_method, view?.settlement)} className="u-w-170" />,
    curRead: <input readOnly value={cur} className="u-w-80" />,
    cur: (<select aria-label="Loại tiền" value={cur} onChange={(e) => { setCur(e.target.value); setRateTouched(false); setDirty(true); }}>
                    <option value="">VND</option>
                    {curs.filter((c) => c.active && c.code !== "VND").map((c) => <option key={c.code} value={c.code}>{c.code}</option>)}
                  </select>),
    rate: cur && <input className="num u-w-110 m-rate" value={rate} onChange={(e) => { setRate(e.target.value); setRateTouched(true); setDirty(true); }} title={tableRate ? `Bảng tỷ giá: ${rateText(tableRate)}` : "Chưa có tỷ giá trong bảng"} />,
    fxDong: settle !== "credit"
      ? <label className="radio"><input type="checkbox" checked={cashDong} disabled={readOnly} onChange={(e) => { setCashDong(e.target.checked); setDirty(true); }} /> {purchase ? "Trả" : "Thu"} bằng tiền đồng</label>
      : <span className="muted small">Có khoản trả trước thì phần cấn trừ ghi theo tỷ giá sổ của khoản đó; số hóa đơn và thuế giữ tỷ giá hóa đơn.</span>,
    rateReason: <input className="grow" value={rateReason} onChange={(e) => { setRateReason(e.target.value); setDirty(true); }} placeholder="Tỷ giá ngân hàng thực tế khác bảng tỷ giá" />,
  };
  const suggestBar = purchase && !readOnly && (
            <SuggestBar s={sug.on ? sug : undefined} count={marks} inv={hasInv ? totalsOf(lines) : null} onSeeAll={seeEverything} onDrop={dropAll}
              now={{ net: lines.reduce((a, l) => a + (l.seller ? l.amount || 0 : 0), 0), disc: lines.reduce((a, l) => a + (l.seller ? l.disc || 0 : 0), 0), vat: lines.reduce((a, l) => a + (l.seller ? lineVat(l) : 0), 0) }} saved={!!view} />
          );
  const costPart = (
    <>
              {purchase && (imp ? stockType : !typed && hasCustoms) && (
                <PreCosts rows={pre} onChange={changePre} partners={partnerItems} curs={foreignOn ? curs.filter((c) => c.active && c.code !== "VND") : []} rates={preRates} date={date} minorOf={minorOf} />
              )}
              {purchase && (!typed || stockType) && (
                <div className="u-mt-12">
                  <div className="vsection">Chi phí mua hàng phân bổ vào giá nhập kho</div>
                  {costs.length > 0 && (
                    <div className="gridwrap">
                      <table className="grid edit">
                        <thead><tr><th>Diễn giải</th><th className="u-w-144 u-ta-right">Số tiền</th><th className="u-w-160" title="Bỏ trống: chính nhà cung cấp của chứng từ">Nhà cung cấp</th><th className="u-w-110" title="Bỏ trống: 331 của nhà cung cấp chi phí. Chọn 111, 112, 141… khi khoản này trả bằng nguồn khác">TK Có</th><th className="u-w-120">Phân bổ theo</th><th className="u-w-90">Ký hiệu HĐ</th><th className="u-w-100">Số HĐ</th><th className="u-w-130">Ngày HĐ</th><th className="u-w-80">% thuế</th><th className="u-w-110 u-ta-right">Tiền thuế</th><th className="u-w-32" /></tr></thead>
                        <tbody>
                          {costs.map((c) => (
                            <tr key={c.k} data-k={c.k}>
                              <td><input value={c.desc} placeholder="Vận chuyển, bốc xếp, bảo hiểm" onChange={(e) => setCost(c.k, { desc: e.target.value })} /></td>
                              <td data-c="amount"><MoneyInput className="num" value={c.amount} onValue={(n) => setCost(c.k, { amount: n })} /></td>
                              <td>{cur ? <span className="muted small">Nhà cung cấp chứng từ</span> : <Picker label="Chi phí mua hàng, nhà cung cấp" items={partnerItems} value={c.partner} onChange={(v) => setCost(c.k, { partner: v })} placeholder={partner || "NCC"} />}</td>
                              <td>{cur ? <span className="muted small">331</span> : <Picker label="Chi phí mua hàng, TK Có" items={costAccPick} value={c.acc} onChange={(v) => setCost(c.k, { acc: v })} placeholder="331" warn={c.acc ? "" : cellWarn(found, 0, ["cost"], "")} />}</td>
                              <td><select value={c.alloc} onChange={(e) => setCost(c.k, { alloc: e.target.value as Cost["alloc"] })}><option value="value">Giá trị</option><option value="qty">Số lượng</option></select></td>
                              <td data-c="series"><input value={c.series} placeholder="C26TAA" onChange={(e) => setCost(c.k, { series: e.target.value })} /></td>
                              <td><input value={c.number} placeholder="Không có HĐ" onChange={(e) => setCost(c.k, { number: e.target.value })} /></td>
                              <td><DateInput value={c.date} onChange={(e) => setCost(c.k, { date: e.target.value })} /></td>
                              <td>{c.number.trim() ? <select value={c.vat} onChange={(e) => setCost(c.k, { vat: e.target.value })}><VatOptions rates={ratesOn(c.date)} value={c.vat} /></select> : <span className="muted small">—</span>}</td>
                              <td>{c.number.trim() ? <MoneyInput className="num" zero value={costVat(c)} onValue={(n) => setCost(c.k, { vatAmt: n })} /> : <span className="muted small">—</span>}</td>
                              <td className="center"><button className="iconbtn small" aria-label="Xóa chi phí" title="Xóa chi phí" onClick={() => { setCosts((cs) => cs.filter((x) => x.k !== c.k)); setDirty(true); }}><Icon name="trash" size={15} /></button></td>
                            </tr>
                          ))}
                        </tbody>
                      </table>
                    </div>
                  )}
                  <div className="gridbtns">
                    <button className="btn" onClick={addCost}><Icon name="plus" size={15} /> Thêm chi phí</button>
                    <span className="muted small">Ghi Nợ TK kho của từng dòng hàng, Có 331 của nhà cung cấp chi phí hoặc TK Có đã chọn. Có hóa đơn thì thuế vào 1331.{cur ? " Chứng từ ngoại tệ chỉ nhận chi phí của chính nhà cung cấp này; trả bên khác thì ghi ở Phí trước thông quan hoặc lập Chi phí mua hàng riêng." : ""}</span>
                  </div>
                </div>
              )}
    </>
  );
  const panes = (m: Mark) => (
    <>
              {tab === "acc" && (
                <div className="gridwrap vgrid" data-tab="acc">
                  <TradeAccounts purchase={purchase} hasInv={hasInv} itemOf={itemOf} stockPick={stockAccPick} accPick={accPick} cogsPick={cogsPick} vatPick={vatPick}
                    lines={lines.map((l) => ({ ...l, direct: typed ? directType : l.direct, transit: l.transit && (!typed || stockType) }))}
                    accOf={(l) => lineAccount(l.account, purchase, l.direct, !!l.item, defAcc, isLeaf)} onLine={(k, x) => setLine(k, x)}
                    modes={modes} findings={found} onFindings={setFound} noOf={noOf} warnOf={accWarn}
                    path={savePath.path} method={savePath.method} body={build(true)} />
                </div>
              )}
              {purchase && (
                <div className="gridwrap vgrid" data-tab="import" style={tab === "import" ? undefined : { display: "none" }}>
                  <table className="grid edit pin2">
                    <thead><tr><th className="center u-w-32">#</th><th className="u-w-110">Mã hàng</th><th>Diễn giải</th>
                      <th className="u-w-120 u-ta-right">Giá trị hàng</th>
                      <th className="u-w-120 u-ta-right" title="Nguyên tệ nhân tỷ giá hải quan khi có, nếu không là giá trị hàng; cộng phần phí trước thông quan chia cho dòng">Giá tính thuế NK</th>
                      <th className="u-w-70" title="Nhập % để tính tiền thuế NK">% NK</th>
                      <th className="u-w-134 u-ta-right">Thuế NK</th><th className="u-w-134 u-ta-right">Thuế CBPG</th><th className="u-w-120" title="TK chi tiết thuộc 333 kế toán dùng cho thuế chống bán phá giá; bỏ trống là 3339">TK thuế CBPG</th><th className="u-w-134 u-ta-right">Thuế TTĐB</th><th className="u-w-134 u-ta-right">Thuế BVMT</th>
                      {hasCustoms && <th className="u-w-90">% GTGT NK</th>}{hasCustoms && <th className="u-w-134 u-ta-right">Tiền GTGT NK</th>}
                    </tr></thead>
                    <tbody>
                      {lines.map((l, i) => (
                        <tr key={l.k} data-k={l.k}>
                          <td className="center muted">{i + 1}</td>
                          <td className="muted">{l.item || "—"}</td>
                          <td className="muted"><CellText>{l.desc || itemOf(l.item)?.name || ""}</CellText></td>
                          <td className="muted u-ta-right">{moneyZ(base(l))}</td>
                          <td className="muted u-ta-right">{moneyZ(nkBase(l))}</td>
                          <td><input className="num" aria-label={`% thuế NK dòng ${i + 1}`} value={l.nkPct} onChange={(e) => { const pc = parseDec(e.target.value); setLine(l.k, { nkPct: e.target.value, ...(e.target.value.trim() ? { nk: Math.round((nkBase(l) * pc) / 100) } : {}) }); }} /></td>
                          <td><MoneyInput className="num" aria-label={`Thuế NK dòng ${i + 1}`} value={l.nk} onValue={(n) => setLine(l.k, { nk: n, nkPct: "" })} /></td>
                          <td data-c="cbpg"><MoneyInput className="num" aria-label={`Thuế chống bán phá giá dòng ${i + 1}`} value={l.cbpg} onValue={(n) => setLine(l.k, { cbpg: n })} /></td>
                          <td data-c="cbpgAcc"><Picker label={`Dòng ${i + 1}, TK thuế CBPG`} items={taxAccPick} value={l.cbpgAcc} onChange={(v) => { cbpgRemember(v); setLine(l.k, { cbpgAcc: v }); }} placeholder="3339" warn={cellWarn(found, noOf(l.k), ["duty"], l.cbpgAcc)} /></td>
                          <td><MoneyInput className="num" value={l.ttdb} onValue={(n) => setLine(l.k, { ttdb: n })} /></td>
                          <td><MoneyInput className="num" value={l.bvmt} onValue={(n) => setLine(l.k, { bvmt: n })} /></td>
                          {hasCustoms && <td><select value={l.nkVat} onChange={(e) => setLine(l.k, { nkVat: e.target.value })}><option value="">—</option><VatOptions rates={ratesOn(customs.date)} value={l.nkVat} /></select></td>}
                          {hasCustoms && <td>{l.nkVat ? <MoneyInput className={"num" + (l.nkVatAmt !== null && l.nkVatAmt !== calcNkVat(l) ? " edited" : "")} zero value={nkVatOf(l)} onValue={(n) => setLine(l.k, { nkVatAmt: n })} /> : <span className="muted small">—</span>}</td>}
                        </tr>
                      ))}
                    </tbody>
                  </table>
                  <div className="muted small u-p-8">Thuế nhập khẩu, chống bán phá giá, TTĐB, BVMT cộng vào giá nhập kho hoặc chi phí (Có 3333, TK thuế CBPG đã chọn hoặc 3339, 3332, 33381). Thuế GTGT hàng nhập khẩu tính trên giá trị hàng cộng phí trước thông quan và các thuế đó, ghi Nợ 1331, Có 33312, vào bảng kê đầu vào theo tờ khai.</div>
                </div>
              )}
              {(!typed || stockType) && (
                <div className="gridwrap vgrid" data-tab="lots" style={tab === "lots" ? undefined : { display: "none" }}>
                  <LotTab purchase={purchase} date={date} lines={lines} nameOf={(c) => itemOf(c)?.name ?? ""} tracked={lotTracked} num={qtyNum} show={(n) => qtyShow(String(n))} newKey={uid}
                    onLine={(k, x) => setLine(k, x)} onLines={(ls) => { setLines(ls); setDirty(true); }} />
                </div>
              )}
                <div className="gridwrap vgrid" data-tab="stats" style={tab === "stats" ? undefined : { display: "none" }}>
                  <table className="grid edit pin2">
                    <thead><tr><th className="center u-w-32">#</th><th className="u-w-110">Mã hàng</th><th>Diễn giải</th>
                      {DIM_COLS.map(([, , label]) => <th key={label} className="u-w-140">{label}</th>)}
                      {!purchase && <th className="u-w-120" title="Chỉ cần khi mặt hàng tồn ở nhiều TK kho">TK kho xuất</th>}
                      {purchase && <th className="center u-w-90" title="Chi phí không được trừ khi tính thuế TNDN (đưa vào 03/TNDN)">CP không hợp lý</th>}
                    </tr></thead>
                    <tbody>
                      {lines.map((l, i) => (
                        <tr key={l.k} data-k={l.k}>
                          <td className="center muted">{i + 1}</td>
                          <td className="muted">{l.item || "—"}</td>
                          <td className="muted"><CellText>{l.desc || itemOf(l.item)?.name || ""}</CellText></td>
                          {DIM_COLS.map(([key, kind, label]) => (
                            <td key={kind} className={l.fill?.[kind as "department"]?.state === "new" ? "vabfill" : undefined}><Picker label={`Dòng ${i + 1}, ${label}`} items={dimPick(kind)} value={String(l[key] ?? "")} onChange={(v) => setLine(l.k, { [key]: v } as Partial<Line>)} placeholder="—" /></td>
                          ))}
                          {!purchase && <td>{l.item ? <Picker label={`Dòng ${i + 1}, TK kho xuất`} items={stockAccPick} value={l.stockAcc} onChange={(v) => setLine(l.k, { stockAcc: v })} placeholder={itemOf(l.item)?.inventory_account ?? "156"} /> : <span className="muted small">—</span>}</td>}
                          {purchase && <td className="center"><input type="checkbox" aria-label={`CP không hợp lý dòng ${i + 1}`} checked={l.cpk} onChange={(e) => setLine(l.k, { cpk: e.target.checked })} /></td>}
                        </tr>
                      ))}
                    </tbody>
                  </table>
                  {!dims.length && <div className="muted small u-p-8">Chưa có giá trị chiều phân tích nào. Thêm ở Danh mục, Chiều phân tích.</div>}
                </div>
              <div className="gridwrap vgrid" data-tab="money" style={tab === "money" || (tab === "import" && !purchase) ? undefined : { display: "none" }}>
                <table className="grid edit pin2">
                  <thead>
                    <tr>
                      <th className="center u-w-32">#</th>
                      <th className="u-w-110">Mã hàng</th>
                      <th>{svcType ? "Tên dịch vụ, diễn giải" : "Tên hàng, diễn giải"}</th>
                      <th className="u-w-90">Kho</th>
                      {purchase && <th className="u-w-110" title="Nhập kho: TK kho của mặt hàng. Dịch vụ, dùng ngay: TK chi phí. Chữ mờ là tài khoản mặc định, bấm vào để đổi">TK Nợ</th>}
                      {purchase && <th className="u-w-92" title="Một chứng từ mua dùng chung một TK Có: đổi ở dòng nào thì cả chứng từ đổi theo. Chọn 111, 112 là trả tiền ngay">TK Có</th>}
                      {dedCol && <th className="center u-w-60" title="Thuế GTGT đầu vào không được khấu trừ: cộng vào TK Nợ của dòng, hoặc ghi vào TK thuế chọn ở thẻ Hạch toán">Không KT</th>}
                      <th className="u-w-70">ĐVT</th>
                      <th style={{ width: 76, textAlign: "right" }}>Số lượng</th>
                      <th className="u-w-110 u-ta-right">Đơn giá</th>
                      {cur && <th className="u-w-110 u-ta-right">Nguyên tệ {cur}</th>}
                      <th className="u-w-144 u-ta-right">Thành tiền</th>
                      {ext && <th className="u-w-110 u-ta-right" title="Chiết khấu thương mại trên hóa đơn; số ghi sổ và giá tính thuế là thành tiền trừ chiết khấu">Chiết khấu</th>}
                      {!purchase ? <th className="u-w-110">TK doanh thu</th> : wayCol && <th className="u-w-120" title="Nhập kho, hàng mua đang đi đường (TK 151), hoặc dùng ngay không qua kho">Cách ghi</th>}
                      {hasInv && <th className="u-w-80">% thuế</th>}
                      {hasInv && <th className="u-w-134 u-ta-right" title="Sửa được theo số trên hóa đơn">Tiền thuế</th>}
                      <th className="u-w-32" />
                    </tr>
                  </thead>
                  <tbody>
                    {lines.map((l, i) => {
                      const it = itemOf(l.item);
                      const cf = (f: string) => (l.fill?.[f as "item"]?.state === "new" ? "vabfill" : undefined);
                      const sugRow = purchase && (l.sn !== undefined || l.fill || l.seller) ? rowOf(l, i) : null;
                      return (
                        <Fragment key={l.k}>
                        <tr data-k={l.k} onFocusCapture={() => setAt(l.k)}>
                          <td {...m.td(l.k, "#", "center muted")}>{i + 1}</td>
                          <td {...m.td(l.k, "item", cf("item"))}><Picker key={"i" + pickGen} label={`Dòng ${i + 1}, Mã hàng`} items={itemPick} value={l.item} placeholder="Dịch vụ" warn={!purchase && (itemOf(l.item) as { method?: string } | undefined)?.method === "specific" ? `${l.item} tính giá đích danh: lập phiếu xuất kho chọn lô ở Kho, Xuất kho, rồi ghi hóa đơn bán không qua kho.` : undefined} onChange={(v) => { if (svcType) { if (v) void toStock(l.k, { item: v, direct: false, wh: l.wh || (l.seller ? "" : whPick[0]?.value ?? ""), desc: l.desc || (itemOf(v)?.name ?? "") }); return; } const d = v ? itemDefaults(v, l) : {}; setLine(l.k, { item: v, cu: "", cf: 1, ...d, wh: d.wh ?? (v && !l.wh && !directType && !l.seller ? whPick[0]?.value ?? "" : l.wh), desc: l.desc || (itemOf(v)?.name ?? "") }); }} /></td>
                          <td><input data-desc value={l.desc} placeholder={it?.name ?? memo} onChange={(e) => setLine(l.k, { desc: e.target.value })} /></td>
                          <td {...m.td(l.k, "wh", cf("warehouse"))} title={svcType || isDirect(l) ? "Dòng này không nhập kho. Chọn kho thì VAB hỏi đổi sang nhập kho." : undefined}>{purchase || l.item
                            ? <Picker key={"w" + pickGen} label={`Dòng ${i + 1}, Kho`} items={whPick} value={l.wh} placeholder={svcType || isDirect(l) ? "Không" : ""} invalid={!!l.item && !isDirect(l) && !l.wh}
                                onChange={(v) => { if (v && (svcType || directType)) void toStock(l.k, { wh: v, direct: false }); else setLine(l.k, { wh: v, ...(v && l.direct ? { direct: false, account: "" } : {}) }); }} />
                            : <span className="muted small">—</span>}</td>
                          {purchase && <td {...m.td(l.k, "account", cf("account"))}>{debitCell(l, i)}</td>}
                          {purchase && <td><Picker label={`Dòng ${i + 1}, TK Có`} items={creditPick} value={settleAcc} placeholder={settle === "bank" ? "112" : settle === "cash" ? "111" : debtBase} warn={noOf(l.k) ? cellWarn(found, 0, ["settle"], "") : ""} onChange={pickCredit} /></td>}
                          {dedCol && <td className="center"><input type="checkbox" aria-label={`Dòng ${i + 1}, không khấu trừ thuế`} title={vatOut(l) ? `Thuế đang ghi vào TK ${l.vatAcc} (thẻ Hạch toán)` : undefined} checked={l.nonDed || vatOut(l)} onChange={(e) => setLine(l.k, { nonDed: e.target.checked, ...(e.target.checked ? {} : { vatAcc: "" }) })} /></td>}
                          <td className={cf("factor")}>{l.item && (altUnits(l.item).length || l.cf !== 1) ? (
                            <select aria-label={`Đơn vị tính dòng ${i + 1}`} value={l.cu} title="Nhập theo đơn vị quy đổi; khi cất đổi về đơn vị tính chính"
                              onChange={(e) => { const u = altUnits(l.item).find((x) => x.unit === e.target.value); setLine(l.k, e.target.value === l.cu ? { cu: l.cu, cf: l.cf } : { cu: u?.unit ?? "", cf: u?.factor ?? 1 }); }}>
                              <option value="">{it?.unit ?? ""}</option>
                              {l.cf !== 1 && !altUnits(l.item).some((u) => u.unit === l.cu) && <option value={l.cu}>{l.cu} (= {String(l.cf).replace(".", ",")})</option>}
                              {altUnits(l.item).map((u) => <option key={u.unit} value={u.unit}>{u.unit} (= {String(u.factor).replace(".", ",")})</option>)}
                            </select>
                          ) : <span className="muted">{it?.unit ?? l.seller?.unit ?? ""}</span>}</td>
                          <td {...m.td(l.k, "qty")}>{l.item || l.seller ? <input className="num" aria-label={`Số lượng dòng ${i + 1}`} value={l.qty} title={DECIMAL_HINT} onChange={(e) => setLine(l.k, { qty: e.target.value })} onBlur={() => { const v = readDecimal(l.qty); if (v !== null && qtyShow(v) !== l.qty) setLine(l.k, { qty: qtyShow(v) }); }} /> : <span className="muted small">—</span>}</td>
                          <td><input className="num" aria-label={`Đơn giá dòng ${i + 1}`} value={l.priceText ?? decShow(l.price)} onChange={(e) => setLine(l.k, { price: parseDec(e.target.value), priceText: e.target.value })} onBlur={() => setLine(l.k, { priceText: undefined })} /></td>
                          {cur && <td {...m.td(l.k, "orig")}><input className="num" value={l.orig} onChange={(e) => setLine(l.k, { orig: e.target.value })} /></td>}
                          <td {...m.td(l.k, "amount")}><MoneyInput className="num" aria-label={`Thành tiền dòng ${i + 1}`} value={l.amount} onValue={(n) => setLine(l.k, { amount: n })} onKeyDown={(e) => { if (e.key === "Enter" && i === lines.length - 1) addLine(); }} /></td>
                          {ext && <td {...m.td(l.k, "disc")}><MoneyInput className="num" aria-label={`Chiết khấu dòng ${i + 1}`} value={l.disc} onValue={(n) => setLine(l.k, { disc: n })} /></td>}
                          {!purchase ? <td {...m.td(l.k, "account")}><Picker label={`Dòng ${i + 1}, TK doanh thu`} items={accPick} value={l.account} onChange={(v) => setLine(l.k, { account: v })} placeholder={accHint("511", defAcc.sale_revenue)} warn={accWarn(l)} /></td>
                            : wayCol && <td>{it ? (
                              <select aria-label={`Cách ghi dòng ${i + 1}`} value={l.direct ? "direct" : l.transit ? "transit" : "stock"} title="Hàng mua đang đi đường (TK 151): hóa đơn về trước, hàng về sau" onChange={(e) => setLine(l.k, { direct: e.target.value === "direct", transit: e.target.value === "transit", account: "" })}>
                                <option value="stock">Nhập kho</option>
                                <option value="transit">Hàng đi đường (TK 151)</option>
                                {!typed && <option value="direct">Dùng ngay</option>}
                              </select>
                            ) : <span className="muted small">Chi phí</span>}</td>}
                          {hasInv && <td><select value={l.vat} onChange={(e) => setLine(l.k, { vat: e.target.value })}><VatOptions rates={ratesOn(inv.date)} value={l.vat} /></select></td>}
                          {hasInv && <td {...m.td(l.k, "vatAmt", M && l.vatAmt === null ? "calc" : undefined)}><MoneyInput className={"num" + (l.vatAmt !== null && l.vatAmt !== calcVat(l) ? " edited" : "")} zero value={lineVat(l)} onValue={(n) => setLine(l.k, { vatAmt: n })} /></td>}
                          <td className="center">{lines.length > 1 && <button className="iconbtn small" aria-label="Xóa dòng" title="Xóa dòng" onClick={() => { setLines((ls) => ls.filter((x) => x.k !== l.k)); setDirty(true); }}><Icon name="trash" size={15} /></button>}</td>
                        </tr>
                        {m.under(l.k, colCount)}
                        {sugRow && <tr className="sugtr" onFocusCapture={() => setAt(l.k)}><td /><td colSpan={colCount - 1}>{sugRow}</td></tr>}
                        </Fragment>
                      );
                    })}
                  </tbody>
                  <tfoot>
                    <tr><td /><td>Cộng</td><td /><td />{purchase && <td />}{purchase && <td />}{dedCol && <td />}<td /><td /><td />{cur && <td className="u-ta-right">{minorText(totalOrig, curMinor)}</td>}<td className="u-ta-right">{moneyZ(lines.reduce((s, l) => s + (l.amount || 0), 0))}</td>{ext && <td className="u-ta-right">{moneyZ(lines.reduce((s, l) => s + (l.disc || 0), 0))}</td>}{(!purchase || wayCol) && <td />}{hasInv && <td />}{hasInv && <td className="u-ta-right">{moneyZ(vat)}</td>}<td /></tr>
                  </tfoot>
                </table>
              </div>
              {M && <div className={"gridwrap vgrid" + (tab === "costs" ? "" : " m-hide")} data-tab="costs">{costPart}</div>}
    </>
  );
  const reasonInput = <input className="grow" value={vatReason} maxLength={200} onChange={(e) => { setVatReason(e.target.value); setDirty(true); }} placeholder="Ví dụ: Theo số thuế trên hóa đơn của người bán" />;
  const gridBtns = (
    <>
                <button className="btn" onClick={addLine}><Icon name="plus" size={15} /> Thêm dòng</button>
                {purchase && <button className="btn" onClick={() => setDiscBox(true)} title="Chia tổng chiết khấu của hóa đơn vào cột Chiết khấu các dòng">Phân bổ chiết khấu</button>}
    </>
  );
  const readPanes = (
    <>
              {viewIn && tab !== "acc" && <div className="gridwrap vgrid"><TradeRead tab={tab === "costs" ? "money" : tab} rows={viewRows} purchase={purchase} cur={cur} hasInv={hasInv} dimLabels={DIM_COLS.map((d) => d[2])} /></div>}
              {purchase && view?.active && !editing && tab === "money" && !!view.issued?.length && <div className="u-p-8-12"><LinkedDocs docs={view.issued} mode="issued" onOpen={(d) => setOpenDoc(d.key)} /></div>}
              <div className="gridwrap vgrid" style={tab === "acc" || !viewIn ? undefined : { display: "none" }}>
                <table className="grid">
                  <thead><tr><th className="u-w-32">#</th><th>Diễn giải</th><th className="u-w-110">TK Nợ</th><th className="u-w-110">TK Có</th><th className="u-w-150 u-ta-right">Số tiền</th></tr></thead>
                  <tbody>
                    {(posting?.voucher.lines ?? []).map((l, i) => (
                      <tr key={i}><td className="center muted">{i + 1}</td><td><CellText>{l.memo}</CellText></td>{[accCode(l.debit_account), accCode(l.credit_account)].map((c, j) => <td key={j} className={waitWarn(modes, c) ? "warnacc" : undefined} title={waitWarn(modes, c) || undefined}>{c}</td>)}<td className="u-ta-right">{money(l.amount.amount)}</td></tr>
                    ))}
                    {!posting && <tr className="emptyrow"><td colSpan={5}>Đang tải…</td></tr>}
                  </tbody>
                </table>
              </div>
    </>
  );
  const readBelow = (
    <>
              {view && <div className="muted small u-mt-8">Ngày {dmy(view.date)} · {SETTLE[view.settlement] ?? view.settlement}{purchase ? "" : ". Giá vốn hàng bán được ghi khi chạy Tính giá xuất kho ở phân hệ Kho."}</div>}
              {view && (view.allocated_costs?.length ?? 0) > 0 && (
                <div className="u-mt-12">
                  <div className="vsection">Chi phí đã phân bổ từ chứng từ khác</div>
                  <table className="grid">
                    <thead><tr><th className="u-w-150">Số chứng từ chi phí</th><th className="u-w-110">Ngày</th><th className="u-ta-right">Số tiền</th></tr></thead>
                    <tbody>{(view.allocated_costs ?? []).map((c) => <tr key={c.voucher_id}><td>{c.voucher_no}</td><td>{dmy(c.date)}</td><td className="u-ta-right">{money(c.amount)}</td></tr>)}</tbody>
                  </table>
                </div>
              )}
    </>
  );
  const reloadBtn = /người khác sửa/.test(err) && view && <> <button type="button" className="btn small" onClick={() => { if (M) { void reloadLatest(); return; } setEditing(false); setDirty(false); setErr(""); void load(view.voucher_id); }}>Tải lại bản mới nhất</button></>;
  const openOther = (id: string) => openDocument(id, openTrade, openVoucher).catch((e) => setErr(errText(e)));
  const errMore = <>
    {reloadBtn}
    {pending && <> <button type="button" className="btn small" disabled={busy} onClick={() => void save()}>Kiểm tra lại</button></>}
    {other && <> <button type="button" className="btn small" onClick={() => void openOther(other)}>Mở chứng từ đó</button></>}
  </>;
  const undo = (
    <>
            {(view?.active || view?.status === "draft") && !editing && <button className="btn ghost danger" disabled={busy} onClick={cancel}><Icon name="undo" size={15} /> Hủy chứng từ</button>}
            {view?.active && !editing && <button className="btn ghost" disabled={busy} onClick={() => void unpost()} title="Ra khỏi sổ, báo cáo; ở lại danh sách giữ số, sửa và ghi lại được">Bỏ ghi</button>}
    </>
  );
  const historyBtn = view && !editing && <button className="btn" title="Lập, sửa, ghi sổ, hủy của chứng từ này" onClick={() => setHistory(true)}>Lịch sử</button>;
  const stockBtns = (
    <>
                {!purchase && view?.active && !editing && view.stock_moves.length > 0 && <button className="btn" disabled={busy} onClick={() => void printIssue()} title="In phiếu xuất kho mẫu 02-VT từ chứng từ bán này"><Icon name="print" size={15} /> In phiếu xuất</button>}
                {purchase && view?.active && !editing && view.stock_moves.length > 0 && <button className="btn" disabled={busy} onClick={() => void printReceipt()} title="In phiếu nhập kho mẫu 01-VT"><Icon name="print" size={15} /> In phiếu nhập</button>}
                {purchase && view?.active && !editing && view.stock_moves.length > 0 && <button className="btn" disabled={busy} onClick={() => setIssueFor(true)} title="Mở phiếu xuất kho điền sẵn mặt hàng, số lượng còn lại, kho, lô; chưa cất thì chưa ghi gì">Lập phiếu xuất</button>}
    </>
  );
  const copyBtn = view && !editing && <button className="btn" disabled={busy} title="Mở form mới điền sẵn nội dung chứng từ này, ngày hôm nay; chưa lưu gì" onClick={() => openTrade({ kind: target.kind, copyFrom: view.voucher_id })}>Sao chép</button>;
  const viewBtns = (
    <>
                <button className="btn" onClick={() => openTrade({ kind: target.kind })}><Icon name="plus" size={15} /> Thêm mới</button>
                {(view?.active || view?.status === "draft") && <button className={"btn" + (view?.active ? " primary" : "")} disabled={busy} onClick={() => void startEdit()} title="Mở lại các ô mã hàng, kho, tài khoản, số tiền để sửa; cất thì ghi lại vào chính chứng từ này, giữ số">Sửa</button>}
                {view?.status === "draft" && !editing && <button className="btn primary" disabled={busy} onClick={() => void repost()} title="Ghi lại theo nội dung đã nhập, giữ số">Ghi sổ</button>}
    </>
  );
  const markCount = marks.filled > 0 && <span className={marks.unseen ? "sugcount" : "muted small"}>VAB điền {marks.filled} ô, chưa xem {marks.unseen}</span>;
  const reconBtn = <button type="button" className={"btn small" + (recon ? " on" : "")} aria-pressed={recon} title="Khung đối chiếu: hóa đơn gốc và công nợ của đối tượng" onClick={() => { setRecon(!recon); saveRecon(!recon); }}>Đối chiếu</button>;
  const dlgs = (
    <>
      {debtBox && !purchase && <CustomerDebtDialog partner={partner} name={p?.name ?? ""} date={date} onClose={() => setDebtBox(false)} />}
      {debtBox && purchase && <SupplierDebtDialog partner={partner} name={p?.name ?? ""} date={date} onClose={() => setDebtBox(false)} />}
      {issueFor && view && <IssueFromReceipts keys={[`v${view.voucher_id}`]} onClose={() => setIssueFor(false)} onSaved={() => void load(view.voucher_id)} />}
      {openDoc && <StockDocDialog docKey={openDoc} onClose={() => setOpenDoc(null)} />}
    </>
  );
  const side = recon && (() => {
        const base = purchase ? "331" : "131";
        const acc = (reconAccs.find((a) => a.code === base) ?? reconAccs.find((a) => a.code.startsWith(base)))?.code ?? base;
        return (
          <ReconPanel title={target.source ? "Đối chiếu hóa đơn, công nợ" : "Đối chiếu công nợ"} onClose={() => { setRecon(false); saveRecon(false); }}>
            {sug.on && !readOnly && <SuggestBasis s={sug} at={atLine?.sn ?? 1} name={atLine?.seller?.name ?? ""} />}
            {target.source && <InvoiceSide row={target.source} net={net} vat={vat} />}
            <OpenDebts account={acc} object={partner} name={p?.name ?? ""} date={date} hint={purchase ? "Chọn nhà cung cấp để xem công nợ." : "Chọn khách hàng để xem công nợ."} />
          </ReconPanel>
        );
      })();
  const dlgs2 = (
    <>
      {discBox && <DiscountDialog onClose={() => setDiscBox(false)} onApply={applyDiscount} />}
      {isCost && <PurchaseCostDialog onClose={() => { setIsCost(false); openTrade(null); }} />}
    </>
  );

  const digest = (x: TradeIn): Digest => {
    const pick = (a: string | null | undefined) => a ?? "";
    return [
      ["Ngày hạch toán", dmy(x.date)], [purchase ? "Nhà cung cấp" : "Khách hàng", x.partner], ["Diễn giải", x.memo], ["Thanh toán", SETTLE[x.settlement] ?? x.settlement],
      ["Hóa đơn", x.invoice ? `${x.invoice.form_no} ${x.invoice.series} ${x.invoice.number} ngày ${dmy(x.invoice.date)}` : ""], ["Tờ khai", x.customs ? `${x.customs.number} ngày ${dmy(x.customs.date)}` : ""], ["Loại tiền", x.currency || "VND"],
      ...x.lines.map((l, i): Digest[number] => [`Dòng ${i + 1}`, [pick(l.item), pick(l.description), pick(l.warehouse), l.qty ? `SL ${qtyShow(l.qty)}` : "", l.account ? `TK ${l.account}` : "", moneyZ(l.amount), l.discount ? `CK ${moneyZ(l.discount)}` : "", l.vat_code ? `thuế ${l.vat_code}` : ""].filter(Boolean).join(" · ")]),
      ...(x.costs ?? []).map((c, i): Digest[number] => [`Chi phí ${i + 1}`, `${c.description} · ${moneyZ(c.amount)}`]),
    ];
  };
  const reloadLatest = async () => {
    if (!view) return;
    const mine = build(true);
    setErr("");
    await load(view.voucher_id);
    const now = await api.get<TradeIn>(`/trade/documents/${view.voucher_id}/input`).catch(() => null);
    if (now && typeof mine !== "string") setCompare(digestDiff(digest(mine), digest(now)));
  };

  if (M) {
    const canAdd = !M.lockOf(me, ["objects"], 2);
    const more2 = purchase && (!readOnly || moreCount > 0);
    const hide = more ? "m-more" : "m-more m-hide";
    const editTabs: [typeof tab, string, string | undefined, ReactNode][] = [
      ["money", "Hàng tiền", undefined, undefined],
      ...(purchase && (!typed || stockType) ? [["costs", "Chi phí mua hàng", "Chi phí phân bổ vào giá nhập kho, phí trước thông quan", costs.length + pre.length ? ` (${costs.length + pre.length})` : undefined] as [typeof tab, string, string, ReactNode]] : []),
      ...(purchase && (!typed || imp) ? [["import", imp ? "Thuế" : "Thuế nhập khẩu", "Thuế nhập khẩu, chống bán phá giá, TTĐB, BVMT và thuế GTGT hàng nhập khẩu của từng dòng", undefined] as [typeof tab, string, string, ReactNode]] : []),
      ["stats", "Thống kê", "Chiều phân tích của từng dòng", undefined],
      ...(!typed || stockType ? [["lots", "Số lô", "Số lô, hạn dùng của từng dòng hàng", lines.some((l) => l.item && !l.direct && !l.lot && lotTracked(l.item)) ? " !" : undefined] as [typeof tab, string, string, ReactNode]] : []),
      ["acc", "Hạch toán", "Tài khoản của từng dòng và bút toán sẽ ghi", accWarns > 0 && <span className="tabwarn" title={`${accWarns} dòng cần xem lại tài khoản, vẫn ghi sổ được`}>{accWarns}</span>],
    ];
    const readTabs: [typeof tab, string, string | undefined, ReactNode][] = [
      ...(viewIn ? [["money", "Hàng tiền"], ["stats", "Thống kê"], ...(viewRows.some((x) => x.stocked) ? [["lots", "Số lô"]] : []), ...(viewDuty ? [["import", "Thuế nhập khẩu"]] : [])].map(([k, l]) => [k, l, undefined, undefined] as [typeof tab, string, undefined, undefined]) : []),
      ["acc", "Hạch toán", undefined, undefined],
    ];
    const tabs = readOnly ? readTabs : editTabs;
    const gross = view && readOnly ? view.gross_amount : net + vat;
    return (
      <M.Form vm={{
        cls: "m-trade", name: title, no: view?.voucher_no ?? (no || "(số tự động)"), badge, state: !view && !target.id ? "Chưa cất" : editing ? "Đang sửa" : undefined,
        tools: <>{copyBtn}{historyBtn}{renumBtn}{ctl.debt}{reconBtn}</>, notices, dialogs: <>{renumDlg}{dlgs}{dlgs2}</>,
        top: (
          <>
            {barKind}
            {purchase ? barPay : <label className="chk">Thanh toán
              <select aria-label="Thanh toán" value={settle} disabled={readOnly} onChange={(e) => { setSettle(e.target.value); setSettleAcc(""); setDirty(true); }}>{SETTLE_LONG(target.kind).map(([v, l]) => <option key={v} value={v}>{l}</option>)}</select>
            </label>}
            {barRest}
          </>
        ),
        fields: [
          { f: "partner", label: purchase ? "Nhà cung cấp" : "Khách hàng", col: 1, req: true, node: <>{ctl.partner}{ctl.name}</>, add: canAdd ? { text: "Thêm ở Danh mục", hash: `#/catalog/${purchase ? "supplier" : "customer"}` } : undefined },
          { f: "address", label: "Địa chỉ", col: 1, node: <>{ctl.address}<label className="inl">MST</label>{ctl.tax}</> },
          { f: "memo", label: "Diễn giải", col: 1, node: ctl.memo },
          ...(more2 ? [
            { f: "more", label: "", col: 1 as const, node: ctl.moreBtn },
            { f: "deliverer", label: "Người giao hàng", col: 1 as const, cls: hide, node: ctl.deliverer },
            { f: "buyer", label: "NV mua hàng", col: 1 as const, cls: hide, node: ctl.buyer },
            { f: "attach", label: "Kèm theo", col: 1 as const, cls: hide, node: <>{ctl.attachments}<label className="inl">Tham chiếu</label>{ctl.reference}</> },
          ] : []),
          { f: "date", label: "Ngày hạch toán", col: 2, req: true, node: ctl.date },
          { f: "no", label: "Số chứng từ", col: 2, node: ctl.no },
          ...(readOnly ? [{ f: "inv", label: "Hóa đơn", col: 2 as const, node: ctl.invRead }] : hasInv ? [
            { f: "inv", label: "Hóa đơn", title: "Mẫu số, ký hiệu, số hóa đơn", col: 2 as const, req: true, cls: "m-inv", node: <>{ctl.invForm}{ctl.invSeries}{ctl.invNo}</> },
            { f: "invDate", label: "Ngày hóa đơn", col: 2 as const, req: true, node: ctl.invDate },
          ] : []),
          ...(!readOnly && purchase && hasCustoms ? [{ f: "customs", label: "Số tờ khai HQ", title: "Số tờ khai hải quan", col: 2 as const, req: true, node: ctl.customsNo }, { f: "customsDate", label: "Ngày tờ khai", col: 2 as const, req: true, node: ctl.customsDate }] : []),
          ...(!readOnly && imp ? [{ f: "customsRate", label: "Tỷ giá hải quan", col: 2 as const, node: ctl.customsRate }] : []),
          ...(readOnly && purchase && view && settle !== "credit" ? [{ f: "pay", label: "Thanh toán", col: 2 as const, node: ctl.payRead }] : []),
          ...(readOnly ? (cur ? [{ f: "cur", label: "Loại tiền", col: 2 as const, node: ctl.curRead }] : []) : foreignOn || cur ? [{ f: "cur", label: cur ? "Loại tiền, tỷ giá" : "Loại tiền", col: 2 as const, node: <>{ctl.cur}{ctl.rate}</> }] : []),
          ...(cur ? [{ f: "fxDong", label: "Ngoại tệ", col: 2 as const, node: ctl.fxDong }] : []),
          ...(!readOnly && needRateReason ? [{ f: "rateReason", label: "Lý do tỷ giá", col: 2 as const, req: true, node: ctl.rateReason }] : []),
        ],
        sum: {
          label: "Tổng thanh toán", value: moneyZ(gross), words: gross > 0 ? docSo(gross) : undefined,
          rows: [["Tiền hàng", moneyZ(view && readOnly ? view.net_amount : net)], ["Thuế GTGT", moneyZ(view && readOnly ? view.vat_amount : vat)],
            ...(!readOnly ? ([["Thuế NK, TTĐB, BVMT", dutyTotal], ["GTGT hàng nhập khẩu", nkVatTotal], ["Chi phí mua hàng", costTotal + costVatTotal], ["Phí trước thông quan", preTotal]] as [string, number][]).filter(([, v]) => v > 0).map(([l, v]): [string, ReactNode] => [l, moneyZ(v)]) : [])],
          sub: !readOnly && cur ? `${minorText(totalOrig, curMinor)} ${cur}` : undefined,
        },
        above: !readOnly && suggestBar,
        tabs: tabs.map(([id, label, title, warn]) => ({ id, label, title, warn })), tab: readOnly && (!viewIn || !tabs.some(([k]) => k === tab)) ? "acc" : tab, setTab: (t) => setTab(t as typeof tab),
        panes: (m) => (readOnly ? readPanes : panes(m)),
        actions: !readOnly && tab === "money" && (
          <>
            {gridBtns}
            <button type="button" className="btn t" aria-pressed={ext} disabled={colsUsed} title={colsUsed ? "Có dòng đang dùng các cột này nên luôn hiện" : purchase ? "Không khấu trừ, Chiết khấu, Cách ghi" : "Chiết khấu"} onClick={() => { try { localStorage.setItem(COLS_KEY, cols ? "0" : "1"); } catch {  } setCols(!cols); }}>{ext ? "Bớt cột" : "Hiện thêm cột"}</button>
          </>
        ),
        hint: !readOnly && tab === "money" && (svcType ? "Mỗi dòng một dịch vụ, TK Nợ là TK chi phí" : purchase ? "Dịch vụ, chi phí: để trống mã hàng và kho" : "Dịch vụ: để trống mã hàng"),
        below: readOnly ? readBelow : (vatEdited || costs.some((c) => c.vatAmt !== null)) && <div className="frow" data-f="vatReason"><label className="req">Lý do sửa tiền thuế</label>{reasonInput}</div>,
        note: !readOnly && !marks.filled && "Ghi sổ ngay khi cất, không có nháp",
        editing: !readOnly, dirty: !readOnly && dirty, busy, check, tried, err, errMore, what: whatName, leave: () => openTrade(null), close: () => void close(),
        discard: view ? { run: () => { setErr(""); void load(view.voucher_id); }, idle: "Thôi sửa" } : { run: restart },
        undo, side, compare: compare && { rows: compare, close: () => setCompare(null) },
        foot: readOnly ? <>{stockBtns}{viewBtns}</> : (
          <>
            {markCount}
            {tab !== "acc" && <button type="button" className="btn" onClick={() => setTab("acc")} title="Bút toán sẽ ghi, do VAB tính từ nội dung đang nhập">Xem bút toán</button>}
            <button type="button" className="btn primary" data-kbd="Ctrl Enter" disabled={busy} onClick={() => void save()}>Cất và ghi sổ</button>
          </>
        ),
      }} />
    );
  }

  return (
    <div className={"overlay full" + (recon ? " with-recon" : "")}>
      {renumDlg}
      <div className="vform">
        <div className="vhead">
          <div className="vtitle">
            <span className="vtype">{title}</span>
            <span className="vno">{view?.voucher_no ?? (no || "(số tự động)")}</span>
            {renumBtn}
            {badge}
          </div>
        </div>
        <div className="vbody" inert={!!pending}>
          {notices}
          <div className="settlebar tradebar" aria-label="Loại chứng từ, hóa đơn và thanh toán">
            {barKind}
            {purchase ? (
              barPay
            ) : SETTLE_LONG(target.kind).map(([v, l]) => (
              <label key={v} className="chk"><input type="radio" name="settle" checked={settle === v} disabled={readOnly} onChange={() => { setSettle(v); setSettleAcc(""); setDirty(true); }} /> {l}</label>
            ))}
            {barRest}
          </div>

          <div className="vgeneral vg-trade">
            <div className="vleft">
              <div className="vsection">{purchase ? "Nhà cung cấp" : "Khách hàng"}</div>
              <div className="frow">
                <label>{purchase ? "Mã NCC" : "Mã khách hàng"}</label>
                {ctl.partner}
                {ctl.name}
                {ctl.debt}
              </div>
              <div className="frow"><label>Địa chỉ</label>{ctl.address}
                <label className="inl">MST</label>{ctl.tax}</div>
              <div className="frow"><label>Diễn giải</label>{ctl.memo}</div>
              {purchase && (!readOnly || moreCount > 0) && (
                <div className="frow morebar"><label />{ctl.moreBtn}</div>
              )}
              {purchase && (
                <div data-more hidden={!more}>
                  <div className="frow"><label>Người giao hàng</label>{ctl.deliverer}</div>
                  <div className="frow">
                    <label>NV mua hàng</label>
                    {ctl.buyer}
                  </div>
                  <div className="frow">
                    <label>Kèm theo</label>{ctl.attachments}
                    <span className="muted small" style={{ margin: "0 6px" }}>Tham chiếu</span>{ctl.reference}
                  </div>
                </div>
              )}
            </div>
            <div className="vright">
              <div className="vsection">Chứng từ</div>
              <div className="frow"><label>Ngày hạch toán</label>{ctl.date}
                <label className="inl" htmlFor="tf-no" title="Số chứng từ">Số</label>{ctl.no}</div>
              {readOnly ? (
                <div className="frow"><label>Hóa đơn</label>{ctl.invRead}</div>
              ) : hasInv && (
                <>
                  <div className="frow"><label title="Mẫu số, ký hiệu, số hóa đơn">Hóa đơn</label>{ctl.invForm}{ctl.invSeries}{ctl.invNo}</div>
                  <div className="frow"><label>Ngày hóa đơn</label>{ctl.invDate}</div>
                </>
              )}
              {!readOnly && purchase && hasCustoms && (
                <div className="frow"><label>Tờ khai hải quan</label>{ctl.customsNo}{ctl.customsDate}</div>
              )}
              {!readOnly && imp && (
                <div className="frow"><label>Tỷ giá hải quan</label>{ctl.customsRate}</div>
              )}
              {readOnly && purchase && view && settle !== "credit" && <div className="frow"><label>Thanh toán</label>{ctl.payRead}</div>}
              {(foreignOn || !!cur) && (readOnly ? (cur && <div className="frow"><label>Loại tiền</label>{ctl.curRead}</div>) : (
                <div className="frow">
                  <label>Loại tiền, tỷ giá</label>
                  {ctl.cur}
                  {ctl.rate}
                </div>
              ))}
              {cur && <div className="frow"><label>Ngoại tệ</label>{ctl.fxDong}</div>}
              {!readOnly && needRateReason && <div className="frow"><label>Lý do tỷ giá</label>{ctl.rateReason}</div>}
            </div>
            <div className="vtotal">
              <div className="vtotal-label">Tổng thanh toán</div>
              <div className="vtotal-num">{moneyZ(view ? view.gross_amount : net + vat)}</div>
              <div className="vtotal-sub">Hàng: {moneyZ(view && !editing ? view.net_amount : net)} · Thuế: {moneyZ(view && !editing ? view.vat_amount : vat)}</div>
              {!readOnly && cur && <div className="vtotal-sub">{minorText(totalOrig, curMinor)} {cur}</div>}
              {!readOnly && (dutyTotal > 0 || nkVatTotal > 0 || costTotal > 0 || preTotal > 0) && <div className="vtotal-sub">Thuế NK, TTĐB, BVMT: {moneyZ(dutyTotal)} · GTGT NK: {moneyZ(nkVatTotal)} · Chi phí: {moneyZ(costTotal + costVatTotal)}{preTotal > 0 ? <> · Phí trước thông quan: {moneyZ(preTotal)}</> : null}</div>}
            </div>
          </div>

          {!readOnly ? (
            <>
          {suggestBar}
              <div className="vgridbox">
              {panes(NO_MARK)}
              <div className="vtabs">
                <button type="button" className={"tab" + (tab === "money" ? " active" : "")} onClick={() => setTab("money")}>Hàng tiền</button>
                <button type="button" className={"tab" + (tab === "stats" ? " active" : "")} onClick={() => setTab("stats")} title="Chiều phân tích của từng dòng">Thống kê</button>
                {(!typed || stockType) && <button type="button" className={"tab" + (tab === "lots" ? " active" : "")} onClick={() => setTab("lots")} title="Số lô, hạn dùng của từng dòng hàng">Số lô{lines.some((l) => l.item && !l.direct && !l.lot && lotTracked(l.item)) ? " !" : ""}</button>}
                {purchase && (!typed || imp) && <button type="button" className={"tab" + (tab === "import" ? " active" : "")} onClick={() => setTab("import")} title="Thuế nhập khẩu, chống bán phá giá, TTĐB, BVMT và thuế GTGT hàng nhập khẩu của từng dòng">{imp ? "Thuế" : "Thuế nhập khẩu"}</button>}
                <button type="button" className={"tab" + (tab === "acc" ? " active" : "")} onClick={() => setTab("acc")} title="Tài khoản của từng dòng và bút toán sẽ ghi">Hạch toán{accWarns > 0 && <span className="tabwarn" title={`${accWarns} dòng cần xem lại tài khoản, vẫn ghi sổ được`}>{accWarns}</span>}</button>
              </div>
              </div>
              <div className="gridbtns">
                {gridBtns}
                <span className="muted small">{svcType ? "Mỗi dòng một dịch vụ, TK Nợ là TK chi phí (642, 641, 627…)." : purchase ? "Dịch vụ, chi phí: để trống mã hàng và kho, chọn TK Nợ." : "Bỏ trống mã hàng cho dịch vụ, chi phí."} Tiền thuế tính theo thuế suất; sửa được cho khớp số trên hóa đơn.{purchase && (!typed || stockType) ? " Hóa đơn về trước, hàng về sau: chọn Hàng đi đường (TK 151)." : ""}</span>
              </div>
              {costPart}
              {(vatEdited || costs.some((c) => c.vatAmt !== null)) && (
                <div className="frow u-mt-8">
                  <label>Lý do sửa tiền thuế</label>
                  {reasonInput}
                </div>
              )}
            </>
          ) : (
            <>
              <div className="vtabs">
                {viewIn && <button type="button" className={"tab" + (tab === "money" ? " active" : "")} onClick={() => setTab("money")}>Hàng tiền</button>}
                {viewIn && <button type="button" className={"tab" + (tab === "stats" ? " active" : "")} onClick={() => setTab("stats")}>Thống kê</button>}
                {viewIn && viewRows.some((x) => x.stocked) && <button type="button" className={"tab" + (tab === "lots" ? " active" : "")} onClick={() => setTab("lots")}>Số lô</button>}
                {viewIn && viewDuty && <button type="button" className={"tab" + (tab === "import" ? " active" : "")} onClick={() => setTab("import")}>Thuế nhập khẩu</button>}
                <button type="button" className={"tab" + (tab === "acc" || !viewIn ? " active" : "")} onClick={() => setTab("acc")}>Hạch toán</button>
                {(view?.active || view?.status === "draft") && <span className="muted small" style={{ marginRight: 8 }}>Muốn đổi mã hàng, kho, tài khoản thì bấm Sửa ở góc dưới. </span>}{view && view.stock_moves.length > 0 && <span className="muted small">Kèm {view.stock_moves.length} phiếu {purchase ? "nhập" : "xuất"} kho</span>}
              </div>
              {readPanes}
              {readBelow}
            </>
          )}
        </div>
        {err && <div className="vmsg" role="alert"><div className="alert err">{err}{errMore}</div></div>}
        <div className="vfoot">
          <div className="vfoot-left">
            {!editing && <button className="btn ghost" onClick={close}>{readOnly ? "Đóng" : "Bỏ thay đổi"}</button>}
            {undo}
            {editing && <button className="btn ghost" disabled={busy} onClick={() => view && void load(view.voucher_id)}>Thôi sửa</button>}
          </div>
          <div className="vfoot-right">
            {readOnly ? (
              <>
                {historyBtn}
                {stockBtns}
                {copyBtn}
                {viewBtns}
              </>
            ) : (
              <>
                {markCount}
                <span className="muted small">Ctrl+Enter: Cất và ghi sổ</span>
                <button className="btn primary" disabled={busy} onClick={save}>Cất và ghi sổ</button>
              </>
            )}
          </div>
        </div>
        <div className="vheadright">{reconBtn}<button className="iconbtn" aria-label="Đóng (Esc)" title="Đóng (Esc)" onClick={close}><Icon name="close" /></button></div>
      </div>
      {dlgs}
      {side}
      {dlgs2}
    </div>
  );
}
