
export interface UnitAlt { unit: string; factor: number }

const num = (s: string) => Number(s.trim().replace(/\s/g, "").replace(",", "."));

export function parseUnits(s: string | undefined | null, base = ""): UnitAlt[] {
  const out: UnitAlt[] = [];
  for (const part of (s ?? "").split(/[;\n]/)) {
    const m = part.split("=");
    if (m.length !== 2) continue;
    const unit = m[0].trim();
    const factor = num(m[1]);
    if (!unit || !(factor > 0) || !Number.isFinite(factor)) continue;
    if (base && unit.toLowerCase() === base.trim().toLowerCase()) continue;
    if (out.some((u) => u.unit.toLowerCase() === unit.toLowerCase())) continue;
    out.push({ unit, factor });
  }
  return out;
}

export function checkUnits(s: string | undefined | null, base: string): string {
  const seen = new Set<string>();
  for (const raw of (s ?? "").split(/[;\n]/)) {
    const part = raw.trim();
    if (!part) continue;
    const m = part.split("=");
    if (m.length !== 2 || !m[0].trim()) return `Đơn vị quy đổi "${part}": viết dạng tên=hệ số, ví dụ thùng=24.`;
    const unit = m[0].trim();
    const factor = num(m[1]);
    if (!(factor > 0) || !Number.isFinite(factor)) return `Đơn vị quy đổi ${unit}: hệ số phải là số lớn hơn 0.`;
    if (factor === 1) return `Đơn vị quy đổi ${unit}: hệ số 1 trùng đơn vị tính chính.`;
    if (base.trim() && unit.toLowerCase() === base.trim().toLowerCase()) return `Đơn vị quy đổi ${unit} trùng đơn vị tính chính.`;
    if (seen.has(unit.toLowerCase())) return `Đơn vị quy đổi ${unit} bị lặp.`;
    seen.add(unit.toLowerCase());
  }
  return "";
}

const round4 = (x: number) => Math.round(x * 10000) / 10000;

export const baseQty = (qty: number, factor: number) => String(round4(qty * factor));

export const basePrice = (price: number, factor: number) => (factor > 0 ? price / factor : price);

export interface UnitRow { unit: string; factor: string }
export function unitRows(s: string | undefined | null): UnitRow[] {
  return (s ?? "").split(/[;\n]/).map((p) => p.trim()).filter(Boolean).map((p) => { const [u = "", f = ""] = p.split("="); return { unit: u.trim(), factor: f.trim() }; });
}
export function joinUnits(rows: UnitRow[]): string {
  return rows.filter((r) => r.unit.trim() || r.factor.trim()).map((r) => `${r.unit.trim()}=${r.factor.trim()}`).join("; ");
}
