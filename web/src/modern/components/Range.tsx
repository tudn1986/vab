import { DateInput } from "../../components/DateInput";
import { Icon } from "../../components/Icons";
import type { Range } from "../../components/RangeBar";
import { dmy, RANGE_LABEL, rangeOf, type RangeKey } from "../../format";
import { Pop } from "./Pop";

export function rangeText(r: { from: string; to: string }): string {
  const a = dmy(r.from), b = dmy(r.to);
  if (!a || !b) return a ? `từ ${a}` : b ? `đến ${b}` : "Mọi ngày";
  if (a === b) return a;
  return `${a.slice(6) === b.slice(6) ? a.slice(0, 5) : a} – ${b}`;
}

export function RangePick({ value, onChange }: { value: Range; onChange: (r: Range) => void }) {
  const bad = !!value.from && !!value.to && value.from > value.to;
  const name = value.key === "custom" ? "" : RANGE_LABEL[value.key];
  return (
    <Pop menu={false} cls={"btn m-range" + (bad ? " bad" : "")} title="Đổi kỳ đang xem"
      button={<><Icon name="calendar" size={14} />{name && <span>{name}</span>}<span className={name ? "m-dim" : undefined}>{rangeText(value)}</span><Icon name="down" size={12} /></>}>
      {(close) => (
        <div className="m-rangebox rangebar">
          <div className="m-presets">
            {(Object.keys(RANGE_LABEL) as RangeKey[]).filter((k) => k !== "custom").map((k) => (
              <button key={k} type="button" className={"btn" + (value.key === k ? " on" : "")} aria-pressed={value.key === k} onClick={() => { onChange({ key: k, ...rangeOf(k) }); close(); }}>{RANGE_LABEL[k]}</button>
            ))}
          </div>
          <div className="m-fromto">
            <label>Từ ngày <DateInput aria-label="Từ ngày" className={bad ? "invalid" : ""} value={value.from} onChange={(e) => onChange({ ...value, key: "custom", from: e.target.value })} /></label>
            <label>Đến ngày <DateInput aria-label="Đến ngày" className={bad ? "invalid" : ""} value={value.to} onChange={(e) => onChange({ ...value, key: "custom", to: e.target.value })} /></label>
          </div>
          {bad && <div className="bad small" role="alert">Từ ngày đang sau Đến ngày.</div>}
        </div>
      )}
    </Pop>
  );
}
