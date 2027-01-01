import { useEffect, useRef, useState, type ChangeEvent, type InputHTMLAttributes } from "react";
import { useFloat } from "../float";
import { useDismiss } from "../a11y";
import { useModern } from "../skin";

type Props = Omit<InputHTMLAttributes<HTMLInputElement>, "value" | "onChange" | "type"> & { value: string; onChange: (e: ChangeEvent<HTMLInputElement>) => void };
const pad = (n: number) => String(n).padStart(2, "0");
export const monthText = (v: string) => (/^\d{4}-\d{2}$/.test(v) ? `${v.slice(5)}/${v.slice(0, 4)}` : "");

export function parseMonth(s: string, base = new Date()): string | null {
  const t = s.trim();
  if (!t) return "";
  let m: number, y = base.getFullYear();
  let r = /^(\d{4})-(\d{1,2})$/.exec(t);
  if (r) { y = +r[1]; m = +r[2]; }
  else if (/^\d+$/.test(t)) {
    if (t.length <= 2) m = +t;
    else if (t.length === 4) { m = +t.slice(0, 2); y = 2000 + +t.slice(2); }
    else if (t.length === 6) { m = +t.slice(0, 2); y = +t.slice(2); }
    else return null;
  } else {
    r = /^(\d{1,2})[/.\-\s](\d{2}|\d{4})$/.exec(t);
    if (!r) return null;
    m = +r[1]; y = r[2].length === 2 ? 2000 + +r[2] : +r[2];
  }
  return m >= 1 && m <= 12 && y >= 1900 && y <= 2200 ? `${y}-${pad(m)}` : null;
}
export const addMonth = (v: string, n: number) => { const k = +v.slice(0, 4) * 12 + +v.slice(5) - 1 + n; return `${Math.floor(k / 12)}-${pad((k % 12) + 1)}`; };

export function MonthInput(p: Props) {
  return useModern() ? <Month {...p} /> : <input type="month" {...p} />;
}

function Month({ value, onChange, className, disabled, readOnly, ...rest }: Props) {
  const [text, setText] = useState(monthText(value));
  const [bad, setBad] = useState(false);
  const [open, setOpen] = useState(false);
  const [year, setYear] = useState(0);
  const box = useRef<HTMLSpanElement>(null);
  useDismiss(open, () => setOpen(false), box);
  useFloat(open, box);
  useEffect(() => { setText(monthText(value)); setBad(false); }, [value]);
  const edit = !disabled && !readOnly;
  const emit = (v: string) => { setText(monthText(v)); setBad(false); if (v !== value) onChange({ target: { value: v }, currentTarget: { value: v } } as unknown as ChangeEvent<HTMLInputElement>); };
  const commit = () => { const v = parseMonth(text); if (v === null) setBad(true); else emit(v); };
  const now = /^\d{4}-\d{2}$/.test(value) ? value : `${new Date().getFullYear()}-${pad(new Date().getMonth() + 1)}`;
  return (
    <span className="dateinput m-month" ref={box}>
      <input {...rest} type="text" inputMode="numeric" autoComplete="off" placeholder="mm/yyyy" value={text} disabled={disabled} readOnly={readOnly} className={(className ? className + " " : "") + (bad ? "invalid" : "")}
        aria-invalid={bad || undefined} title={bad ? `${text.trim()} không phải tháng hợp lệ. Gõ dạng mm/yyyy.` : rest.title ?? "Gõ mm/yyyy; phím + và - đổi một tháng"}
        onChange={(e) => { setText(e.target.value); setBad(false); if (/^\d{1,2}\/\d{4}$/.test(e.target.value.trim())) { const v = parseMonth(e.target.value); if (v) emit(v); } }}
        onBlur={() => { if (edit) commit(); }}
        onKeyDown={(e) => {
          if (!edit) return;
          const d = e.key === "+" || e.key === "=" || e.key === "ArrowUp" ? 1 : e.key === "-" || e.key === "ArrowDown" ? -1 : 0;
          if (e.key === "Enter") commit();
          else if (d) { const v = parseMonth(text); if (v) { e.preventDefault(); emit(addMonth(v, d)); } }
        }} />
      {edit && <button type="button" className="datebtn" tabIndex={-1} aria-label="Chọn tháng" title="Chọn tháng" onClick={() => { setYear(+now.slice(0, 4)); setOpen((o) => !o); }}>
        <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" aria-hidden="true"><rect x="3" y="5" width="18" height="16" rx="2" /><path d="M3 10h18M8 3v4M16 3v4" /></svg>
      </button>}
      {open && (
        <span className="m-pop m-monthpop" role="dialog" aria-label="Chọn tháng" data-noguard="">
          <span className="m-monthyear"><button type="button" className="m-ib" aria-label="Năm trước" onClick={() => setYear(year - 1)}>‹</button><b>{year}</b><button type="button" className="m-ib" aria-label="Năm sau" onClick={() => setYear(year + 1)}>›</button></span>
          <span className="m-months">{Array.from({ length: 12 }, (_, i) => { const v = `${year}-${pad(i + 1)}`; return <button key={v} type="button" className={"btn" + (v === value ? " on" : "")} aria-pressed={v === value} onClick={() => { emit(v); setOpen(false); }}>Tháng {i + 1}</button>; })}</span>
        </span>
      )}
    </span>
  );
}
