import { createContext, useState } from "react";
import { colLetter, parseFormula, type FormulaCol } from "../formula";
import { Modal } from "./Modal";

export const FormulaScope = createContext<string | null>(null);

const KEY = (scope: string) => `vab.fx.${scope}`;
export function loadFormulas(scope: string): FormulaCol[] {
  try { const v = JSON.parse(localStorage.getItem(KEY(scope)) || "[]"); return Array.isArray(v) ? v : []; } catch { return []; }
}
export function saveFormulas(scope: string, defs: FormulaCol[]) {
  try { localStorage.setItem(KEY(scope), JSON.stringify(defs)); } catch {  }
}

export function FormulaDialog({ numeric, defs, onChange, onClose }: { numeric: string[]; defs: FormulaCol[]; onChange: (d: FormulaCol[]) => void; onClose: () => void }) {
  const [name, setName] = useState("");
  const [expr, setExpr] = useState("");
  const [percent, setPercent] = useState(false);
  const parsed = expr.trim() ? parseFormula(expr) : null;
  const bad = parsed && "error" in parsed ? parsed.error : parsed && parsed.vars.some((v) => v.charCodeAt(0) - 65 >= numeric.length) ? `Bảng chỉ có cột ${colLetter(0)} đến ${colLetter(numeric.length - 1)}.` : "";
  const add = () => {
    if (!name.trim() || !parsed || bad) return;
    onChange([...defs, { name: name.trim(), expr: expr.trim().toUpperCase(), percent }]);
    setName(""); setExpr(""); setPercent(false);
  };
  return (
    <Modal title="Cột công thức" onClose={onClose} footer={<button className="btn" onClick={onClose}>Đóng</button>}>
      <p className="muted small u-mt-0">Dùng chữ cái của cột số, số, + - * / và ngoặc. Ví dụ chênh lệch: B-A; tỷ lệ tăng: (B-A)/A*100 (chọn Hiện dạng phần trăm). Dòng Cộng tính lại theo công thức từ các cột cộng.</p>
      <div className="muted small u-mb-8">{numeric.map((t, i) => <span key={t} className="u-mr-12"><b>{colLetter(i)}</b>: {t}</span>)}</div>
      {defs.map((d, i) => (
        <div key={i} className="colrow" style={{ display: "flex", gap: 8, alignItems: "center", padding: "3px 0" }}>
          <span className="u-fx-1"><b>{d.name}</b> = {d.expr}{d.percent ? " (%)" : ""}</span>
          <button className="btn small" aria-label={`Bỏ cột ${d.name}`} onClick={() => onChange(defs.filter((_, j) => j !== i))}>Bỏ</button>
        </div>
      ))}
      <div style={{ display: "grid", gridTemplateColumns: "110px 1fr", gap: 8, alignItems: "center", marginTop: 8 }}>
        <label htmlFor="fx-name">Tên cột</label>
        <input id="fx-name" value={name} maxLength={40} onChange={(e) => setName(e.target.value)} placeholder="Ví dụ Chênh lệch" />
        <label htmlFor="fx-expr">Công thức</label>
        <input id="fx-expr" value={expr} onChange={(e) => setExpr(e.target.value)} placeholder="Ví dụ B-A" className={bad ? "invalid" : ""} aria-invalid={!!bad}
          onKeyDown={(e) => { if (e.key === "Enter") add(); }} />
        <span />
        <label className="chk"><input type="checkbox" checked={percent} onChange={(e) => setPercent(e.target.checked)} /> Hiện dạng phần trăm (một chữ số lẻ)</label>
      </div>
      {bad && <div className="bad small u-mt-6" role="alert">{bad}</div>}
      <div className="u-mt-10"><button className="btn primary" disabled={!name.trim() || !parsed || !!bad} onClick={add}>Thêm cột</button></div>
    </Modal>
  );
}
