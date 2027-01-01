import { Act } from "../components/Act";
import { useState } from "react";
import { api, errText } from "../api";
import { askConfirm, askReason } from "../components/Ask";
import { BrokenItems } from "../components/BrokenItems";
import { DataTable } from "../components/DataTable";
import { DateInput } from "../components/DateInput";
import { MoneyInput } from "../components/MoneyInput";
import { initRange } from "../components/RangeBar";
import { toast } from "../components/Toast";
import { qtyShow } from "../components/TradeForm";
import { dmy, money, moneyZ } from "../format";
import { provisionNeed, type Provision } from "../stockdoc";
import { useApp, useLoad } from "../store";
import { vnoCell } from "./Books";

export function ProvisionView() {
  const { bump } = useApp();
  const [asOf, setAsOf] = useState(() => initRange("month").to);
  const [nrv, setNrv] = useState<Record<string, { v: number | null; note: string }>>({});
  const [only, setOnly] = useState(false);
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  const sheet = useLoad(async () => { const s = await api.get<Provision>("/stock/provisions/sheet", { as_of: asOf }); setNrv(Object.fromEntries(s.lines.map((l) => [l.item, { v: l.nrv_unit, note: l.note }]))); return s; }, [asOf]);
  const list = useLoad(() => api.get<Provision[]>("/stock/provisions"), []);
  const s = sheet.data;
  const rows = (s?.lines ?? []).map((l) => { const n = nrv[l.item] ?? { v: l.nrv_unit, note: l.note }; return { ...l, nrv_unit: n.v, note: n.note, required: provisionNeed(l.qty, l.cost, n.v) }; });
  const need = rows.reduce((a, r) => a + r.required, 0);
  const diff = need - (s?.previous ?? 0);
  const shown = only ? rows.filter((r) => r.required > 0) : rows;
  const set = (item: string, p: Partial<{ v: number | null; note: string }>) => setNrv((x) => ({ ...x, [item]: { ...(x[item] ?? { v: null, note: "" }), ...p } }));
  const post = async () => {
    if (!s) return;
    const what = diff > 0 ? `Trích thêm ${moneyZ(diff)}: Nợ ${s.expense}, Có ${s.account}` : diff < 0 ? `Hoàn nhập ${moneyZ(-diff)}: Nợ ${s.account}, Có ${s.expense}` : "Số phải lập bằng số đã lập, chỉ lưu bảng tính, không có bút toán";
    if (!(await askConfirm("Ghi sổ dự phòng", `${what}. Ngày ghi sổ ${dmy(asOf)}.`, { ok: "Ghi sổ" }))) return;
    setBusy(true); setErr("");
    try {
      await api.post("/stock/provisions", { as_of: asOf, account: s.account, expense: s.expense, memo: "", lines: rows.filter((r) => r.nrv_unit !== null).map((r) => ({ item: r.item, nrv_unit: r.nrv_unit, note: r.note.trim() })) });
      toast("Đã ghi dự phòng giảm giá hàng tồn kho."); bump();
    } catch (e) { setErr(errText(e)); } finally { setBusy(false); }
  };
  const cancel = async (p: Provision) => {
    const reason = await askReason(`Hủy dự phòng ngày ${dmy(p.as_of)}`, "Chỉ hủy được lần lập gần nhất. Bút toán dự phòng được hủy theo.", { ok: "Hủy" });
    if (!reason) return;
    try { await api.post(`/stock/provisions/${p.id}/cancel`, { reason }); bump(); } catch (e) { toast(errText(e), "err"); }
  };
  return (
    <div className="listpage">
      <div className="toolbar"><label className="tlabel">Đến ngày</label><DateInput aria-label="Lập dự phòng đến ngày" value={asOf} onChange={(e) => setAsOf(e.target.value)} />
        <label className="chk"><input type="checkbox" checked={only} onChange={(e) => setOnly(e.target.checked)} /> Chỉ mặt hàng phải lập</label><div className="spacer" />
        <Act note={s ? <>{diff >= 0 ? "Trích thêm" : "Hoàn nhập"} <b>{moneyZ(Math.abs(diff))}</b>, ghi sổ ngày {dmy(asOf)}</> : ""}><button className="btn primary" disabled={!s || busy || (!need && !s.previous)} onClick={() => void post()}>Ghi sổ dự phòng</button></Act></div>
      {(err || sheet.error) && <div className="alert err" role="alert">{err || sheet.error}</div>}
      {s && <div className="stockkpis"><div>Phải lập đến {dmy(asOf)}<b>{moneyZ(need)}</b></div><div>Đã lập (dư Có {s.account})<b>{moneyZ(s.previous)}</b></div><div>{diff >= 0 ? "Trích thêm" : "Hoàn nhập"}<b>{moneyZ(Math.abs(diff))}</b></div></div>}
      <BrokenItems rows={s?.lines ?? []} what="chưa tính được giá gốc" />
      <p className="muted small" style={{ margin: "0 0 6px" }}>Giá trị thuần có thể thực hiện được là giá bán ước tính trừ chi phí hoàn thành và chi phí bán hàng ước tính, cho một đơn vị. Để trống nếu mặt hàng không phải lập dự phòng.</p>
      <DataTable rows={shown} rowKey={(r) => r.item} loading={sheet.loading} empty={only ? "Không mặt hàng nào phải lập dự phòng." : "Không có hàng tồn vào ngày này."} cols={[
        { key: "i", title: "Mã hàng", width: 110, render: (r) => r.item }, { key: "n", title: "Tên hàng", render: (r) => r.item_name }, { key: "u", title: "ĐVT", width: 55, render: (r) => r.unit }, { key: "q", title: "Tồn", width: 85, align: "right", render: (r) => qtyShow(r.qty) },
        { key: "p", title: "Giá gốc 1 ĐV", width: 110, align: "right", render: (r) => money(Number(r.qty) ? Math.round(r.cost / Number(r.qty)) : 0) }, { key: "c", title: "Giá gốc", width: 125, align: "right", render: (r) => money(r.cost), sum: (r) => r.cost },
        { key: "v", title: "Giá trị thuần 1 ĐV", width: 140, align: "right", noSort: true, render: (r) => <MoneyInput className="num" aria-label={`Giá trị thuần ${r.item}`} value={r.nrv_unit ?? 0} onValue={(n) => set(r.item, { v: n > 0 ? n : null })} />, text: (r) => money(r.nrv_unit) },
        { key: "r", title: "Phải lập", width: 125, align: "right", render: (r) => money(r.required), sum: (r) => r.required },
        { key: "g", title: "Căn cứ", width: 200, noSort: true, render: (r) => <input aria-label={`Căn cứ ${r.item}`} value={r.note} onChange={(e) => set(r.item, { note: e.target.value })} placeholder="Báo giá, giá bán sau kỳ…" />, text: (r) => r.note },
      ]} />
      <div className="panel"><div className="panelhead">Các lần đã lập</div>
        <DataTable<Provision> rows={list.data ?? []} rowKey={(r) => String(r.id)} loading={list.loading} error={list.error} empty="Chưa lập dự phòng lần nào." cols={[
          { key: "d", title: "Đến ngày", width: 110, render: (r) => dmy(r.as_of) }, { key: "r", title: "Phải lập", align: "right", render: (r) => moneyZ(r.required) }, { key: "p", title: "Đã lập trước đó", align: "right", render: (r) => moneyZ(r.previous) },
          { key: "x", title: "Trích thêm (hoàn nhập)", align: "right", render: (r) => (r.difference < 0 ? `(${moneyZ(-r.difference)})` : moneyZ(r.difference)) }, { key: "v", title: "Chứng từ", width: 140, render: (r) => vnoCell(r) },
          { key: "c", title: "", width: 70, noExport: true, render: (r) => (r.id === list.data?.[0]?.id ? <button className="btn ghost small" onClick={() => void cancel(r)}>Hủy</button> : null) },
        ]} /></div>
    </div>
  );
}
