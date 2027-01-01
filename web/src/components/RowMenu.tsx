import { useEffect, useRef, useState } from "react";
import { usePop } from "../pop";

export interface RowAction { label: string; run?: () => void; disabled?: string; danger?: boolean }

export function RowMenu({ items, label }: { items: RowAction[]; label: string }) {
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLSpanElement>(null);
  const pop = usePop(open, box, 260, 320, true);
  useEffect(() => {
    if (!open) return;
    const off = (e: MouseEvent) => { if (!box.current?.contains(e.target as Node)) setOpen(false); };
    const esc = (e: KeyboardEvent) => { if (e.key === "Escape") setOpen(false); };
    document.addEventListener("mousedown", off);
    document.addEventListener("keydown", esc);
    return () => { document.removeEventListener("mousedown", off); document.removeEventListener("keydown", esc); };
  }, [open]);
  return (
    <span ref={box} className="rowmenu" onClick={(e) => e.stopPropagation()} onDoubleClick={(e) => e.stopPropagation()}>
      <button type="button" className="btn small ghost" aria-haspopup="menu" aria-expanded={open} aria-label={`Thao tác với ${label}`} title="Thao tác"
        onClick={() => setOpen((o) => !o)}
        onKeyDown={(e) => { if ((e.shiftKey && e.key === "F10") || e.key === "ContextMenu") { e.preventDefault(); setOpen(true); } }}>⋯</button>
      {open && (
        <ul className="rowmenu-list" role="menu" style={pop}>
          {items.map((it) => (
            <li key={it.label} role="none">
              <button type="button" role="menuitem" className={it.danger ? "danger" : undefined} disabled={!!it.disabled || !it.run} title={it.disabled}
                onClick={() => { setOpen(false); it.run?.(); }}>{it.label}{it.disabled && <span className="muted small"> ({it.disabled})</span>}</button>
            </li>
          ))}
        </ul>
      )}
    </span>
  );
}
