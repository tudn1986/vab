import { useEffect, useId, useRef, useState, type ChangeEvent, type InputHTMLAttributes, type KeyboardEvent } from "react";
import { dateMissText, setDateMiss } from "../datemiss";
import { dmy } from "../format";

const pad = (n: number) => String(n).padStart(2, "0");
const iso = (y: number, m: number, d: number) => `${y}-${pad(m)}-${pad(d)}`;
const valid = (y: number, m: number, d: number) => y >= 1900 && y <= 2200 && m >= 1 && m <= 12 && d >= 1 && d <= new Date(y, m, 0).getDate();

export function parseDateText(s: string, full = false, base = new Date()): string | null {
  const t = s.trim();
  if (!t) return "";
  let m = /^(\d{4})-(\d{1,2})-(\d{1,2})$/.exec(t);
  if (m) { const [y, mo, d] = [+m[1], +m[2], +m[3]]; return valid(y, mo, d) ? iso(y, mo, d) : null; }
  const by = base.getFullYear(), bm = base.getMonth() + 1;
  let d: number, mo: number, y: number;
  if (/^\d+$/.test(t)) {
    if (t.length === 8) { d = +t.slice(0, 2); mo = +t.slice(2, 4); y = +t.slice(4); }
    else if (full) return null;
    else if (t.length === 6) { d = +t.slice(0, 2); mo = +t.slice(2, 4); y = 2000 + +t.slice(4); }
    else if (t.length === 4) { d = +t.slice(0, 2); mo = +t.slice(2, 4); y = by; }
    else if (t.length <= 2) { d = +t; mo = bm; y = by; }
    else return null;
  } else {
    m = /^(\d{1,2})[/.\-\s](\d{1,2})(?:[/.\-\s](\d{2}|\d{4}))?$/.exec(t);
    if (!m) return null;
    if (full && (!m[3] || m[3].length !== 4)) return null;
    d = +m[1]; mo = +m[2]; y = m[3] ? (m[3].length === 2 ? 2000 + +m[3] : +m[3]) : by;
  }
  return valid(y, mo, d) ? iso(y, mo, d) : null;
}

export function addDays(v: string, n: number) {
  const dt = new Date(`${v}T00:00:00Z`);
  dt.setUTCDate(dt.getUTCDate() + n);
  return dt.toISOString().slice(0, 10);
}

type Props = Omit<InputHTMLAttributes<HTMLInputElement>, "value" | "onChange" | "type" | "min" | "max"> & {
  value: string | undefined;
  onChange?: (e: ChangeEvent<HTMLInputElement>) => void;
  min?: string;
  max?: string;
};

export function DateInput({ value: v0, onChange, min, max, className, onBlur, onKeyDown, onFocus, readOnly, disabled, title, placeholder, ...rest }: Props) {
  const value = v0 ?? "";
  const [text, setText] = useState(value ? dmy(value) : "");
  const [bad, setBad] = useState(false);
  const focused = useRef(false);
  const sent = useRef(value);
  const pick = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (value !== sent.current || !focused.current) { setText(value ? dmy(value) : ""); setBad(false); }
    sent.current = value;
  }, [value]);
  const emit = (v: string) => {
    sent.current = v;
    onChange?.({ target: { value: v }, currentTarget: { value: v } } as unknown as ChangeEvent<HTMLInputElement>);
  };
  const edit = !readOnly && !disabled;
  const inp = useRef<HTMLInputElement>(null);
  const key = useRef(Symbol("date"));
  const range = [min && `từ ${dmy(min)}`, max && `đến ${dmy(max)}`].filter(Boolean).join(" ");
  const miss = bad && edit ? { text: text.trim(), range: parseDateText(text) === null ? undefined : range } : null;
  useEffect(() => { setDateMiss(key.current, miss && { ...miss, el: inp.current }); });
  useEffect(() => { const k = key.current; return () => setDateMiss(k, null); }, []);
  useEffect(() => { if (!edit) { setText(value ? dmy(value) : ""); setBad(false); } }, [edit]); // eslint-disable-line react-hooks/exhaustive-deps
  const out = (v: string) => !!v && ((!!min && v < min) || (!!max && v > max));
  const commit = () => {
    const v = parseDateText(text);
    if (v === null || out(v)) { setBad(true); return; }
    setBad(false);
    setText(v ? dmy(v) : "");
    if (v !== value) emit(v);
  };
  const errId = useId();
  return (
    <span className="dateinput">
      <input
        {...rest}
        ref={inp}
        type="text"
        inputMode="numeric"
        autoComplete="off"
        value={text}
        readOnly={readOnly}
        disabled={disabled}
        className={(className ? className + " " : "") + (miss ? "invalid" : "")}
        title={miss ? dateMissText(miss) : title}
        placeholder={placeholder ?? "dd/mm/yyyy"}
        aria-invalid={!!miss || undefined}
        aria-describedby={miss ? errId : undefined}
        onFocus={(e) => { focused.current = true; onFocus?.(e); }}
        onChange={(e) => {
          const t = e.target.value;
          setText(t);
          setBad(false);
          const v = parseDateText(t, true);
          if (v && out(v)) setBad(true);
          else if (v) { if (v !== value) emit(v); }
          else if (t.trim() === "" && value) emit("");
        }}
        onBlur={(e) => { focused.current = false; if (edit) commit(); onBlur?.(e); }}
        onKeyDown={(e: KeyboardEvent<HTMLInputElement>) => {
          if (edit) {
            if (e.key === "Enter") commit();
            else if ((e.key === "+" || e.key === "-" || e.key === "=") && !e.ctrlKey && !e.altKey) {
              const cur = parseDateText(text, true);
              if (cur) { e.preventDefault(); const v = addDays(cur, e.key === "-" ? -1 : 1); setText(dmy(v)); setBad(out(v)); if (!out(v)) emit(v); }
            }
          }
          onKeyDown?.(e);
        }}
      />
      {miss && <span className="dateerr" id={errId}>{dateMissText(miss)}</span>}
      {edit && (
        <>
          <button type="button" className="datebtn" tabIndex={-1} title="Chọn ngày trên lịch" aria-label="Chọn ngày trên lịch"
            onClick={() => { const p = pick.current as (HTMLInputElement & { showPicker?: () => void }) | null; try { p?.showPicker?.(); } catch { p?.focus(); } }}>
            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" aria-hidden="true"><rect x="3" y="5" width="18" height="16" rx="2" /><path d="M3 10h18M8 3v4M16 3v4" /></svg>
          </button>
          <input ref={pick} type="date" className="datepick" tabIndex={-1} aria-hidden="true" value={value || ""} min={min} max={max}
            onChange={(e) => { const v = e.target.value; setText(v ? dmy(v) : ""); setBad(false); if (v !== value) emit(v); }} />
        </>
      )}
    </span>
  );
}
