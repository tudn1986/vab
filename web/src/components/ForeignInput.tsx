import { useState } from "react";
import { minorParse, minorText } from "../format";

export function ForeignInput({ label, minor, value, onValue }: { label: string; minor: number; value: number; onValue: (n: number) => void }) {
  const [text, setText] = useState<string | null>(null);
  return <input className="num" aria-label={label} value={text ?? (value ? minorText(value, minor) : "")} onChange={(e) => { setText(e.target.value); onValue(minorParse(e.target.value, minor) ?? 0); }} onBlur={() => setText(null)} />;
}
