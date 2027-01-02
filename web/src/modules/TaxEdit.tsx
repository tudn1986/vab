import { useState } from "react";
import { api, errText } from "../api";
import { askConfirm } from "../components/Ask";
import { initRange, RangeBar, type Range } from "../components/RangeBar";
import { rangeFrom, rangeParams, useReportParams } from "../drill";
import { dmy, money, moneyZ } from "../format";
import { useApp, useLoad } from "../store";
import type { FormCell } from "../types";

export const RESPONSIBILITY = "VAB chỉ hỗ trợ tổng hợp số liệu, người lập chịu trách nhiệm tính chính xác của số liệu báo cáo thuế.";
export const COMPANY_WIDE = "Tờ khai lập cho toàn công ty, không theo chi nhánh đang chọn.";

export interface Change { sheet: string; row_key: string; code: string; op: "set" | "add" | "remove" | "restore" | "reset"; value: string; note: string }
interface Override { sheet: string; row_key: string; code: string; op: string; value: string; note: string; user: string; updated_at: string }
interface Overrides { filed_date: string | null; locked: boolean; edits: Override[] }

type Kind = "gtgt01" | "tndn03" | "kk05" | "qtt05";
type Target = "gtgt" | "input" | "output" | "tndn" | "pl031a" | "losses" | "kk" | "qtt" | "05-1" | "05-2" | "05-3";
export const TARGETS: { id: Target; label: string; kind: Kind; sheet: string; period: "range" | "year" | "quarter" }[] = [
  { id: "gtgt", label: "Tờ khai 01/GTGT", kind: "gtgt01", sheet: "", period: "range" },
  { id: "input", label: "Bảng kê mua vào", kind: "gtgt01", sheet: "input", period: "range" },
  { id: "output", label: "Bảng kê bán ra", kind: "gtgt01", sheet: "output", period: "range" },
  { id: "tndn", label: "Tờ khai 03/TNDN", kind: "tndn03", sheet: "", period: "year" },
  { id: "pl031a", label: "Phụ lục 03-1A/TNDN", kind: "tndn03", sheet: "pl031a", period: "year" },
  { id: "losses", label: "Phụ lục 03-2A/TNDN (chuyển lỗ)", kind: "tndn03", sheet: "03-2A", period: "year" },
  { id: "kk", label: "Tờ khai 05/KK-TNCN", kind: "kk05", sheet: "", period: "quarter" },
  { id: "qtt", label: "Tờ khai 05/QTT-TNCN", kind: "qtt05", sheet: "", period: "year" },
  { id: "05-1", label: "Bảng kê 05-1", kind: "qtt05", sheet: "05-1", period: "year" },
  { id: "05-2", label: "Bảng kê 05-2", kind: "qtt05", sheet: "05-2", period: "year" },
  { id: "05-3", label: "Bảng kê 05-3", kind: "qtt05", sheet: "05-3", period: "year" },
];

export interface Line { code: string; stt: string; label: string; unit?: string; amount: number; base: number | undefined; edited: boolean }
export interface Row { key: string; values: Record<string, string>; original: Record<string, string>; added: boolean; removed: boolean }
export interface Column { key: string; label: string; kind: "text" | "money" | "count" | "flag" | "tick" | "use" | "decision" }

const INVOICE_COLUMNS: Column[] = [
  { key: "posting_date", label: "Ngày ghi sổ (yyyy-mm-dd)", kind: "text" },
  { key: "invoice_date", label: "Ngày hóa đơn (yyyy-mm-dd)", kind: "text" },
  { key: "form_no", label: "Mẫu số", kind: "text" },
  { key: "series", label: "Ký hiệu", kind: "text" },
  { key: "number", label: "Số hóa đơn", kind: "text" },
  { key: "party_tax_code", label: "Mã số thuế", kind: "text" },
  { key: "party_name", label: "Tên bên kia", kind: "text" },
  { key: "vat_code", label: "Thuế suất", kind: "text" },
  { key: "base", label: "Giá chưa thuế", kind: "money" },
  { key: "vat", label: "Thuế GTGT", kind: "money" },
];
const DEDUCTION_COLUMNS: Column[] = [
  { key: "valid_invoice", label: "Có hóa đơn, chứng từ hợp lệ", kind: "tick" },
  { key: "non_cash", label: "Có chứng từ không dùng tiền mặt", kind: "tick" },
  { key: "deferred_contract", label: "Trả chậm: có hợp đồng", kind: "tick" },
  { key: "deferred_due", label: "Trả chậm: đã đến hạn", kind: "tick" },
  { key: "taxable_use", label: "Dùng cho hoạt động chịu thuế", kind: "use" },
  { key: "looked_up", label: "Đã tra cứu hóa đơn", kind: "tick" },
  { key: "decision", label: "Kế toán quyết định", kind: "decision" },
];
const LOSS_COLUMNS: Column[] = [
  { key: "amount", label: "Số lỗ phát sinh", kind: "money" },
  { key: "used_before", label: "Đã chuyển các kỳ trước", kind: "money" },
  { key: "used_now", label: "Chuyển kỳ này", kind: "money" },
  { key: "remaining", label: "Còn được chuyển", kind: "money" },
  { key: "last_year", label: "Chuyển đến hết năm", kind: "count" },
];

const CHOICES: Partial<Record<Column["kind"], [string, string][]>> = {
  flag: [["0", "Không"], ["1", "Có"]],
  tick: [["", "Chưa xét"], ["1", "Có"], ["0", "Không"]],
  use: [["", "Chưa xét"], ["all", "Toàn bộ"], ["part", "Một phần"], ["none", "Không"]],
  decision: [["", "Chưa xét"], ["yes", "Được khấu trừ"], ["no", "Không được khấu trừ"]],
};

const text = (v: unknown): string => (v === null || v === undefined ? "" : v === true ? "1" : v === false ? "0" : String(v));
const record = (o: Record<string, unknown>) => Object.fromEntries(Object.entries(o).map(([k, v]) => [k, text(v)]));

export function amountText(s: string): string | null {
  const t = s.trim().replace(/[.\s]/g, "");
  return /^-?\d+$/.test(t) ? t : null;
}

type RawRow = Record<string, unknown> & { key?: string; year?: number; added?: boolean; deduction?: Record<string, unknown> | null };
interface RawList { rows?: RawRow[]; removed?: RawRow[]; original?: Record<string, Record<string, string>>; columns?: { key: string; code: string; label: string; kind: string }[] }
interface RawForm extends Record<string, unknown> {
  rows: (Record<string, unknown> & { stt: string; label: string; code?: string; amount?: number; source?: string; value?: FormCell | null; tax?: FormCell | null; cell?: FormCell | null })[];
  base?: Record<string, number>;
  warnings?: string[];
  losses?: RawRow[];
  removed_losses?: RawRow[];
  base_losses?: RawRow[];
  appendix1?: RawList;
  appendix2?: RawList;
  appendix3?: RawList;
}

export function linesOf(f: RawForm, flat: boolean): Line[] {
  const base = f.base ?? {};
  if (flat) {
    return f.rows.map((r) => ({ code: String(r.code), stt: "", label: r.label, amount: Number(r.amount), base: base[String(r.code)], edited: r.source === "nhập tay" }));
  }
  return f.rows.flatMap((r) => [r.value, r.tax, r.cell].filter((c): c is FormCell => !!c && !!c.code).map((c) => ({ code: c.code, stt: r.stt, label: r.label, unit: c.unit, amount: c.amount, base: base[c.code], edited: c.overridden })));
}

function invoiceRows(l: RawList): Row[] {
  const one = (r: RawRow, removed: boolean): Row => ({
    key: String(r.key), added: !!r.added, removed,
    values: record({ ...r, ...(r.deduction ?? {}) }),
    original: l.original?.[String(r.key)] ?? {},
  });
  return [...(l.rows ?? []).map((r) => one(r, false)), ...(l.removed ?? []).map((r) => one(r, true))];
}

function lossRows(f: RawForm): Row[] {
  const base = new Map((f.base_losses ?? []).map((r) => [String(r.year), record(r)]));
  const one = (r: RawRow, removed: boolean): Row => {
    const values = record(r), was = base.get(String(r.year));
    const original = was ? Object.fromEntries(Object.entries(was).filter(([k, v]) => values[k] !== v)) : {};
    return { key: String(r.year), values, original, added: !!f.base_losses?.length && !was, removed };
  };
  return [...(f.losses ?? []).map((r) => one(r, false)), ...(f.removed_losses ?? []).map((r) => one(r, true))];
}

interface View { lines: Line[] | null; rows: Row[] | null; columns: Column[]; warnings: string[] }

async function load(target: Target, range: Range, year: number): Promise<View> {
  const period = { from: range.from, to: range.to };
  const view = (v: Partial<View>): View => ({ lines: null, rows: null, columns: [], warnings: [], ...v });
  if (target === "input" || target === "output") {
    const l = await api.get<RawList & { warnings?: string[] }>("/reports/vat/invoices", { ...period, direction: target });
    return view({ rows: invoiceRows(l), columns: target === "input" ? [...INVOICE_COLUMNS, ...DEDUCTION_COLUMNS] : INVOICE_COLUMNS, warnings: l.warnings ?? [] });
  }
  const path = target === "gtgt" ? "/reports/vat/return-01gtgt" : target === "pl031a" ? "/cit/return-03tndn/appendix-1a" : target === "tndn" || target === "losses" ? "/cit/return-03tndn" : target === "kk" ? "/payroll/pit-return" : "/payroll/pit-qtt";
  const q = target === "gtgt" || target === "kk" ? period : { year };
  const f = await api.get<RawForm>(path, q);
  const warnings = f.warnings ?? [];
  if (target === "losses") return view({ rows: lossRows(f), columns: LOSS_COLUMNS, warnings });
  if (target === "05-1" || target === "05-2" || target === "05-3") {
    const a = (target === "05-1" ? f.appendix1 : target === "05-2" ? f.appendix2 : f.appendix3) ?? {};
    const columns = (a.columns ?? []).filter((c) => c.key !== "stt").map((c): Column => ({ key: c.key, label: c.code ? `${c.label} [${c.code}]` : c.label, kind: c.kind as Column["kind"] }));
    return view({ rows: invoiceRows(a), columns, warnings });
  }
  return view({ lines: linesOf(f, target === "pl031a"), warnings });
}

function Lines({ lines, sheet, locked, send }: { lines: Line[]; sheet: string; locked: boolean; send: (c: Change[]) => Promise<boolean> }) {
  const [typed, setTyped] = useState<Record<string, string>>({});
  const [note, setNote] = useState("");
  const [err, setErr] = useState("");
  const pending = Object.keys(typed);
  const save = async () => {
    const changes: Change[] = [];
    for (const code of pending) {
      const value = amountText(typed[code]);
      if (value === null) { setErr(`Chỉ tiêu [${code}]: "${typed[code]}" không phải là số. Gõ số đồng, không có chữ.`); return; }
      changes.push({ sheet, row_key: "", code, op: "set", value, note });
    }
    setErr("");
    if (await send(changes)) { setTyped({}); setNote(""); }
  };
  return (
    <>
      {err && <div className="alert err" role="alert">{err}</div>}
      <div className="toolbar noprint">
        <input aria-label="Ghi chú cho lần sửa" placeholder="Ghi chú (không bắt buộc)" value={note} onChange={(e) => setNote(e.target.value)} disabled={locked} />
        <button className="btn primary" disabled={locked || !pending.length} onClick={() => void save()}>Cất số đã sửa{pending.length ? ` (${pending.length})` : ""}</button>
      </div>
      <div className="gridwrap">
        <table className="grid">
          <thead><tr><th className="u-w-50">STT</th><th>Chỉ tiêu</th><th className="u-w-70">Mã</th><th className="u-w-150 u-ta-right">Số từ sổ</th><th className="u-w-200 u-ta-right">Số đang dùng</th><th className="u-w-150"></th></tr></thead>
          <tbody>
            {lines.map((l) => (
              <tr key={l.code}>
                <td className="center">{l.stt}</td>
                <td>{l.label}{l.unit === "bp" && <span className="muted small"> (1/100 %, 2000 = 20 %)</span>}</td>
                <td>[{l.code}]</td>
                <td className="u-ta-right">{l.base === undefined ? "" : moneyZ(l.base)}</td>
                <td className="u-ta-right"><input className="num" aria-label={`Số đang dùng của chỉ tiêu ${l.code}`} disabled={locked} value={typed[l.code] ?? (l.amount ? money(l.amount) : "0")} onChange={(e) => setTyped({ ...typed, [l.code]: e.target.value })} /></td>
                <td>{l.edited && <><span className="badge draft">đã sửa</span> <button className="btn ghost small" disabled={locked} aria-label={`Trả chỉ tiêu ${l.code} về số từ sổ`} onClick={() => void send([{ sheet, row_key: "", code: l.code, op: "reset", value: "", note: "" }])}>Về số gốc</button></>}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </>
  );
}

const newKey = () => `tay-${Date.now().toString(36)}-${Math.floor(Math.random() * 1e6).toString(36)}`;

function RowForm({ row, columns, sheet, onClose, send }: { row: Row | null; columns: Column[]; sheet: string; onClose: () => void; send: (c: Change[]) => Promise<boolean> }) {
  const [values, setValues] = useState<Record<string, string>>(() => Object.fromEntries(columns.map((c) => [c.key, row?.values[c.key] ?? ""])));
  const [lossYear, setLossYear] = useState("");
  const [note, setNote] = useState("");
  const [err, setErr] = useState("");
  const losses = sheet === "03-2A";
  const save = async () => {
    const key = row?.key ?? (losses ? lossYear.trim() : newKey());
    if (!row && losses && !/^\d{4}$/.test(key)) { setErr("Nhập năm phát sinh lỗ, bốn chữ số."); return; }
    const changes: Change[] = row ? [] : [{ sheet, row_key: key, code: "", op: "add", value: "", note }];
    for (const c of columns) {
      const before = row?.values[c.key] ?? "";
      if (values[c.key] === before) continue;
      let value = values[c.key];
      if ((c.kind === "money" || c.kind === "count") && value.trim() !== "") {
        const n = amountText(value);
        if (n === null) { setErr(`Cột "${c.label}": "${value}" không phải là số.`); return; }
        value = n;
      }
      if ((c.kind === "money" || c.kind === "count") && value.trim() === "") value = "0";
      changes.push({ sheet, row_key: key, code: c.key, op: "set", value, note });
    }
    if (!changes.length) { onClose(); return; }
    setErr("");
    if (await send(changes)) onClose();
  };
  return (
    <div className="panel noprint">
      <div className="panelhead">{row ? "Sửa dòng" : "Thêm dòng"}</div>
      {err && <div className="alert err" role="alert">{err}</div>}
      <div className="form2">
        {!row && losses && <><label>Năm phát sinh lỗ</label><input value={lossYear} onChange={(e) => setLossYear(e.target.value)} aria-label="Năm phát sinh lỗ" /></>}
        {columns.map((c) => {
          const choices = CHOICES[c.kind];
          const was = row?.original[c.key];
          return [
            <label key={`l-${c.key}`}>{c.label}</label>,
            <div key={c.key}>
              {choices
                ? <select aria-label={c.label} value={values[c.key]} onChange={(e) => setValues({ ...values, [c.key]: e.target.value })}>{choices.map(([v, n]) => <option key={v} value={v}>{n}</option>)}</select>
                : <input aria-label={c.label} className={c.kind === "money" || c.kind === "count" ? "num" : ""} value={values[c.key]} onChange={(e) => setValues({ ...values, [c.key]: e.target.value })} />}
              {was !== undefined && <span className="muted small"> Số từ sổ: {c.kind === "money" ? moneyZ(Number(was)) : was || "(trống)"}</span>}
            </div>,
          ];
        })}
        <label>Ghi chú (không bắt buộc)</label><input aria-label="Ghi chú cho dòng" value={note} onChange={(e) => setNote(e.target.value)} />
      </div>
      <div className="toolbar"><button className="btn primary" onClick={() => void save()}>Cất dòng</button><button className="btn ghost" onClick={onClose}>Đóng</button></div>
    </div>
  );
}

function Rows({ rows, columns, sheet, locked, send }: { rows: Row[]; columns: Column[]; sheet: string; locked: boolean; send: (c: Change[]) => Promise<boolean> }) {
  const [open, setOpen] = useState<Row | "new" | null>(null);
  const shown = (r: Row, c: Column) => {
    const v = r.values[c.key] ?? "";
    if (c.kind === "money") return money(Number(v));
    return CHOICES[c.kind]?.find(([k]) => k === v)?.[1] ?? v;
  };
  const act = (r: Row, op: Change["op"]) => send([{ sheet, row_key: r.key, code: "", op, value: "", note: "" }]);
  const remove = async (r: Row) => {
    if (await askConfirm("Bỏ dòng khỏi bảng kê", "Dòng này không còn được cộng vào tờ khai. Vẫn xem lại và lấy lại được. Chứng từ và sổ không đổi.", { ok: "Bỏ dòng" })) await act(r, "remove");
  };
  const live = rows.filter((r) => !r.removed), gone = rows.filter((r) => r.removed);
  const table = (list: Row[], removed: boolean) => (
    <div className="gridwrap">
      <table className="grid compact">
        <thead><tr><th className="u-w-200"></th>{columns.map((c) => <th key={c.key}>{c.label}</th>)}</tr></thead>
        <tbody>
          {list.map((r) => (
            <tr key={r.key}>
              <td>
                {removed
                  ? <button className="btn ghost small" disabled={locked} onClick={() => void act(r, "restore")}>Lấy lại</button>
                  : <>
                    <button className="btn small" disabled={locked} onClick={() => setOpen(r)}>Sửa</button>
                    <button className="btn ghost small" disabled={locked} onClick={() => void remove(r)}>Bỏ</button>
                    {(r.added || Object.keys(r.original).length > 0) && <span className="badge draft">{r.added ? "thêm tay" : "đã sửa"}</span>}
                    {Object.keys(r.original).length > 0 && <button className="btn ghost small" disabled={locked} onClick={() => void act(r, "reset")}>Về số gốc</button>}
                  </>}
              </td>
              {columns.map((c) => <td key={c.key} className={c.kind === "money" ? "u-ta-right" : ""} title={r.original[c.key] !== undefined ? `Số từ sổ: ${r.original[c.key]}` : undefined}>{shown(r, c)}</td>)}
            </tr>
          ))}
          {!list.length && <tr className="emptyrow"><td colSpan={columns.length + 1}>Không có dòng nào.</td></tr>}
        </tbody>
      </table>
    </div>
  );
  return (
    <>
      <div className="toolbar noprint"><button className="btn" disabled={locked} onClick={() => setOpen("new")}>Thêm dòng</button></div>
      {open && <RowForm key={open === "new" ? "new" : open.key} row={open === "new" ? null : open} columns={columns} sheet={sheet} send={send} onClose={() => setOpen(null)} />}
      {table(live, false)}
      {gone.length > 0 && <><div className="panelhead">Dòng đã bỏ (không cộng vào đâu)</div>{table(gone, true)}</>}
    </>
  );
}

export function TaxEdit() {
  const { company, bump } = useApp();
  const [p, setP] = useReportParams("tax-edit");
  const target = (TARGETS.find((t) => t.id === p.what) ?? TARGETS[0]);
  const thisYear = new Date().getFullYear();
  const year = Number(p.year) || thisYear;
  const chosen = rangeFrom(p, initRange(target.period === "quarter" ? "quarter" : "month"));
  const range: Range = target.period === "year" ? { key: "custom", from: `${year}-01-01`, to: `${year}-12-31` } : chosen;
  const [err, setErr] = useState("");
  const [msg, setMsg] = useState("");
  const data = useLoad(() => load(target.id, range, year), [target.id, range.from, range.to, year]);
  const saved = useLoad(() => api.get<Overrides>("/tax-overrides", { kind: target.kind, from: range.from, to: range.to }), [target.kind, range.from, range.to]);
  const locked = saved.data?.locked ?? false;
  const send = async (changes: Change[]) => {
    setErr(""); setMsg("");
    try {
      await api.post("/tax-overrides", { kind: target.kind, from: range.from, to: range.to, changes });
      setMsg("Đã cất. Màn hình, bản in, tệp Excel và XML của kỳ này dùng số mới. Sổ kế toán không đổi.");
      data.reload(); saved.reload(); bump();
      return true;
    } catch (e) { setErr(errText(e)); return false; }
  };
  const saveReturn = async () => {
    setErr(""); setMsg("");
    try {
      await api.post("/tax-returns", { kind: target.kind, from: range.from, to: range.to, note: "" });
      setMsg("Đã lưu bản nháp tờ khai của kỳ này.");
      saved.reload(); bump();
    } catch (e) { setErr(errText(e)); }
  };
  const history = (saved.data?.edits ?? []).filter((e) => e.sheet === target.sheet);
  return (
    <div className="listpage">
      <div className="toolbar noprint">
        <label className="tlabel">Sửa ở</label>
        <select aria-label="Bảng kê, tờ khai cần sửa" value={target.id} onChange={(e) => { setMsg(""); setErr(""); setP({ what: e.target.value, from: "", to: "", rk: "" }); }}>
          {TARGETS.map((t) => <option key={t.id} value={t.id}>{t.label}</option>)}
        </select>
        {target.period === "year"
          ? <select aria-label="Năm" value={year} onChange={(e) => setP({ year: e.target.value })}>{[0, 1, 2].map((d) => thisYear - d).map((y) => <option key={y} value={y}>{y}</option>)}</select>
          : <RangeBar value={chosen} onChange={(r) => setP(rangeParams(r))} />}
        <div className="spacer" />
        <button className="btn" onClick={() => void saveReturn()}>Lưu bản nháp tờ khai</button>
      </div>
      <div className="reporthead">
        <div className="rh-company">{company}</div>
        <div className="rh-sub">{target.label} · từ {dmy(range.from)} đến {dmy(range.to)}</div>
      </div>
      <div className="alert info">{RESPONSIBILITY} {COMPANY_WIDE}</div>
      {locked && <div className="alert warn">Kỳ này đã có tờ khai đã nộp{saved.data?.filed_date ? ` ngày ${dmy(saved.data.filed_date)}` : ""}, bản đã nộp không sửa. Muốn khai bổ sung thì bấm Lưu bản nháp tờ khai rồi sửa.</div>}
      {err && <div className="alert err" role="alert">{err}</div>}
      {msg && <div className="alert ok" role="status">{msg}</div>}
      {data.error && <div className="alert err">{data.error}</div>}
      {(data.data?.warnings ?? []).map((w, i) => <div key={i} className="alert warn">{w}</div>)}
      {data.loading && !data.data && <p className="muted">Đang tải…</p>}
      {data.data?.lines && <Lines key={`${target.id}-${range.from}-${range.to}`} lines={data.data.lines} sheet={target.sheet} locked={locked} send={send} />}
      {data.data?.rows && <Rows key={`${target.id}-${range.from}-${range.to}`} rows={data.data.rows} columns={data.data.columns} sheet={target.sheet} locked={locked} send={send} />}
      {history.length > 0 && (
        <div className="panel">
          <div className="panelhead">Số đang được sửa tay</div>
          <table className="grid compact">
            <thead><tr><th>Dòng, chỉ tiêu</th><th>Thao tác</th><th>Giá trị</th><th>Ghi chú</th><th>Người sửa</th><th>Ngày</th></tr></thead>
            <tbody>{history.map((e) => <tr key={`${e.row_key}-${e.code}`}><td>{[e.row_key, e.code === "-" ? "" : e.code].filter(Boolean).join(" · ")}</td><td>{e.op === "add" ? "Thêm dòng" : e.op === "remove" ? "Bỏ dòng" : "Đặt số"}</td><td>{e.value}</td><td>{e.note}</td><td>{e.user}</td><td>{dmy(e.updated_at.slice(0, 10))}</td></tr>)}</tbody>
          </table>
        </div>
      )}
    </div>
  );
}
