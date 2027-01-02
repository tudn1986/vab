import { useRef, useState, type ReactNode } from "react";
import { useDismiss } from "../a11y";
import { useModern } from "../skin";
import { Icon } from "./Icons";

export function WorkMenu({ label, up, children }: { label: string;  up?: boolean; children: ReactNode }) {
  const M = useModern();
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  useDismiss(open, () => setOpen(false), box);
  if (M) return <M.Menu label={label}>{children}</M.Menu>;
  return (
    <div className="utilbox" ref={box}>
      <button type="button" className="btn" aria-haspopup="menu" aria-expanded={open} onClick={() => setOpen((o) => !o)}>{label} <Icon name="down" size={12} /></button>
      {open && <div role="menu" className={"dropdown right" + (up ? " up" : "")} onClick={() => setOpen(false)}>{children}</div>}
    </div>
  );
}
