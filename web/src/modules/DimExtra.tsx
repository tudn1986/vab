import { DateInput } from "../components/DateInput";
import { useState } from "react";
import { api, errText } from "../api";
import { askConfirm } from "../components/Ask";
import { Modal } from "../components/Modal";
import { dmy, isoToday, moneyZ, parseMoney } from "../format";
import { useLoad } from "../store";

export interface DimDetail { id: string; kind: string; code: string; name: string; parent: string; parent_name: string; category: string; category_name: string; start_date: string; end_date: string }
export interface DimCategory { kind: string; code: string; name: string; used: number }
export interface BudgetLine { item: string; item_name: string; amount: number; note: string }
export interface BudgetReportRow { item: string; item_name: string; budget: number; actual: number; remaining: number; permille: number | null }
export interface BudgetReport { kind: string; code: string; name: string; from: string; to: string; rows: BudgetReportRow[]; budget: number; actual: number }

export const LINE_DIMS: [string, string][] = [
  ["expense_item", "Khoản mục CP"], ["department", "Đơn vị"], ["cost_object", "Đối tượng THCP"],
  ["project", "Công trình"], ["contract", "Hợp đồng"], ["statistic", "Mã thống kê"],
];

export function missingDims(dims: Record<string, string>, ...required: (string[] | undefined)[]): string[] {
  const need = new Set(required.flatMap((r) => r ?? []));
  return LINE_DIMS.map(([k]) => k).filter((k) => need.has(k) && !dims[k]);
}

export const BUDGET_KINDS = ["project", "cost_object", "contract", "department"];
export const DATED_KINDS = ["project", "cost_object", "contract"];

export function dimTree<T extends { code: string }>(list: T[], parentOf: (x: T) => string): { d: T; level: number }[] {
  const out: { d: T; level: number }[] = [];
  const codes = new Set(list.map((x) => x.code));
  const seen = new Set<string>();
  const walk = (parent: string, level: number) => {
    for (const d of list.filter((x) => (parent ? parentOf(x) === parent : !codes.has(parentOf(x))) && !seen.has(x.code)).sort((a, b) => a.code.localeCompare(b.code))) {
      seen.add(d.code);
      out.push({ d, level });
      walk(d.code, level + 1);
    }
  };
  walk("", 0);
  for (const d of list) if (!seen.has(d.code)) out.push({ d, level: 0 });
  return out;
}

export function checkDetail(f: { code?: string; parent: string; start_date: string; end_date: string }): string {
  if (f.code && f.parent.trim().toLowerCase() === f.code.trim().toLowerCase()) return "Không chọn được cấp trên là chính nó.";
  if (f.start_date && f.end_date && f.end_date < f.start_date) return "Ngày kết thúc phải từ ngày bắt đầu trở đi.";
  return "";
}

export function checkBudget(lines: { item: string; amount: number }[]): string {
  const seen = new Set<string>();
  for (const [i, l] of lines.entries()) {
    if (l.amount < 0) return `Dòng ${i + 1}: số dự toán không được âm.`;
    if (!l.amount) continue;
    const k = l.item.trim().toLowerCase();
    if (seen.has(k)) return `Dòng ${i + 1}: khoản mục ${l.item.trim() || "(chung)"} đã có ở dòng trước.`;
    seen.add(k);
  }
  return "";
}

export function DetailFields({ kind, code, f, set, parents, cats }: {
  kind: string; code: string; f: { parent: string; category: string; start_date: string; end_date: string };
  set: (p: Partial<{ parent: string; category: string; start_date: string; end_date: string }>) => void;
  parents: { code: string; name: string }[]; cats: DimCategory[];
}) {
  return (
    <>
      <label>Thuộc</label>
      <select value={f.parent} onChange={(e) => set({ parent: e.target.value })}>
        <option value="">(Cấp cao nhất)</option>
        {parents.filter((p) => p.code !== code).map((p) => <option key={p.code} value={p.code}>{p.code} · {p.name}</option>)}
      </select>
      <label>{kind === "project" ? "Loại công trình" : kind === "cost_object" ? "Loại đối tượng" : "Phân loại"}</label>
      <select value={f.category} onChange={(e) => set({ category: e.target.value })}>
        <option value="">(Chưa phân loại)</option>
        {cats.filter((c) => c.kind === kind).map((c) => <option key={c.code} value={c.code}>{c.name}</option>)}
      </select>
      {DATED_KINDS.includes(kind) && <>
        <label>Ngày bắt đầu</label><DateInput value={f.start_date} onChange={(e) => set({ start_date: e.target.value })} />
        <label>Ngày kết thúc</label><DateInput value={f.end_date} onChange={(e) => set({ end_date: e.target.value })} />
      </>}
    </>
  );
}

export function CategoriesDialog({ kind, label, onClose }: { kind: string; label: string; onClose: () => void }) {
  const list = useLoad(() => api.get<DimCategory[]>("/dimension-categories", { kind }), [kind]);
  const [f, setF] = useState({ code: "", name: "" });
  const [err, setErr] = useState("");
  const save = async () => {
    if (!f.code.trim() || /\s/.test(f.code.trim()) || !f.name.trim()) return setErr("Cần nhập mã (không có khoảng trắng) và tên.");
    try { await api.post("/dimension-categories", { kind, code: f.code.trim(), name: f.name.trim() }); setF({ code: "", name: "" }); setErr(""); list.reload(); } catch (e) { setErr(errText(e)); }
  };
  const del = async (c: DimCategory) => {
    if (!(await askConfirm("Xóa phân loại", `Xóa phân loại ${c.code} · ${c.name}?`, { ok: "Xóa", danger: true }))) return;
    try { await api.del(`/dimension-categories/${kind}/${encodeURIComponent(c.code)}`); list.reload(); } catch (e) { setErr(errText(e)); }
  };
  return (
    <Modal title={`Phân loại: ${label}`} onClose={onClose} footer={<><div className="spacer" /><button className="btn ghost" onClick={onClose}>Đóng</button></>}>
      {err && <div className="alert err">{err}</div>}
      <table className="grid">
        <thead><tr><th className="u-w-110">Mã</th><th>Tên</th><th className="u-w-90">Đang dùng</th><th className="u-w-60" /></tr></thead>
        <tbody>
          {(list.data ?? []).map((c) => (
            <tr key={c.code}><td>{c.code}</td><td>{c.name}</td><td className="num">{c.used}</td>
              <td className="center">{c.used === 0 && <button className="btn ghost sm" onClick={() => del(c)}>Xóa</button>}</td></tr>
          ))}
          <tr>
            <td><input value={f.code} placeholder="Mã" onChange={(e) => setF({ ...f, code: e.target.value })} /></td>
            <td><input value={f.name} placeholder="Tên phân loại" onChange={(e) => setF({ ...f, name: e.target.value })} /></td>
            <td colSpan={2}><button className="btn primary sm" onClick={save}>Thêm, sửa</button></td>
          </tr>
        </tbody>
      </table>
      <div className="muted">Gõ mã đã có để đổi tên. Phân loại đang dùng không xóa được.</div>
    </Modal>
  );
}

export function BudgetDialog({ dim, items, onClose }: { dim: { id: string; code: string; name: string }; items: { code: string; name: string }[]; onClose: () => void }) {
  const [lines, setLines] = useState<{ item: string; amount: string; note: string }[] | null>(null);
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState(false);
  useLoad(() => api.get<{ lines: BudgetLine[] }>(`/dimensions/${dim.id}/budget`).then((b) => {
    setLines(b.lines.length ? b.lines.map((l) => ({ item: l.item, amount: moneyZ(l.amount), note: l.note })) : [{ item: "", amount: "", note: "" }]);
    return b;
  }), [dim.id]);
  const parsed = (lines ?? []).map((l) => ({ item: l.item, amount: parseMoney(l.amount), note: l.note.trim() }));
  const total = parsed.reduce((s, l) => s + l.amount, 0);
  const set = (i: number, p: Partial<{ item: string; amount: string; note: string }>) => setLines((ls) => (ls ?? []).map((l, j) => (j === i ? { ...l, ...p } : l)));
  const save = async () => {
    const e = checkBudget(parsed);
    if (e) return setErr(e);
    setBusy(true);
    try { await api.put(`/dimensions/${dim.id}/budget`, { lines: parsed.filter((l) => l.amount > 0) }); onClose(); } catch (x) { setErr(errText(x)); } finally { setBusy(false); }
  };
  return (
    <Modal title={`Dự toán ${dim.code} · ${dim.name}`} wide onClose={onClose} footer={<>
      <button className="btn ghost" onClick={() => setLines((ls) => [...(ls ?? []), { item: "", amount: "", note: "" }])}>Thêm dòng</button>
      <div className="spacer" /><button className="btn ghost" onClick={onClose}>Đóng</button>
      <button className="btn primary" disabled={busy || !lines} onClick={save}>Cất</button></>}>
      {err && <div className="alert err">{err}</div>}
      <table className="grid">
        <thead><tr><th className="u-w-260">Khoản mục chi phí</th><th className="u-w-170 u-ta-right">Dự toán</th><th>Ghi chú</th><th className="u-w-40" /></tr></thead>
        <tbody>
          {(lines ?? []).map((l, i) => (
            <tr key={i}>
              <td><select value={l.item} onChange={(e) => set(i, { item: e.target.value })}>
                <option value="">(Chung, không chia khoản mục)</option>
                {items.map((it) => <option key={it.code} value={it.code}>{it.code} · {it.name}</option>)}
              </select></td>
              <td><input className="u-ta-right" value={l.amount} onChange={(e) => set(i, { amount: e.target.value })} /></td>
              <td><input value={l.note} onChange={(e) => set(i, { note: e.target.value })} /></td>
              <td className="center"><button className="btn ghost sm" title="Xóa dòng" onClick={() => setLines((ls) => (ls ?? []).filter((_, j) => j !== i))}>×</button></td>
            </tr>
          ))}
          <tr><td>Cộng</td><td className="num">{moneyZ(total)}</td><td colSpan={2} /></tr>
        </tbody>
      </table>
    </Modal>
  );
}

export function BudgetReportDialog({ dim, onClose }: { dim: { id: string; code: string; name: string }; onClose: () => void }) {
  const [from, setFrom] = useState("");
  const [to, setTo] = useState(isoToday());
  const r = useLoad(() => api.get<BudgetReport>(`/dimensions/${dim.id}/budget-report`, from ? { from, to } : { to }), [dim.id, from, to]);
  const d = r.data;
  return (
    <Modal title={`Tình hình thực hiện dự toán: ${dim.code} · ${dim.name}`} wide onClose={onClose} footer={<><div className="spacer" /><button className="btn ghost" onClick={onClose}>Đóng</button></>}>
      <div className="toolbar">
        <label>Từ ngày</label><DateInput value={from} onChange={(e) => setFrom(e.target.value)} title="Để trống: từ ngày bắt đầu của công trình, đối tượng" />
        <label>Đến ngày</label><DateInput value={to} onChange={(e) => setTo(e.target.value)} />
        {d && <span className="muted">Kỳ {dmy(d.from)}–{dmy(d.to)}</span>}
      </div>
      {r.error && <div className="alert err">{r.error}</div>}
      {d && (
        <table className="grid">
          <thead><tr><th>Khoản mục chi phí</th><th className="u-ta-right">Dự toán</th><th className="u-ta-right">Thực tế</th><th className="u-ta-right">Còn lại</th><th className="u-ta-right u-w-100">Tỷ lệ</th></tr></thead>
          <tbody>
            {d.rows.map((x) => (
              <tr key={x.item}><td>{x.item ? `${x.item} · ${x.item_name}` : "Chung, chưa gắn khoản mục"}</td>
                <td className="num">{moneyZ(x.budget)}</td><td className="num">{moneyZ(x.actual)}</td>
                <td className="num" style={{ color: x.remaining < 0 ? "var(--danger-t)" : undefined }}>{moneyZ(x.remaining)}</td>
                <td className="num">{x.permille == null ? "" : `${(x.permille / 10).toFixed(1)}%`}</td></tr>
            ))}
            <tr><td><b>Cộng</b></td><td className="num"><b>{moneyZ(d.budget)}</b></td><td className="num"><b>{moneyZ(d.actual)}</b></td><td className="num"><b>{moneyZ(d.budget - d.actual)}</b></td><td /></tr>
          </tbody>
        </table>
      )}
      <div className="muted">Thực tế là chi phí ghi vào TK 154, 241, 6xx (trừ 632), 811 có gắn đối tượng này; bút toán kết chuyển giữa các TK chi phí và kết chuyển giá thành sang 155, 157, 632, 911 không tính lại.</div>
    </Modal>
  );
}
