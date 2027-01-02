import { useEffect, useState } from "react";
import { dmy, rangeOf } from "../format";
import type { Range } from "./RangeBar";

export function wholeYear(r: Range): Range | null {
  if (!/^\d{4}-/.test(r.to)) return null;
  const y = r.to.slice(0, 4), from = `${y}-01-01`, to = `${y}-12-31`;
  if (r.from <= from && r.to >= to) return null;
  const cur = rangeOf("year");
  return { key: cur.from === from ? "year" : "custom", from, to };
}

export function EmptyPeriod({ range, watch, count, onYear }: { range: Range; watch: string; count: (r: Range) => Promise<number>; onYear: (r: Range) => void }) {
  const year = wholeYear(range);
  const [n, setN] = useState<number | null>(null);
  useEffect(() => {
    setN(null);
    if (!year) return;
    let live = true;
    count(year).then((x) => { if (live) setN(x); }, () => undefined);
    return () => { live = false; };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [watch, year?.from, year?.to]);
  if (!year) return null;
  return (
    <div className="alert info emptyperiod noprint" role="status">
      Không có phát sinh từ {dmy(range.from)} đến {dmy(range.to)}.{" "}
      {n === 0 ? `Cả năm ${year.to.slice(0, 4)} cũng chưa có dòng nào.` : <>{n ? `Cả năm ${year.to.slice(0, 4)} có ${n.toLocaleString("vi-VN")} dòng. ` : ""}<button type="button" className="btn small" onClick={() => onYear(year)}>Xem cả năm {year.to.slice(0, 4)}</button></>}
    </div>
  );
}
