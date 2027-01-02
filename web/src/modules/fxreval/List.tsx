import { useState } from "react";
import { api, errText } from "../../api";
import { Act } from "../../components/Act";
import { askConfirm, askReason } from "../../components/Ask";
import { DataTable, type Col } from "../../components/DataTable";
import { initRange, RangeBar, type Range } from "../../components/RangeBar";
import { RowMenu, type RowAction } from "../../components/RowMenu";
import { toast } from "../../components/Toast";
import { dmy, moneyZ } from "../../format";
import { useApp, useLoad } from "../../store";
import { Peek } from "./Peek";
import { confirmPost, go, has, netText, noRight, RIGHT, STATUS, type DocList, type DocRow, type FxDoc } from "./model";

const TABS: [string, string][] = [["", "Tất cả"], ["draft", "Nháp"], ["unposted", "Bỏ ghi"], ["posted", "Đã ghi sổ"]];

function twoYears(): Range {
  const y = initRange("year");
  return { key: "custom", from: `${Number(y.from.slice(0, 4)) - 1}${y.from.slice(4)}`, to: y.to };
}

export function FxRevalList() {
  const { me, bump } = useApp();
  const [range, setRange] = useState<Range>(twoYears);
  const [status, setStatus] = useState("");
  const [q, setQ] = useState("");
  const [picked, setPicked] = useState("");
  const [busy, setBusy] = useState(false);
  const r = useLoad(() => api.get<DocList>("/fx-revaluation/docs", { from: range.from, to: range.to, status, q }), [range.from, range.to, status, q]);
  const rows = r.data?.rows ?? [];
  const cur = rows.find((x) => x.id === picked) ?? null;
  const counts: Record<string, number> = { "": r.data?.all ?? 0, draft: r.data?.draft ?? 0, unposted: r.data?.unposted ?? 0, posted: r.data?.posted ?? 0 };

  const run = async (fn: () => Promise<string>) => {
    setBusy(true);
    try { const done = await fn(); if (done) { toast(done, "ok"); bump(); r.reload(); } }
    catch (e) { toast(errText(e), "err"); r.reload(); }
    finally { setBusy(false); }
  };
  const post = (x: DocRow) => run(async () => {
    const doc = await api.get<FxDoc>(`/fx-revaluation/docs/${x.id}`);
    if (!doc.plan.can_post || (doc.plan.totals.skipped > 0 && !doc.skip_reason.trim())) { go({ doc: x.id }); return ""; }
    return (await confirmPost(doc)) ? `Đã ghi sổ phiếu ${x.doc_no}.` : "";
  });
  const unpost = (x: DocRow) => run(async () => {
    const reason = await askReason("Bỏ ghi phiếu đánh giá lại", `Bỏ ghi phiếu ${x.doc_no} ngày ${dmy(x.reval_date)}: VAB đảo bút toán cùng ngày, phiếu giữ nguyên số để sửa rồi ghi lại. Đã kết chuyển lãi lỗ khoảng có ngày này thì kết chuyển lại sau đó.`, { ok: "Bỏ ghi" });
    if (!reason) return "";
    await api.post(`/fx-revaluation/docs/${x.id}/unpost`, { reason });
    return `Đã bỏ ghi phiếu ${x.doc_no}.`;
  });
  const remove = (x: DocRow) => run(async () => {
    if (!(await askConfirm("Xóa phiếu đánh giá lại", `Xóa phiếu ${x.doc_no} ngày ${dmy(x.reval_date)} (chưa từng ghi sổ).`, { ok: "Xóa", danger: true }))) return "";
    await api.del(`/fx-revaluation/docs/${x.id}`);
    setPicked("");
    return `Đã xóa phiếu ${x.doc_no}.`;
  });

  const actions = (x: DocRow): RowAction[] => [
    { label: "Xem", run: () => go({ doc: x.id }) },
    { label: "Sửa", run: () => go({ doc: x.id }), disabled: x.status === "posted" ? "phiếu đã ghi sổ: bỏ ghi trước" : x.legacy ? "lần đánh giá bản cũ" : has(me, RIGHT.edit) ? undefined : noRight("Sửa") },
    { label: "Ghi sổ", run: () => void post(x), disabled: x.status === "posted" ? "đã ghi sổ" : x.legacy ? "lần đánh giá bản cũ" : has(me, RIGHT.post) ? undefined : noRight("Ghi sổ") },
    { label: "Bỏ ghi", run: () => void unpost(x), disabled: x.status !== "posted" ? "phiếu chưa ghi sổ" : has(me, RIGHT.unpost) ? undefined : noRight("Bỏ ghi") },
    { label: "Xóa", danger: true, run: () => void remove(x), disabled: x.status !== "draft" ? "phiếu đã từng ghi sổ phải giữ số" : x.legacy ? "lần đánh giá bản cũ" : has(me, RIGHT.del) ? undefined : noRight("Xóa") },
  ];
  const offOf = (label: string) => (cur ? actions(cur).find((a) => a.label === label) : undefined);
  const footer = (label: string, danger = false) => {
    const a = offOf(label);
    return <button type="button" className={"btn" + (danger ? " danger" : "")} disabled={busy || !a || !!a.disabled} title={!a ? "Chọn một phiếu trong danh sách" : a.disabled} onClick={() => a?.run?.()}>{label}</button>;
  };

  const cols: Col<DocRow>[] = [
    { key: "no", title: "Số phiếu", width: 130, render: (x) => <a className="link" role="button" tabIndex={0} onClick={() => go({ doc: x.id })} onKeyDown={(e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); go({ doc: x.id }); } }}>{x.doc_no}</a>, text: (x) => x.doc_no },
    { key: "date", title: "Ngày đánh giá", width: 120, render: (x) => dmy(x.reval_date) },
    { key: "memo", title: "Diễn giải", render: (x) => x.memo },
    { key: "cur", title: "Loại tiền", width: 110, render: (x) => x.currencies.join(", ") },
    { key: "sel", title: "Đã chọn", width: 90, align: "right", render: (x) => (x.legacy ? "" : `${x.selected}/${x.selectable}`) },
    { key: "gain", title: "Lãi", width: 130, align: "right", render: (x) => moneyZ(x.gain) },
    { key: "loss", title: "Lỗ", width: 130, align: "right", render: (x) => moneyZ(x.loss) },
    { key: "net", title: "Số thuần", width: 130, align: "right", render: (x) => moneyZ(x.net) },
    { key: "st", title: "Trạng thái", width: 120, render: (x) => <><span className={`badge ${x.status}`}>{STATUS[x.status] ?? x.status}</span>{x.missing_rate && <span className="badge draft">Thiếu tỷ giá</span>}</>, text: (x) => STATUS[x.status] ?? x.status },
    { key: "entry", title: "Bút toán", width: 80, align: "right", render: (x) => (x.entry_no ? String(x.entry_no) : "") },
    { key: "act", title: "", width: 48, noExport: true, noSort: true, render: (x) => <RowMenu label={`phiếu ${x.doc_no}`} items={actions(x)} /> },
  ];

  return (
    <div className="listpage fxreval">
      <div className="toolbar fxr-bar">
        <RangeBar value={range} onChange={setRange} />
        <input aria-label="Tìm phiếu" placeholder="Tìm số phiếu, diễn giải" value={q} onChange={(e) => setQ(e.target.value)} />
        <div className="spacer" />
        <button type="button" className="btn" onClick={() => r.reload()}>Nạp lại</button>
        <button type="button" className="btn primary" disabled={!has(me, RIGHT.create) || r.data?.foreign_enabled === false} title={has(me, RIGHT.create) ? undefined : noRight("Thêm")} onClick={() => go({ doc: "new" })}>Lập phiếu mới</button>
      </div>
      <div className="tabbar" role="tablist" aria-label="Trạng thái phiếu">
        {TABS.map(([k, l]) => <button key={k} type="button" role="tab" aria-selected={status === k} className={"tab" + (status === k ? " active" : "")} onClick={() => setStatus(k)}>{l} ({counts[k]})</button>)}
      </div>
      {r.data?.foreign_enabled === false && <div className="alert warn" role="status">Dữ liệu chưa bật ngoại tệ nên không có gì để đánh giá lại. Bật ở <a className="link" href="#/system/currency">Thiết lập, Ngoại tệ</a>.</div>}
      <DataTable cols={cols} rows={rows} rowKey={(x) => x.id} onOpen={(x) => go({ doc: x.id })} onSelect={(x) => setPicked(x.id)} loading={r.loading} error={r.error}
        empty="Chưa có phiếu đánh giá lại trong kỳ này. Bấm Lập phiếu mới để đánh giá lại tại một ngày." exportTitle="Phiếu đánh giá lại ngoại tệ" />
      {r.data && <div className="reportfoot">Đang hiện <b>{rows.length}</b> phiếu. Phiếu đã ghi sổ trong danh sách: lãi <b>{moneyZ(r.data.posted_gain)}</b>, lỗ <b>{moneyZ(r.data.posted_loss)}</b>, số thuần <b>{netText(r.data.posted_gain - r.data.posted_loss)}</b></div>}
      {cur && <Peek row={cur} />}
      <Act note={cur ? <>Phiếu đang chọn: <b>{cur.doc_no}</b>, {STATUS[cur.status] ?? cur.status}</> : "Chọn một phiếu để xem, sửa, ghi sổ"}>
        {footer("Xóa", true)}
        {footer("Bỏ ghi")}
        <div className="spacer" />
        {footer("Xem")}
        {footer("Sửa")}
        {footer("Ghi sổ")}
      </Act>
    </div>
  );
}
