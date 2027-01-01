import { useModern } from "../skin";
import { askConfirm, askReason } from "../components/Ask";
import { useEffect, useMemo, useRef, useState } from "react";
import { linkKey } from "../a11y";
import { api, errText } from "../api";
import { DataTable, type Col } from "../components/DataTable";
import { ExportButtons } from "../components/Export";
import { Icon } from "../components/Icons";
import { Modal } from "../components/Modal";
import { initRange, RangeBar } from "../components/RangeBar";
import { dmy, money, moneyZ } from "../format";
import { getHeld, heldEpoch, setHeld } from "../inboxheld";
import { useApp, useLoad } from "../store";
import type { TradeDraft } from "../types";
import { ACCOUNT_STATE, GdtSettingsDialog, followPlan, loadSettings, pickFollow, relText, relations, syncSettings, type GdtAccount, type GdtSettings } from "./gdtTools";
import { openInvoiceWindow } from "../invwin";
import { WorkMenu } from "../components/WorkMenu";
import { InvoiceViewDialog } from "./InvoiceView";
import { InboxBatchDialog } from "./InboxBatch";
import { heldRows, setBridge } from "../gdtheld";
import { oldPayload, readShowOnly, sameSeller, type SugAnswer } from "../suggest";
import { InvoiceReceiptDialog, type RecvInit } from "./Purchase";

export interface InboxRow {
  id?: number; direction: string; source: string; portal: string; seller_tax_code: string; form_no: string; series: string; number: string;
  issue_date: string; party_name: string; party_tax_code: string; net_amount: number | null; vat_amount: number | null; gross_amount: number | null;
  gdt_status: string; has_xml?: boolean; has_detail?: boolean; voucher_no: string | null;
  invoice_status?: string; doc_kind?: string; currency?: string; fx_rate?: string; buyer_tax_code?: string; buyer_mismatch?: boolean;
  rel_nature?: string; rel_form_no?: string; rel_series?: string; rel_number?: string; rel_date?: string;
  detail?: unknown; xml?: string | null;
  skipped?: { reason: string; by: string; at: string } | null;
}
const SOURCE: Record<string, string> = { gdt: "Cổng thuế", xml: "Tệp XML", tvan: "TVAN", hddt_conn: "hddt_conn" };
export const KIND: Record<string, string> = { vat: "HĐ GTGT", sales: "HĐ bán hàng", delivery: "Phiếu xuất kho", other: "Khác" };
export const STATUS: Record<string, string> = { "1": "Mới", "2": "Thay thế", "3": "Điều chỉnh", "4": "Bị thay thế", "5": "Bị điều chỉnh", "6": "Bị hủy" };
export const kindOf = (r: InboxRow) => r.doc_kind || ({ "1": "vat", "2": "sales", "6": "delivery" } as Record<string, string>)[(r.form_no ?? "").trim()] || "other";

export const noVoucherReason = (r: InboxRow): string =>
  kindOf(r) === "delivery" ? "Phiếu xuất kho, không phải hóa đơn thuế: chỉ đối chiếu kho"
    : r.invoice_status === "4" ? "Đã bị thay thế trên Cổng: lập theo hóa đơn thay thế"
    : r.invoice_status === "6" ? "Đã bị hủy trên Cổng"
    : r.skipped ? `Bỏ qua: ${r.skipped.reason}` : "";

export const splitInbox = (rows: InboxRow[]) => ({
  pending: rows.filter((r) => !r.voucher_no && !noVoucherReason(r)),
  done: rows.filter((r) => !!r.voucher_no),
  other: rows.filter((r) => !r.voucher_no && !!noVoucherReason(r)),
});

export const syncChannels = (direction: string) => [
  { portal: "standard", status: "5", label: "Hóa đơn có mã" },
  { portal: "standard", status: "6", label: "Hóa đơn không mã" },
  ...(direction === "purchase" ? [{ portal: "pos", status: "8", label: "Hóa đơn máy tính tiền" }] : []),
];

export const monthWindows = (from: string, to: string): [string, string][] => {
  const out: [string, string][] = [];
  const end = new Date(`${to}T00:00:00Z`);
  let d = new Date(`${from}T00:00:00Z`);
  while (d <= end && out.length < 120) {
    const last = new Date(Date.UTC(d.getUTCFullYear(), d.getUTCMonth() + 1, 0));
    out.push([d.toISOString().slice(0, 10), (last < end ? last : end).toISOString().slice(0, 10)]);
    d = new Date(Date.UTC(d.getUTCFullYear(), d.getUTCMonth() + 1, 1));
  }
  return out;
};

const readText = (f: Blob) => new Promise<string>((res, rej) => { const r = new FileReader(); r.onload = () => res(String(r.result ?? "")); r.onerror = () => rej(r.error); r.readAsText(f); });
const sleep = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));
export type GdtPace = Pick<GdtSettings, "delayMs" | "retryWaitS" | "retries">;
export async function gdtCall<T>(f: () => Promise<T>, note: (s: string) => void, pause: (ms: number) => Promise<void> = sleep,
  pace: GdtPace = { delayMs: 2000, retryWaitS: 60, retries: 3 }): Promise<T> {
  for (let k = 0; ; k++) {
    await pause(pace.delayMs);
    try { return await f(); } catch (e) {
      if (k >= pace.retries || !/\b429\b/.test(errText(e))) throw e;
      note(`Cổng báo gọi quá nhiều (lỗi 429): chờ ${pace.retryWaitS} giây rồi thử lại (lần ${k + 1}/${pace.retries})…`);
      await pause(pace.retryWaitS * 1000);
    }
  }
}

export const otherCompany = (taxCode: string, company: string) => {
  const ten = (x: string) => x.replace(/\D/g, "").slice(0, 10);
  return ten(taxCode).length === 10 && ten(company).length === 10 && ten(taxCode) !== ten(company);
};

export interface Coverage { portal: string; status: string; from: string; to: string; total: number; fetched: number; at: string }
export interface Dataset { format: "vab-hddt-dataset"; version: 1; company_tax_code: string; direction: string; saved_at?: string; coverage: Coverage[]; invoices: InboxRow[] }

export const invKey = (r: InboxRow) =>
  [r.direction, (r.seller_tax_code ?? "").trim(), (r.form_no ?? "").trim(), (r.series ?? "").trim().toUpperCase(), (r.number ?? "").trim().replace(/^0+(?=\d)/, "")].join("|");

export function mergeRows(base: InboxRow[], add: InboxRow[]): InboxRow[] {
  const m = new Map(base.map((r) => [invKey(r), r]));
  for (const r of add) {
    const k = invKey(r);
    const o = m.get(k);
    if (!o) { m.set(k, r); continue; }
    const filled = Object.fromEntries(Object.entries(r).filter(([, v]) => v !== "" && v !== null && v !== undefined));
    m.set(k, { ...o, ...filled, detail: r.detail ?? o.detail, xml: r.xml ?? o.xml, voucher_no: o.voucher_no } as InboxRow);
  }
  return [...m.values()];
}

const str = (v: unknown) => (v === null || v === undefined ? "" : String(v));
const num = (v: unknown) => (v === null || v === undefined || v === "" || Number.isNaN(Number(v)) ? null : Number(v));

const dsDir = (v: unknown, fallback: string) => { const d = str(v).toLowerCase(); return d === "purchase" ? "purchase" : d === "sold" || d === "sales" || d === "sale" ? "sold" : fallback; };

export function readDataset(text: string, direction: string): { invoices: InboxRow[]; company: string; coverage: Coverage[] } {
  const j = JSON.parse(text.replace(/^\uFEFF/, ""));
  const root = (j?.dataset ?? j) as Record<string, unknown>;
  const meta = (root.meta ?? {}) as Record<string, unknown>;
  const list = (root.invoices ?? root.documents) as Record<string, unknown>[] | undefined;
  if (!Array.isArray(list)) throw new Error("Tệp không có danh sách hóa đơn.");
  const dir = dsDir(root.direction ?? meta.direction, direction);
  const invoices = list.map((item): InboxRow => {
    if (item && "seller_tax_code" in item) return { ...(item as unknown as InboxRow), direction: str(item.direction) || dir, voucher_no: null };
    const norm = item?.normalized as Record<string, unknown> | undefined;
    const x = (norm && typeof norm === "object" ? { ...norm, raw: item.rawDetail ?? norm.rawDetail ?? item.rawSummary ?? norm.rawSummary } : item ?? {}) as Record<string, unknown>;
    const seller = (x.seller ?? {}) as Record<string, unknown>;
    const buyer = (x.buyer ?? {}) as Record<string, unknown>;
    const am = (x.amounts ?? {}) as Record<string, unknown>;
    const rel = (x.relation ?? {}) as Record<string, unknown>;
    const orig = (rel.original ?? {}) as Record<string, unknown>;
    const rowDir = dsDir(x.direction, dir);
    const sellerTax = str(x.sellerTax ?? seller.taxCode ?? x.nbmst);
    const buyerTax = str(x.buyerTax ?? buyer.taxCode ?? x.nmmst);
    const purchase = rowDir === "purchase";
    const relKindText = str(rel.kind) === "replacement" ? "Thay thế" : str(rel.kind) === "adjustment" ? "Điều chỉnh" : "";
    return {
      direction: rowDir, source: "hddt_conn", portal: /sco|pos/.test(str(x.invoiceSource ?? x.source)) ? "pos" : "standard",
      seller_tax_code: sellerTax, form_no: str(x.templateNo ?? x.khmshdon), series: str(x.series ?? x.symbol ?? x.khhdon), number: str(x.invoiceNo ?? x.shdon),
      issue_date: str(x.issueDate ?? x.tdlap).slice(0, 10),
      party_name: purchase ? str(x.sellerName ?? seller.name ?? x.nbten) : str(x.buyerName ?? buyer.name ?? x.nmten),
      party_tax_code: purchase ? sellerTax : buyerTax,
      net_amount: num(x.subtotal ?? x.beforeVat ?? x.totalBeforeTax ?? am.beforeTax ?? am.subtotal ?? x.tgtcthue),
      vat_amount: num(x.vatAmount ?? x.vat ?? x.totalTax ?? am.tax ?? am.vat ?? x.tgtthue),
      gross_amount: num(x.grandTotal ?? x.totalAmount ?? x.total ?? am.total ?? x.tgtttbso),
      gdt_status: str(x.processingStatus ?? x.ttxly), invoice_status: str(x.invoiceStatus ?? x.status ?? x.tthai),
      currency: str(x.currency ?? x.dvtte), fx_rate: num(x.exchangeRate ?? x.tgia) ?? undefined, buyer_tax_code: buyerTax,
      ...(relKindText || orig.series ? {
        rel_nature: relKindText || str(rel.description), rel_form_no: str(orig.templateNo), rel_series: str(orig.series),
        rel_number: str(orig.invoiceNo), rel_date: str(orig.issuedAt).slice(0, 10),
      } : {}),
      voucher_no: null, detail: (x.raw ?? x.detail ?? undefined) as unknown,
    } as InboxRow;
  }).filter((r) => r.seller_tax_code && r.series && r.number);
  const company = str(root.company_tax_code ?? meta.accountTaxCode ?? root.accountTaxCode);
  return { invoices, company, coverage: Array.isArray(root.coverage) ? (root.coverage as Coverage[]) : [] };
}

const DS_FIELDS = ["direction", "source", "portal", "seller_tax_code", "form_no", "series", "number", "issue_date", "party_name", "party_tax_code",
  "net_amount", "vat_amount", "gross_amount", "gdt_status", "invoice_status", "doc_kind", "currency", "fx_rate", "buyer_tax_code",
  "rel_nature", "rel_form_no", "rel_series", "rel_number", "rel_date", "detail", "xml"] as const;
export const toCore = (r: InboxRow) => Object.fromEntries(DS_FIELDS.map((k) => [k, (r as unknown as Record<string, unknown>)[k] ?? null]).filter(([, v]) => v !== null));

const portalDetail = (r: InboxRow) => api.post<unknown>("/gdt/detail", { portal: r.portal, seller_tax_code: r.seller_tax_code, form_no: r.form_no, series: r.series, number: r.number });
setBridge({ pack: toCore, read: (text) => readDataset(text, "purchase"), detail: (r, note) => gdtCall(() => portalDetail(r), note, undefined, loadSettings()) });

interface QueryOut { items: InboxRow[]; fetched: number; total: number; next_cursor: string | null; done: boolean; foreign?: number }

function GdtDialog({ direction, from, to, onClose, addRows, fetchDetails, getRows }: {
  direction: string; from: string; to: string; onClose: () => void;
  addRows: (rows: InboxRow[], cov: Coverage[]) => Promise<void>; fetchDetails: (note: (s: string) => void) => Promise<string>;
  getRows: () => InboxRow[];
}) {
  const [settings, setSettings] = useState(loadSettings);
  useEffect(() => { void syncSettings().then(setSettings); }, []);
  const [cfg, setCfg] = useState(false);
  const st = useLoad(() => api.get<{ logged_in: boolean; username: string; saved?: GdtAccount }>("/gdt/status"), []);
  const company = useLoad(() => api.get<{ tax_code?: string }>("/company").catch(() => ({} as { tax_code?: string })), []);
  const [img, setImg] = useState("");
  const [f, setF] = useState({ username: "", password: "", captcha: "" });
  const [msg, setMsg] = useState<string[]>([]);
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const [detail, setDetail] = useState(true);
  const [manual, setManual] = useState(false);
  const saved = st.data?.saved;
  const bySaved = saved?.state === "ready" && !manual;
  const codeRef = useRef<HTMLInputElement>(null);
  const loadCaptcha = async (keepErr = false) => { if (!keepErr) setErr(""); setF((x) => ({ ...x, captcha: "" })); try { setImg((await api.post<{ image: string }>("/gdt/captcha", {})).image); } catch (e) { setErr(errText(e)); } };
  const asked = useRef(false);
  const login = async () => {
    if (bySaved ? !f.captcha.trim() : !f.username.trim() || !f.password || !f.captcha.trim()) { setErr(bySaved ? "Nhập mã xác nhận." : "Nhập tên đăng nhập, mật khẩu và mã xác nhận."); return; }
    setBusy(true); setErr("");
    try { await api.post("/gdt/login", bySaved ? { saved: true, captcha: f.captcha.trim() } : { username: f.username.trim(), password: f.password, captcha: f.captcha.trim() }); setF({ ...f, password: "", captcha: "" }); setImg(""); asked.current = false; st.reload(); }
    catch (e) { setErr(errText(e)); st.reload(); void loadCaptcha(true).then(() => codeRef.current?.focus()); } finally { setBusy(false); }
  };
  useEffect(() => {
    if (asked.current || !st.data || st.data.logged_in || st.data.saved?.state !== "ready") return;
    asked.current = true;
    void loadCaptcha().then(() => codeRef.current?.focus());
  }, [st.data]);
  const followRelated = async (note: (s: string) => void) => {
    const plan = followPlan(getRows(), from, to, settings.followMonths, new Date().toISOString().slice(0, 10));
    if (!plan.queries.length) return "Hóa đơn đối ứng: không cần tra cứu thêm ngoài kỳ.";
    let found = 0; const errs: string[] = [];
    for (const [i, fq] of plan.queries.entries()) {
      const who = fq.sellers.slice(0, 3).join(", ") + (fq.sellers.length > 3 ? "…" : "");
      note(`Tra cứu hóa đơn đối ứng ${i + 1}/${plan.queries.length}: ${dmy(fq.from)}${fq.to !== fq.from ? ` đến ${dmy(fq.to)}` : ""}, MST người bán ${who}…`);
      try {
        let cursor: string | null = null; const got: InboxRow[] = [];
        for (let p = 0; p < 100; p++) {
          const r: QueryOut = await gdtCall(() => api.post<QueryOut>("/gdt/query", { direction, portal: fq.portal, status: fq.status, from: fq.from, to: fq.to, cursor, delay_ms: settings.delayMs }), note, undefined, settings);
          got.push(...r.items.map((x) => ({ ...x, voucher_no: null })));
          if (r.done || !r.next_cursor) break;
          cursor = r.next_cursor;
        }
        const keep = pickFollow(fq, got);
        found += keep.length;
        if (keep.length) await addRows(keep, []);
      } catch (e) { errs.push(`${dmy(fq.from)}: ${errText(e)}`); if (/gdt_other_company|khác mã số thuế|đăng nhập/i.test(errText(e))) break; }
    }
    return `Hóa đơn đối ứng ngoài kỳ: ${plan.queries.length} lượt tra cứu, tìm thấy ${found} hóa đơn.${plan.dropped ? ` Còn ${plan.dropped} lượt chưa tra cứu (tối đa 60 lượt mỗi lần): bấm Tra cứu lần nữa.` : ""}${errs.length ? " Lỗi: " + errs.slice(0, 5).join("; ") : ""}`;
  };
  const run = async () => {
    setBusy(true); setErr("");
    const out: string[] = [];
    const show = (line?: string) => setMsg(line ? [...out, line] : [...out]);
    for (const ch of syncChannels(direction)) {
      let got = 0; let total = 0; let foreign = 0; const errs: string[] = []; const rows: InboxRow[] = []; const cov: Coverage[] = [];
      for (const [wf, wt] of monthWindows(from, to)) {
        let cursor: string | null = null; let wt0 = 0; let wg = 0;
        try {
          for (let i = 0; i < 100; i++) {
            const r: QueryOut = await gdtCall(() => api.post<QueryOut>("/gdt/query", { direction, portal: ch.portal, status: ch.status, from: wf, to: wt, cursor, delay_ms: settings.delayMs }), (m) => show(m), undefined, settings);
            rows.push(...r.items.map((x) => ({ ...x, voucher_no: null })));
            got += r.fetched; wg += r.fetched; foreign += r.foreign ?? 0; if (!cursor) { total += r.total; wt0 = r.total; }
            show(`${ch.label}, ${dmy(wf)} đến ${dmy(wt)}: đã lấy ${got}…`);
            if (r.done || !r.next_cursor) break;
            cursor = r.next_cursor;
          }
          cov.push({ portal: ch.portal, status: ch.status, from: wf, to: wt, total: wt0, fetched: wg, at: new Date().toISOString() });
        } catch (e) { errs.push(`${dmy(wf)} đến ${dmy(wt)}: ${errText(e)}`); if (/gdt_other_company|khác mã số thuế/.test(errText(e))) break; }
      }
      await addRows(rows, cov);
      out.push(`${ch.label} (trạng thái ${ch.status}): Cổng báo ${total}, đã lấy ${got}.${foreign ? ` Bỏ qua ${foreign} hóa đơn không phải của công ty.` : ""}${errs.length ? " Lỗi: " + errs.join("; ") : ""}`);
      show();
    }
    if (settings.followRelated) { out.push(await followRelated((m) => show(m))); show(); }
    if (detail) { out.push(await fetchDetails((m) => show(m))); show(); }
    out.push("Danh sách chỉ nằm trong trình duyệt, chưa lưu: bấm Lưu dataset để giữ lại.");
    show(); setBusy(false); st.reload();
  };
  const logged = st.data?.logged_in;
  const openAccount = () => { onClose(); location.hash = "/system/gdt"; };
  if (cfg) return <GdtSettingsDialog onClose={() => setCfg(false)} onSaved={(s) => setSettings(s)} />;
  return (
    <Modal guard={false} title="Tra cứu hóa đơn trên Cổng hóa đơn điện tử" onClose={onClose}
      footer={<>
        {logged && <button className="btn ghost" disabled={busy} onClick={async () => { await api.post("/gdt/logout", {}).catch(() => null); st.reload(); }}>Đăng xuất Cổng</button>}
        <button className="btn ghost" disabled={busy} title="Thời gian chờ giữa các lần gọi Cổng, tra cứu hóa đơn đối ứng" onClick={() => setCfg(true)}>Cấu hình</button>
        <span className="spacer" /><button className="btn ghost" onClick={onClose}>Đóng</button>
        {logged ? <button className="btn primary" disabled={busy} onClick={run}>Tra cứu</button> : <button className="btn primary" disabled={busy || !img} onClick={login}>Đăng nhập</button>}
      </>}>
      {err && <div className="alert err" role="alert">{err}</div>}
      {msg.length > 0 && <div className="alert ok">{msg.map((m, i) => <div key={i}>{m}</div>)}</div>}
      {st.loading && !st.data ? <p className="muted">Đang kiểm tra…</p> : logged ? (
        <>
          <p>Đang đăng nhập Cổng với tài khoản <b>{st.data?.username}</b>. Bấm Tra cứu để lấy hóa đơn {direction === "purchase" ? "mua vào" : "bán ra"} từ {dmy(from)} đến {dmy(to)} vào dataset: có mã, không mã{direction === "purchase" ? ", máy tính tiền" : ""}. Không lưu vào dữ liệu kế toán.</p>
          {otherCompany(st.data?.username ?? "", company.data?.tax_code ?? "") && <div className="alert err" role="alert">Tài khoản Cổng {st.data?.username} khác mã số thuế của công ty ({company.data?.tax_code}): hóa đơn lấy về sẽ là của đơn vị khác. Đăng xuất Cổng và đăng nhập bằng tài khoản của công ty.</div>}
          <p className="muted small">Cổng chỉ cho tra cứu trong một tháng và chặn khi gọi dồn: VAB chia kỳ theo tháng, mỗi lần gọi cách nhau {settings.delayMs} mili giây, gặp lỗi 429 thì chờ {settings.retryWaitS} giây rồi thử lại. {settings.followRelated ? `Hóa đơn đối ứng ngoài kỳ được tra cứu thêm (tìm hóa đơn thay thế, điều chỉnh trong ${settings.followMonths} tháng sau kỳ).` : "Không tra cứu hóa đơn đối ứng ngoài kỳ."} Đổi ở nút Cấu hình bên dưới.</p>
          <label className="chk"><input type="checkbox" checked={detail} onChange={(e) => setDetail(e.target.checked)} /> Lấy luôn chi tiết hàng hóa của hóa đơn (chậm hơn, cần để lập chứng từ)</label>
        </>
      ) : (
        <>
          {saved && ACCOUNT_STATE[saved.state] && <div className="alert warn">{ACCOUNT_STATE[saved.state]}</div>}
          {!bySaved && location.protocol !== "https:" && <div className="alert warn">Trang đang chạy HTTP, mật khẩu Cổng đi qua mạng nội bộ không mã hóa. Nên mở VAB Web bằng địa chỉ HTTPS.</div>}
          {bySaved
            ? <p>Đăng nhập Cổng bằng tài khoản đã lưu <b>{saved?.username}</b>: chỉ cần nhập mã xác nhận.</p>
            : <p className="muted small">Dùng tài khoản tra cứu hóa đơn điện tử của doanh nghiệp. Mật khẩu nhập ở đây chỉ gửi tới Cổng qua lõi VAB, không lưu lại.{saved?.state === "none" ? <> Để lần sau chỉ nhập mã xác nhận, lưu tài khoản ở <a className="link" role="button" tabIndex={0} onKeyDown={linkKey} onClick={openAccount}>Thiết lập, Cổng hóa đơn điện tử</a>.</> : null}</p>}
          <div className="form2">
            {!bySaved && <>
              <label>Tên đăng nhập (mã số thuế)</label><input aria-label="Tên đăng nhập Cổng" autoComplete="off" value={f.username} onChange={(e) => setF({ ...f, username: e.target.value })} />
              <label>Mật khẩu</label><input type="password" aria-label="Mật khẩu Cổng" autoComplete="off" value={f.password} onChange={(e) => setF({ ...f, password: e.target.value })} />
            </>}
            <label>Mã xác nhận</label>
            <div>
              {img ? <img src={img} alt="Mã xác nhận" style={{ height: 40, verticalAlign: "middle", background: "#fff" }} /> : null}{" "}
              <button className="btn small" onClick={() => void loadCaptcha()}>{img ? "Đổi mã" : "Lấy mã xác nhận"}</button>{" "}
              <input ref={codeRef} aria-label="Mã xác nhận" autoComplete="off" className="u-w-110" value={f.captcha} onChange={(e) => setF({ ...f, captcha: e.target.value })}
                onKeyDown={(e) => { if (e.key === "Enter" && img && !busy) { e.preventDefault(); void login(); } }} />
            </div>
          </div>
          {saved?.state === "ready" && <p className="small"><a className="link" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => { setErr(""); setManual(!manual); }}>{manual ? `Dùng tài khoản đã lưu ${saved.username}` : "Đăng nhập bằng tài khoản khác"}</a></p>}
        </>
      )}
    </Modal>
  );
}

export function InboxView() {
  const { openTrade, objects, company: book, dataRev } = useApp();
  const kept = getHeld<Dataset>(book);
  const epoch = useRef(heldEpoch()).current;
  const company = useLoad(() => api.get<{ tax_code?: string }>("/company").catch(() => ({} as { tax_code?: string })), []);
  const ctax = company.data?.tax_code ?? "";
  const [ds, setDsState] = useState<Dataset | null>(kept.ds);
  const [dirty, setDirty] = useState(kept.dirty);
  const setDs = (d: Dataset | null, isDirty = true) => { setHeld(epoch, d, isDirty); setDsState(d); setDirty(!!d && isDirty); };
  const [recv, setRecv] = useState<RecvInit | null>(null);
  const [batch, setBatch] = useState<InboxRow[] | null>(null);
  const [direction, setDirection] = useState(kept.ds?.direction ?? "purchase");
  const [range, setRange] = useState(() => initRange("month"));
  const [q, setQ] = useState("");
  const [show, setShow] = useState<"pending" | "all" | "other" | "rel">("pending");
  const [kind, setKind] = useState("");
  const [gdt, setGdt] = useState(false);
  const [msg, setMsg] = useState("");
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState("");
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [view, setView] = useState<InboxRow | null>(null);
  const [viewNote, setViewNote] = useState("");
  const fileRef = useRef<HTMLInputElement>(null);
  const dsRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!ds?.company_tax_code || !ctax || !otherCompany(ds.company_tax_code, ctax)) return;
    setErr(`Đã đóng danh sách hóa đơn của MST ${ds.company_tax_code} vì không phải của công ty đang mở (${ctax}).`);
    setDs(null, false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [ds, ctax]);

  useEffect(() => {
    if (!dirty) return;
    const warn = (e: BeforeUnloadEvent) => { e.preventDefault(); };
    window.addEventListener("beforeunload", warn);
    return () => window.removeEventListener("beforeunload", warn);
  }, [dirty]);

  const rows = useMemo(() => (ds && ds.direction === direction ? ds.invoices : []), [ds, direction]);
  const rel = useMemo(() => relations(rows), [rows]);
  const inR = (r: InboxRow) => !r.issue_date || (r.issue_date >= range.from && r.issue_date <= range.to);
  const inRange = show === "rel" ? rows.filter((r) => { const i = rel.get(r); return !!i && (inR(r) || i.others.some(inR)); }) : rows.filter(inR);
  const text = q.trim().toLowerCase();
  const found = text ? inRange.filter((r) => [r.number, r.series, r.party_name, r.party_tax_code].some((v) => (v ?? "").toLowerCase().includes(text))) : inRange;
  const split = splitInbox(found);
  const shown = (show === "pending" ? split.pending : show === "other" ? split.other : found)
    .filter((r) => !kind || kindOf(r) === kind)
    .sort((a, b) => (b.issue_date || "").localeCompare(a.issue_date || ""));

  const markBooked = async (d: Dataset): Promise<Dataset> => {
    try {
      const keys = d.invoices.map((r) => ({ seller_tax_code: r.seller_tax_code, series: r.series, number: r.number }));
      const out: string[] = [];
      for (let i = 0; i < keys.length; i += 2000) out.push(...await api.ask<string[]>("/gdt/booked", { direction: d.direction, keys: keys.slice(i, i + 2000) }));
      const skip: InboxRow["skipped"][] = [];
      for (let i = 0; i < keys.length; i += 2000) skip.push(...await api.ask<InboxRow["skipped"][]>("/gdt/skipped", { direction: d.direction, keys: keys.slice(i, i + 2000) }).catch(() => []));
      return { ...d, invoices: d.invoices.map((r, i) => ({ ...r, voucher_no: out[i] || null, skipped: skip[i] ?? null })) };
    } catch { return d; }
  };
  const setSkip = async (r: InboxRow, on: boolean) => {
    const no = `${r.series}-${r.number}`;
    const reason = on ? await askReason("Không lập chứng từ cho hóa đơn", `Hóa đơn ${no} của ${r.party_name} ra khỏi danh sách chờ, xem lại ở mục Phiếu xuất kho, bị thay thế, bị hủy, bỏ qua. Sổ và tờ khai không đổi. Nêu lý do:`, { ok: "Bỏ qua hóa đơn" }) : null;
    if (on ? !reason : !(await askConfirm("Đưa hóa đơn về danh sách chờ", `Bỏ đánh dấu bỏ qua của hóa đơn ${no}. Lý do đã ghi: ${r.skipped?.reason ?? ""}`, { ok: "Đưa về danh sách chờ" }))) return;
    setErr(""); setMsg("");
    try {
      await api.put("/gdt/skipped", { direction, keys: [{ seller_tax_code: r.seller_tax_code, series: r.series, number: r.number }], reason });
      const now = getHeld<Dataset>(book);
      if (now.ds) setDs(await markBooked(now.ds), now.dirty);
      setMsg(on ? `Đã bỏ qua hóa đơn ${no}.` : `Hóa đơn ${no} đã về danh sách chờ.`);
    } catch (e) { setErr(errText(e)); }
  };
  useEffect(() => {
    const now = getHeld<Dataset>(book);
    if (!now.ds?.invoices.length) return;
    let live = true;
    void markBooked(now.ds).then((d) => {
      const cur = getHeld<Dataset>(book);
      if (!live || !cur.ds || cur.ds !== now.ds) return;
      if (d.invoices.some((r, i) => r.voucher_no !== cur.ds!.invoices[i].voucher_no || r.skipped?.reason !== cur.ds!.invoices[i].skipped?.reason)) setDs(d, cur.dirty);
    });
    return () => { live = false; };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [dataRev, book]);
  const addRows = async (add: InboxRow[], cov: Coverage[] = [], mark = true) => {
    const held = getHeld<Dataset>(book).ds;
    const base: Dataset = held && held.direction === direction ? held : { format: "vab-hddt-dataset", version: 1, company_tax_code: ctax, direction, coverage: [], invoices: [] };
    const next: Dataset = { ...base, invoices: mergeRows(base.invoices, add), coverage: [...base.coverage, ...cov] };
    setDs(mark ? await markBooked(next) : next);
  };
  const detailOf = portalDetail;
  const fetchDetails = async (note: (s: string) => void) => {
    const pace = loadSettings();
    const todo = (getHeld<Dataset>(book).ds?.invoices ?? []).filter((r) => r.direction === direction && r.source === "gdt" && !r.detail && !r.xml && !r.voucher_no && !noVoucherReason(r)
      && (!r.issue_date || (r.issue_date >= range.from && r.issue_date <= range.to)));
    let ok = 0; const bad: string[] = [];
    for (const r of todo) {
      try {
        const detail = await gdtCall(() => detailOf(r), note, undefined, pace);
        await addRows([{ ...r, detail }], [], false);
        ok++; note(`Đã lấy chi tiết ${ok}/${todo.length} hóa đơn…`);
      } catch (e) { bad.push(`${r.series}-${r.number}: ${errText(e)}`); if (/đăng nhập|khác mã số thuế/i.test(errText(e))) break; }
    }
    return `Đã lấy chi tiết hàng hóa của ${ok}/${todo.length} hóa đơn.${bad.length ? " Không lấy được: " + bad.slice(0, 10).join("; ") + (bad.length > 10 ? "…" : "") : ""}`;
  };

  const upload = async (file: File) => {
    setErr(""); setMsg("");
    try {
      const r = await api.upload<{ items: InboxRow[]; skipped: string[] }>("/gdt/parse", file, { direction, source: "xml" });
      await addRows(r.items.map((x) => ({ ...x, voucher_no: null })));
      setMsg(`Đã đọc ${r.items.length} hóa đơn vào dataset (chưa lưu).${r.skipped.length ? " Bỏ qua: " + r.skipped.join("; ") : ""}`);
    } catch (e) { setErr(errText(e)); }
  };
  const openDs = async (file: File) => {
    setErr(""); setMsg("");
    if (dirty && !(await askConfirm("Mở dataset khác", "Dataset đang mở chưa lưu. Mở tệp khác thì mất danh sách này.", { ok: "Bỏ danh sách, mở tệp", danger: true }))) return;
    try {
      const r = readDataset(await readText(file), direction);
      if (r.company && ctax && otherCompany(r.company, ctax)) throw new Error(`Dataset của MST ${r.company}, không phải của công ty (${ctax}).`);
      const own = r.invoices.filter((x) => !otherCompany(x.direction === "purchase" ? x.buyer_tax_code ?? "" : x.seller_tax_code, ctax));
      const dir = own[0]?.direction ?? r.invoices[0]?.direction ?? direction;
      setDirection(dir);
      const days = own.filter((x) => x.direction === dir && x.issue_date).map((x) => x.issue_date.slice(0, 10)).sort();
      if (days.length) setRange({ ...range, key: "custom" as typeof range.key, from: days[0], to: days[days.length - 1] });
      setDs(await markBooked({ format: "vab-hddt-dataset", version: 1, company_tax_code: ctax || r.company, direction: dir, coverage: r.coverage, invoices: own.filter((x) => x.direction === dir) }), false);
      setMsg(`Đã mở dataset ${file.name}: ${own.length} hóa đơn.${r.invoices.length - own.length ? ` Bỏ qua ${r.invoices.length - own.length} hóa đơn không phải của công ty.` : ""}`);
    } catch (e) { setErr(e instanceof SyntaxError ? "Tệp không phải JSON hợp lệ." : errText(e)); }
  };
  const saveDs = () => {
    if (!ds) return;
    const d: Dataset = { ...ds, company_tax_code: ctax || ds.company_tax_code, saved_at: new Date().toISOString(), invoices: ds.invoices.map((r) => ({ ...r, voucher_no: null })) };
    const name = `HDDT_${d.company_tax_code || "VAB"}_${d.direction === "purchase" ? "MUAVAO" : "BANRA"}_${d.saved_at!.slice(0, 10)}.json`;
    const a = document.createElement("a");
    a.href = URL.createObjectURL(new Blob([JSON.stringify(d)], { type: "application/json" }));
    a.download = name; a.click(); setTimeout(() => URL.revokeObjectURL(a.href), 1000);
    setDs({ ...ds, saved_at: d.saved_at }, false);
    setMsg(`Đã lưu dataset ${name} (${d.invoices.length} hóa đơn) về máy của bạn.`);
  };
  const closeDs = async () => {
    if (dirty && !(await askConfirm("Đóng dataset", "Dataset chưa lưu. Đóng thì mất danh sách này.", { ok: "Đóng, không lưu", danger: true }))) return;
    setDs(null, false); setMsg("");
  };
  const draftFor = async (r: InboxRow, note: (s: string) => void) => {
    let inv = r;
    if (!r.detail && !r.xml) { inv = { ...r, detail: await gdtCall(() => detailOf(r), note, undefined, loadSettings()) }; await addRows([inv], [], false); }
    const draft = await api.post<TradeDraft>("/gdt/draft-from", { invoice: toCore(inv) });
    if (draft.kind === "purchase" && draft.suggest && draft.suggest !== "off") {
      try { draft.answer = await api.post<SugAnswer>("/gdt/suggest", { invoice: toCore(inv), old: oldPayload(sameSeller(heldRows(), inv), toCore), show_only: readShowOnly() }); } catch {  }
    }
    return draft;
  };
  const makeVoucher = async (r: InboxRow) => {
    setErr(""); setBusy(invKey(r));
    try {
      let inv = r;
      if (!r.detail && !r.xml) { inv = { ...r, detail: await detailOf(r) }; await addRows([inv], [], false); }
      const draft = await api.post<TradeDraft>("/gdt/draft-from", { invoice: toCore(inv) });
      openTrade({ kind: draft.kind === "sale" ? "sale" : "purchase", draft, source: inv, _n: Date.now() });
    } catch (e) { setErr(errText(e)); } finally { setBusy(""); }
  };
  const receiveFor = (r: InboxRow) => {
    const tax = (r.seller_tax_code || r.party_tax_code || "").trim();
    const o = objects.find((x) => x.active && (x.tax_code ?? "").trim() === tax && (x.kind === "supplier" || x.roles?.some((y) => y.role === "supplier" && y.active)));
    setRecv({
      partner: o?.code ?? "", form_no: r.form_no || "1", series: r.series, number: r.number, date: r.issue_date,
      note: o ? undefined : `Chưa có nhà cung cấp mã số thuế ${tax} trong danh mục: thêm ở Danh mục, Nhà cung cấp, hoặc chọn nhà cung cấp dưới đây.`,
    });
  };
  const viewInvoice = async (r: InboxRow) => {
    setErr("");
    const has = !!(r.detail || r.xml || r.source !== "gdt");
    const win = openInvoiceWindow(has ? { kind: "ready", row: r } : { kind: "loading" });
    if (win) {
      if (has) return;
      setBusy(invKey(r));
      try { const inv = { ...r, detail: await detailOf(r) }; await addRows([inv], [], false); win.set({ kind: "ready", row: inv }); }
      catch (e) { win.set({ kind: "nodetail", row: r, error: errText(e) }); }
      finally { setBusy(""); }
      return;
    }
    setViewNote("Không mở được cửa sổ riêng nên VAB hiện hóa đơn ngay trong trang. Nếu trình duyệt chặn cửa sổ bật lên: bấm biểu tượng chặn ở thanh địa chỉ, chọn luôn cho phép với trang này, rồi bấm PDF lại.");
    if (has) { setView(r); return; }
    setBusy(invKey(r));
    try { const inv = { ...r, detail: await detailOf(r) }; await addRows([inv], [], false); setView(inv); }
    catch (e) { setErr(`Chưa lấy được chi tiết hóa đơn từ Cổng (${errText(e)}): bản thể hiện chỉ có số liệu tổng.`); setView(r); }
    finally { setBusy(""); }
  };
  const downloadXml = (r: InboxRow) => {
    const a = document.createElement("a");
    a.href = URL.createObjectURL(new Blob([r.xml ?? ""], { type: "application/xml" }));
    a.download = `${r.series}-${r.number}.xml`; a.click(); setTimeout(() => URL.revokeObjectURL(a.href), 1000);
  };
  const cols: Col<InboxRow>[] = [
    { key: "d", title: "Ngày hóa đơn", width: 100, render: (r) => dmy(r.issue_date) },
    { key: "s", title: "Ký hiệu", width: 90, render: (r) => r.series },
    { key: "n", title: "Số hóa đơn", width: 95, render: (r) => r.number },
    { key: "k", title: "Loại", width: 105, render: (r) => <>{KIND[kindOf(r)]}{r.invoice_status && r.invoice_status !== "1" ? <div className={`badge ${["4", "6"].includes(r.invoice_status) ? "err" : "warn"}`}>{STATUS[r.invoice_status] ?? r.invoice_status}</div> : null}{r.gdt_status === "6" ? <div className="small muted">Không mã</div> : r.portal === "pos" ? <div className="small muted">Máy tính tiền</div> : null}</> },
    { key: "p", title: direction === "purchase" ? "Người bán" : "Người mua", render: (r) => <>{r.party_name}<div className="small muted">{r.party_tax_code}</div></> },
    { key: "net", title: "Tiền hàng", width: 125, align: "right", render: (r) => moneyZ(r.net_amount ?? 0), sum: (r) => r.net_amount ?? 0 },
    { key: "vat", title: "Tiền thuế", width: 110, align: "right", render: (r) => money(r.vat_amount ?? 0), sum: (r) => r.vat_amount ?? 0 },
    { key: "g", title: "Tổng thanh toán", width: 130, align: "right", render: (r) => <>{moneyZ(r.gross_amount ?? 0)}{r.currency && r.currency !== "VND" ? <div className="badge warn" title={`Tỷ giá trên hóa đơn ${r.fx_rate || "?"}`}>{r.currency}</div> : null}</>, sum: (r) => r.gross_amount ?? 0 },
    { key: "rel", title: "Quan hệ", width: 190, render: (r) => { const i = rel.get(r); return i ? <span className={`small${i.others.length ? "" : " warn"}`}>{relText(i, range.from, range.to)}</span> : null; } },
    { key: "src", title: "Nguồn", width: 95, render: (r) => <>{SOURCE[r.source] ?? r.source}{r.detail || r.xml ? <div className="small muted">Có chi tiết</div> : null}</> },
    { key: "v", title: "Chứng từ", width: direction === "purchase" ? 330 : 180, render: (r) => (r.voucher_no
      ? <span className="badge posted">{r.voucher_no}</span>
      : noVoucherReason(r) ? <span className="small muted">{noVoucherReason(r)}{r.skipped && <> <button className="btn small ghost" title={`${r.skipped.by} đánh dấu ngày ${dmy(r.skipped.at.slice(0, 10))}`} onClick={() => void setSkip(r, false)}>Bỏ đánh dấu</button></>}</span>
      : <div className="u-d-flex u-g-4">
        <button className="btn small primary" disabled={busy === invKey(r)} onClick={() => makeVoucher(r)}>Lập chứng từ</button>
        {direction === "purchase" && <button className="btn small" title="Hàng đã về, đã lập chứng từ mua không kèm hóa đơn: nhận hóa đơn này cho chứng từ đó" onClick={() => receiveFor(r)}>Nhận cho chứng từ đã có</button>}
        <button className="iconbtn" aria-label={`Bỏ qua hóa đơn ${r.series}-${r.number}`} title="Không lập chứng từ cho hóa đơn này (nêu lý do)" onClick={() => void setSkip(r, true)}><Icon name="close" size={14} /></button>
      </div>) },
    { key: "x", title: "", width: 92, render: (r) => <div className="u-d-flex u-g-4">
      <button className="btn small" disabled={busy === invKey(r)} aria-label={`Xem bản thể hiện hóa đơn ${r.series}-${r.number}`} title="Xem bản thể hiện (in, lưu PDF)" onClick={() => void viewInvoice(r)}>PDF</button>
      {r.xml ? <button className="iconbtn" aria-label="Tải tệp XML" title="Tải tệp XML" onClick={() => downloadXml(r)}><Icon name="receipt" size={15} /></button> : null}
    </div> },
  ];
  const M = useModern();
  const work = { role: "menuitem" };
  const files = (
    <>
      <button {...work} onClick={() => dsRef.current?.click()}>Mở dataset</button>
      <button {...work} disabled={!ds} onClick={saveDs}>Lưu dataset</button>
      {ds && <button {...work} onClick={closeDs}>Đóng dataset</button>}
      <button {...work} onClick={() => fileRef.current?.click()}>Đọc tệp XML, ZIP</button>
      <button {...work} title="Thời gian chờ giữa các lần tra cứu Cổng, tra cứu hóa đơn đối ứng" onClick={() => setSettingsOpen(true)}>Cấu hình</button>
    </>
  );
  const filters = (
    <>
      <select aria-label="Hiện" value={show} onChange={(e) => setShow(e.target.value as "pending" | "all" | "other" | "rel")}>
        <option value="pending">Chờ lập chứng từ</option><option value="all">Tất cả</option><option value="other">Phiếu xuất kho, bị thay thế, bị hủy, bỏ qua</option>
        <option value="rel">Cặp thay thế, điều chỉnh</option>
      </select>
      <select aria-label="Loại chứng từ" value={kind} onChange={(e) => setKind(e.target.value)}>
        <option value="">Mọi loại</option>{Object.entries(KIND).map(([k, v]) => <option key={k} value={k}>{v}</option>)}
      </select>
    </>
  );
  return (
    <div className="listpage">
      <div className="toolbar">
        <select aria-label="Loại hóa đơn" value={direction} onChange={(e) => setDirection(e.target.value)}>
          <option value="purchase">Hóa đơn mua vào</option><option value="sold">Hóa đơn bán ra</option>
        </select>
        <RangeBar value={range} onChange={setRange} />
        <input className="searchbox" placeholder="Tìm theo số, tên, mã số thuế" aria-label="Tìm hóa đơn" value={q} onChange={(e) => setQ(e.target.value)} />
        {!M && filters}
        <div className="spacer" />
        <WorkMenu label="Dataset">{files}</WorkMenu>
        <input ref={dsRef} type="file" accept=".json,application/json" hidden onChange={(e) => { const f = e.target.files?.[0]; e.target.value = ""; if (f) void openDs(f); }} />
        <input ref={fileRef} type="file" accept=".xml,.zip" hidden onChange={(e) => { const f = e.target.files?.[0]; e.target.value = ""; if (f) void upload(f); }} />
        {direction === "purchase" && <button className="btn" disabled={!split.pending.length} title="Lập một lượt chứng từ mua cho nhiều hóa đơn đang chờ trong kỳ, mỗi hóa đơn một chứng từ" onClick={() => setBatch(shown.filter((r) => split.pending.includes(r)))}>Lập loạt chứng từ</button>}
        <button className="btn primary" onClick={() => setGdt(true)}><Icon name="refresh" size={15} /> Tra cứu Cổng thuế</button>
        <ExportButtons />
      </div>
      {err && <div className="alert err" role="alert">{err}</div>}
      {msg && <div className="alert ok">{msg}</div>}
      <div className="balstrip">
        {M && filters}
        <span>{ds ? <>Đang xem <b>{shown.length}</b> trong dataset <b>{ds.invoices.length}</b> hóa đơn{dirty ? <b className="warn"> (chưa lưu)</b> : ds.saved_at ? <>, đã lưu {dmy(ds.saved_at.slice(0, 10))}</> : null}</> : "Chưa mở dataset"}</span>
        <span>Chờ lập chứng từ: <b>{split.pending.length}</b></span><span>Đã lập: <b>{split.done.length}</b></span><span title="Phiếu xuất kho, hóa đơn bị thay thế, bị hủy, hóa đơn bạn đã bỏ qua">Không lập: <b>{split.other.length}</b></span>
      </div>
      <DataTable cols={cols} rows={shown} rowKey={(r) => invKey(r)} loading={false}
        empty={ds ? (show === "pending" ? "Không có hóa đơn chờ nhập trong kỳ" : "Không có hóa đơn trong kỳ") : "Chưa có dataset: tra cứu Cổng thuế, mở dataset đã lưu hoặc đọc tệp XML. Hóa đơn không lưu vào dữ liệu kế toán."} />
      {gdt && <GdtDialog direction={direction} from={range.from} to={range.to} onClose={() => setGdt(false)} addRows={(r, c) => addRows(r, c)} fetchDetails={fetchDetails}
        getRows={() => { const held = getHeld<Dataset>(book).ds; return held && held.direction === direction ? held.invoices : []; }} />}
      {settingsOpen && <GdtSettingsDialog onClose={() => setSettingsOpen(false)} onSaved={() => setMsg("Đã cất cấu hình tra cứu Cổng.")} />}
      {view && <InvoiceViewDialog row={view} note={viewNote} onClose={() => setView(null)} />}
      {batch && <InboxBatchDialog rows={batch} draftFor={draftFor} onClose={(made) => { setBatch(null); const now = getHeld<Dataset>(book); if (made && now.ds) void markBooked(now.ds).then((d) => setDs(d, now.dirty)); }} />}
      {recv && <InvoiceReceiptDialog init={recv} onClose={() => setRecv(null)} />}
    </div>
  );
}
