import { ReportMeta, RhTitle } from "../components/ReportHead";
import { SCREENS } from "../screens";
import { linkKey } from "../a11y";
import { useMemo, useState } from "react";
import { InboxView } from "./Inbox";
import { api, errText } from "../api";
import { cancelText, runBulkCancel } from "../bulk";
import { askCancelReason, askReason } from "../components/Ask";
import { cancelledToast } from "../cancel";
import { HistoryDialog } from "../components/History";
import { toast } from "../components/Toast";
import { DataTable, type Col } from "../components/DataTable";
import { ListFrame } from "../components/ListFrame";
import { tradeCatalog, tradeSystems, type GridRow } from "../gridcols";
import { Icon } from "../components/Icons";
import { ProcessFlow } from "../components/ProcessFlow";
import { initRange, RangeBar, type Range } from "../components/RangeBar";
import { IssueFromReceipts } from "../components/IssueFlow";
import { DOC_TYPES, docTypeName, issuedWarn, payMethodName } from "../components/TradeForm";
import type { StockDocView } from "../stockdoc";
import { useCurrencies } from "../fx";
import { dmy, minorText, money, moneyZ } from "../format";
import { useApp, useLoad } from "../store";
import { modern } from "../skin";
import type { PartnerAging, PartnerBalanceRow, PartnerBalances, TradeKind, TradeView } from "../types";
import { ObjectsView } from "./Catalog";
import { Page, type P } from "./Modules";
import { VoucherList } from "./VoucherList";
import { AdjustList, OffsetDialog } from "./Adjust";
import { OrdersList } from "./Orders";
import { OrderProfitView } from "./OrderProfit";
import { DeferredScreen } from "./Deferred";
import { ContractsScreen } from "./Contracts";
import { SettleByInvoice } from "./Settle";
import { DocOffsetView } from "./DocOffset";
import { ReconcileView, S31View } from "./DetailBooks";
import { DebtInvoicesView } from "./DebtInvoices";
import { BackBar, useDrillTo } from "../components/Drill";
import { NONE, orNone, rangeFrom, rangeParams, useReportParams, useSubView } from "../drill";
import { InvoiceReceiptList, PURCHASE_REPORTS, PurchaseCostDialog, PurchaseCostList, PurchaseReports, TransitScreen } from "./Purchase";

export function TradeList({ kind }: { kind: TradeKind }) {
  const { me, openTrade, bump } = useApp();
  const [bulkMsg, setBulkMsg] = useState<{ text: string; bad: boolean } | null>(null);
  const [progress, setProgress] = useState("");
  const [costBox, setCostBox] = useState(false);
  const [rev, setRev] = useState(0);
  const [hist, setHist] = useState<GridRow | null>(null);
  const [issueKeys, setIssueKeys] = useState<string[] | null>(null);
  const issuedNote = async (id: string) => (kind === "purchase" ? issuedWarn(await api.get<StockDocView>(`/stock/docs/v${id}`).catch(() => null)) : "");
  const catalog = useMemo(() => tradeCatalog(kind, {
    docType: (v) => docTypeName(v) || <span className="muted">Chứng từ mua hàng</span>,
    settle: (r) => (r.settlement === "credit" ? "Chưa thanh toán" : payMethodName(String(r.payment_method ?? ""), String(r.settlement ?? ""))),
  }), [kind]);
  const systems = useMemo(() => tradeSystems(kind), [kind]);
  async function cancelPicked(rows: GridRow[], done: () => void) {
    const live = rows.filter((r) => r.status !== "cancelled");
    const reason = await askReason("Hủy chứng từ hàng loạt", `Hủy ${live.length} chứng từ đã chọn: chứng từ ra khỏi danh sách, sổ và báo cáo ở chính kỳ phát sinh, phiếu kho được bỏ, nội dung còn trong nhật ký. Nhập lý do (dùng cho cả ${live.length} chứng từ):`, { ok: "Hủy chứng từ" });
    if (!reason) return;
    setBulkMsg(null);
    const r = await runBulkCancel(
      rows.map((x) => ({ id: x.id, no: x.voucher_no, date: String(x.posting_date ?? ""), active: x.status !== "cancelled" })),
      (id) => api.post(`/trade/documents/${id}/cancel`, { reason }).catch((e) => { throw new Error(errText(e)); }),
      (d, t) => setProgress(`${d}/${t}`),
    );
    setProgress("");
    setBulkMsg({ text: cancelText(r) + (r.ok.length ? "\nXem lại trong Thiết lập › Nhật ký truy cập › Chứng từ đã hủy." : ""), bad: r.failed.length > 0 });
    done();
    bump();
  }
  const M = modern();
  const lock = (M && M.lockOf(me, [kind], 2)) || undefined;
  const add = (
    <>
      {kind === "purchase" && (
        <select className="addkind" disabled={!!lock} aria-label="Thêm chứng từ mua theo loại" value="" title="Chọn loại chứng từ mua cần lập"
          onChange={(e) => { const v = e.target.value; if (v === "pcost") setCostBox(true); else if (v) openTrade({ kind, docType: v }); }}>
          <option value="">Thêm chứng từ mua…</option>
          {DOC_TYPES.map(([v, l]) => <option key={v} value={v}>{l}</option>)}
          <option value="pcost">Chi phí mua hàng (dịch vụ là chi phí mua hàng)</option>
        </select>
      )}
      <button className="btn primary" disabled={!!lock} title={lock} onClick={() => openTrade({ kind })}><Icon name="plus" size={15} /> {kind === "purchase" ? "Mua hàng" : "Bán hàng"}</button>
    </>
  );
  return (
    <ListFrame key={`${kind}-${rev}`}
      screen={`trade.${kind}`}
      endpoint="/trade/documents/grid"
      base={{ kind }}
      catalog={catalog}
      systems={systems}
      tabs={[["", "Tất cả"], ["posted", "Đã ghi sổ"], ["unposted", "Bỏ ghi"]]}
      defaultTab="posted"
      onOpen={(r) => openTrade({ kind, id: r.id })}
      rowMenu={(r, done) => [
        { label: "Xem, sửa", run: () => openTrade({ kind, id: r.id }) },
        { label: "Sao chép", run: () => openTrade({ kind, copyFrom: r.id }) },
        ...(kind === "purchase" ? [{ label: "Lập phiếu xuất", run: () => setIssueKeys([`v${r.id}`]), disabled: r.status === "posted" ? undefined : "chứng từ chưa ghi sổ" }] : []),
        r.status === "draft"
          ? { label: "Ghi sổ", run: () => void api.post(`/trade/documents/${r.id}/post`).then(() => { toast(`Đã ghi sổ lại ${r.voucher_no}.`); done(); bump(); }, (e) => toast(errText(e), "err")) }
          : { label: "Bỏ ghi", run: () => void (async () => {
            const reason = await askReason("Bỏ ghi", `Bỏ ghi chứng từ ${r.voucher_no}: ra khỏi sổ, báo cáo, bảng kê; phiếu kho được bỏ; ở lại danh sách giữ số.${await issuedNote(r.id)} Nhập lý do:`, { ok: "Bỏ ghi" });
            if (!reason) return;
            try { await api.post(`/trade/documents/${r.id}/unpost`, { reason }); toast(`Đã bỏ ghi ${r.voucher_no}.`); done(); bump(); } catch (e) { toast(errText(e), "err"); }
          })() },
        { label: "Hủy", danger: true, run: () => void (async () => {
          const reason = await askCancelReason(`Hủy chứng từ ${r.voucher_no}?`, `Chứng từ ngày ${dmy(String(r.posting_date ?? r.date ?? ""))} sẽ ra khỏi danh sách, sổ và báo cáo ở chính tháng phát sinh; phiếu kho kèm theo được bỏ. Nội dung còn trong nhật ký.${await issuedNote(r.id)}`);
          if (!reason) return;
          try { await api.post(`/trade/documents/${r.id}/cancel`, { reason }); toast(cancelledToast(r.voucher_no)); done(); bump(); } catch (e) { toast(errText(e), "err"); }
        })() },
        { label: "Lịch sử", run: () => setHist(r) },
      ]}
      actions={add}
      bulk={(rows, done) => {
        const n = rows.filter((r) => r.status !== "cancelled").length;
        return (
          <>
            {kind === "purchase" && <button className="btn" disabled={!rows.some((r) => r.status === "posted")} onClick={() => setIssueKeys(rows.filter((r) => r.status === "posted").map((r) => `v${r.id}`))} title="Lập một phiếu xuất kho điền sẵn từ các chứng từ mua đã chọn">Lập phiếu xuất{rows.length ? ` (${rows.filter((r) => r.status === "posted").length})` : ""}</button>}
            <button className="btn" disabled={!n || !!progress} onClick={() => void cancelPicked(rows, done)} title="Hủy các chứng từ đã chọn còn hiệu lực">Hủy{rows.length ? ` (${n})` : ""}</button>
            {progress && <span className="muted small">Đang hủy {progress}</span>}
          </>
        );
      }}
      totals="sums"
      search="Tìm số, hóa đơn, đối tượng (gõ không dấu được)"
      empty={kind === "purchase" ? "Chưa có chứng từ mua hàng trong kỳ. Bấm Mua hàng để lập." : "Chưa có chứng từ bán hàng trong kỳ. Bấm Bán hàng để lập."}
      notice={bulkMsg && <div className={"alert " + (bulkMsg.bad ? "warn" : "ok")} style={{ whiteSpace: "pre-line" }}>{bulkMsg.text} <a className="link" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => setBulkMsg(null)}>Đóng</a></div>}
      legacy={async (f, page, size) => {
        const d = await loadTradePage(kind, { key: "custom", from: f.from, to: f.to }, page, size, f.status === "posted" ? "active" : f.status, f.q.toLowerCase());
        const rows = d.paged ? d.rows : d.rows.filter((r) => r.kind === kind).slice(page * size, page * size + size);
        return { rows: rows.map(tradeRow), total: d.paged ? d.total : d.rows.filter((r) => r.kind === kind).length };
      }}>
      {hist && <HistoryDialog id={hist.id} no={hist.voucher_no} onClose={() => setHist(null)} />}
      {costBox && <PurchaseCostDialog onClose={() => { setCostBox(false); setRev((x) => x + 1); }} />}
      {issueKeys && <IssueFromReceipts keys={issueKeys} onClose={() => setIssueKeys(null)} />}
    </ListFrame>
  );
}

function tradeRow(r: TradeView): GridRow {
  return {
    id: r.voucher_id, voucher_no: r.voucher_no, voucher_type: "PKT", posting_date: r.date, status: r.active ? "posted" : r.status === "draft" ? "draft" : "cancelled", unposted: r.status === "draft",
    object_code: r.partner, object_name: "", trade_invoice: r.invoice_no, invoice_late: r.invoice_late, goods_amount: r.net_amount,
    tax_amount: r.vat_amount, total: r.gross_amount, settlement: r.settlement, payment_method: r.payment_method, doc_type: r.doc_type, buyer: r.buyer, buyer_name: r.buyer_name,
  };
}

const DEBT_GROUPS: [string, string][] = [["", "Theo đối tượng"], ["order", "Theo đơn mua hàng"], ["contract", "Theo hợp đồng"], ["project", "Theo công trình"], ["buyer", "Theo nhân viên mua hàng"]];
const GROUP_COL: Record<string, string> = { order: "Đơn mua hàng", contract: "Hợp đồng", project: "Công trình", buyer: "Nhân viên mua hàng" };

export function PartnerDebt({ account }: { account: "131" | "331" }) {
  const { company } = useApp();
  const mod = account === "131" ? "sell" : "buy";
  const [p, setP] = useReportParams(`debt-${account}`);
  const range = rangeFrom(p, initRange("year"));
  const setRange = (r: Range) => setP(rangeParams(r));
  const mode = (p.mode === "aging" || p.mode === "due" ? p.mode : "balance") as "balance" | "aging" | "due";
  const group = p.group ?? "";
  const { on: fxOn, list: curs, minorOf } = useCurrencies();
  const cur = p.currency ?? "";
  const grp = account === "331" && mode === "balance" && !cur ? group : "";
  const bal = useLoad(() => (mode === "balance" ? api.get<PartnerBalances>("/reports/partner-balances", { account, from: range.from, to: range.to, group_by: grp || undefined, currency: cur || undefined }) : Promise.resolve(null)), [account, range.from, range.to, mode, grp, cur]);
  const age = useLoad(() => (mode !== "balance" ? api.get<PartnerAging>("/reports/partner-aging", { account, as_of: range.to, basis: mode === "due" ? "due" : "doc", currency: cur || undefined }) : Promise.resolve(null)), [account, range.to, mode, cur]);
  const recv = account === "131";
  const [offset, setOffset] = useState(false);
  const who = recv ? "khách hàng" : "nhà cung cấp";
  const balCols: Col<PartnerBalanceRow>[] = [
    ...(grp ? ([{
      key: "grp", title: GROUP_COL[grp] ?? "Nhóm", width: 190,
      render: (r: PartnerBalanceRow) => (r.group_code ? <>{r.group_code} <span className="muted">{r.group_name ?? ""}</span></> : <span className="muted">(không có)</span>),
      text: (r: PartnerBalanceRow) => `${r.group_code ?? ""} ${r.group_name ?? ""}`.trim(),
    }] as Col<PartnerBalanceRow>[]) : []),
    { key: "code", title: "Mã", width: 120, render: (r) => r.object_code || <span className="muted">(không đối tượng)</span> },
    { key: "name", title: `Tên ${who}`, render: (r) => r.object_name },
    { key: "od", title: "Nợ đầu kỳ", width: 120, align: "right", render: (r) => money(r.opening_debit), sum: (r) => r.opening_debit },
    { key: "oc", title: "Có đầu kỳ", width: 120, align: "right", render: (r) => money(r.opening_credit), sum: (r) => r.opening_credit },
    { key: "d", title: "Phát sinh Nợ", width: 125, align: "right", render: (r) => money(r.debit), sum: (r) => r.debit },
    { key: "c", title: "Phát sinh Có", width: 125, align: "right", render: (r) => money(r.credit), sum: (r) => r.credit },
    { key: "cd", title: "Nợ cuối kỳ", width: 125, align: "right", render: (r) => money(r.closing_debit), sum: (r) => r.closing_debit },
    { key: "cc", title: "Có cuối kỳ", width: 125, align: "right", render: (r) => money(r.closing_credit), sum: (r) => r.closing_credit },
  ];
  const fcText = (n: number) => (n ? minorText(n, minorOf(cur)) : "");
  if (cur) {
    type Fc = NonNullable<PartnerBalanceRow["fc"]>;
    const parts: [string, string, (v: Fc) => number][] = [
      ["fod", "Nợ đầu kỳ", (v) => Math.max(v.opening, 0)], ["foc", "Có đầu kỳ", (v) => Math.max(-v.opening, 0)],
      ["fd", "Phát sinh Nợ", (v) => v.debit], ["fc", "Phát sinh Có", (v) => v.credit],
      ["fcd", "Nợ cuối kỳ", (v) => Math.max(v.closing, 0)], ["fcc", "Có cuối kỳ", (v) => Math.max(-v.closing, 0)],
    ];
    balCols.push(...parts.map(([key, label, get]): Col<PartnerBalanceRow> => ({ key, title: `${label} ${cur}`, width: 120, align: "right", render: (r) => (r.fc ? fcText(get(r.fc)) : "") })));
  }
  const drill = useDrillTo(mode === "balance" ? `Tổng hợp công nợ ${recv ? "phải thu" : "phải trả"}` : mode === "due" ? "Công nợ theo hạn thanh toán" : `Tuổi nợ ${recv ? "phải thu" : "phải trả"}`);
  const toBook = drill(mod, "s31"), toInvoices = drill(mod, "debtinv");
  const openBalance = toBook && ((r: PartnerBalanceRow) => toBook(
    { account, object: orNone(r.object_code), ...(grp ? { [grp]: orNone(r.group_code) } : {}), ...(cur ? { currency: cur } : {}), ...rangeParams(range) },
    { name: "Số dư cuối kỳ ở báo cáo tổng hợp", value: r.closing_debit - r.closing_credit }));
  const openAging = toInvoices && ((r: PartnerAging["rows"][number]) => toInvoices({ object: r.object_code, to: range.to }, { name: "Còn nợ ở báo cáo tuổi nợ", value: r.open }));
  type A = PartnerAging["rows"][number];
  const labels = age.data?.labels ?? [];
  const ageCols: Col<A>[] = [
    { key: "code", title: "Mã", width: 120, render: (r) => r.object_code },
    { key: "name", title: `Tên ${who}`, render: (r) => r.object_name },
    ...labels.map((l, i): Col<A> => ({ key: "b" + i, title: mode === "due" && i === 0 ? l : l + " ngày", width: 110, align: "right", render: (r) => money(r.buckets[i]), sum: (r) => r.buckets[i] ?? 0 })),
    { key: "open", title: "Còn nợ", width: 125, align: "right", render: (r) => money(r.open), sum: (r) => r.open },
    { key: "un", title: recv ? "Khách trả trước" : "Trả trước NCC", width: 125, align: "right", render: (r) => money(r.unapplied), sum: (r) => r.unapplied },
    ...(cur ? ([{ key: "fc", title: `Còn nợ ${cur}`, width: 130, align: "right", render: (r) => fcText(r.original ?? 0) }] as Col<A>[]) : []),
  ];
  return (
    <div className="listpage">
      <BackBar />
      <div className="toolbar">
        <RangeBar value={range} onChange={setRange} asOf={mode !== "balance"} />
        <select aria-label="Cách xem công nợ" value={mode} onChange={(e) => setP({ mode: e.target.value })}>
          <option value="balance">Tổng hợp công nợ</option>
          <option value="aging">Phân tích tuổi nợ theo ngày chứng từ</option>
          <option value="due">Phân tích công nợ theo hạn thanh toán</option>
        </select>
        {fxOn && curs.length > 0 && (
          <select aria-label="Loại tiền công nợ" value={cur} onChange={(e) => setP({ currency: e.target.value })}>
            <option value="">Mọi loại tiền (đồng)</option>
            {curs.map((c) => <option key={c.code} value={c.code}>{c.code}</option>)}
          </select>
        )}
        {account === "331" && mode === "balance" && !cur && (
          <select aria-label="Nhóm công nợ" value={group} onChange={(e) => setP({ group: e.target.value })}>
            {DEBT_GROUPS.map(([v, l]) => <option key={v} value={v}>{l}</option>)}
          </select>
        )}
        <div className="spacer" />
        <button className="btn" onClick={() => setOffset(true)}>Bù trừ công nợ</button>
        <button className="iconbtn" aria-label="In" title="In" onClick={() => window.print()}><Icon name="print" /></button>
      </div>
      {offset && <OffsetDialog onClose={() => setOffset(false)} />}
      <div className="reporthead"><ReportMeta />
        <div className="rh-company">{company}</div>
        <RhTitle>{mode === "balance" ? `TỔNG HỢP CÔNG NỢ ${recv ? "PHẢI THU" : "PHẢI TRẢ"}` : mode === "due" ? `PHÂN TÍCH CÔNG NỢ ${recv ? "PHẢI THU" : "PHẢI TRẢ"} THEO HẠN THANH TOÁN` : `PHÂN TÍCH TUỔI NỢ ${recv ? "PHẢI THU" : "PHẢI TRẢ"}`}</RhTitle>
        <div className="rh-sub">Tài khoản {account}{grp ? ` · ${GROUP_COL[grp]}` : ""}{cur ? ` · Loại tiền ${cur}, kèm số đồng ghi sổ` : ""} · {mode === "balance" ? `Từ ${dmy(range.from)} đến ${dmy(range.to)}` : `Đến ngày ${dmy(range.to)}`}</div>
      </div>
      {mode === "balance"
        ? <DataTable cols={balCols} onOpen={openBalance} openCol="code" openTitle="Xem sổ chi tiết công nợ của đối tượng" rows={bal.data?.rows ?? []} rowKey={(r, i) => (r.group_code ?? "") + "|" + r.object_code + i} loading={bal.loading} error={bal.error} empty={`Không có công nợ ${who} trong kỳ.`} />
        : <DataTable cols={ageCols} onOpen={openAging} openCol="code" openTitle="Xem công nợ theo từng hóa đơn" rows={age.data?.rows ?? []} rowKey={(r, i) => r.object_code + i} loading={age.loading} error={age.error} empty={`Không có ${who} còn nợ.`} />}
      {mode !== "balance" && !!age.data?.unassigned && <div className="alert warn noprint" role="status">Có {moneyZ(age.data.unassigned)} công nợ chưa gắn đối tượng, không nằm trong bảng này. {toBook && <a className="link" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => toBook({ account, object: NONE, ...rangeParams(range) })}>Xem các dòng đó</a>}</div>}
      {mode === "due" && <div className="reportfoot muted small">Hạn = ngày chứng từ + số ngày được nợ của {who} (Danh mục, thẻ Điều khoản). Số dư đầu kỳ tính theo hạn của từng hóa đơn công nợ đầu kỳ. Tiền thu, trả trừ vào hóa đơn cũ nhất trước.</div>}
      {mode === "balance" && bal.data && <div className="reportfoot muted small">Dư cuối kỳ: Nợ {moneyZ(bal.data.total.closing_debit)} · Có {moneyZ(bal.data.total.closing_credit)}</div>}
    </div>
  );
}

export function BuyModule({ tab, setTab, go }: P) {
  const { openTrade } = useApp();
  const [rview, setRview] = useSubView("buy", "reports", "detail");
  const tabs = SCREENS.buy;
  return (
    <Page title="Mua hàng" tabs={tabs} tab={tab} setTab={setTab}>
      {tab === "flow" && (
        <ProcessFlow
          title="Quy trình mua hàng"
          nodes={[
            { id: "ncc", label: "Nhà cung cấp", icon: "person", col: 0, row: 0, onClick: () => setTab("supplier"), tone: "book" },
            { id: "buy", label: "Mua hàng hóa, dịch vụ", icon: "buy", col: 1, row: 0, onClick: () => openTrade({ kind: "purchase" }) },
            { id: "stock", label: "Nhập kho", icon: "stock", col: 2, row: 0, onClick: () => go("stock", "summary"), tone: "book" },
            { id: "inv", label: "Bảng kê hóa đơn đầu vào", icon: "tax", col: 1, row: 1, onClick: () => go("tax", "input"), tone: "book" },
            { id: "pay", label: "Trả tiền nhà cung cấp", icon: "payment", col: 2, row: 1, onClick: () => setTab("payinv") },
            { id: "debt", label: "Công nợ phải trả", icon: "count", col: 3, row: 1, onClick: () => setTab("debt"), tone: "end" },
          ]}
          edges={[["ncc", "buy"], ["buy", "stock"], ["buy", "inv"], ["buy", "pay"], ["pay", "debt"]]}
          links={[
            ...DOC_TYPES.map(([v, l]) => ({ label: l, onClick: () => openTrade({ kind: "purchase", docType: v }) })),
            { label: "Hóa đơn chờ nhập", onClick: () => setTab("inbox") },
            { label: "Đơn mua hàng", onClick: () => setTab("orders") },
            { label: "Hợp đồng mua", onClick: () => setTab("contracts") },
            { label: "Trả lại, giảm giá hàng mua", onClick: () => setTab("adjust") },
            { label: "Nhận hóa đơn (hàng về trước, hóa đơn về sau)", onClick: () => setTab("invrecv") },
            { label: "Hàng mua đang đi đường (TK 151)", onClick: () => setTab("transit") },
            { label: "Chi phí mua hàng về sau", onClick: () => setTab("pcost") },
            ...PURCHASE_REPORTS.map(([k, l]) => ({ label: l, onClick: () => go("buy", "reports", { view: k }) })),
            { label: "Trả tiền theo hóa đơn", onClick: () => setTab("payinv") },
            { label: "Đối trừ chứng từ công nợ", onClick: () => setTab("match") },
            { label: "Tổng hợp công nợ phải trả", onClick: () => setTab("debt") },
            { label: "Sổ chi tiết thanh toán với người bán (S31-DN)", onClick: () => setTab("s31") },
            { label: "Công nợ phải trả theo hóa đơn", onClick: () => setTab("debtinv") },
            { label: "Biên bản đối chiếu công nợ", onClick: () => setTab("recon") },
            { label: "Bảng kê hóa đơn mua vào", onClick: () => go("tax", "input") },
            { label: "Sổ cái TK 331", onClick: () => go("general", "ledger", { account: "331" }) },
          ]}
        />
      )}
      {tab === "inbox" && <InboxView />}
      {tab === "orders" && <OrdersList kind="purchase_order" />}
      {tab === "contracts" && <ContractsScreen side="purchase" />}
      {tab === "list" && <TradeList kind="purchase" />}
      {tab === "adjust" && <AdjustList side="purchase" />}
      {tab === "invrecv" && <InvoiceReceiptList />}
      {tab === "transit" && <TransitScreen />}
      {tab === "pcost" && <PurchaseCostList />}
      {tab === "reports" && <PurchaseReports view={rview} setView={setRview} />}
      {tab === "payinv" && <SettleByInvoice side="purchase" />}
      {tab === "match" && <DocOffsetView side="purchase" />}
      {tab === "pay" && <VoucherList types={["PC", "BN"]} addLabel="Trả tiền" purpose="supplier_payment" />}
      {tab === "debt" && <PartnerDebt account="331" />}
      {tab === "s31" && <S31View account="331" />}
      {tab === "debtinv" && <DebtInvoicesView account="331" />}
      {tab === "recon" && <ReconcileView account="331" />}
      {tab === "supplier" && <ObjectsView kind="supplier" />}
    </Page>
  );
}

export function SellModule({ tab, setTab, go }: P) {
  const { openTrade, openVoucher } = useApp();
  const tabs = SCREENS.sell;
  return (
    <Page title="Bán hàng" tabs={tabs} tab={tab} setTab={setTab}>
      {tab === "flow" && (
        <ProcessFlow
          title="Quy trình bán hàng"
          nodes={[
            { id: "kh", label: "Khách hàng", icon: "person", col: 0, row: 0, onClick: () => setTab("customer"), tone: "book" },
            { id: "sell", label: "Bán hàng hóa, dịch vụ", icon: "sell", col: 1, row: 0, onClick: () => openTrade({ kind: "sale" }) },
            { id: "stock", label: "Xuất kho, tính giá vốn", icon: "stock", col: 2, row: 0, onClick: () => go("stock", "costing"), tone: "book" },
            { id: "inv", label: "Bảng kê hóa đơn đầu ra", icon: "tax", col: 1, row: 1, onClick: () => go("tax", "output"), tone: "book" },
            { id: "collect", label: "Thu tiền khách hàng", icon: "receipt", col: 2, row: 1, onClick: () => openVoucher({ type: "PT" }) },
            { id: "debt", label: "Công nợ phải thu", icon: "count", col: 3, row: 1, onClick: () => setTab("debt"), tone: "end" },
          ]}
          edges={[["kh", "sell"], ["sell", "stock"], ["sell", "inv"], ["inv", "collect"], ["collect", "debt"]]}
          links={[
            { label: "Báo giá", onClick: () => setTab("quote") },
            { label: "Đơn bán hàng", onClick: () => setTab("orders") },
            { label: "Hợp đồng bán", onClick: () => setTab("contracts") },
            { label: "Lãi lỗ theo đơn hàng", onClick: () => setTab("orderpl") },
            { label: "Trả lại, giảm giá hàng bán", onClick: () => setTab("adjust") },
            { label: "Thu tiền theo hóa đơn", onClick: () => setTab("collectinv") },
            { label: "Đối trừ chứng từ công nợ", onClick: () => setTab("match") },
            { label: "Tổng hợp công nợ phải thu", onClick: () => setTab("debt") },
            { label: "Sổ chi tiết thanh toán với người mua (S31-DN)", onClick: () => setTab("s31") },
            { label: "Công nợ phải thu theo hóa đơn", onClick: () => setTab("debtinv") },
            { label: "Biên bản đối chiếu công nợ", onClick: () => setTab("recon") },
            { label: "Phân bổ doanh thu chưa thực hiện (TK 3387)", onClick: () => setTab("deferred") },
            { label: "Bảng kê hóa đơn bán ra", onClick: () => go("tax", "output") },
            { label: "Sổ cái TK 131", onClick: () => go("general", "ledger", { account: "131" }) },
          ]}
        />
      )}
      {tab === "quote" && <OrdersList kind="quote" />}
      {tab === "orders" && <OrdersList kind="sales_order" />}
      {tab === "contracts" && <ContractsScreen side="sale" />}
      {tab === "orderpl" && <OrderProfitView />}
      {tab === "list" && <TradeList kind="sale" />}
      {tab === "adjust" && <AdjustList side="sale" />}
      {tab === "collectinv" && <SettleByInvoice side="sale" />}
      {tab === "match" && <DocOffsetView side="sale" />}
      {tab === "collect" && <VoucherList types={["PT", "BC"]} addLabel="Thu tiền" purpose="customer_receipt" />}
      {tab === "debt" && <PartnerDebt account="131" />}
      {tab === "s31" && <S31View account="131" />}
      {tab === "debtinv" && <DebtInvoicesView account="131" />}
      {tab === "recon" && <ReconcileView account="131" />}
      {tab === "deferred" && <DeferredScreen />}
      {tab === "customer" && <ObjectsView kind="customer" />}
    </Page>
  );
}

async function loadTradePage(kind: TradeKind, range: Range, page: number, size: number, status: string, q: string, buyer = ""): Promise<{ rows: TradeView[]; total: number; paged: boolean }> {
  const r = await api.page<TradeView>("/trade/documents", { from: range.from, to: range.to, kind, limit: size, offset: page * size, status, q, buyer: buyer || undefined });
  if (r.total === null) return { rows: r.rows, total: r.rows.length, paged: false };
  const filtered = r.total !== null && (r.filtered || (!status && !q));
  if (filtered) return { rows: r.rows, total: r.total ?? 0, paged: true };
  const rows = await api.get<TradeView[]>("/trade/documents", { from: range.from, to: range.to, kind, buyer: buyer || undefined });
  return { rows, total: rows.length, paged: false };
}
