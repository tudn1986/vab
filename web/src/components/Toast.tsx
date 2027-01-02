import { useEffect, useRef, useState } from "react";

interface T { id: number; text: string; kind: "ok" | "err" | "info" }
let push: ((t: T) => void) | null = null;
let seq = 0;

export function toast(text: string, kind: T["kind"] = "ok") {
  const t = { id: ++seq, text, kind };
  if (push) push(t);
  else if (kind === "err") console.warn(text);
}

const STAY = 4000;
function Item({ t, close }: { t: T; close: () => void }) {
  const [hold, setHold] = useState(false);
  const end = useRef(close);
  end.current = close;
  useEffect(() => {
    if (t.kind === "err" || hold) return;
    const h = setTimeout(() => end.current(), STAY);
    return () => clearTimeout(h);
  }, [t.kind, hold]);
  return (
    <div className={"toast " + t.kind} role={t.kind === "err" ? "alert" : undefined} onMouseEnter={() => setHold(true)} onMouseLeave={() => setHold(false)} onFocus={() => setHold(true)} onBlur={() => setHold(false)}>
      <span>{t.text}</span>
      <button type="button" className="toastx" aria-label="Đóng thông báo" onClick={close}>×</button>
    </div>
  );
}

export function ToastHost() {
  const [items, setItems] = useState<T[]>([]);
  useEffect(() => {
    push = (t) => setItems((x) => {
      const y = [...x.filter((i) => i.kind !== t.kind || i.text !== t.text), t];
      while (y.length > 4) { const k = y.findIndex((i) => i.kind !== "err"); y.splice(k < 0 || k === y.length - 1 ? 0 : k, 1); }
      return y;
    });
    return () => { push = null; };
  }, []);
  return (
    <div className="toasts" role="status" aria-live="polite">
      {items.map((t) => <Item key={t.id} t={t} close={() => setItems((x) => x.filter((i) => i.id !== t.id))} />)}
    </div>
  );
}
