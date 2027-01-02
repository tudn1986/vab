import { api } from "../api";
import { fefo, lotHint, lotsOf, lotWarn, splitAmount } from "../lots";
import type { LotBalance } from "../stockdoc";
import { useLoad } from "../store";
import { DateInput } from "./DateInput";
import { Picker } from "./Picker";
import { toast } from "./Toast";

export interface LotLine { k: string; item: string; desc: string; wh: string; qty: string; cf: number; amount: number; disc: number; orig: string; vatAmt: number | null; direct: boolean; lot: string; hsd: string }

export function applyFefo<T extends LotLine>(lines: T[], bal: LotBalance[], date: string, num: (s: string) => number, show: (n: number) => string, newKey: () => string): { lines: T[]; left: string[] } {
  const used: Record<string, Record<string, number>> = {};
  const key = (l: LotLine) => `${l.item}|${l.wh}`;
  const add = (l: LotLine, lot: string, q: number) => { (used[key(l)] ??= {})[lot] = (used[key(l)]?.[lot] ?? 0) + q; };
  for (const l of lines) if (l.item && l.lot) add(l, l.lot, num(l.qty) * l.cf);
  const left: string[] = [];
  const out = lines.flatMap((l): T[] => {
    const need = num(l.qty) * l.cf;
    if (!l.item || l.lot || l.direct || !(need > 0)) return [l];
    const { take, short } = fefo(lotsOf(bal, l.item, l.wh), need, date, used[key(l)]);
    if (!take.length) { left.push(l.item); return [l]; }
    if (take.length === 1 && !short) { add(l, take[0].lot, need); return [{ ...l, lot: take[0].lot, hsd: take[0].expiry }]; }
    if (l.cf !== 1 || l.orig) { left.push(l.item); return [l]; }
    if (short) left.push(l.item);
    const parts = [...take.map((t) => t.qty), ...(short ? [short] : [])];
    const amounts = splitAmount(l.amount, parts), discs = splitAmount(l.disc, parts);
    take.forEach((t) => add(l, t.lot, t.qty));
    return parts.map((q, i) => ({ ...l, k: i ? newKey() : l.k, qty: show(q), amount: amounts[i], disc: discs[i], vatAmt: null, lot: take[i]?.lot ?? "", hsd: take[i]?.expiry ?? "" }));
  });
  return { lines: out, left: [...new Set(left)] };
}

export function LotTab<T extends LotLine>({ purchase, date, lines, nameOf, tracked, num, show, newKey, onLine, onLines }: {
  purchase: boolean; date: string; lines: T[]; nameOf: (item: string) => string; tracked: (item: string) => boolean;
  num: (s: string) => number; show: (n: number) => string; newKey: () => string; onLine: (k: string, p: { lot?: string; hsd?: string }) => void; onLines: (l: T[]) => void;
}) {
  const bal = useLoad(() => (purchase ? Promise.resolve([] as LotBalance[]) : api.get<LotBalance[]>("/stock/lot-balance", { as_of: date }).catch(() => [] as LotBalance[])), [purchase, date]).data ?? [];
  const rows = lines.map((l, i) => ({ l, i })).filter(({ l }) => l.item && !l.direct);
  const auto = () => {
    const r = applyFefo(lines, bal, date, num, show, newKey);
    onLines(r.lines);
    toast(r.left.length ? `Chưa đủ lô còn hạn cho ${r.left.join(", ")}; các dòng khác đã điền.` : "Đã điền số lô, lô hết hạn trước lấy trước.", r.left.length ? "info" : "ok");
  };
  return <>
    <table className="grid edit">
      <thead><tr><th className="center u-w-32">#</th><th className="u-w-120">Mã hàng</th><th>Tên hàng</th><th className="u-w-90">Kho</th><th className="u-w-90 u-ta-right">Số lượng</th><th className="u-w-200">Số lô</th><th className="u-w-140">Hạn dùng</th><th className="u-w-210">Tình trạng lô</th></tr></thead>
      <tbody>
        {rows.map(({ l, i }) => {
          const lots = purchase ? [] : lotsOf(bal, l.item, l.wh);
          const same = rows.filter((x) => x.l.item === l.item && x.l.wh === l.wh && x.l.lot === l.lot).reduce((s, x) => s + num(x.l.qty) * x.l.cf, 0);
          const warn = purchase ? (l.hsd && l.hsd < date ? "Hạn dùng trước ngày chứng từ" : "") : lotWarn(lots, l.lot, same, date);
          const need = !l.lot && tracked(l.item);
          return (
            <tr key={l.k} data-k={l.k}>
              <td className="center muted">{i + 1}</td><td className="muted">{l.item}</td><td className="muted">{l.desc || nameOf(l.item)}</td><td className="muted">{l.wh}</td><td className="num muted">{l.qty}</td>
              <td data-c="lot">{purchase ? <input aria-label={`Số lô dòng ${i + 1}`} value={l.lot} maxLength={60} className={need ? "invalid" : ""} onChange={(e) => onLine(l.k, { lot: e.target.value })} />
                : <Picker label={`Số lô dòng ${i + 1}`} items={lots.map((x) => ({ value: x.lot_no, code: x.lot_no, name: lotHint(x) }))} value={l.lot} invalid={need} placeholder={lots.length ? "Chọn lô" : "Kho chưa có lô"}
                  onChange={(v) => onLine(l.k, { lot: v, hsd: lots.find((x) => x.lot_no === v)?.expiry ?? "" })} />}</td>
              <td>{purchase ? <DateInput aria-label={`Hạn dùng dòng ${i + 1}`} value={l.hsd} onChange={(e) => onLine(l.k, { hsd: e.target.value })} /> : <span className="muted">{l.hsd ? l.hsd.split("-").reverse().join("/") : ""}</span>}</td>
              <td className={warn || need ? "warn" : "muted"}>{warn || (need ? "Mặt hàng bắt buộc ghi số lô" : !purchase && l.lot ? lotHint(lots.find((x) => x.lot_no === l.lot)!) : "")}</td>
            </tr>
          );
        })}
        {!rows.length && <tr><td colSpan={8} className="muted">Chưa có dòng hàng nào qua kho.</td></tr>}
      </tbody>
    </table>
    <div className="gridbtns u-p-8">
      {!purchase && <button className="btn" disabled={!rows.some(({ l }) => !l.lot)} onClick={auto} title="Điền lô cho các dòng chưa chọn; một lô không đủ thì tách dòng">Lấy lô hết hạn trước</button>}
      <span className="muted small">Số lô chỉ theo dõi số lượng và hạn dùng, không đổi cách tính giá xuất. Mặt hàng bắt buộc ghi số lô đánh dấu ở Danh mục, Vật tư hàng hóa.</span>
    </div>
  </>;
}
