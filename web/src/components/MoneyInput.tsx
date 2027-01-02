import { useEffect, useRef, useState, type InputHTMLAttributes } from "react";
import { setDateMiss } from "../datemiss";
import { moneyZ, parseAmountText } from "../format";
import { skin } from "../skin";

type Props = Omit<InputHTMLAttributes<HTMLInputElement>, "value" | "onChange"> & {
  value: number | null | undefined;
  onValue: (n: number) => void;
  zero?: boolean;
};

export function MoneyInput({ value, onValue, zero, className, onFocus, onBlur, title, ...rest }: Props) {
  const [text, setText] = useState<string | null>(null);
  const fmt = () => (value ? moneyZ(value) : zero ? moneyZ(value ?? 0) : "");
  const plain = () => (value ? String(value) : fmt());
  const frac = text !== null && parseAmountText(text).frac;
  const strict = frac && skin() === "modern";
  const inp = useRef<HTMLInputElement>(null);
  const key = useRef(Symbol("money"));
  useEffect(() => { setDateMiss(key.current, strict ? { text: text!.trim(), frac: true, el: inp.current } : null); });
  useEffect(() => { const k = key.current; return () => setDateMiss(k, null); }, []);
  return (
    <input
      {...rest}
      ref={inp}
      className={(className ?? "") + (frac ? " invalid" : "")}
      inputMode="decimal"
      value={text ?? fmt()}
      title={strict ? "VND không dùng số lẻ: gõ lại số nguyên" : frac ? "Tiền đồng không có phần lẻ: số đã được làm tròn" : title}
      onFocus={(e) => { if (!strict) setText(plain()); onFocus?.(e); }}
      onChange={(e) => { setText(e.target.value); onValue(parseAmountText(e.target.value).n); }}
      onBlur={(e) => { if (!strict) setText(null); onBlur?.(e); }}
    />
  );
}
