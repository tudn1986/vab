import { Act } from "../components/Act";
import { useEffect, useMemo, useState, type ReactNode } from "react";
import { useModern } from "../skin";
import { api, errText } from "../api";
import { askConfirm, askReason } from "../components/Ask";
import { DataTable, type Col } from "../components/DataTable";
import { DateInput } from "../components/DateInput";
import { Icon } from "../components/Icons";
import { Modal } from "../components/Modal";
import { MoneyInput } from "../components/MoneyInput";
import { Picker } from "../components/Picker";
import { initRange, RangeBar } from "../components/RangeBar";
import { dmy, isoToday, moneyZ, uid } from "../format";
import { statementsFor, useRegime } from "../regime";
import { useApp, useLoad } from "../store";
import { takesObject } from "../voucherform";
import { vnoCell } from "./Books";

export interface CompRow { code: string; name: string; level: number; entry: boolean; amount: number; parts: { code: string; sign: number }[] }
interface CompForm { statement: string; from: string; to: string; note: string; saved: boolean; books_start: string; updated_by?: string | null; updated_at?: string | null; rows: CompRow[] }
interface CompSet { statement: string; from: string; to: string; note: string; figures: number; updated_by: string; updated_at: string }
interface RetroLineView { debit: string; credit: string; amount: number; memo: string; posted_debit?: string | null; posted_credit?: string | null }
interface Retro { id: number; code: string; posting_date: string; error_date: string; description: string; voucher_id?: string | null; voucher_no?: string | null; retained_effect: number; lines: RetroLineView[] }
export interface RestatementNote { from: string; to: string; items: { code: string; description: string; error_date: string; posting_date: string }[]; statements: { code: string; name: string; column: string; rows: { code: string; name: string; reported: number; adjustment: number; restated: number }[] }[] }

const stampOf = (f: CompForm) => JSON.stringify([f.updated_at ?? "", f.note, f.rows.filter((r) => r.entry && r.amount).map((r) => [r.code, r.amount])]);

export function compTotals(rows: CompRow[], entered: Record<string, number>): Record<string, number> {
  const by = new Map(rows.map((r) => [r.code, r]));
  const out: Record<string, number> = {};
  const value = (code: string, seen: string[]): number => {
    if (code in out) return out[code];
    const r = by.get(code);
    if (!r || seen.includes(code)) return 0;
    const v = r.entry ? entered[code] ?? 0 : r.parts.reduce((a, p) => a + p.sign * value(p.code, [...seen, code]), 0);
    return (out[code] = v);
  };
  for (const r of rows) value(r.code, []);
  return out;
}

export interface RetroForm { code: string; posting: string; error: string; description: string; lines: { k: string; debit: string; credit: string; debitObj: string; creditObj: string; amount: number; memo: string }[] }

export function buildRetro(f: RetroForm): { body?: object; error?: string } {
  if (!f.code.trim()) return { error: "Nhập mã điều chỉnh." };
  if (!f.posting || !f.error) return { error: "Nhập ngày ghi sổ và ngày của sai sót." };
  if (f.error >= f.posting) return { error: "Ngày của sai sót phải thuộc năm trước năm ghi sổ. Sai sót trong năm thì sửa hoặc điều chỉnh ngay trên chứng từ." };
  if (!f.description.trim()) return { error: "Mô tả sai sót: nội dung này lên thuyết minh báo cáo." };
  const ls = f.lines.filter((l) => l.debit || l.credit || l.amount);
  if (!ls.length) return { error: "Nhập bút toán đúng của năm có sai sót." };
  for (const [i, l] of ls.entries()) {
    if (!l.debit || !l.credit) return { error: `Dòng ${i + 1}: chọn TK Nợ và TK Có.` };
    if (!(l.amount > 0)) return { error: `Dòng ${i + 1}: số tiền phải lớn hơn 0.` };
  }
  return { body: { code: f.code.trim(), posting_date: f.posting, error_date: f.error, description: f.description.trim(), lines: ls.map((l) => ({ debit_code: l.debit, credit_code: l.credit, debit_object: l.debitObj || null, credit_object: l.creditObj || null, amount: l.amount, memo: l.memo.trim() || f.description.trim() })) } };
}
export const postedAccount = (code: string) => (/^[5-8]/.test(code) ? "4211" : code);

const Msg = ({ m }: { m: { ok: boolean; t: string } | null }) => (m ? <div className={`alert ${m.ok ? "ok" : "err"}`} role={m.ok ? "status" : "alert"}>{m.t}</div> : null);
const priorYear = (d: string) => String(Number(d.slice(0, 4)) - 1);

export function ComparativesScreen() {
  const [view, setView] = useState<"comp" | "retro">("comp");
  const M = useModern();
  const hint = view === "comp" ? "Cho năm trước khi dùng VAB: số ở cột kỳ trước của báo cáo kết quả, lưu chuyển tiền tệ và thuyết minh." : "Sai sót trọng yếu của năm trước phát hiện sau khi đã khóa sổ, lập báo cáo.";
  const lead = M ? <select aria-label="Việc với số so sánh" value={view} onChange={(e) => setView(e.target.value as "comp" | "retro")}><option value="comp">Nhập số so sánh</option><option value="retro">Điều chỉnh hồi tố</option></select> : null;
  return (
    <div className="listpage">
      {!M && <div className="toolbar">
        <button className={"btn small" + (view === "comp" ? " primary" : "")} aria-pressed={view === "comp"} onClick={() => setView("comp")}>Nhập số so sánh</button>
        <button className={"btn small" + (view === "retro" ? " primary" : "")} aria-pressed={view === "retro"} onClick={() => setView("retro")}>Điều chỉnh hồi tố</button>
        <span className="muted small">{hint}</span>
      </div>}
      {view === "comp" ? <EnterFigures lead={lead} hint={M ? hint : ""} /> : <RetroList lead={lead} hint={M ? hint : ""} />}
    </div>
  );
}

function EnterFigures({ lead, hint }: { lead: ReactNode; hint: string }) {
  const regime = useRegime();
  const { bump } = useApp();
  const names: [string, string][] = [...statementsFor(regime).filter((s) => s.code !== "B01").map((s) => [s.code, s.label] as [string, string]), ["TK", "Phát sinh tài khoản loại 5 đến 8 (cho thuyết minh)"]];
  const [st, setSt] = useState("B02");
  const [range, setRange] = useState(initRange("lastyear"));
  const okRange = !!range.from && !!range.to && range.from <= range.to;
  const key = `${st}|${range.from}|${range.to}`;
  const form = useLoad(() => (okRange ? api.get<CompForm>(`/comparatives/${st}`, { from: range.from, to: range.to }).then((data) => ({ key, data })) : Promise.resolve(null)), [st, range.from, range.to]);
  const sets = useLoad(() => api.get<CompSet[]>("/comparatives"), []);
  const [val, setVal] = useState<Record<string, number>>({});
  const [note, setNote] = useState("");
  const [dirty, setDirty] = useState(false);
  const [msg, setMsg] = useState<{ ok: boolean; t: string } | null>(null);
  const [base, setBase] = useState<{ key: string; data: CompForm } | null>(null);
  const [newer, setNewer] = useState(false);
  const fill = (f: { key: string; data: CompForm }) => {
    setVal(Object.fromEntries(f.data.rows.filter((r) => r.entry && r.amount).map((r) => [r.code, r.amount])));
    setNote(f.data.note); setBase(f); setDirty(false); setNewer(false);
  };
  useEffect(() => {
    const f = form.data;
    if (!f || f.key !== key) return;
    if (base?.key !== f.key) fill(f);
    else if (stampOf(f.data) === stampOf(base.data)) return;
    else if (dirty) setNewer(true);
    else fill(f);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [form.data]);
  useEffect(() => { setMsg(null); }, [st, range.from, range.to]);
  const cur = base?.key === key ? base.data : null;
  const rows = useMemo(() => cur?.rows ?? [], [cur]);
  const totals = useMemo(() => compTotals(rows, val), [rows, val]);
  const late = !!cur && range.from >= cur.books_start;
  const change = async (fn: () => void) => { if (!dirty || (await askConfirm("Chưa cất số vừa nhập", "Đổi báo cáo hoặc kỳ sẽ bỏ các số chưa cất.", { ok: "Bỏ và đổi" }))) { setNewer(false); fn(); } };
  const reload = async () => {
    if (dirty && !(await askConfirm("Tải lại số so sánh", "Lấy số vừa được cất về lưới. Số đang nhập chưa cất sẽ mất.", { ok: "Tải lại", danger: true }))) return;
    if (form.data?.key === key) fill(form.data);
  };
  const put = async (figures: { code: string; amount: number }[], ok: string) => {
    try {
      await api.put("/comparatives", { statement: st, from: range.from, to: range.to, note: note.trim(), figures });
      setDirty(false); setNewer(false); form.reload(); sets.reload(); bump(); setMsg({ ok: true, t: ok });
    } catch (e) { setMsg({ ok: false, t: errText(e) }); }
  };
  const clear = async () => { if (await askConfirm("Xóa số so sánh", "Xóa toàn bộ số đã nhập của báo cáo và kỳ này?", { ok: "Xóa", danger: true })) await put([], "Đã xóa số so sánh."); };
  const label = (c: string) => names.find(([k]) => k === c)?.[1] ?? c;
  return (
    <>
      <div className="toolbar">
        {lead}<label>Báo cáo</label><select aria-label="Báo cáo so sánh" value={st} onChange={(e) => { const v = e.target.value; void change(() => setSt(v)); }}>{names.map(([k, l]) => <option key={k} value={k}>{l}</option>)}</select>
        <RangeBar value={range} onChange={(r) => void change(() => setRange(r))} />
        <div className="spacer" />
        {cur?.saved && <button className="btn ghost danger" onClick={() => void clear()}>Xóa số đã nhập</button>}
        <Act note={dirty ? "Có số vừa nhập chưa cất" : "Số nhập ở đây chỉ hiện ở cột so sánh của báo cáo, không ghi sổ"}><button className="btn primary" disabled={!rows.length || late} onClick={() => void put(rows.filter((r) => r.entry && val[r.code]).map((r) => ({ code: r.code, amount: val[r.code] })), "Đã cất số so sánh.")}>Cất</button></Act>
      </div>
      {hint && <p className="muted small u-m-6-12">{hint}</p>}
      <Msg m={msg} />
      {newer && <div className="alert warn" role="status">Số so sánh vừa được người khác cất. Phần đang nhập ở đây vẫn giữ nguyên; bấm Cất là ghi đè số đó. <button className="btn small" onClick={() => void reload()}>Tải lại</button></div>}
      {form.error && <div className="alert err" role="alert">{form.error}</div>}
      {late && <div className="alert warn">Kỳ này đã có sổ trên VAB (bắt đầu {dmy(cur!.books_start)}), báo cáo tự lấy số từ sổ. Chỉ nhập cho kỳ bắt đầu trước ngày đó.</div>}
      {cur && !late && <>
        <div className="toolbar u-bd-0"><label>Nguồn số liệu</label><input style={{ width: 420 }} aria-label="Nguồn số liệu" value={note} placeholder="VD: Báo cáo tài chính năm trước đã nộp ngày 30/03" onChange={(e) => { setNote(e.target.value); setDirty(true); }} /><span className="muted small">{cur.saved ? `Cất lần cuối: ${cur.updated_by ?? ""}` : "Chưa cất"}</span></div>
        <div className="gridwrap">
          <table className="grid edit compact">
            <thead><tr><th className="u-w-80">{st === "TK" ? "TK" : "Mã số"}</th><th>Chỉ tiêu</th><th className="u-w-220">Số trên báo cáo</th></tr></thead>
            <tbody>{rows.map((r) => (
              <tr key={r.code} className={!r.entry ? "lvl1" : undefined}>
                <td className="center">{r.code}</td><td className="center" style={{ textAlign: "left", paddingLeft: 8 + r.level * 14, whiteSpace: "normal" }}>{r.name}</td>
                <td className={r.entry ? undefined : "num"}>{r.entry ? <MoneyInput className="num" aria-label={`Số ${r.code}`} value={val[r.code] ?? 0} onValue={(n) => { setVal((v) => ({ ...v, [r.code]: n })); setDirty(true); }} /> : r.parts.length ? <span aria-label={`Tổng ${r.code}`}>{moneyZ(totals[r.code] ?? 0)}</span> : ""}</td>
              </tr>))}</tbody>
          </table>
        </div>
        <p className="muted small u-m-6-12">{st === "TK" ? "Nhập số thuần cả kỳ: doanh thu bên Có, chi phí bên Nợ, đều là số dương." : st === "B02" ? "Chi phí và khoản giảm trừ nhập số dương, VAB tự trừ khi cộng." : "Khoản tiền chi và khoản giảm trừ nhập số âm, đúng như số trong ngoặc trên báo cáo."} Dòng in đậm do VAB tự cộng.</p>
      </>}
      {!!sets.data?.length && <><div className="toolbar"><b>Đã nhập</b></div><DataTable cols={[
        { key: "s", title: "Báo cáo", render: (s: CompSet) => label(s.statement) },
        { key: "p", title: "Kỳ", width: 200, render: (s: CompSet) => `${dmy(s.from)} đến ${dmy(s.to)}` },
        { key: "f", title: "Số chỉ tiêu", width: 100, align: "right", render: (s: CompSet) => s.figures },
        { key: "n", title: "Nguồn", render: (s: CompSet) => s.note },
      ]} rows={sets.data} rowKey={(s) => s.statement + s.from + s.to} onOpen={(s) => void change(() => { setSt(s.statement); setRange({ key: "custom", from: s.from, to: s.to }); })} /></>}
    </>
  );
}

function RetroList({ lead, hint }: { lead: ReactNode; hint: string }) {
  const list = useLoad(() => api.get<Retro[]>("/retro-adjustments"), []);
  const [edit, setEdit] = useState<Retro | "new" | null>(null);
  const cols: Col<Retro>[] = [
    { key: "c", title: "Mã", width: 100, render: (r) => r.code },
    { key: "e", title: "Ngày sai sót", width: 110, render: (r) => dmy(r.error_date) },
    { key: "p", title: "Ngày ghi sổ", width: 110, render: (r) => dmy(r.posting_date) },
    { key: "d", title: "Nội dung sai sót", render: (r) => r.description },
    { key: "a", title: "Ảnh hưởng LNST đầu năm", width: 180, align: "right", render: (r) => moneyZ(r.retained_effect) },
    { key: "v", title: "Chứng từ", width: 130, render: (r) => (r.voucher_id ? vnoCell({ voucher_no: r.voucher_no, voucher_id: r.voucher_id, voucher_type: "PKT" }) : "Chỉ trình bày lại"), text: (r) => r.voucher_no ?? "" },
  ];
  const years = [...new Set((list.data ?? []).map((r) => r.posting_date.slice(0, 4)))].sort().reverse();
  const [year, setYear] = useState("");
  const y = years.includes(year) ? year : years[0] ?? "";
  return (
    <>
      <div className="toolbar">{lead ?? <b>Điều chỉnh hồi tố sai sót năm trước</b>}{hint && <span className="muted small">{hint}</span>}<div className="spacer" /><button className="btn primary" onClick={() => setEdit("new")}><Icon name="plus" size={15} /> Thêm điều chỉnh</button></div>
      <DataTable cols={cols} rows={list.data ?? []} rowKey={(r) => String(r.id)} onOpen={setEdit} loading={list.loading} error={list.error} empty="Chưa có điều chỉnh hồi tố." />
      {y && <><div className="toolbar"><b>Ảnh hưởng đến số so sánh</b><label>Báo cáo năm</label><select aria-label="Báo cáo năm" value={y} onChange={(e) => setYear(e.target.value)}>{years.map((v) => <option key={v}>{v}</option>)}</select></div><div style={{ padding: "0 12px 12px" }}><RestatementTable from={`${y}-01-01`} to={`${y}-12-31`} dep={list.data} /></div></>}
      {edit && <RetroDialog item={edit === "new" ? null : edit} onClose={() => setEdit(null)} onSaved={() => { setEdit(null); list.reload(); }} />}
    </>
  );
}

export function RestatementTable({ from, to, dep, title }: { from: string; to: string; dep?: unknown; title?: string }) {
  const r = useLoad(() => api.get<RestatementNote>("/reports/restatement", { from, to }), [from, to, dep]);
  if (r.error) return <div className="alert err" role="alert">{r.error}</div>;
  if (!r.data?.items?.length) return null;
  return (
    <div className="notetable">
      {title && <h4>{title}</h4>}
      <ul style={{ margin: "4px 0 8px", paddingLeft: 20 }}>{r.data.items.map((i) => <li key={i.code}>{i.code}: {i.description} (sai sót ngày {dmy(i.error_date)}, ghi sổ điều chỉnh ngày {dmy(i.posting_date)})</li>)}</ul>
      {r.data.statements.map((s) => (
        <table key={s.code} className="grid compact" style={{ marginBottom: 10 }}>
          <thead><tr><th className="u-w-70">Mã số</th><th>{s.name}, cột {s.column.toLowerCase()}</th><th className="num u-w-160">Số đã báo cáo</th><th className="num u-w-160">Điều chỉnh</th><th className="num u-w-160">Số trình bày lại</th></tr></thead>
          <tbody>{s.rows.map((x) => <tr key={x.code}><td>{x.code}</td><td>{x.name}</td><td className="num">{moneyZ(x.reported)}</td><td className="num">{moneyZ(x.adjustment)}</td><td className="num">{moneyZ(x.restated)}</td></tr>)}</tbody>
        </table>))}
    </div>
  );
}

function RetroDialog({ item, onClose, onSaved }: { item: Retro | null; onClose: () => void; onSaved: () => void }) {
  const { leafAccounts, objects, accByCode, bump } = useApp();
  const today = isoToday();
  const line = () => ({ k: uid(), debit: "", credit: "", debitObj: "", creditObj: "", amount: 0, memo: "" });
  const [f, setF] = useState<RetroForm>({ code: "", posting: `${today.slice(0, 4)}-01-01`, error: `${priorYear(today)}-12-31`, description: "", lines: [line()] });
  const [msg, setMsg] = useState<{ ok: boolean; t: string } | null>(null);
  const accs = useMemo(() => leafAccounts.map((a) => ({ value: a.code, code: a.code, name: a.name })), [leafAccounts]);
  const objs = useMemo(() => objects.filter((o) => o.active).map((o) => ({ value: o.id, code: o.code, name: o.name })), [objects]);
  const setLine = (k: string, p: Partial<RetroForm["lines"][number]>) => setF({ ...f, lines: f.lines.map((l) => (l.k === k ? { ...l, ...p } : l)) });
  const save = async () => {
    const b = buildRetro(f);
    if (b.error) return setMsg({ ok: false, t: b.error });
    try { await api.post("/retro-adjustments", b.body, uid()); bump(); onSaved(); } catch (e) { setMsg({ ok: false, t: errText(e) }); }
  };
  const cancel = async () => {
    const reason = item && (await askReason("Bỏ điều chỉnh hồi tố", `Bỏ ${item.code}${item.voucher_no ? ` và hủy chứng từ ${item.voucher_no}` : ""}. Cột so sánh trở lại số đã báo cáo.`, { ok: "Bỏ điều chỉnh" }));
    if (!reason) return;
    try { await api.post(`/retro-adjustments/${item.id}/cancel`, { reason }); bump(); onSaved(); } catch (e) { setMsg({ ok: false, t: errText(e) }); }
  };
  if (item) return (
    <Modal wide title={`Điều chỉnh hồi tố ${item.code}`} onClose={onClose} footer={<><button className="btn ghost danger" onClick={() => void cancel()}>Bỏ điều chỉnh</button><div className="spacer" /><button className="btn ghost" onClick={onClose}>Đóng</button></>}>
      <Msg m={msg} />
      <p>{item.description}. Sai sót ngày {dmy(item.error_date)}, ghi sổ ngày {dmy(item.posting_date)}{item.voucher_no ? `, chứng từ ${item.voucher_no}` : ", không cần chứng từ"}.</p>
      <table className="grid compact"><thead><tr><th>Bút toán đúng của năm trước</th><th>Đã ghi sổ năm nay</th><th>Diễn giải</th><th className="num">Số tiền</th></tr></thead>
        <tbody>{item.lines.map((l, i) => <tr key={i}><td>Nợ {l.debit} / Có {l.credit}</td><td>{l.posted_debit ? `Nợ ${l.posted_debit} / Có ${l.posted_credit}` : "Chỉ phân loại lại cột so sánh"}</td><td>{l.memo}</td><td className="num">{moneyZ(l.amount)}</td></tr>)}</tbody></table>
    </Modal>
  );
  return (
    <Modal wide="xl" title="Thêm điều chỉnh hồi tố" onClose={onClose} footer={<><div className="spacer" /><button className="btn ghost" onClick={onClose}>Đóng</button><button className="btn primary" onClick={() => void save()}>Cất và ghi sổ</button></>}>
      <Msg m={msg} />
      <div className="alert info">Chỉ dùng cho sai sót trọng yếu. Sai sót nhỏ của năm trước ghi thẳng vào thu nhập, chi phí năm nay. Tờ khai thuế bổ sung lập riêng ở phân hệ Thuế.</div>
      <div className="form2">
        <label>Mã (*)</label><input aria-label="Mã điều chỉnh" value={f.code} placeholder="VD: HT01" onChange={(e) => setF({ ...f, code: e.target.value })} />
        <label>Nội dung sai sót (*)</label><input aria-label="Nội dung sai sót" value={f.description} placeholder="VD: Bỏ sót chi phí thuê kho tháng 12" onChange={(e) => setF({ ...f, description: e.target.value })} />
        <label>Ngày của sai sót (*)</label><DateInput aria-label="Ngày của sai sót" value={f.error} onChange={(e) => setF({ ...f, error: e.target.value })} />
        <label>Ngày ghi sổ (*)</label><DateInput aria-label="Ngày ghi sổ điều chỉnh" value={f.posting} onChange={(e) => setF({ ...f, posting: e.target.value })} />
      </div>
      <p className="muted small">Nhập phần chênh lệch đúng như phải ghi ở năm có sai sót, vẫn dùng TK doanh thu, chi phí. VAB ghi sổ năm nay qua 4211 và trình bày lại cột so sánh.</p>
      <table className="grid edit compact">
        <thead><tr><th>Diễn giải</th><th className="u-w-150">TK Nợ</th><th className="u-w-150">TK Có</th><th className="u-w-150">Số tiền</th><th className="u-w-190">Ghi sổ năm nay</th><th className="u-w-36" /></tr></thead>
        {f.lines.map((l, i) => { const od = takesObject(accByCode.get(l.debit)), oc = takesObject(accByCode.get(l.credit)); const pd = postedAccount(l.debit), pc = postedAccount(l.credit); return (
          <tbody key={l.k}>
            <tr>
              <td><input aria-label={`Diễn giải dòng ${i + 1}`} value={l.memo} onChange={(e) => setLine(l.k, { memo: e.target.value })} /></td>
              <td><Picker items={accs} value={l.debit} label={`TK Nợ dòng ${i + 1}`} onChange={(v) => setLine(l.k, { debit: v })} /></td>
              <td><Picker items={accs} value={l.credit} label={`TK Có dòng ${i + 1}`} onChange={(v) => setLine(l.k, { credit: v })} /></td>
              <td><MoneyInput className="num" aria-label={`Số tiền dòng ${i + 1}`} value={l.amount} onValue={(n) => setLine(l.k, { amount: n })} /></td>
              <td className="center">{l.debit && l.credit ? (pd === pc ? "Không ghi sổ, chỉ phân loại lại" : `Nợ ${pd} / Có ${pc}`) : ""}</td>
              <td><button className="iconbtn small" aria-label={`Xóa dòng ${i + 1}`} title="Xóa dòng" onClick={() => setF({ ...f, lines: f.lines.filter((x) => x.k !== l.k) })}><Icon name="trash" size={15} /></button></td>
            </tr>
            {(od || oc) && <tr><td colSpan={6}><div className="toolbar u-p-2-0-6 u-bd-0">
              {od && <Picker width={240} items={objs} value={l.debitObj} label={`Đối tượng Nợ dòng ${i + 1}`} placeholder={`Đối tượng của TK ${l.debit}`} onChange={(v) => setLine(l.k, { debitObj: v })} />}
              {oc && <Picker width={240} items={objs} value={l.creditObj} label={`Đối tượng Có dòng ${i + 1}`} placeholder={`Đối tượng của TK ${l.credit}`} onChange={(v) => setLine(l.k, { creditObj: v })} />}
            </div></td></tr>}
          </tbody>); })}
      </table>
      <button className="btn small u-mt-6" onClick={() => setF({ ...f, lines: [...f.lines, line()] })}><Icon name="plus" size={15} /> Thêm dòng</button>
    </Modal>
  );
}
