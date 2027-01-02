import { useMemo, useState } from "react";
import { linkKey } from "../a11y";
import { api, errText } from "../api";
import { askConfirm, askReason } from "../components/Ask";
import { DataTable, type Col } from "../components/DataTable";
import { DateInput } from "../components/DateInput";
import { Icon } from "../components/Icons";
import { IssueFromReceipts } from "../components/IssueFlow";
import { LinkedDocs, ReceiptIssued, useReceiptRows } from "../components/IssuePick";
import { Modal } from "../components/Modal";
import { Picker } from "../components/Picker";
import { initRange, RangeBar, type Range } from "../components/RangeBar";
import { RowMenu } from "../components/RowMenu";
import { StockSlipDialog } from "../components/StockSlip";
import { toast } from "../components/Toast";
import { qtyShow, qtyToApi, useStockCatalog } from "../components/TradeForm";
import { dmy, isoToday, money, uid } from "../format";
import { openPrintWindow } from "../print";
import { docActions, DOC_STATUS, issueBlock, SLIP_TITLE, SOURCE_LABEL, type Norm, type SlipKind, type StockDocRow, type StockDocView, type StockReason } from "../stockdoc";
import { printDocView, printDocViews } from "../stockprint";
import { useApp, useLoad } from "../store";
import { modern, useModern } from "../skin";
import { docSo } from "../print";
import { printUnitOf, useOpenRow, usePrintHeader, vnoCell } from "./Books";

const errToast = (e: unknown) => toast(errText(e), "err");

async function drop(r: StockDocRow, how: "unpost" | "cancel"): Promise<boolean> {
  const name = `phiếu ${r.doc_no}`;
  let reason = "";
  if (r.status === "posted") {
    const x = await askReason(how === "unpost" ? `Bỏ ghi sổ kho ${name}` : `Hủy ${name}`,
      how === "unpost" ? "Phiếu về trạng thái nháp, tồn kho và bút toán nhập kho của phiếu được gỡ." : "Tồn kho và bút toán của phiếu được gỡ. Phiếu hủy vẫn nằm trong danh sách để tra cứu.",
      { ok: how === "unpost" ? "Bỏ ghi" : "Hủy phiếu" });
    if (!x) return false;
    reason = x;
  } else if (!(await askConfirm(`Hủy ${name}`, "Phiếu nháp chưa đổi tồn kho. Hủy phiếu này?", { ok: "Hủy phiếu", danger: true }))) return false;
  await api.post(`/stock/docs/${r.id}/${how}`, { reason });
  return true;
}

export function StockDocDialog({ docKey, onClose, onEdit, onCopy }: { docKey: string; onClose: () => void; onEdit?: (v: StockDocView) => void; onCopy?: (v: StockDocView) => void }) {
  const M = useModern();
  const cat = useStockCatalog();
  const header = usePrintHeader();
  const { data: v, error } = useLoad(() => api.get<StockDocView>(`/stock/docs/${docKey}`), [docKey]);
  const print = () => { const w = openPrintWindow(); if (w && v) printDocView(w, v, cat, printUnitOf(header)); };
  const own = v?.source === "slip";
  const canIssue = !!v && !issueBlock(v);
  const rows = useReceiptRows(canIssue ? docKey : null);
  const [sub, setSub] = useState<string | null>(null);
  const [issuing, setIssuing] = useState(false);
  const i = v?.input;
  const dl: [string, unknown][] = v ? [
    ["Loại nghiệp vụ", v.reason_name || SOURCE_LABEL[v.source]], ["Trạng thái", <span key="s" className={`badge ${v.status}`}>{DOC_STATUS[v.status]}</span>],
    ["Ngày", dmy(v.date)], [v.kind === "transfer" ? "Kho xuất, nhận" : "Kho", v.kind === "transfer" ? `${v.warehouse} → ${v.to_warehouse}${v.final_warehouse ? ` → ${v.final_warehouse}` : ""}` : v.warehouse],
    ["Đối tượng", v.object_code ? `${v.object_code} ${v.object_name}` : ""], ["Người giao nhận", [v.person, i?.department].filter(Boolean).join(", ")],
    ["Chứng từ gốc", i?.ref_no ? `${i.ref_no}${i.ref_date ? ` ngày ${dmy(i.ref_date)}` : ""}` : ""], ["Người lập", v.created_by],
    ["Diễn giải", v.memo], ["Chứng từ kế toán", v.voucher_no ? vnoCell(v) : "chưa có"],
    ...(v.cancel_reason ? [["Lý do hủy", v.cancel_reason] as [string, unknown]] : []),
  ] : [];
  const btns = (
    <>
        {canIssue && <button className="btn" onClick={() => setIssuing(true)} title="Mở phiếu xuất kho điền sẵn từ phiếu nhập này; chưa cất thì chưa ghi gì">Lập phiếu xuất</button>}
        {v && own && !v.source_doc && onCopy && <button className="btn" onClick={() => onCopy(v)}>Nhân bản</button>}
        <button className="btn" disabled={!v || v.status === "cancelled"} onClick={print}>In phiếu</button>
        {v && own && !v.source_doc && v.status !== "cancelled" && onEdit && <button className="btn primary" onClick={() => onEdit(v)}>Sửa</button>}
    </>
  );
  const detail = (v: StockDocView) => (
        <DataTable noExport filterRow={false} rows={v.detail} rowKey={(l) => String(l.move_id) + l.item} empty="Phiếu không có dòng."
          cols={[
            { key: "i", title: "Mã hàng", width: 110, render: (l) => l.item }, { key: "n", title: "Tên hàng", render: (l) => l.item_name }, { key: "u", title: "ĐVT", width: 60, render: (l) => l.unit },
            { key: "q", title: "Số lượng", width: 90, align: "right", render: (l) => qtyShow(l.qty) },
            { key: "p", title: "Đơn giá", width: 110, align: "right", render: (l) => (l.amount !== null && Number(l.qty) ? money(Math.round(l.amount / Number(l.qty))) : "") },
            { key: "a", title: "Giá trị", width: 120, align: "right", render: (l) => (l.amount === null ? <span className="muted small">chưa tính giá</span> : money(l.amount)), sum: (l) => l.amount ?? 0 },
            { key: "d", title: "TK Nợ", width: 70, render: (l) => l.debit_account }, { key: "c", title: "TK Có", width: 70, render: (l) => l.credit_account },
            { key: "l", title: "Số lô", width: 90, render: (l) => l.lot_no }, { key: "e", title: "Hạn dùng", width: 95, render: (l) => dmy(l.expiry) }, { key: "v", title: "Bút toán", width: 120, render: (l) => vnoCell(l) },
          ]} />
  );
  const links = (v: StockDocView) => (
    <>
        {v.kind === "receipt" && <ReceiptIssued rows={rows} issued={v.issued ?? []} onOpen={(d) => setSub(d.key)} />}
        {v.kind === "issue" && <LinkedDocs docs={v.sources ?? []} mode="sources" onOpen={(d) => setSub(d.key)} />}
        {!!v.link_notes?.length && <div className="alert info u-mt-10">{v.link_notes.map((n) => <div key={n}>{n}</div>)}</div>}
    </>
  );
  const dlgs = (
    <>
      {sub && <StockDocDialog docKey={sub} onClose={() => setSub(null)} />}
      {issuing && <IssueFromReceipts keys={[docKey]} onClose={() => setIssuing(false)} />}
    </>
  );
  if (M) {
    const ro = (x: unknown) => <div className="m-ro">{x as never}</div>;
    const at = (k: string) => dl.find(([l]) => l === k)?.[1];
    const amount = v?.detail.every((l) => l.amount !== null) ? v.detail.reduce((s, l) => s + (l.amount ?? 0), 0) : null;
    const items = new Set(v?.detail.map((l) => l.item)).size;
    const col = (k: string, c: 1 | 2, label = k) => ({ f: k, label, col: c, node: ro(at(k)) });
    return (
      <M.Form vm={{
        cls: "m-slip m-view", name: v ? `Phiếu ${SLIP_TITLE[v.kind].toLowerCase()}` : "Phiếu kho", no: v?.doc_no ?? "", badge: v && <span className={`badge ${v.status}`}>{DOC_STATUS[v.status]}</span>, state: v || error ? undefined : "Đang tải…",
        dialogs: dlgs, err: error, fields: v ? [
          col("Loại nghiệp vụ", 1), col("Đối tượng", 1), col("Người giao nhận", 1), col("Diễn giải", 1), col("Chứng từ gốc", 1), ...(v.cancel_reason ? [col("Lý do hủy", 1)] : []),
          col("Ngày", 2), col(v.kind === "transfer" ? "Kho xuất, nhận" : "Kho", 2), col("Người lập", 2), col("Chứng từ kế toán", 2, "Bút toán"),
        ] : [],
        sum: { label: "Giá trị", value: v ? (amount === null ? "Chưa tính giá" : money(amount) || "0") : "", words: amount ? docSo(amount) : undefined, sub: v && `${items} mặt hàng` },
        tabs: [{ id: "lines", label: v?.kind === "receipt" ? "Hàng nhập" : v?.kind === "transfer" ? "Hàng chuyển" : "Hàng xuất" }], tab: "lines", setTab: () => undefined,
        panes: () => v && <div className="gridwrap vgrid" data-tab="lines">{detail(v)}</div>, below: v && links(v),
        editing: false, what: "Phiếu kho", leave: onClose, over: {}, foot: btns,
      }} />
    );
  }
  return (
    <Modal wide="xl" title={v ? `Phiếu ${SLIP_TITLE[v.kind].toLowerCase()} ${v.doc_no}` : "Phiếu kho"} onClose={onClose}
      footer={<><button className="btn ghost" onClick={onClose}>Đóng</button>
        {btns}</>}>
      {error && <div className="alert err">{error}</div>}
      {v && <>
        <dl className="docview" style={{ margin: "0 0 12px" }}>{dl.map(([k, x]) => <span key={k} style={{ display: "contents" }}><dt>{k}</dt><dd>{x as never}</dd></span>)}</dl>
        {detail(v)}
        {links(v)}
      </>}
      {dlgs}
    </Modal>
  );
}

function OrderDialog({ onClose }: { onClose: () => void }) {
  const { bump } = useApp();
  const [date, setDate] = useState(isoToday());
  const [keys, setKeys] = useState<string[] | null>(null);
  const [err, setErr] = useState("");
  const d = useLoad(async () => { const r = (await api.get<StockDocRow[]>("/stock/docs", { from: date, to: date })).filter((x) => x.status === "posted"); setKeys(null); return r; }, [date]);
  const rows = d.data ?? [];
  const order = keys ?? rows.map((r) => r.key);
  const by = new Map(rows.map((r) => [r.key, r]));
  const move = (i: number, by1: number) => { const n = order.slice(); const [x] = n.splice(i, 1); n.splice(i + by1, 0, x); setKeys(n); };
  const save = async () => {
    try { await api.post("/stock/docs/order", { date, keys: order }); bump(); toast(`Đã sắp lại thứ tự phiếu ngày ${dmy(date)}.`); onClose(); } catch (e) { setErr(errText(e)); }
  };
  return (
    <Modal wide title="Sắp thứ tự phiếu kho trong ngày" onClose={onClose} footer={<><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" disabled={!keys} onClick={() => void save()}>Cất thứ tự</button></>}>
      {(err || d.error) && <div className="alert err" role="alert">{err || d.error}</div>}
      <div className="toolbar u-p-0"><label className="tlabel">Ngày</label><DateInput aria-label="Ngày sắp phiếu" value={date} onChange={(e) => setDate(e.target.value)} />
        <button className="btn" disabled={!rows.length} onClick={() => setKeys([...order].sort((a, b) => Number(by.get(a)?.kind !== "receipt") - Number(by.get(b)?.kind !== "receipt")))}>Đưa phiếu nhập lên trước</button></div>
      <p className="muted small">Phiếu đứng trên được tính giá trước. Cách tính bình quân tức thời và nhập trước xuất trước phụ thuộc thứ tự này.</p>
      <table className="grid compact"><thead><tr><th className="u-w-40">#</th><th>Số phiếu</th><th>Loại</th><th>Kho</th><th>Diễn giải</th><th className="u-w-80" /></tr></thead>
        <tbody>{order.map((k, i) => { const r = by.get(k); return r ? (
          <tr key={k}><td className="center">{i + 1}</td><td>{r.doc_no}</td><td>{SLIP_TITLE[r.kind]}</td><td>{r.warehouse}{r.to_warehouse ? ` → ${r.to_warehouse}` : ""}</td><td>{r.memo}</td>
            <td><button className="iconbtn small" aria-label={`Đưa ${r.doc_no} lên`} disabled={i === 0} onClick={() => move(i, -1)}>↑</button><button className="iconbtn small" aria-label={`Đưa ${r.doc_no} xuống`} disabled={i === order.length - 1} onClick={() => move(i, 1)}>↓</button></td></tr>) : null; })}
          {!order.length && <tr><td colSpan={6} className="muted">{d.loading ? "Đang tải…" : "Không có phiếu đã ghi sổ kho trong ngày này."}</td></tr>}</tbody></table>
    </Modal>
  );
}

type Edit = { kind: SlipKind; source?: StockDocView; edit?: boolean };

export function StockDocList({ kind }: { kind: SlipKind }) {
  const { me, bump } = useApp();
  const cat = useStockCatalog();
  const header = usePrintHeader();
  const openRow = useOpenRow();
  const [range, setRange] = useState<Range>(initRange("month"));
  const [reason, setReason] = useState("");
  const [status, setStatus] = useState("");
  const [wh, setWh] = useState("");
  const [picked, setPicked] = useState<Set<string>>(new Set());
  const [edit, setEdit] = useState<Edit | null>(null);
  const [view, setView] = useState<string | null>(null);
  const [ordering, setOrdering] = useState(false);
  const [failed, setFailed] = useState<string[]>([]);
  const [issueKeys, setIssueKeys] = useState<string[] | null>(null);
  const { data, error, loading } = useLoad(() => api.get<StockDocRow[]>("/stock/docs", { from: range.from, to: range.to, kind }), [range.from, range.to, kind]);
  const rows = useMemo(() => (data ?? []).filter((r) => (!reason || (r.reason_name || SOURCE_LABEL[r.source]) === reason) && (status ? r.status === status : r.status !== "cancelled") && (!wh || r.warehouse === wh || r.to_warehouse === wh)).reverse(), [data, reason, status, wh]);
  const reasons = useMemo(() => [...new Set((data ?? []).map((r) => r.reason_name || SOURCE_LABEL[r.source] || r.source))].sort(), [data]);
  const act = (f: () => Promise<unknown>) => () => void f().then((x) => { if (x !== false) bump(); }, errToast);
  const open = (r: StockDocRow, how: "edit" | "copy") => () => void api.get<StockDocView>(`/stock/docs/${r.key}`).then((v) => setEdit({ kind: r.kind, source: v, edit: how === "edit" }), errToast);
  const printMany = async (rs: StockDocRow[]) => {
    const w = openPrintWindow();
    if (!w) { toast("Trình duyệt chặn cửa sổ in. Cho phép cửa sổ mới của trang này rồi bấm lại.", "err"); return; }
    try { printDocViews(w, await Promise.all(rs.map((r) => api.get<StockDocView>(`/stock/docs/${r.key}`))), cat, printUnitOf(header)); } catch (e) { w.close(); errToast(e); }
  };
  const actions = (r: StockDocRow) => docActions(r, {
    view: () => setView(r.key), edit: open(r, "edit"), copy: open(r, "copy"), print: () => void printMany([r]), voucher: () => void openRow(r), issue: () => setIssueKeys([r.key]),
    post: act(() => api.post(`/stock/docs/${r.id}/post`, {}).then(() => toast(`Đã ghi sổ kho phiếu ${r.doc_no}.`))), unpost: act(() => drop(r, "unpost")), cancel: act(() => drop(r, "cancel")),
  });
  const chosen = rows.filter((r) => picked.has(r.key));
  const drafts = chosen.filter((r) => r.status === "draft");
  const issuable = chosen.filter((r) => !issueBlock(r));
  const postMany = async () => {
    const bad: string[] = [];
    for (const r of [...drafts].sort((a, b) => a.date.localeCompare(b.date) || (a.id ?? 0) - (b.id ?? 0))) {
      try { await api.post(`/stock/docs/${r.id}/post`, {}); } catch (e) { bad.push(`${r.doc_no}: ${errText(e)}`); }
    }
    bump(); setPicked(new Set()); setFailed(bad);
    if (!bad.length) toast(`Đã ghi sổ kho ${drafts.length} phiếu.`);
  };
  const cols: Col<StockDocRow>[] = [
    { key: "d", title: "Ngày", width: 95, render: (r) => dmy(r.date) },
    { key: "no", title: "Số phiếu", width: 125, render: (r) => <a className="link" role="button" tabIndex={0} onKeyDown={linkKey} onClick={() => setView(r.key)}>{r.doc_no || "(chưa có số)"}</a>, text: (r) => r.doc_no },
    { key: "r", title: "Loại nghiệp vụ", width: 200, render: (r) => r.reason_name || SOURCE_LABEL[r.source] || r.source },
    { key: "w", title: kind === "transfer" ? "Kho xuất → nhận" : "Kho", width: kind === "transfer" ? 130 : 70, render: (r) => (r.to_warehouse ? `${r.warehouse} → ${r.to_warehouse}${r.final_warehouse ? ` → ${r.final_warehouse}` : ""}` : r.warehouse) },
    { key: "p", title: "Đối tượng, người giao nhận", width: 190, render: (r) => [r.object_name || r.object_code, r.person !== r.object_name ? r.person : ""].filter(Boolean).join(", ") },
    { key: "m", title: "Diễn giải", render: (r) => r.memo },
    { key: "n", title: "Mặt hàng", width: 75, align: "right", render: (r) => r.lines },
    { key: "c", title: "TK đối ứng", width: 85, render: (r) => r.contra_accounts },
    { key: "a", title: "Giá trị", width: 125, align: "right", render: (r) => (r.status !== "draft" && r.amount === null ? <span className="muted small">chưa tính giá</span> : money(r.amount)), sum: (r) => r.amount ?? 0, text: (r) => (r.amount === null ? "" : money(r.amount)) },
    { key: "s", title: "Trạng thái", width: 110, render: (r) => <span className={`badge ${r.status}`}>{DOC_STATUS[r.status]}</span> },
    { key: "x", title: "", width: 44, noExport: true, noSort: true, render: (r) => <RowMenu label={`phiếu ${r.doc_no}`} items={actions(r)} /> },
  ];
  const title = SLIP_TITLE[kind];
  const table = (
    <DataTable cols={cols} rows={rows} rowKey={(r) => r.key} loading={loading} error={error} checkable checked={picked} onCheck={setPicked} onOpen={(r) => setView(r.key)}
        rowClass={(r) => (r.status === "cancelled" ? "muted" : "")} empty={`Chưa có phiếu ${title.toLowerCase()} nào trong kỳ. Bấm Lập phiếu để bắt đầu.`} exportTitle={`Danh sách phiếu ${title.toLowerCase()}`} />
  );
  const failNote = !!failed.length && <div className="alert err" role="alert"><b>{failed.length} phiếu chưa ghi sổ được:</b>{failed.map((f) => <div key={f}>{f}</div>)}</div>;
  const dialogs = (
    <>
      {view && <StockDocDialog docKey={view} onClose={() => setView(null)} onEdit={(v) => { setView(null); setEdit({ kind: v.kind, source: v, edit: true }); }} onCopy={(v) => { setView(null); setEdit({ kind: v.kind, source: v }); }} />}
      {edit && <StockSlipDialog kind={edit.kind} source={edit.source} edit={edit.edit} onClose={() => setEdit(null)} />}
      {ordering && <OrderDialog onClose={() => setOrdering(false)} />}
      {issueKeys && <IssueFromReceipts keys={issueKeys} onClose={() => setIssueKeys(null)} onSaved={() => setPicked(new Set())} />}
    </>
  );
  const M = modern();
  if (M) {
    const lock = M.lockOf(me, ["stock"], 2) || undefined;
    const count = (s: string) => (data ?? []).filter((r) => (s ? r.status === s : r.status !== "cancelled")).length;
    return (
      <M.PlainList
        primary={<button className="btn primary" disabled={!!lock} title={lock} onClick={() => setEdit({ kind })}><Icon name="plus" size={15} /> Lập phiếu {title.toLowerCase()}</button>}
        tools={<>
          <button className="btn" disabled={chosen.length !== 1} title={chosen.length === 1 ? "Mở phiếu đang chọn" : "Chọn một phiếu trước"} onClick={() => setView(chosen[0].key)}>Xem</button>
          <button className="btn" disabled={!drafts.length} title={drafts.length ? "Ghi sổ các phiếu nháp đã chọn, phiếu ngày trước ghi trước" : "Chọn phiếu nháp trước"} onClick={() => void postMany()}>Ghi sổ{chosen.length ? ` (${drafts.length})` : ""}</button>
          <button className="btn" disabled={!chosen.length} title={chosen.length ? undefined : "Chọn phiếu trước"} onClick={() => void printMany(chosen)}><Icon name="print" size={15} /> In{chosen.length ? ` (${chosen.length})` : ""}</button>
          {kind === "receipt" && <button className="btn" disabled={!issuable.length} title={issuable.length ? "Lập một phiếu xuất kho điền sẵn từ các phiếu nhập đã chọn" : "Chọn phiếu nhập đã ghi sổ còn hàng trước"} onClick={() => setIssueKeys(issuable.map((r) => r.key))}>Lập phiếu xuất{chosen.length ? ` (${issuable.length})` : ""}</button>}
          <button className="btn t" onClick={() => setOrdering(true)}>Thứ tự trong ngày</button>
        </>}
        range={{ value: range, set: setRange }}
        status={{ value: status, set: setStatus, tabs: [["", "Còn hiệu lực", count("")], ["draft", "Nháp", count("draft")], ["posted", "Đã ghi sổ", count("posted")], ["cancelled", "Đã hủy", count("cancelled")]] }}
        filters={<>
          <select aria-label="Loại nghiệp vụ" value={reason} onChange={(e) => setReason(e.target.value)}><option value="">Mọi nghiệp vụ</option>{reasons.map((r) => <option key={r}>{r}</option>)}</select>
          <select aria-label="Kho" value={wh} onChange={(e) => setWh(e.target.value)}><option value="">Tất cả kho</option>{cat.warehouses.map((w) => <option key={w.code} value={w.code}>{w.code} - {w.name}</option>)}</select>
        </>}
        notice={failNote}>
        {table}{dialogs}
      </M.PlainList>
    );
  }
  return (
    <div className="listpage">
      <div className="toolbar">
        <RangeBar value={range} onChange={setRange} />
        <select aria-label="Loại nghiệp vụ" value={reason} onChange={(e) => setReason(e.target.value)}><option value="">Mọi nghiệp vụ</option>{reasons.map((r) => <option key={r}>{r}</option>)}</select>
        <select aria-label="Kho" value={wh} onChange={(e) => setWh(e.target.value)}><option value="">Tất cả kho</option>{cat.warehouses.map((w) => <option key={w.code} value={w.code}>{w.code} - {w.name}</option>)}</select>
        <select aria-label="Trạng thái" value={status} onChange={(e) => setStatus(e.target.value)}><option value="">Trừ phiếu đã hủy</option><option value="draft">Nháp</option><option value="posted">Đã ghi sổ kho</option><option value="cancelled">Đã hủy</option></select>
        <div className="spacer" />
        {!!chosen.length && <button className="btn" onClick={() => void printMany(chosen)}>In {chosen.length} phiếu</button>}
        {!!issuable.length && <button className="btn" onClick={() => setIssueKeys(issuable.map((r) => r.key))} title="Lập một phiếu xuất kho điền sẵn từ các phiếu nhập đã chọn">Lập phiếu xuất ({issuable.length})</button>}
        {!!drafts.length && <button className="btn" onClick={() => void postMany()}>Ghi sổ {drafts.length} phiếu nháp</button>}
        <button className="btn" onClick={() => setOrdering(true)}>Thứ tự trong ngày</button>
        <button className="btn primary" onClick={() => setEdit({ kind })}><Icon name="plus" size={15} /> Lập phiếu {title.toLowerCase()}</button>
      </div>
      {failNote}
      {table}
      {dialogs}
    </div>
  );
}

export function StockReasonsView() {
  const { bump, leafAccounts } = useApp();
  const { data, error, loading } = useLoad(() => api.get<StockReason[]>("/stock/reasons"), []);
  const [e, setE] = useState<StockReason | null>(null);
  const [err, setErr] = useState("");
  const save = async () => {
    if (!e) return;
    try { await api.put(`/stock/reasons/${e.code}`, { name: e.name, account: e.account, hint: e.hint, active: e.active }); setE(null); bump(); } catch (x) { setErr(errText(x)); }
  };
  return (
    <div className="listpage">
      <div className="toolbar"><span className="muted small">Mỗi loại nghiệp vụ điền sẵn một tài khoản đối ứng khi lập phiếu; trên phiếu vẫn sửa được. Phiếu đã lập giữ tài khoản của phiếu.</span></div>
      <DataTable rows={data ?? []} rowKey={(r) => r.code} loading={loading} error={error} onOpen={(r) => { setErr(""); setE(r); }}
        cols={[
          { key: "k", title: "Phiếu", width: 100, render: (r) => SLIP_TITLE[r.kind] }, { key: "c", title: "Mã", width: 100, render: (r) => r.code }, { key: "n", title: "Loại nghiệp vụ", render: (r) => r.name },
          { key: "a", title: "TK khai", width: 80, render: (r) => r.account }, { key: "d", title: "TK điền sẵn", width: 100, render: (r) => r.default_account || (r.account ? <span className="warn">chưa mở</span> : "") },
          { key: "h", title: "Ghi chú", render: (r) => r.hint }, { key: "s", title: "Dùng", width: 90, render: (r) => (r.active ? "Đang theo dõi" : "Ngừng theo dõi") },
          { key: "x", title: "", width: 60, noExport: true, render: (r) => <button className="btn ghost small" aria-label={`Sửa ${r.name}`} onClick={() => { setErr(""); setE(r); }}>Sửa</button> },
        ]} />
      {e && <Modal title={`Loại nghiệp vụ ${e.code}`} onClose={() => setE(null)} footer={<><button className="btn ghost" onClick={() => setE(null)}>Đóng</button><button className="btn primary" onClick={() => void save()}>Cất</button></>}>
        {err && <div className="alert err" role="alert">{err}</div>}
        <div className="form2">
          <label>Tên</label><input aria-label="Tên loại nghiệp vụ" value={e.name} onChange={(x) => setE({ ...e, name: x.target.value })} />
          <label>TK đối ứng</label><Picker items={leafAccounts.map((a) => ({ value: a.code, code: a.code, name: a.name }))} value={e.account} placeholder="Không điền sẵn" onChange={(v) => setE({ ...e, account: v })} />
          <label>Ghi chú</label><input aria-label="Ghi chú" value={e.hint} onChange={(x) => setE({ ...e, hint: x.target.value })} />
          <label>Đang theo dõi</label><input type="checkbox" aria-label="Đang theo dõi" checked={e.active} onChange={(x) => setE({ ...e, active: x.target.checked })} style={{ width: 18 }} />
        </div>
      </Modal>}
    </div>
  );
}

export function NormsView() {
  const { bump } = useApp();
  const { items } = useStockCatalog();
  const pick = useMemo(() => items.filter((i) => i.active).map((i) => ({ value: i.code, code: i.code, name: i.name, hint: i.unit })), [items]);
  const { data, error, loading } = useLoad(() => api.get<Norm[]>("/stock/norms"), []);
  const [e, setE] = useState<{ product: string; isNew: boolean; lines: { k: string; component: string; qty: string; note: string }[] } | null>(null);
  const [err, setErr] = useState("");
  const row = () => ({ k: uid(), component: "", qty: "", note: "" });
  const open = (n?: Norm) => { setErr(""); setE({ product: n?.product ?? "", isNew: !n, lines: n ? n.lines.map((l) => ({ k: uid(), component: l.component, qty: qtyShow(l.qty), note: l.note })) : [row(), row()] }); };
  const put = async (product: string, lines: { component: string; qty: string; note: string }[]) => { await api.put(`/stock/norms/${encodeURIComponent(product)}`, { lines }); bump(); };
  const save = async () => {
    if (!e?.product) { setErr("Chọn thành phẩm."); return; }
    const ls = e.lines.filter((l) => l.component || l.qty.trim());
    if (!ls.length) { setErr("Định mức chưa có vật liệu nào."); return; }
    try { await put(e.product, ls.map((l) => ({ component: l.component, qty: qtyToApi(l.qty), note: l.note.trim() }))); setE(null); } catch (x) { setErr(errText(x)); }
  };
  const remove = async (n: Norm) => { if (await askConfirm("Xóa định mức", `Xóa định mức của ${n.product} ${n.product_name}?`, { ok: "Xóa", danger: true })) await put(n.product, []).catch(errToast); };
  const setL = (k: string, p: Partial<{ component: string; qty: string; note: string }>) => setE((x) => x && { ...x, lines: x.lines.map((l) => (l.k === k ? { ...l, ...p } : l)) });
  return (
    <div className="listpage">
      <div className="toolbar"><span className="muted small">Khai số vật liệu cho một đơn vị thành phẩm. Khi lập phiếu xuất cho sản xuất, bấm Lấy theo định mức.</span><div className="spacer" /><button className="btn primary" onClick={() => open()}><Icon name="plus" size={15} /> Khai định mức</button></div>
      <DataTable rows={data ?? []} rowKey={(r) => r.product} loading={loading} error={error} empty="Chưa khai định mức nào." onOpen={open}
        cols={[{ key: "p", title: "Thành phẩm", width: 130, render: (r) => r.product }, { key: "n", title: "Tên", width: 240, render: (r) => r.product_name }, { key: "u", title: "ĐVT", width: 60, render: (r) => r.unit },
          { key: "l", title: "Vật liệu cho một đơn vị", render: (r) => r.lines.map((l) => `${l.component} × ${qtyShow(l.qty)}`).join("; ") },
          { key: "x", title: "", width: 44, noExport: true, render: (r) => <RowMenu label={`định mức ${r.product}`} items={[{ label: "Sửa", run: () => open(r) }, { label: "Xóa", danger: true, run: () => void remove(r) }]} /> }]} />
      {e && <Modal wide title="Định mức vật liệu" onClose={() => setE(null)} footer={<><button className="btn ghost" onClick={() => setE(null)}>Đóng</button><button className="btn primary" onClick={() => void save()}>Cất</button></>}>
        {err && <div className="alert err" role="alert">{err}</div>}
        <div className="form2"><label>Thành phẩm (*)</label>{e.isNew ? <Picker items={pick} value={e.product} onChange={(v) => setE({ ...e, product: v })} placeholder="Mã thành phẩm" /> : <b>{e.product}</b>}</div>
        <table className="grid edit u-mt-10 u-w-100pc"><thead><tr><th className="u-w-180">Vật liệu</th><th className="u-w-130 u-ta-right">Số lượng cho 1 đơn vị</th><th>Ghi chú</th><th className="u-w-32" /></tr></thead>
          <tbody>{e.lines.map((l, i) => <tr key={l.k}><td><Picker items={pick} value={l.component} onChange={(v) => setL(l.k, { component: v })} placeholder="Mã vật liệu" /></td>
            <td><input className="num" aria-label={`Định mức dòng ${i + 1}`} value={l.qty} onChange={(x) => setL(l.k, { qty: x.target.value })} /></td><td><input aria-label={`Ghi chú dòng ${i + 1}`} value={l.note} onChange={(x) => setL(l.k, { note: x.target.value })} /></td>
            <td><button className="iconbtn small" aria-label="Xóa dòng" onClick={() => setE({ ...e, lines: e.lines.filter((x) => x.k !== l.k) })}><Icon name="trash" size={15} /></button></td></tr>)}</tbody></table>
        <div className="gridbtns"><button className="btn" onClick={() => setE({ ...e, lines: [...e.lines, row()] })}><Icon name="plus" size={15} /> Thêm dòng</button></div>
      </Modal>}
    </div>
  );
}
