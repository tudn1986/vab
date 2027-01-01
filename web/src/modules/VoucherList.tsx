import { linkKey } from "../a11y";
import { useRef, useState, type ReactNode } from "react";
import { useDismiss } from "../a11y";
import { api, errText } from "../api";
import { cancelledToast, cancelVoucher } from "../cancel";
import { HistoryDialog } from "../components/History";
import { DateReasonDialog } from "../components/DateReason";
import type { RowAction } from "../components/RowMenu";
import { toast } from "../components/Toast";
import { askConfirm, askReason } from "../components/Ask";
import { runBulk, bulkText, bulkAction, runBulkCancel, cancelText, type BulkMode } from "../bulk";
import { ListFrame } from "../components/ListFrame";
import { VOUCHER_CATALOG, VOUCHER_SYSTEMS, type GridRow } from "../gridcols";
import { Icon } from "../components/Icons";
import { dmy, moneyZ, STATUS_LABEL } from "../format";
import { useApp, VOUCHER_TYPES } from "../store";
import { ownerHash, tradeKindOf, tradeScreen } from "../voucherform";
import { modern } from "../skin";
import { printUnitOf, usePrintHeader } from "./Books";
import { openPrintWindow, voucherHtml, writePrint } from "../print";
import type { BulkCopyOut, VoucherRow, VoucherView } from "../types";

export const VOUCHER_TABS: [string, string][] = [["", "Tất cả"], ["waiting", "Chưa ghi sổ"], ["draft", "Nháp"], ["unposted", "Bỏ ghi"], ["submitted", STATUS_LABEL.submitted], ["approved", STATUS_LABEL.approved], ["posted", STATUS_LABEL.posted]];
export const cancellable = (r: GridRow) => r.status === "posted" || (r.status === "draft" && !!r.unposted);

export const VOUCHER_FN: Record<string, string> = { PT: "cash_receipt", PC: "cash_payment", BC: "bank_credit", BN: "bank_debit", PKT: "general_journal" };

const ONLY = {
  customer_receipt: { label: "Chỉ thu nợ TK 131", note: "Phiếu thu, giấy báo có có dòng Có TK 131. Bỏ dấu tích để xem mọi phiếu thu." },
  supplier_payment: { label: "Chỉ trả nợ TK 331", note: "Phiếu chi, giấy báo nợ có dòng Nợ TK 331. Bỏ dấu tích để xem mọi phiếu chi." },
};

export function VoucherList({ types, addLabel, addType = types[0], purpose }: { types: string[]; addLabel?: string; addType?: string; purpose?: "customer_receipt" | "supplier_payment" }) {
  const { me, openVoucher, openTrade, bump, accounts, objects, company } = useApp();
  const header = usePrintHeader();
  async function printMany(rows: GridRow[]) {
    const w = openPrintWindow();
    if (!w) { setBulkMsg({ text: "Trình duyệt chặn cửa sổ in. Hãy cho phép cửa sổ bật lên với trang này rồi bấm In lại.", bad: true }); return; }
    const acc = new Map(accounts.map((a) => [a.id, a.code]));
    const obj = new Map((objects ?? []).map((o) => [o.id, o]));
    const unit = printUnitOf(header, company);
    const pages: string[] = [];
    const missed: string[] = [];
    for (const r of rows.slice(0, 200)) {
      const vv = await api.get<VoucherView>(`/vouchers/${r.id}`).catch((e: unknown) => { missed.push(`${r.voucher_no}: ${errText(e)}`); return null; });
      if (!vv) continue;
      const v = vv.voucher;
      const o = obj.get(v.object_id ?? v.lines.map((l) => l.debit_object || l.credit_object).find(Boolean) ?? "");
      pages.push(voucherHtml({ type: v.voucher_type, no: v.voucher_no, date: v.voucher_date, memo: v.memo, person: o ? { code: o.code, name: o.name, address: o.address } : null,
        lines: v.lines.map((l) => ({ debit: acc.get(l.debit_account) ?? "", credit: acc.get(l.credit_account) ?? "", amount: l.amount.amount, memo: l.memo })) }, unit));
    }
    if (pages.length) writePrint(w, `In ${pages.length} chứng từ`, pages.map((h) => `<div style="break-after: page">${h}</div>`).join(""));
    else w.close();
    const said: string[] = [];
    if (missed.length) said.push(`${pages.length ? `Đã in ${pages.length} chứng từ. ` : ""}Không in được ${missed.length} chứng từ, chọn lại các chứng từ này để in tiếp:`, ...missed);
    if (rows.length > 200) said.push("Chỉ in 200 chứng từ đầu. Chọn ít hơn để in phần còn lại.");
    setBulkMsg(said.length ? { text: said.join("\n"), bad: true } : null);
  }
  const [menu, setMenu] = useState(false);
  const splitRef = useRef<HTMLDivElement>(null);
  useDismiss(menu, () => setMenu(false), splitRef);
  const [bulkMsg, setBulkMsg] = useState<{ text: string; bad: boolean } | null>(null);
  const [bulkCopy, setBulkCopy] = useState<{ rows: GridRow[]; done: () => void } | null>(null);
  const [progress, setProgress] = useState("");
  async function bulk(mode: BulkMode, picked: VoucherRow[], done: () => void) {
    const n = picked.filter((r) => bulkAction(mode, r.status)).length;
    const title = mode === "post" ? "Ghi sổ hàng loạt" : "Bỏ ghi hàng loạt";
    let reason = "";
    if (mode === "post") {
      if (!(await askConfirm(title, `Ghi sổ ${n} chứng từ đã chọn?`, { ok: "Ghi sổ" }))) return;
    } else {
      const r = await askReason(title, `Bỏ ghi ${n} chứng từ đã chọn. Nhập lý do (dùng cho cả ${n} chứng từ):`, { ok: "Bỏ ghi" });
      if (r === null) return;
      reason = r;
    }
    setBulkMsg(null);
    const r = await runBulk(mode, picked, (id, a) => api.post(`/vouchers/${id}/actions/${a}`, reason ? { reason } : undefined), (d, t) => setProgress(`${d}/${t}`));
    setProgress("");
    setBulkMsg({ text: bulkText(mode, r), bad: r.failed.length > 0 });
    done();
    bump();
  }
  async function cancelPicked(rows: GridRow[], done: () => void) {
    const live = rows.filter(cancellable);
    const reason = await askReason("Hủy chứng từ hàng loạt", `Hủy ${live.length} chứng từ đã chọn: chứng từ ra khỏi danh sách, sổ và báo cáo ở chính kỳ phát sinh, nội dung còn trong nhật ký. Nhập lý do (dùng cho cả ${live.length} chứng từ):`, { ok: "Hủy chứng từ" });
    if (!reason) return;
    setBulkMsg(null);
    const r = await runBulkCancel(
      rows.map((x) => ({ id: x.id, no: x.voucher_no, date: String(x.posting_date ?? ""), active: cancellable(x) })),
      (id) => api.post(`/vouchers/${id}/actions/cancel`, { reason }),
      (d, t) => setProgress(`${d}/${t}`),
    );
    setProgress("");
    setBulkMsg({ text: cancelText(r) + (r.ok.length ? "\nXem lại trong Thiết lập › Nhật ký truy cập › Chứng từ đã hủy." : ""), bad: r.failed.length > 0 });
    done();
    bump();
  }
  const isManual = (r: GridRow) => !r.source || r.source === "manual";
  const copyable = (rows: GridRow[]) => rows.filter(isManual).length;
  const bulkButtons = (rows: GridRow[], done: () => void) => {
    const picked = rows as unknown as VoucherRow[];
    const n = (k: number) => (rows.length ? ` (${k})` : "");
    const canPost = picked.filter((r) => bulkAction("post", r.status)).length;
    const canUnpost = picked.filter((r) => bulkAction("unpost", r.status)).length;
    const canCancel = rows.filter(cancellable).length;
    return (
      <>
        <button className="btn" disabled={!canPost || !!progress} onClick={() => void bulk("post", picked, done)} title="Ghi sổ các chứng từ đã chọn chưa ghi sổ">Ghi sổ{n(canPost)}</button>
        <button className="btn" disabled={!canUnpost || !!progress} onClick={() => void bulk("unpost", picked, done)} title="Bỏ ghi các chứng từ đã chọn đã ghi sổ">Bỏ ghi{n(canUnpost)}</button>
        <button className="btn" disabled={!canCancel || !!progress} onClick={() => void cancelPicked(rows, done)} title="Hủy các chứng từ đã chọn đã ghi sổ hoặc đang bỏ ghi">Hủy{n(canCancel)}</button>
        <button className="btn" disabled={!copyable(rows) || !!progress} onClick={() => setBulkCopy({ rows: rows.filter(isManual), done })} title="Lập nháp mới cùng một ngày từ các chứng từ lập tay đã chọn; chứng từ của phân hệ bỏ qua">Sao chép{n(copyable(rows))}</button>
        <button className="btn" disabled={!rows.length} onClick={() => void printMany(rows)} title="In các chứng từ đã chọn theo mẫu, mỗi chứng từ một trang"><Icon name="print" size={15} /> In{n(rows.length)}</button>
        {progress && <span className="muted small">Đang làm {progress}</span>}
      </>
    );
  };
  const M = modern();
  const lock = (t: string) => (M && M.lockOf(me, [VOUCHER_FN[t]], 2)) || undefined;
  const add = (
    <div className="splitbtn" ref={splitRef}>
      <button className="btn primary" disabled={!!lock(addType)} title={lock(addType)} onClick={() => openVoucher({ type: addType })}><Icon name="plus" size={15} /> {addLabel ?? VOUCHER_TYPES[addType].name}</button>
      {types.length > 1 && (
        <>
          <button className="btn primary caret" aria-label="Chọn loại chứng từ" aria-haspopup="true" aria-expanded={menu} onClick={() => setMenu((m) => !m)}><Icon name="down" size={14} /></button>
          {menu && (
            <div className="dropdown right">
              {types.map((t) => <button key={t} disabled={!!lock(t)} title={lock(t)} onClick={() => { setMenu(false); openVoucher({ type: t }); }}>{VOUCHER_TYPES[t].name}</button>)}
            </div>
          )}
        </>
      )}
    </div>
  );
  const [only, setOnly] = useState(true);
  async function openOwner(v: VoucherView, no: string) {
    const o = v.owner!;
    const code = new Map(accounts.map((a) => [a.id, a.code]));
    const kind = o.module === "trade" ? await tradeKindOf(v.voucher.id) : null;
    const hash = kind ? "" : ownerHash(o, v.voucher.lines.map((l) => ({ debit: code.get(l.debit_account) ?? "", credit: code.get(l.credit_account) ?? "" })));
    const text = `Chứng từ ${no} do phân hệ lập (${o.label}): ghi sổ ở màn hình ${kind ? tradeScreen(kind) : o.screen} để sổ kho, công nợ, hóa đơn đi cùng.`;
    if (!kind && !hash) throw new Error(text);
    if (!(await askConfirm("Chứng từ của phân hệ", text, { ok: `Mở ở ${kind ? tradeScreen(kind) : o.screen}` }))) return;
    if (kind) openTrade({ kind, id: v.voucher.id });
    else location.hash = hash!;
  }
  const [hist, setHist] = useState<GridRow | null>(null);
  const rowMenu = (r: GridRow, done: () => void): RowAction[] => {
    const st = r.status;
    const manual = !r.source || r.source === "manual";
    const open = () => openVoucher({ type: r.voucher_type, id: r.id });
    const run = (f: () => Promise<unknown>) => () => void f().then(() => { done(); bump(); }, (e) => toast(errText(e), "err"));
    const post: RowAction = st === "posted"
      ? { label: "Bỏ ghi", run: run(async () => {
        const reason = await askReason("Bỏ ghi", `Bỏ ghi chứng từ ${r.voucher_no}: chứng từ ra khỏi sổ, báo cáo, ở lại danh sách để sửa và ghi lại, giữ số. Nhập lý do:`, { ok: "Bỏ ghi" });
        if (reason) await api.post(`/vouchers/${r.id}/actions/unpost`, { reason });
      }) }
      : { label: "Ghi sổ", run: run(async () => {
        const v = await api.get<VoucherView>(`/vouchers/${r.id}`);
        if (v.owner) return openOwner(v, r.voucher_no);
        const act = v.allowed_actions.includes("self_post") ? "self_post" : v.allowed_actions.includes("post") ? "post" : "";
        if (!act) throw new Error(`Chưa ghi sổ được ${r.voucher_no} từ danh sách: mở chứng từ để gửi duyệt hoặc duyệt trước.`);
        await api.post(`/vouchers/${r.id}/actions/${act}`);
      }) };
    const remove: RowAction = cancellable(r)
      ? { label: "Hủy", danger: true, run: run(async () => { const v = await cancelVoucher(r.id, r.voucher_no); if (v) toast(cancelledToast(r.voucher_no)); }) }
      : st === "draft"
        ? { label: "Xóa", danger: true, run: run(async () => {
          if (await askConfirm(`Xóa nháp ${r.voucher_no}?`, "Nháp chưa từng ghi sổ được xóa hẳn; nội dung còn trong nhật ký.", { ok: "Xóa", danger: true })) await api.del(`/vouchers/${r.id}`);
        }) }
        : { label: "Hủy hoặc xóa", disabled: "trả lại về nháp trước" };
    return [
      { label: "Xem", run: open },
      st === "draft" ? { label: "Sửa", run: open } : { label: "Sửa", disabled: st === "posted" ? "bỏ ghi trước" : "trả lại trước" },
      post,
      manual ? { label: "Sao chép", run: () => openVoucher({ type: r.voucher_type, copyFrom: r.id }) } : { label: "Sao chép", disabled: "mở chứng từ để sao chép ở màn hình của phân hệ" },
      remove,
      { label: "Lịch sử", run: () => setHist(r) },
    ];
  };
  return (
    <>
    {hist && <HistoryDialog id={hist.id} no={hist.voucher_no} onClose={() => setHist(null)} />}
    {bulkCopy && (
      <DateReasonDialog title={`Sao chép ${bulkCopy.rows.length} chứng từ thành nháp`} ok="Lập nháp" withReason={false}
        intro="Mỗi chứng từ đã chọn thành một nháp mới, số tự cấp, cùng ngày chứng từ và ngày hạch toán bạn chọn. Số hóa đơn để trống. Chưa ghi sổ: mở từng nháp để sửa rồi ghi sổ."
        onClose={() => setBulkCopy(null)}
        onOk={async (date) => {
          const r = await api.post<BulkCopyOut>("/vouchers/copy", { ids: bulkCopy.rows.map((x) => x.id), date });
          const lines = [`Đã lập ${r.created.length} nháp ngày ${dmy(date)}${r.created.length ? ": " + r.created.map((c) => `${c.voucher_no} (từ ${c.from_no})`).join(", ") : ""}.`];
          if (r.skipped.length) lines.push(`Bỏ qua ${r.skipped.length}:`, ...r.skipped.map((x) => `${x.voucher_no}: ${x.reason}`));
          setBulkMsg({ text: lines.join("\n"), bad: r.skipped.length > 0 });
          bulkCopy.done();
          setBulkCopy(null);
          bump();
        }} />
    )}
    <ListFrame
        rowMenu={rowMenu}
        notice={bulkMsg && <div className={"alert " + (bulkMsg.bad ? "warn" : "ok")} style={{ whiteSpace: "pre-line" }}>{bulkMsg.text} <a className="link" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => setBulkMsg(null)}>Đóng</a></div>}
        screen={`vouchers.${types.join("-")}${purpose ? `.${purpose}` : ""}`}
        endpoint="/vouchers/grid"
        base={{ types: types.join(","), ...(purpose && only ? { purpose } : {}) }}
        catalog={VOUCHER_CATALOG}
        systems={VOUCHER_SYSTEMS}
        tabs={VOUCHER_TABS}
        onOpen={(r) => openVoucher({ type: r.voucher_type, id: r.id })}
        actions={purpose ? <>{add}<label className="chk" title={ONLY[purpose].note}><input type="checkbox" checked={only} onChange={(e) => setOnly(e.target.checked)} /> {ONLY[purpose].label}</label></> : add}
        bulk={bulkButtons}
        totals="cash"
        search="Tìm số, diễn giải, đối tượng, tài khoản (gõ không dấu được)"
        empty="Chưa có chứng từ trong kỳ này. Bấm nút Thêm để lập chứng từ đầu tiên."
        legacy={async (f, page, size) => {
          const r = await loadVoucherPage(types, f, page, size);
          return { rows: r.rows as unknown as GridRow[], total: r.total };
        }}
      />
    </>
  );
}

export function pageTotals(rows: VoucherRow[]) {
  const live = rows.filter((r) => r.status !== "cancelled");
  const side = (r: VoucherRow) => VOUCHER_TYPES[r.voucher_type]?.side;
  const add = (xs: VoucherRow[]) => xs.reduce((s, r) => s + r.total, 0);
  const unposted = live.filter((r) => r.status !== "posted");
  return {
    count: live.length,
    cancelled: rows.length - live.length,
    receipt: add(live.filter((r) => side(r) === "debit")),
    payment: add(live.filter((r) => side(r) === "credit")),
    other: add(live.filter((r) => !side(r))),
    hasOther: live.some((r) => !side(r)),
    unposted: unposted.length,
  };
}

export function PageTotals({ rows }: { rows: VoucherRow[] }) {
  const t = pageTotals(rows);
  const parts: ReactNode[] = [];
  if (t.receipt || !t.hasOther) parts.push(<span key="t">Thu <b>{moneyZ(t.receipt)}</b></span>);
  if (t.payment || !t.hasOther) parts.push(<span key="c">Chi <b>{moneyZ(t.payment)}</b></span>);
  if (t.hasOther) parts.push(<span key="k">Chứng từ khác <b>{moneyZ(t.other)}</b></span>);
  return (
    <div className="pagetotals">
      <span>Tổng trang này ({t.count} chứng từ{t.cancelled ? `, không gồm ${t.cancelled} đã hủy` : ""}{t.unposted ? `, có ${t.unposted} chưa ghi sổ` : ""}):</span>
      {parts}
    </div>
  );
}

type VFilter = { from: string; to: string; status: string; q: string };

async function loadVoucherPage(types: string[], f: VFilter, page: number, size: number): Promise<{ rows: VoucherRow[]; total: number }> {
  const r = await api.page<VoucherRow>("/vouchers", {
    types: types.join(","),
    type: types.length === 1 ? types[0] : undefined,
    from: f.from,
    to: f.to,
    status: f.status,
    q: f.q,
    limit: size,
    offset: page * size,
  });
  if (r.total !== null) return { rows: r.rows, total: r.total };
  const s = f.q.toLowerCase();
  const all = (await Promise.all(types.map((t) => api.get<VoucherRow[]>("/vouchers", { type: t, from: f.from, to: f.to, limit: 2000 }))))
    .flat()
    .filter((x) => !f.status || x.status === f.status)
    .filter((x) => !s || x.voucher_no.toLowerCase().includes(s) || x.memo.toLowerCase().includes(s))
    .sort((a, b) => b.posting_date.localeCompare(a.posting_date) || b.voucher_no.localeCompare(a.voucher_no));
  return { rows: all.slice(page * size, page * size + size), total: all.length };
}
