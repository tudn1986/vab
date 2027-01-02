import { useState } from "react";
import { api, errText } from "../api";
import { askConfirm } from "../components/Ask";
import { DataTable, type Col } from "../components/DataTable";
import { Modal } from "../components/Modal";
import { initRange, RangeBar, type Range } from "../components/RangeBar";
import { dmy, minorParse, minorText, moneyZ, rateText } from "../format";
import { useApp, useLoad } from "../store";

export type FxMethod = "weighted_average" | "specific_identification";
export const METHOD_LABEL: Record<FxMethod, string> = {
  weighted_average: "Bình quân gia quyền di động",
  specific_identification: "Đích danh",
};
export interface FxIssueLine {
  line: string; posting_date: string; entry_no: number; account_code: string; object: string | null; currency: string;
  original: number; booked: number; expected: number | null; diff: number; picked: number; rate: string; memo: string;
}
export interface FxIssueAdjust { account_code: string; currency: string; object: string | null; computed: number; posted: number; diff: number }
export interface FxIssueView {
  from: string; to: string; method: FxMethod; lines: FxIssueLine[]; adjust: FxIssueAdjust[];
  gain: number; loss: number; unpicked: number; entry_no: number | null;
}
export interface FxPick { source: string; original: number }
export interface FxIssueSource { line: string; posting_date: string; entry_no: number; original: number; amount: number; rate: string; remaining: number; memo: string }
export interface FxIssueSourceView {
  line: string; account_code: string; currency: string; object: string | null; original: number; picks: FxPick[]; sources: FxIssueSource[];
}
interface Cur { code: string; minor_units: number }

export function picksBody(line: string, inputs: Record<string, string>, minor: number, need: number): { line: string; picks: FxPick[] } | string {
  const picks: FxPick[] = [];
  for (const [source, s] of Object.entries(inputs)) {
    if (!s.trim()) continue;
    const n = minorParse(s, minor);
    if (n == null || n < 0) return "Số nguyên tệ chọn phải là số không âm.";
    if (n > 0) picks.push({ source, original: n });
  }
  const total = picks.reduce((a, p) => a + p.original, 0);
  if (total > need) return "Tổng nguyên tệ chọn vượt số nguyên tệ của dòng chi.";
  return { line, picks };
}

function PickDialog({ line, minor, onClose }: { line: FxIssueLine; minor: number; onClose: (saved: boolean) => void }) {
  const sv = useLoad(() => api.get<FxIssueSourceView>("/fx-issue/sources", { line: line.line }), [line.line]);
  const [inputs, setInputs] = useState<Record<string, string> | null>(null);
  const [err, setErr] = useState("");
  const vals: Record<string, string> = inputs ?? Object.fromEntries((sv.data?.picks ?? []).map((p) => [p.source, minorText(p.original, minor)]));
  const cols: Col<FxIssueSource>[] = [
    { key: "d", title: "Ngày", width: 90, render: (r) => dmy(r.posting_date) },
    { key: "n", title: "Số bút toán", width: 90, align: "right", render: (r) => r.entry_no },
    { key: "m", title: "Diễn giải", render: (r) => r.memo },
    { key: "o", title: "Nguyên tệ thu", width: 110, align: "right", render: (r) => minorText(r.original, minor) },
    { key: "r", title: "Tỷ giá", width: 90, align: "right", render: (r) => rateText(r.rate) },
    { key: "c", title: "Còn chọn được", width: 110, align: "right", render: (r) => minorText(r.remaining, minor) },
    {
      key: "p", title: "Lấy", width: 120, render: (r) => (
        <input className="num u-w-100" aria-label={`Lấy từ bút toán ${r.entry_no}`} value={vals[r.line] ?? ""}
          onChange={(e) => setInputs({ ...vals, [r.line]: e.target.value })} />
      ),
    },
  ];
  const save = async (clear: boolean) => {
    setErr("");
    const body = clear ? { line: line.line, picks: [] } : picksBody(line.line, vals, minor, line.original);
    if (typeof body === "string") { setErr(body); return; }
    try {
      await api.put<FxIssueSourceView>("/fx-issue/picks", body);
      onClose(true);
    } catch (e) { setErr(errText(e)); }
  };
  const total = Object.values(vals).reduce((a, s) => a + (minorParse(s, minor) ?? 0), 0);
  return (
    <Modal wide title={`Chọn chứng từ thu gốc cho dòng chi ${line.currency} ngày ${dmy(line.posting_date)}`} onClose={() => onClose(false)} footer={
      <>
        <button className="btn" onClick={() => save(true)}>Bỏ chọn</button>
        <button className="btn primary" onClick={() => save(false)}>Lưu</button>
        <button className="btn" onClick={() => onClose(false)}>Đóng</button>
      </>
    }>
      <p className="muted small u-mt-0">
        Dòng chi {minorText(line.original, minor)} {line.currency} trên TK {line.account_code}{line.object ? ` (${line.object})` : ""}. Đã nhập {minorText(total, minor)}.
        Chỉ khi chọn đủ nguyên tệ, dòng chi mới được tính lại theo tỷ giá của các chứng từ thu đã chọn.
      </p>
      {err && <div className="alert err" role="alert">{err}</div>}
      <DataTable cols={cols} rows={sv.data?.sources ?? []} rowKey={(r) => r.line} loading={sv.loading} error={sv.error} empty="Không có chứng từ thu ngoại tệ chọn được" />
    </Modal>
  );
}

export function FxIssue() {
  const { bump } = useApp();
  const [range, setRange] = useState<Range>(initRange("month"));
  const [err, setErr] = useState("");
  const [msg, setMsg] = useState("");
  const [n, setN] = useState(0);
  const [picking, setPicking] = useState<FxIssueLine | null>(null);
  const pv = useLoad(() => api.get<FxIssueView>("/fx-issue", { from: range.from, to: range.to }), [range.from, range.to, n]);
  const curs = useLoad(() => api.get<Cur[]>("/currencies").catch(() => [] as Cur[]), []);
  const minorOf = (c: string) => curs.data?.find((x) => x.code === c)?.minor_units ?? 2;
  const method = pv.data?.method;
  const specific = method === "specific_identification";
  const cols: Col<FxIssueLine>[] = [
    { key: "d", title: "Ngày", width: 90, render: (r) => dmy(r.posting_date) },
    { key: "n", title: "Số BT", width: 70, align: "right", render: (r) => r.entry_no },
    { key: "a", title: "TK", width: 70, render: (r) => r.account_code + (r.object ? ` (${r.object})` : "") },
    { key: "m", title: "Diễn giải", render: (r) => r.memo },
    { key: "o", title: "Nguyên tệ chi", width: 120, align: "right", render: (r) => `${minorText(r.original, minorOf(r.currency))} ${r.currency}` },
    { key: "b", title: "Quy đổi đã ghi", width: 130, align: "right", render: (r) => moneyZ(r.booked) },
    { key: "e", title: "Quy đổi tính lại", width: 130, align: "right", render: (r) => (r.expected == null ? "Chưa chọn đủ" : moneyZ(r.expected)) },
    { key: "x", title: "Chênh lệch", width: 110, align: "right", render: (r) => moneyZ(r.diff) },
    ...(specific ? [{
      key: "p", title: "Chứng từ gốc", width: 130, render: (r: FxIssueLine) => (
        <button className="btn small" onClick={() => setPicking(r)}>{r.picked >= r.original ? "Đã chọn, sửa" : "Chọn"}</button>
      ),
    } as Col<FxIssueLine>] : []),
  ];
  const changeMethod = async (m: FxMethod) => {
    if (m === method) return;
    if (!(await askConfirm("Phương pháp tính tỷ giá xuất quỹ", `Đổi sang ${METHOD_LABEL[m]}. Chứng từ chi ngoại tệ lập sau sẽ tính theo phương pháp này; các chứng từ đã ghi được tính lại khi bạn ghi điều chỉnh.`, { ok: "Đổi" }))) return;
    setErr(""); setMsg("");
    try {
      await api.put("/fx-issue/method", { method: m });
      setN((x) => x + 1);
    } catch (e) { setErr(errText(e)); }
  };
  const post = async () => {
    const d = pv.data;
    if (!d) return;
    const note = d.unpicked ? ` ${d.unpicked} dòng chi chưa chọn đủ chứng từ gốc nên giữ nguyên.` : "";
    if (!(await askConfirm("Tính tỷ giá xuất quỹ", `Ghi bút toán điều chỉnh ngày ${dmy(d.to)}: lãi ${moneyZ(d.gain)} (Có 515), lỗ ${moneyZ(d.loss)} (Nợ 635).${note}`, { ok: "Ghi sổ" }))) return;
    setErr(""); setMsg("");
    try {
      const r = await api.post<FxIssueView>("/fx-issue", { from: range.from, to: range.to });
      setMsg(`Đã ghi điều chỉnh tỷ giá xuất quỹ${r.entry_no ? `, bút toán số ${r.entry_no}` : ""}.`);
      setN((x) => x + 1);
      bump();
    } catch (e) { setErr(errText(e)); }
  };
  const pending = (pv.data?.adjust ?? []).some((a) => a.diff !== 0);
  return (
    <div className="panel">
      <div className="panelhead">Tính tỷ giá xuất quỹ</div>
      <div className="u-p-12">
        <p className="muted small u-mt-0">
          Tính lại số quy đổi của các dòng chi ngoại tệ trên TK 111, 112 theo phương pháp đã chọn, rồi ghi phần chênh lệch vào 515 hoặc 635. Nên làm trước khi đánh giá lại ngoại tệ cuối kỳ. Phương pháp này chỉ áp dụng cho quỹ và ngân hàng; công nợ luôn tính theo bình quân của từng đối tượng.
        </p>
        <div className="toolbar u-p-0 u-mb-8">
          <RangeBar value={range} onChange={setRange} />
          <label className="tlabel u-ml-12">Phương pháp</label>
          <select aria-label="Phương pháp tính tỷ giá xuất quỹ" value={method ?? ""} disabled={!method} onChange={(e) => changeMethod(e.target.value as FxMethod)}>
            {(Object.keys(METHOD_LABEL) as FxMethod[]).map((k) => <option key={k} value={k}>{METHOD_LABEL[k]}</option>)}
          </select>
          <div className="spacer" />
          <button className="btn" disabled={!pending} onClick={post}>Ghi điều chỉnh</button>
        </div>
        {err && <div className="alert err" role="alert">{err}</div>}
        {msg && <div className="alert ok">{msg} <a className="link" href={`#/general/fxreval?date=${range.to}`}>Tiếp: Đánh giá lại ngoại tệ</a></div>}
        <DataTable cols={cols} rows={pv.data?.lines ?? []} rowKey={(r) => r.line} loading={pv.loading} error={pv.error} empty="Không có dòng chi ngoại tệ trong khoảng này" />
        {pv.data && pv.data.adjust.length > 0 && (
          <div className="reportfoot">
            {pv.data.adjust.map((a) => (
              <div key={`${a.account_code}-${a.currency}-${a.object ?? ""}`}>
                TK {a.account_code} {a.currency}{a.object ? ` (${a.object})` : ""}: tính được {moneyZ(a.computed)}, đã điều chỉnh {moneyZ(a.posted)}, còn {moneyZ(a.diff)}
              </div>
            ))}
            <div>Lãi tỷ giá {moneyZ(pv.data.gain)} · Lỗ tỷ giá {moneyZ(pv.data.loss)}{pv.data.unpicked ? ` · ${pv.data.unpicked} dòng chưa chọn đủ chứng từ gốc` : ""}</div>
          </div>
        )}
      </div>
      {picking && <PickDialog line={picking} minor={minorOf(picking.currency)} onClose={(saved) => { setPicking(null); if (saved) setN((x) => x + 1); }} />}
    </div>
  );
}
