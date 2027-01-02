import { useEffect, useMemo, useRef, useState, type ReactNode, type RefObject } from "react";
import { ApiError, api, errText, type MatchField } from "../api";
import { Modal } from "../components/Modal";
import { toCore, type InboxRow } from "./Inbox";
import { CaptchaScreen, ExternalScreen, FailedScreen, MatchLine, NoCodeScreen } from "./InvoiceScreens";

export interface InvLine { name: string; unit: string; qty: string; price: string; amount: string; rate: string; vat: string }
export interface InvModel {
  heading: string; form: string; series: string; number: string; date: string; currency: string; fxRate: string; payment: string;
  seller: { name: string; tax: string; addr: string; bank: string }; buyer: { name: string; tax: string; addr: string };
  lines: InvLine[]; net: string; vat: string; gross: string; words: string; tvan: string; cqtCode: string; source: string; status: string;
}

const s = (v: unknown) => (v === null || v === undefined ? "" : String(v).trim());
const pick = (o: Record<string, unknown>, keys: string[]) => { for (const k of keys) { const v = s(o[k]); if (v) return v; } return ""; };
const num = (v: string) => (v === "" || Number.isNaN(Number(v)) ? v : Number(v).toLocaleString("vi-VN", { maximumFractionDigits: 4 }));
const HEAD: Record<string, string> = { "1": "HÓA ĐƠN GIÁ TRỊ GIA TĂNG", "2": "HÓA ĐƠN BÁN HÀNG", "6": "PHIẾU XUẤT KHO" };

const tag = (root: Element | Document | null | undefined, name: string): Element | null => {
  if (!root) return null;
  const all = root.getElementsByTagName("*");
  for (let i = 0; i < all.length; i++) if (all[i].localName === name) return all[i];
  return null;
};
const txt = (root: Element | Document | null | undefined, name: string) => s(tag(root, name)?.textContent);

function fromXml(xml: string): Partial<InvModel> {
  const doc = new DOMParser().parseFromString(xml, "application/xml");
  if (doc.getElementsByTagName("parsererror").length) return {};
  const tt = tag(doc, "TTChung"); const nb = tag(doc, "NBan"); const nm = tag(doc, "NMua"); const tto = tag(doc, "TToan");
  const ds = tag(doc, "DSHHDVu");
  const lines: InvLine[] = [];
  if (ds) for (const h of Array.from(ds.children).filter((c) => c.localName === "HHDVu")) {
    lines.push({ name: txt(h, "THHDVu"), unit: txt(h, "DVTinh"), qty: num(txt(h, "SLuong")), price: num(txt(h, "DGia")), amount: num(txt(h, "ThTien")), rate: txt(h, "TSuat"), vat: num(txt(h, "TThue")) });
  }
  return {
    form: txt(tt, "KHMSHDon"), series: txt(tt, "KHHDon"), number: txt(tt, "SHDon"), date: txt(tt, "NLap"), currency: txt(tt, "DVTTe"), fxRate: txt(tt, "TGia"),
    payment: txt(tt, "HTTToan"), tvan: txt(tt, "MSTTCGP"),
    seller: { name: txt(nb, "Ten"), tax: txt(nb, "MST"), addr: txt(nb, "DChi"), bank: [txt(nb, "STKNHang"), txt(nb, "TNHang")].filter(Boolean).join(", ") },
    buyer: { name: txt(nm, "Ten") || txt(nm, "HVTNMHang"), tax: txt(nm, "MST"), addr: txt(nm, "DChi") },
    lines, net: num(txt(tto, "TgTCThue")), vat: num(txt(tto, "TgTThue")), gross: num(txt(tto, "TgTTTBSo")), words: txt(tto, "TgTTTBChu"),
    cqtCode: txt(doc, "MCCQT"), source: "Tệp XML",
  };
}

function fromDetail(d: Record<string, unknown>): Partial<InvModel> {
  const raw = (d.hdhhdvu ?? d.lines) as Record<string, unknown>[] | undefined;
  const lines: InvLine[] = (Array.isArray(raw) ? raw : []).map((l) => ({
    name: pick(l, ["ten", "name"]), unit: pick(l, ["dvtinh", "unit"]), qty: num(pick(l, ["sluong", "quantity"])), price: num(pick(l, ["dgia", "unitPrice"])),
    amount: num(pick(l, ["thtien", "amount"])), rate: pick(l, ["ltsuat", "tsuat", "vatRate"]), vat: num(pick(l, ["tthue", "vatAmount"])),
  }));
  return {
    form: pick(d, ["khmshdon"]), series: pick(d, ["khhdon"]), number: pick(d, ["shdon"]), date: pick(d, ["tdlap", "nlap"]), currency: pick(d, ["dvtte"]), fxRate: pick(d, ["tgia"]),
    payment: pick(d, ["thtttoan", "htttoan"]), tvan: pick(d, ["msttcgp", "providerCode"]),
    seller: { name: pick(d, ["nbten"]), tax: pick(d, ["nbmst"]), addr: pick(d, ["nbdchi"]), bank: [pick(d, ["nbstkhoan"]), pick(d, ["nbtnhang"])].filter(Boolean).join(", ") },
    buyer: { name: pick(d, ["nmten", "nmtnmua"]), tax: pick(d, ["nmmst"]), addr: pick(d, ["nmdchi"]) },
    lines, net: num(pick(d, ["tgtcthue"])), vat: num(pick(d, ["tgtthue"])), gross: num(pick(d, ["tgtttbso"])), words: pick(d, ["tgtttbchu"]),
    cqtCode: pick(d, ["mhdon", "mccqt"]), source: "Cổng hóa đơn điện tử",
  };
}

const STATUS: Record<string, string> = { "2": "Hóa đơn thay thế", "3": "Hóa đơn điều chỉnh", "4": "Đã bị thay thế", "5": "Đã bị điều chỉnh", "6": "Đã bị hủy" };

export function invoiceModel(r: InboxRow): InvModel {
  const part = r.xml ? fromXml(r.xml) : r.detail && typeof r.detail === "object" ? fromDetail(r.detail as Record<string, unknown>) : {};
  const purchase = r.direction === "purchase";
  const form = part.form || r.form_no || "";
  const sellerName = part.seller?.name || (purchase ? r.party_name : "");
  const buyerName = part.buyer?.name || (purchase ? "" : r.party_name);
  return {
    heading: HEAD[form.trim()] ?? "HÓA ĐƠN",
    form, series: part.series || r.series, number: part.number || r.number, date: (part.date || r.issue_date || "").slice(0, 10),
    currency: part.currency || r.currency || "VND", fxRate: part.fxRate || r.fx_rate || "", payment: part.payment ?? "",
    seller: { name: sellerName, tax: part.seller?.tax || r.seller_tax_code, addr: part.seller?.addr ?? "", bank: part.seller?.bank ?? "" },
    buyer: { name: buyerName, tax: part.buyer?.tax || r.buyer_tax_code || (purchase ? "" : r.party_tax_code), addr: part.buyer?.addr ?? "" },
    lines: part.lines ?? [], net: part.net || num(s(r.net_amount)), vat: part.vat || num(s(r.vat_amount)), gross: part.gross || num(s(r.gross_amount)),
    words: part.words ?? "", tvan: part.tvan ?? "", cqtCode: part.cqtCode ?? "", source: part.source ?? "Danh sách Cổng (chưa có chi tiết)",
    status: STATUS[r.invoice_status ?? ""] ?? "",
  };
}

const esc = (x: string) => x.replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c] as string);
const dmy = (iso: string) => (/^\d{4}-\d{2}-\d{2}/.test(iso) ? `${iso.slice(8, 10)}/${iso.slice(5, 7)}/${iso.slice(0, 4)}` : iso);

export function invoiceHtml(m: InvModel): string {
  const row = (label: string, v: string) => (v ? `<div class="r"><span class="l">${esc(label)}</span>${esc(v)}</div>` : "");
  const lines = m.lines.length
    ? m.lines.map((l, i) => `<tr><td class="c">${i + 1}</td><td>${esc(l.name)}</td><td class="c">${esc(l.unit)}</td><td class="n">${esc(l.qty)}</td><td class="n">${esc(l.price)}</td><td class="n">${esc(l.amount)}</td><td class="c">${esc(l.rate)}</td><td class="n">${esc(l.vat)}</td></tr>`).join("")
    : `<tr><td colspan="8" class="c muted">Chưa có chi tiết hàng hóa: lấy chi tiết từ Cổng hoặc đọc tệp XML.</td></tr>`;
  return `<!DOCTYPE html><html lang="vi"><head><meta charset="utf-8"><title>${esc(`${m.heading} ${m.series}-${m.number}`)}</title><style>
@page{size:A4;margin:12mm}body{font-family:"Times New Roman",serif;font-size:13px;color:#111;margin:0;padding:12px;background:#fff}
.page{max-width:186mm;margin:0 auto}h1{font-size:19px;text-align:center;margin:0}.sub{text-align:center;font-style:italic;font-size:12px;margin-bottom:10px}
.meta{text-align:right;font-size:12px}.box{border:1px solid #999;padding:8px 10px;margin:8px 0}.r{margin:2px 0}.l{display:inline-block;min-width:150px;font-weight:bold}
table{width:100%;border-collapse:collapse;font-size:12px}th,td{border:1px solid #888;padding:4px 6px;vertical-align:top}th{background:#eee}
.c{text-align:center}.n{text-align:right;white-space:nowrap}.muted{color:#666}.tot{width:60%;margin:8px 0 0 auto}.tot td{border:1px solid #aaa}
.st{color:#b00;font-weight:bold;text-align:center}.foot{margin-top:14px;font-size:11px;color:#444;border-top:1px dashed #999;padding-top:6px}
</style></head><body><div class="page">
<h1>${esc(m.heading)}</h1><div class="sub">Bản thể hiện của hóa đơn điện tử</div>
${m.status ? `<div class="st">${esc(m.status)}</div>` : ""}
<div class="meta">Mẫu số: ${esc(m.form)} · Ký hiệu: ${esc(m.series)} · Số: <b>${esc(m.number)}</b><br>Ngày lập: ${esc(dmy(m.date))}${m.cqtCode ? `<br>Mã của cơ quan thuế: ${esc(m.cqtCode)}` : ""}</div>
<div class="box">${row("Người bán:", m.seller.name)}${row("Mã số thuế:", m.seller.tax)}${row("Địa chỉ:", m.seller.addr)}${row("Tài khoản:", m.seller.bank)}</div>
<div class="box">${row("Người mua:", m.buyer.name)}${row("Mã số thuế:", m.buyer.tax)}${row("Địa chỉ:", m.buyer.addr)}${row("Hình thức thanh toán:", m.payment)}${row("Loại tiền:", m.currency + (m.fxRate && m.currency !== "VND" ? `, tỷ giá ${m.fxRate}` : ""))}</div>
<table><thead><tr><th>STT</th><th>Tên hàng hóa, dịch vụ</th><th>ĐVT</th><th>Số lượng</th><th>Đơn giá</th><th>Thành tiền</th><th>Thuế suất</th><th>Tiền thuế</th></tr></thead><tbody>${lines}</tbody></table>
<table class="tot"><tr><td>Cộng tiền hàng</td><td class="n">${esc(m.net)}</td></tr><tr><td>Tiền thuế GTGT</td><td class="n">${esc(m.vat)}</td></tr><tr><td><b>Tổng tiền thanh toán</b></td><td class="n"><b>${esc(m.gross)}</b></td></tr></table>
${m.words ? `<div class="r"><span class="l">Số tiền bằng chữ:</span>${esc(m.words)}</div>` : ""}
<div class="foot">Nguồn: ${esc(m.source)} · Đơn vị cung cấp giải pháp hóa đơn (TVAN), mã số thuế: ${esc(m.tvan || "không có trên dữ liệu")}. Bản thể hiện do VAB dựng lại từ dữ liệu hóa đơn, không phải bản do người bán phát hành.</div>
</div></body></html>`;
}

export interface TvanInfo { name: string; tax_code: string; pdf: boolean; captcha: boolean; lookup_code: string; page: string; link: string;
 need: string;
 others: [string, string][];
 why?: string;
 xml?: string }

export interface TvanChallenge { ready: boolean; id: string; kind: string; image: string; piece: string; width: number; height: number; piece_width: number; piece_y: number }

export const dialogKey = (r: InboxRow) => `${r.direction}|${r.source}|${r.seller_tax_code}|${r.series}|${r.number}`;

export type Tab = "goc" | "vab";
let lastTab: Tab = "goc";
type Screen = "blocked" | "wait" | "pdf" | "captcha" | "nocode" | "external" | "failed";
const NO_CODE_WHY = ["no_code", "need_xml", "unknown"];
const byHand = (code: string, replace: boolean) => (code ? { lookup_code: code, ...(replace ? { replace_code: true } : {}) } : {});
const failOf = (e: unknown) => ({ code: e instanceof ApiError ? e.code : "", message: errText(e) });

export function useInvoiceView(row: InboxRow, blocked?: ReactNode) {
  const [info, setInfo] = useState<TvanInfo | null>(null);
  const [loading, setLoading] = useState(!blocked);
  const [infoErr, setInfoErr] = useState("");
  const [tab, setTabNow] = useState<Tab>("goc");
  const [pdf, setPdf] = useState<{ url: string; matched: MatchField[] } | null>(null);
  const [err, setErr] = useState<{ code: string; message: string } | null>(null);
  const [code, setCode] = useState("");
  const [replace, setReplace] = useState(false);
  const [turn, setTurn] = useState(0);
  const [again, setAgain] = useState(0);
  const picked = useRef(false);
  const setTab = (k: Tab) => { picked.current = true; setTabNow(k); if (info?.pdf && info.captcha) lastTab = k; };
  const frame = useRef<HTMLIFrameElement>(null);
  const xml = useRef("");
  const m = useMemo(() => invoiceModel(row), [row]);
  const body = () => ({ invoice: toCore(xml.current && !row.xml ? { ...row, xml: xml.current } : row), ...byHand(code, replace) });
  useEffect(() => {
    if (blocked) return;
    let on = true;
    setLoading(true); setInfoErr("");
    api.ask<TvanInfo>("/gdt/tvan/info", { ...body(), read_xml: true }).then(
      (i) => {
        if (!on) return;
        if (i.xml) xml.current = i.xml;
        if (!picked.current && i.pdf && i.captcha && !i.why) setTabNow(lastTab);
        picked.current = true; setInfo(i); setLoading(false);
      },
      (e) => { if (!on) return; if (e instanceof ApiError && e.status === 404) setTabNow("vab"); setInfo(null); setInfoErr(errText(e)); setLoading(false); });
    return () => { on = false; };
  }, [row, code, replace, again, !!blocked]); // eslint-disable-line react-hooks/exhaustive-deps
  const why = info?.why ?? "";
  const direct = !!info && info.pdf && !info.captcha && !why;
  const show = (r: { blob: Blob; matched: MatchField[] }) => setPdf({ url: URL.createObjectURL(new Blob([r.blob], { type: "application/pdf" })), matched: r.matched });
  useEffect(() => {
    if (!direct) return;
    const stop = new AbortController();
    setErr(null); setPdf(null);
    api.fileMatch("/gdt/tvan/pdf", body(), stop.signal).then(
      (r) => { if (!stop.signal.aborted) show(r); },
      (e) => { if (!stop.signal.aborted) setErr(failOf(e)); });
    return () => stop.abort();
  }, [info, turn]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => () => { if (pdf) URL.revokeObjectURL(pdf.url); }, [pdf]);
  const screen: Screen = blocked ? "blocked" : loading ? "wait" : !info ? "failed" : pdf ? "pdf"
    : err ? (err.code === "tvan_no_code" ? "nocode" : "failed")
    : info.pdf && info.captcha && !why ? "captcha" : direct ? "wait"
    : NO_CODE_WHY.includes(why) ? "nocode" : "external";
  const busy = loading ? "Đang kiểm tra nhà cung cấp hóa đơn…" : info?.name ? `Đang lấy bản gốc từ ${info.name}…` : "Đang lấy bản gốc…";
  const file = `${m.seller.tax}_${m.series}_${m.number}.pdf`.replace(/[^\w.-]/g, "_");
  return {
    m, row, info, infoErr, tab, setTab, pdf, err, code, screen, busy, file, frame, body, show, blocked,
    fail: setErr,
    useCode: (c: string, other = false) => {
      setErr(null); setPdf(null);
      if (c === code && other === replace) { setTurn((n) => n + 1); return; }
      setLoading(true); setCode(c); setReplace(other);
    },
    retry: () => { setErr(null); setPdf(null); if (!info) setAgain((n) => n + 1); else setTurn((n) => n + 1); },
  };
}
export type InvoiceViewState = ReturnType<typeof useInvoiceView>;

export function InvoiceTabs({ v }: { v: InvoiceViewState }) {
  return (
    <div className="stattabs" role="tablist" aria-label="Bản thể hiện">
      {([["goc", "Bản gốc"], ["vab", "Bản VAB dựng"]] as const).map(([k, label]) => (
        <button key={k} type="button" role="tab" aria-selected={v.tab === k} onClick={() => v.setTab(k)}>{label}</button>))}
    </div>
  );
}

export function InvoiceBody({ v }: { v: InvoiceViewState }) {
  const { m, info } = v;
  if (v.tab === "vab") return <iframe ref={v.frame as RefObject<HTMLIFrameElement>} className="invwin-frame" title="Bản thể hiện hóa đơn" srcDoc={invoiceHtml(m)} sandbox="allow-same-origin allow-modals" />;
  switch (v.screen) {
    case "blocked": return <>{v.blocked}</>;
    case "wait": return <div role="status">{v.busy}</div>;
    case "pdf": return <>
      <MatchLine matched={v.pdf!.matched} />
      <iframe className="invwin-frame" title="Bản gốc của nhà cung cấp" src={v.pdf!.url} />
    </>;
    case "captcha": return <CaptchaScreen key={v.code} info={info!} body={v.body} code={v.code} onPdf={v.show} onError={v.fail} />;
    case "nocode": return <NoCodeScreen key={v.code} info={info!} m={m} code={v.code} onCode={v.useCode} note={v.err?.message} />;
    case "external": return <ExternalScreen info={info!} m={m} code={v.code} />;
    default: return <FailedScreen info={info} m={m} code={v.code} error={v.err ?? { code: "", message: v.infoErr || "Chưa lấy được thông tin nhà cung cấp hóa đơn." }} onRetry={v.retry} onCode={(c) => v.useCode(c, true)} />;
  }
}

export function InvoiceFoot({ v, onClose, dialog }: { v: InvoiceViewState; onClose: () => void; dialog?: boolean }) {
  const goc = v.tab === "goc";
  return <>
    <span className="small muted">{goc ? (v.pdf && v.info ? `Bản gốc do ${v.info.name} phát hành. VAB không lưu tệp này.` : "") : "Bản VAB dựng từ dữ liệu hóa đơn. Bấm In rồi chọn Lưu thành PDF để có tệp PDF."}</span>
    <span className="spacer" />
    <button type="button" className="btn ghost" onClick={onClose}>Đóng</button>
    {goc ? <>
      {v.pdf && dialog && <a className="btn" href={v.pdf.url} target="_blank" rel="noopener">Mở thẻ riêng</a>}
      {v.pdf && <a className="btn primary" href={v.pdf.url} download={v.file}>Lưu PDF</a>}
    </> : <button type="button" className="btn primary" onClick={() => v.frame.current?.contentWindow?.print()}>In, lưu PDF</button>}
  </>;
}

export function InvoiceViewDialog({ row, onClose, note }: { row: InboxRow; onClose: () => void;  note?: string }) {
  return <InvoiceViewDialogInner key={dialogKey(row)} row={row} onClose={onClose} note={note} />;
}

function InvoiceViewDialogInner({ row, onClose, note }: { row: InboxRow; onClose: () => void; note?: string }) {
  const v = useInvoiceView(row);
  return (
    <Modal wide guard={false} title={`Bản thể hiện hóa đơn ${v.m.series}-${v.m.number}`} onClose={onClose} footer={<InvoiceFoot v={v} onClose={onClose} dialog />}>
      {note && <div className="alert warn" role="status">{note}</div>}
      <InvoiceTabs v={v} />
      <div className="invwin-dialog"><InvoiceBody v={v} /></div>
    </Modal>
  );
}
