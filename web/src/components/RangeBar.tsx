import { RANGE_LABEL, rangeOf, type RangeKey } from "../format";
import { DateInput } from "./DateInput";
import { modern } from "../skin";

export interface Range { key: RangeKey; from: string; to: string }
export const initRange = (k: RangeKey = "year"): Range => ({ key: k, ...rangeOf(k) });

export function RangeBar(p: { value: Range; onChange: (r: Range) => void;  asOf?: boolean }) {
  const M = modern();
  if (p.asOf) return <span className="m-asof"><label>Đến ngày</label> <DateInput aria-label="Đến ngày" value={p.value.to} onChange={(e) => { const to = e.target.value; p.onChange({ key: "custom", from: p.value.from > to ? `${to.slice(0, 4)}-01-01` : p.value.from, to }); }} /></span>;
  return M ? <M.Range {...p} /> : <RangeFields {...p} />;
}

export function RangeFields({ value, onChange }: { value: Range; onChange: (r: Range) => void }) {
  const bad = !!value.from && !!value.to && value.from > value.to;
  return (
    <div className="rangebar">
      <label>Kỳ</label>
      <select aria-label="Kỳ" value={value.key} onChange={(e) => {
        const k = e.target.value as RangeKey;
        onChange(k === "custom" ? { ...value, key: k } : { key: k, ...rangeOf(k) });
      }}>
        {(Object.keys(RANGE_LABEL) as RangeKey[]).map((k) => (
          <option key={k} value={k}>{RANGE_LABEL[k]}</option>
        ))}
      </select>
      <label className="rfrom">Từ</label>
      <DateInput aria-label="Từ ngày" className={bad ? "invalid" : ""} value={value.from} onChange={(e) => onChange({ ...value, key: "custom", from: e.target.value })} />
      <label className="rto">Đến</label>
      <DateInput aria-label="Đến ngày" className={bad ? "invalid" : ""} value={value.to} onChange={(e) => onChange({ ...value, key: "custom", to: e.target.value })} />
      {bad && <span className="bad small">Từ ngày đang sau Đến ngày</span>}
    </div>
  );
}
