import { CellLink, useDrillTo } from "../components/Drill";
import { useReportParams } from "../drill";
import { RestatementTable } from "./Comparatives";
import { useEffect, useRef, useState } from "react";
import { api, errText } from "../api";
import { useLeaveGuard, useNavGuard } from "../a11y";
import { askConfirm } from "../components/Ask";
import { downloadReport } from "../components/Export";
import { dmy, moneyZ } from "../format";
import { useLoad } from "../store";
import { ReportFrame } from "./Books";

interface NoteRow { label: string; account: string; kind: string; cells: (number | null)[] }
interface NoteTable { id: string; title: string; hint: string; columns: { key: string; label: string }[]; rows: NoteRow[] }
interface NotesForm { from: string; to: string; review: string; tables: NoteTable[]; warnings: string[] }
interface TextItem { code: string; level: number; title: string; kind: string; text: string; suggestion: string; status: string; updated_by: string; updated_at: string }
interface TextForm { year: number; items: TextItem[]; saved: number; total: number; review: string }

function useNoteDrafts<F>(scope: string, items: TextItem[], put: (code: string, body: string) => Promise<F>, onSaved: (f: F) => void) {
  const [drafts, setDrafts] = useState<Record<string, string>>({});
  const [saving, setSaving] = useState(false);
  const [bad, setBad] = useState<Record<string, string>>({});
  const seen = useRef(scope);
  useEffect(() => { if (seen.current && scope && seen.current !== scope) { setDrafts({}); setBad({}); } if (scope) seen.current = scope; }, [scope]);
  const changed = items.filter((i) => i.kind !== "heading" && drafts[i.code] !== undefined && drafts[i.code] !== i.text).map((i) => i.code);
  const n = useRef(0);
  n.current = changed.length;
  const drop = (code: string, sent: string) => setDrafts((d) => { if (d[code] !== sent) return d; const x = { ...d }; delete x[code]; return x; });
  const save = async (code: string) => {
    const body = drafts[code];
    if (body === undefined) return;
    try { const f = await put(code, body); drop(code, body); setBad((b) => ({ ...b, [code]: "" })); onSaved(f); } catch (e) { setBad((b) => ({ ...b, [code]: errText(e) })); }
  };
  const saveAll = async () => { setSaving(true); for (const c of changed) await save(c); setSaving(false); };
  useNavGuard(() => n.current > 0, "Thuyết minh còn mục chưa lưu. Rời trang thì phần vừa gõ sẽ mất.");
  useLeaveGuard(changed.length > 0);
  const leave = async () => {
    if (n.current && !(await askConfirm("Còn mục chưa lưu", `Còn ${n.current} mục thuyết minh chưa lưu. Đổi kỳ thì phần vừa gõ sẽ mất.`, { ok: "Bỏ phần chưa lưu", danger: true }))) return false;
    setDrafts({}); setBad({});
    return true;
  };
  return { body: (i: TextItem) => drafts[i.code] ?? i.text, set: (code: string, v: string) => setDrafts((d) => ({ ...d, [code]: v })), changed, saving, bad, save, saveAll, leave };
}
type Drafts = Pick<ReturnType<typeof useNoteDrafts>, "body" | "set" | "changed" | "saving" | "bad" | "save">;

function UnsavedBar({ n, busy, onSave }: { n: number; busy: boolean; onSave: () => void }) {
  return (
    <div className={"notesave" + (n ? " on" : "")} role="status">
      {n > 0 && <><b>Còn {n} mục chưa lưu</b><button type="button" className="btn small primary" disabled={busy} onClick={onSave}>{busy ? "Đang lưu…" : "Lưu tất cả"}</button></>}
    </div>
  );
}

function TextItemEditor({ it, d }: { it: TextItem; d: Drafts }) {
  const body = d.body(it), setBody = (v: string) => d.set(it.code, v);
  if (it.kind === "heading") return <h3 className="noteh u-m-14-0-4">{it.code}. {it.title}</h3>;
  return (
    <div className="noteitem" style={{ margin: "6px 0 10px", paddingLeft: (it.level - 1) * 14 }}>
      <div><b>{it.code}</b> {it.title}{it.updated_by && <span className="muted small"> · sửa bởi {it.updated_by}</span>}</div>
      <textarea aria-label={`Thuyết minh ${it.code}`} rows={Math.min(8, Math.max(2, body.split("\n").length + 1))} style={{ width: "100%", font: "inherit", padding: 6 }}
        value={body} placeholder={it.suggestion || "Chưa có nội dung"} onChange={(e) => setBody(e.target.value)} />
      <div className="small">
        {!body && it.suggestion && <button className="btn small" onClick={() => setBody(it.suggestion)}>Dùng gợi ý</button>}{" "}
        {d.changed.includes(it.code) && <button className="btn small primary" disabled={d.saving} onClick={() => void d.save(it.code)}>Lưu mục {it.code}</button>}
        {d.bad[it.code] && <span className="bad"> {d.bad[it.code]}</span>}
      </div>
    </div>
  );
}

export const noteAccounts = (text: string) => (/^\s*\d{3,8}(\s*[,;+]\s*\d{3,8})*\s*$/.test(text) ? text.split(/[,;+]/).map((x) => x.trim()) : []);
export const noteObject = (label: string) => / — /.test(label) ? label.split(" — ")[0].trim() : "";
function useNoteAccount(label: string, period: () => [string, string]) {
  const lines = useDrillTo(label)("reports", "lines");
  return (text: string, rowLabel = "") => {
    const list = noteAccounts(text ?? "");
    return <CellLink open={!!lines && list.length > 0 && (() => { const [from, to] = period(); const object = noteObject(rowLabel); lines({ account: list.join(","), ...(object ? { object } : {}), from, to, rk: "custom" }); })} title="Xem số dư và phát sinh của tài khoản">{text}</CellLink>;
  };
}

export function NotesB09View() {
  const noteAccount = useNoteAccount("Thuyết minh B09", () => [from, to]);
  const thisYear = new Date().getFullYear();
  const [np, setNp] = useReportParams("b09");
  const year = Number(np.y) || thisYear;
  const setYear = (v: number) => setNp({ y: String(v) });
  const [part, setPart] = useState<"num" | "text">("num");
  const from = `${year}-01-01`, to = `${year}-12-31`;
  const nums = useLoad(() => api.get<NotesForm>("/reports/notes-b09", { from, to }), [from, to]);
  const text = useLoad(() => api.get<TextForm>("/reports/notes-b09/text", { year }), [year]);
  const [form, setForm] = useState<TextForm | null>(null);
  const [msg, setMsg] = useState("");
  useEffect(() => setForm(text.data), [text.data]);
  const d = useNoteDrafts(form ? String(form.year) : "", form?.items ?? [], (code, body) => api.put<TextForm>(`/reports/notes-b09/text/${encodeURIComponent(code)}`, { body, year: form?.year ?? year }), setForm);
  const copy = async () => {
    if (!(await askConfirm("Chép thuyết minh năm trước", `Chép phần chữ của năm ${year - 1} sang năm ${year}. Mục đã có nội dung được giữ nguyên.`, { ok: "Chép" }))) return;
    try {
      const r = await api.post<TextForm & { copied: number }>("/reports/notes-b09/copy-text", { from_year: year - 1, year, overwrite: false });
      setForm(r);
      setMsg(`Đã chép ${r.copied} mục từ năm ${year - 1}.`);
    } catch (e) { setMsg(errText(e)); }
  };
  return (
    <ReportFrame
      title="THUYẾT MINH BÁO CÁO TÀI CHÍNH (B09-DN)"
      sub={`Năm ${year}, từ ngày ${dmy(from)} đến ngày ${dmy(to)}`}
      excel={() => downloadReport("b09", { from, to }, `thuyet-minh-B09-${year}.xlsx`)}
      tools={<>
        <label className="tlabel">Năm</label>
        <select aria-label="Năm" value={year} onChange={async (e) => { const y = Number(e.target.value); if (await d.leave()) setYear(y); }}>{[0, 1, 2, 3].map((d) => <option key={d} value={thisYear - d}>{thisYear - d}</option>)}</select>
        <label className="chk"><input type="radio" name="b09part" checked={part === "num"} onChange={() => setPart("num")} /> Phần số liệu</label>
        <label className="chk"><input type="radio" name="b09part" checked={part === "text"} onChange={() => setPart("text")} /> Phần thuyết minh bằng chữ</label>
      </>}
    >
      <div className="alert warn">Bản nháp do phần mềm dựng từ sổ cái. Kế toán trưởng cần đối chiếu, bổ sung và ký trước khi nộp.</div>
      {part === "num" && d.changed.length > 0 && <div className="alert warn">Phần thuyết minh bằng chữ còn {d.changed.length} mục chưa lưu.</div>}
      {part === "num" && (
        <>
          {nums.error && <div className="alert err">{nums.error}</div>}
          {nums.loading && <p className="muted">Đang dựng thuyết minh…</p>}
          {nums.data?.warnings.map((w, i) => <div key={i} className="alert warn">{w}</div>)}
          {nums.data?.tables.map((t) => (
            <div key={t.id} className="notetable u-mb-14">
              <div className="u-fw-600 u-m-10-0-2">{t.id.replace(/^N0?/, "")}. {t.title}</div>
              {t.hint && <div className="muted small">{t.hint}</div>}
              <div className="gridwrap">
                <table className="grid compact">
                  <thead><tr><th>Chỉ tiêu</th><th className="u-w-80">TK</th>{t.columns.map((c) => <th key={c.key} className="u-w-150 u-ta-right">{c.label}</th>)}</tr></thead>
                  <tbody>
                    {t.rows.map((r, i) => (
                      <tr key={i} className={r.kind === "total" ? "subtotal" : r.kind === "heading" ? "lvl1" : ""}>
                        <td>{r.label}</td><td>{noteAccount(r.account, r.label)}</td>
                        {r.cells.map((c, j) => <td key={j} className="num">{c === null ? "" : moneyZ(c)}</td>)}
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </div>
          ))}
          <RestatementTable from={from} to={to} title="Điều chỉnh hồi tố sai sót năm trước" />
        </>
      )}
      {part === "text" && (
        <>
          <div className="toolbar u-p-0">
            {form && <span>Đã viết {form.saved}/{form.total} mục</span>}
            <div className="spacer" />
            <button className="btn" onClick={copy}>Chép từ năm {year - 1}</button>
          </div>
          <UnsavedBar n={d.changed.length} busy={d.saving} onSave={() => void d.saveAll()} />
          {msg && <div className="alert ok">{msg}</div>}
          {text.error && <div className="alert err">{text.error}</div>}
          {form?.items.map((it) => <TextItemEditor key={it.code} it={it} d={d} />)}
        </>
      )}
    </ReportFrame>
  );
}

interface InterimItem extends TextItem { applies: string; hint: string }
interface InterimForm { from: string; to: string; year_start: string; review: string; items: InterimItem[]; saved: number; total: number; equity: NoteTable[]; securities: NoteTable[]; warnings: string[] }

export function interimPeriods(year: number): [string, string, string][] {
  const q = (n: number, m1: string, m2: string, d: string): [string, string, string] => [`Quý ${n}/${year}`, `${year}-${m1}-01`, `${year}-${m2}-${d}`];
  return [q(1, "01", "03", "31"), q(2, "04", "06", "30"), [`Sáu tháng đầu năm ${year}`, `${year}-01-01`, `${year}-06-30`], q(3, "07", "09", "30"), q(4, "10", "12", "31")];
}

function InterimItemEditor({ it, d }: { it: InterimItem; d: Drafts }) {
  const body = d.body(it), setBody = (v: string) => d.set(it.code, v);
  if (it.kind === "heading") return <h3 className="noteh u-m-14-0-4">{it.code}. {it.title}</h3>;
  return (
    <div className="noteitem" style={{ margin: "6px 0 10px", paddingLeft: (it.level - 1) * 14 }}>
      <div><b>{it.code}</b> {it.title}{it.applies && <span className="muted small"> · {it.applies}</span>}{it.updated_by && <span className="muted small"> · sửa bởi {it.updated_by}</span>}</div>
      {it.hint && <div className="muted small">{it.hint}</div>}
      <textarea aria-label={`Thuyết minh ${it.code}`} rows={Math.min(8, Math.max(2, body.split("\n").length + 1))} style={{ width: "100%", font: "inherit", padding: 6 }}
        value={body} placeholder={it.suggestion || "Chưa có nội dung"} onChange={(e) => setBody(e.target.value)} />
      <div className="small">
        {!body && it.suggestion && <button className="btn small" onClick={() => setBody(it.suggestion)}>Dùng gợi ý</button>}{" "}
        {d.changed.includes(it.code) && <button className="btn small primary" disabled={d.saving} onClick={() => void d.save(it.code)}>Lưu mục {it.code}</button>}
        {d.bad[it.code] && <span className="bad"> {d.bad[it.code]}</span>}
      </div>
    </div>
  );
}

export function NotesB09aView() {
  const noteAccount = useNoteAccount("Thuyết minh B09a", () => [from, to]);
  const thisYear = new Date().getFullYear();
  const [np, setNp] = useReportParams("b09a");
  const year = Number(np.y) || thisYear;
  const setYear = (v: number) => setNp({ y: String(v) });
  const periods = interimPeriods(year);
  const [pi, setPi] = useState(0);
  const [, from, to] = periods[pi];
  const data = useLoad(() => api.get<InterimForm>("/reports/notes-b09a", { from, to }), [from, to]);
  const [form, setForm] = useState<InterimForm | null>(null);
  const [msg, setMsg] = useState("");
  const [src, setSrc] = useState("");
  useEffect(() => setForm(data.data), [data.data]);
  const d = useNoteDrafts(form ? `${form.from}|${form.to}` : "", form?.items ?? [], (code, body) => api.put<InterimForm>(`/reports/notes-b09a/text/${encodeURIComponent(code)}`, { body, from: form?.from ?? from, to: form?.to ?? to }), setForm);
  const sources = [...interimPeriods(year - 1), ...periods].filter(([, , t]) => t < to);
  const copy = async () => {
    const s = sources.find(([, , t]) => t === src);
    if (!s) { setMsg("Chọn kỳ nguồn để chép."); return; }
    if (!(await askConfirm("Chép thuyết minh kỳ trước", `Chép phần chữ của ${s[0]} sang ${periods[pi][0]}. Mục đã có nội dung được giữ nguyên.`, { ok: "Chép" }))) return;
    try { const r = await api.post<InterimForm & { copied: number }>("/reports/notes-b09a/copy-text", { from_to: s[2], from, to, overwrite: false }); setForm(r); setMsg(`Đã chép ${r.copied} mục từ ${s[0]}.`); } catch (e) { setMsg(errText(e)); }
  };
  const tables = [...(form?.equity ?? []), ...(form?.securities ?? [])];
  return (
    <ReportFrame
      title="THUYẾT MINH BÁO CÁO TÀI CHÍNH CHỌN LỌC (B09a-DN)"
      sub={`${periods[pi][0]}, từ ngày ${dmy(from)} đến ngày ${dmy(to)}`}
      tools={<>
        <label className="tlabel">Năm</label>
        <select aria-label="Năm" value={year} onChange={async (e) => { const y = Number(e.target.value); if (await d.leave()) { setYear(y); setMsg(""); } }}>{[0, 1, 2].map((d) => <option key={d} value={thisYear - d}>{thisYear - d}</option>)}</select>
        <select aria-label="Kỳ giữa niên độ" value={pi} onChange={async (e) => { const i = Number(e.target.value); if (await d.leave()) { setPi(i); setMsg(""); } }}>{periods.map(([l], i) => <option key={l} value={i}>{l}</option>)}</select>
      </>}
    >
      <div className="alert warn">Bản nháp do phần mềm dựng. Kế toán trưởng cần đối chiếu, bổ sung và ký trước khi công bố hoặc nộp.</div>
      {data.error && <div className="alert err">{data.error}</div>}
      {form?.warnings.map((w, i) => <div key={i} className="alert warn">{w}</div>)}
      {tables.map((t) => (
        <div key={t.id} className="notetable u-mb-14">
          <div className="u-fw-600 u-m-10-0-2">{t.title}</div>
          {t.hint && <div className="muted small">{t.hint}</div>}
          <div className="gridwrap"><table className="grid compact">
            <thead><tr><th>Chỉ tiêu</th><th className="u-w-80">TK</th>{t.columns.map((c) => <th key={c.key} className="u-w-140 u-ta-right">{c.label}</th>)}</tr></thead>
            <tbody>{t.rows.map((r, i) => <tr key={i} className={r.kind === "total" ? "subtotal" : r.kind === "heading" ? "lvl1" : ""}><td>{r.label}</td><td>{noteAccount(r.account, r.label)}</td>{r.cells.map((c, j) => <td key={j} className="num">{c === null ? "" : moneyZ(c)}</td>)}</tr>)}</tbody>
          </table></div>
        </div>
      ))}
      <div className="toolbar u-p-0">
        {form && <span>Đã viết {form.saved}/{form.total} mục</span>}
        <div className="spacer" />
        <select aria-label="Kỳ nguồn" value={src} onChange={(e) => setSrc(e.target.value)}><option value="">Chép từ kỳ…</option>{sources.map(([l, , t]) => <option key={l} value={t}>{l}</option>)}</select>
        <button className="btn" disabled={!src} onClick={copy}>Chép</button>
      </div>
      <UnsavedBar n={d.changed.length} busy={d.saving} onSave={() => void d.saveAll()} />
      {msg && <div className="alert ok">{msg}</div>}
      {form?.items.map((it) => <InterimItemEditor key={it.code} it={it} d={d} />)}
    </ReportFrame>
  );
}
