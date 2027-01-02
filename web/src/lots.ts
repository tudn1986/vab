import { dmy } from "./format";
import type { LotBalance } from "./stockdoc";

const r4 = (n: number) => Math.round(n * 1e4) / 1e4;
export const lotsOf = (rows: LotBalance[], item: string, wh: string) => rows
  .filter((r) => r.item === item && (!wh || r.warehouse === wh) && Number(r.qty) > 0)
  .sort((a, b) => (a.expiry || "9999").localeCompare(b.expiry || "9999") || a.lot_no.localeCompare(b.lot_no));
export const lotHint = (r: LotBalance) => `còn ${r.qty.replace(".", ",")}${r.expiry ? `, HSD ${dmy(r.expiry)}` : ""}`;

export interface LotTake { lot: string; expiry: string; qty: number }
export function fefo(lots: LotBalance[], need: number, date: string, used: Record<string, number> = {}): { take: LotTake[]; short: number } {
  let left = need;
  const take: LotTake[] = [];
  for (const l of lots) {
    if (left <= 0) break;
    if (l.expiry && l.expiry < date) continue;
    const free = r4(Number(l.qty) - (used[l.lot_no] ?? 0));
    if (free <= 0) continue;
    const q = Math.min(free, left);
    take.push({ lot: l.lot_no, expiry: l.expiry ?? "", qty: r4(q) });
    left = r4(left - q);
  }
  return { take, short: Math.max(0, left) };
}

export function lotWarn(lots: LotBalance[], lot: string, qty: number, date: string): string {
  if (!lot) return "";
  const l = lots.find((x) => x.lot_no === lot);
  if (!l) return "Kho này không còn lô này";
  if (l.expiry && l.expiry < date) return `Lô hết hạn từ ${dmy(l.expiry)}`;
  return qty > Number(l.qty) + 1e-9 ? `Lô chỉ còn ${l.qty.replace(".", ",")}` : "";
}

export function splitAmount(total: number, parts: number[]): number[] {
  const sum = parts.reduce((s, x) => s + x, 0);
  let left = total;
  return parts.map((p, i) => { const v = i === parts.length - 1 ? left : Math.round((total * p) / (sum || 1)); left -= v; return v; });
}
