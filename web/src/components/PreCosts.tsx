import { minorParse, minorText, moneyZ, rateText, uid } from "../format";
import { rateFor, toVnd, type RateTable } from "../fx";
import type { Currency, PreCustomsCostIn } from "../types";
import { Icon } from "./Icons";
import { MoneyInput } from "./MoneyInput";
import { Picker, type PickItem } from "./Picker";

export interface PreCost { k: string; desc: string; partner: string; cur: string; rate: string; reason: string; orig: string; amount: number; alloc: "value" | "qty" }
export const blankPre = (): PreCost => ({ k: uid(), desc: "", partner: "", cur: "", rate: "", reason: "", orig: "", amount: 0, alloc: "value" });

export function splitShares(total: number, weights: number[]): number[] {
  const sum = weights.reduce((s, w) => s + w, 0);
  if (!(sum > 0)) return weights.map(() => 0);
  const out = weights.map((w) => Math.round((total * w) / sum));
  const left = total - out.reduce((s, x) => s + x, 0);
  if (left) out[weights.indexOf(Math.max(...weights))] += left;
  return out;
}

export const preShares = (fees: { vnd: number; alloc: "value" | "qty" }[], lines: { stocked: boolean; value: number; qty: number }[]): number[] =>
  fees.reduce((acc, f) => splitShares(f.vnd, lines.map((l) => (!l.stocked ? 0 : f.alloc === "qty" ? l.qty : l.value))).map((s, i) => acc[i] + s), lines.map(() => 0));

export const preVnd = (p: PreCost, rates: RateTable, date: string, minorOf: (c: string) => number) =>
  p.cur ? toVnd(p.orig, minorOf(p.cur), rateFor(rates, p.cur, date, p.rate).rate) : p.amount;

export function buildPre(ps: PreCost[], rates: RateTable, date: string, minorOf: (c: string) => number): PreCustomsCostIn[] | string {
  const out: PreCustomsCostIn[] = [];
  for (const [i, p] of ps.entries()) {
    const who = `Phí trước thông quan ${i + 1}`;
    if (!p.partner) return `${who}: chọn nhà cung cấp của khoản phí.`;
    const r = rateFor(rates, p.cur, date, p.rate);
    if (p.cur && !((minorParse(p.orig, minorOf(p.cur)) ?? 0) > 0)) return `${who}: nhập số tiền ${p.cur}.`;
    if (p.cur && !(Number(r.rate) > 0)) return `${who}: chưa có tỷ giá ${p.cur}, nhập tỷ giá.`;
    if (r.differs && !p.reason.trim()) return `${who}: tỷ giá khác bảng tỷ giá, nhập lý do.`;
    if (!p.cur && !(p.amount > 0)) return `${who}: số tiền phải lớn hơn 0.`;
    out.push({
      description: p.desc.trim(), partner: p.partner, allocate: p.alloc, currency: p.cur || null, exchange_rate: p.cur ? r.rate : null,
      rate_reason: r.differs ? p.reason.trim() : "", original: p.cur ? minorParse(p.orig, minorOf(p.cur)) : null, amount: p.cur ? 0 : p.amount,
    });
  }
  return out;
}

export const readPre = (xs: PreCustomsCostIn[] | undefined, minorOf: (c: string) => number): PreCost[] => (xs ?? []).map((x) => ({
  k: uid(), desc: x.description, partner: x.partner, cur: x.currency ?? "", rate: x.exchange_rate ? rateText(x.exchange_rate) : "", reason: x.rate_reason ?? "",
  orig: x.original != null ? minorText(x.original, minorOf(x.currency ?? "")) : "", amount: x.amount ?? 0, alloc: x.allocate === "qty" ? "qty" : "value",
}));

export function PreCosts({ rows, onChange, partners, curs, rates, date, minorOf }: {
  rows: PreCost[]; onChange: (r: PreCost[]) => void; partners: PickItem[]; curs: Currency[]; rates: RateTable; date: string; minorOf: (c: string) => number;
}) {
  const set = (k: string, x: Partial<PreCost>) => onChange(rows.map((p) => (p.k === k ? { ...p, ...x } : p)));
  const info = rows.map((p) => rateFor(rates, p.cur, date, p.rate));
  const anyDiff = info.some((r) => r.differs);
  const total = rows.reduce((s, p) => s + preVnd(p, rates, date, minorOf), 0);
  return (
    <div className="u-mt-12">
      <div className="vsection">Phí trước thông quan (trả bên khác, hoặc loại tiền khác)</div>
      {rows.length > 0 && (
        <div className="gridwrap">
          <table className="grid edit">
            <thead><tr>
              <th>Diễn giải</th><th className="u-w-170">Nhà cung cấp</th>{curs.length > 0 && <><th className="u-w-80">Loại tiền</th><th className="u-w-110 u-ta-right">Nguyên tệ</th><th className="u-w-100 u-ta-right">Tỷ giá</th></>}
              <th className="u-w-130 u-ta-right">Số tiền</th><th className="u-w-110">Phân bổ theo</th>{anyDiff && <th className="u-w-200">Lý do tỷ giá</th>}<th className="u-w-32" />
            </tr></thead>
            <tbody>
              {rows.map((p, i) => (
                <tr key={p.k}>
                  <td><input aria-label={`Diễn giải phí ${i + 1}`} value={p.desc} placeholder="Cước tàu, bảo hiểm, phí ở cảng đi" onChange={(e) => set(p.k, { desc: e.target.value })} /></td>
                  <td><Picker label={`Phí trước thông quan ${i + 1}, nhà cung cấp`} items={partners} value={p.partner} invalid={!p.partner} onChange={(v) => set(p.k, { partner: v })} placeholder="Hãng tàu, bảo hiểm" /></td>
                  {curs.length > 0 && <>
                    <td><select aria-label={`Loại tiền phí ${i + 1}`} value={p.cur} onChange={(e) => set(p.k, { cur: e.target.value, rate: "", reason: "" })}><option value="">VND</option>{curs.map((c) => <option key={c.code} value={c.code}>{c.code}</option>)}</select></td>
                    <td>{p.cur ? <input className="num" aria-label={`Nguyên tệ phí ${i + 1}`} value={p.orig} onChange={(e) => set(p.k, { orig: e.target.value })} /> : <span className="muted small">—</span>}</td>
                    <td>{p.cur ? <input className="num" aria-label={`Tỷ giá phí ${i + 1}`} value={p.rate || rateText(info[i].table)} title={info[i].table ? `Bảng tỷ giá: ${rateText(info[i].table)}` : "Chưa có tỷ giá trong bảng"} onChange={(e) => set(p.k, { rate: e.target.value })} /> : <span className="muted small">—</span>}</td>
                  </>}
                  <td>{p.cur ? <span className="num u-d-block u-ta-right">{moneyZ(preVnd(p, rates, date, minorOf))}</span> : <MoneyInput className="num" aria-label={`Số tiền phí ${i + 1}`} value={p.amount} onValue={(n) => set(p.k, { amount: n })} />}</td>
                  <td><select aria-label={`Phân bổ phí ${i + 1}`} value={p.alloc} onChange={(e) => set(p.k, { alloc: e.target.value as PreCost["alloc"] })}><option value="value">Giá trị</option><option value="qty">Số lượng</option></select></td>
                  {anyDiff && <td>{info[i].differs ? <input aria-label={`Lý do tỷ giá phí ${i + 1}`} value={p.reason} maxLength={200} placeholder="Tỷ giá trên hóa đơn của hãng" onChange={(e) => set(p.k, { reason: e.target.value })} /> : null}</td>}
                  <td className="center"><button className="iconbtn small" aria-label={`Xóa phí ${i + 1}`} title="Xóa khoản phí" onClick={() => onChange(rows.filter((x) => x.k !== p.k))}><Icon name="trash" size={15} /></button></td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
      <div className="gridbtns">
        <button className="btn" onClick={() => onChange([...rows, blankPre()])}><Icon name="plus" size={15} /> Thêm phí trước thông quan</button>
        <span className="muted small">{total > 0 ? <>Cộng <b>{moneyZ(total)}</b>. </> : null}Tính vào giá tính thuế nhập khẩu, thuế GTGT hàng nhập khẩu và giá nhập kho. Khi cất, VAB lập cho mỗi khoản một chứng từ chi phí mua hàng, Có 331 của bên nhận phí; sửa hoặc hủy chứng từ mua thì chứng từ phí theo cùng.</span>
      </div>
    </div>
  );
}
