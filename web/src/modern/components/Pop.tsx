import { useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { useDismiss } from "../../a11y";
import { useFloat } from "../../float";

export function Pop({ button, label, title, cls = "", menu = true, right, disabled, children }: {
  button: ReactNode; label?: string; title?: string; cls?: string;
  menu?: boolean; right?: boolean; disabled?: boolean;
  children: ReactNode | ((close: () => void) => ReactNode);
}) {
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  const btn = useRef<HTMLButtonElement>(null);
  const close = () => { setOpen(false); btn.current?.focus({ preventScroll: true }); };
  useDismiss(open, close, box);
  useFloat(open, box, right);
  const items = () => [...(box.current?.querySelectorAll<HTMLElement>(".m-pop button:not(:disabled), .m-pop a[href]") ?? [])];
  const key = (e: KeyboardEvent) => {
    if (!menu || (e.key !== "ArrowDown" && e.key !== "ArrowUp")) return;
    if ((e.target as HTMLElement).tagName === "INPUT" && e.key === "ArrowUp") return;
    e.preventDefault();
    const d = e.key === "ArrowDown" ? 1 : -1;
    const go = () => { const l = items(), i = l.indexOf(document.activeElement as HTMLElement); l[(i + d + l.length) % l.length]?.focus(); };
    if (!open) { setOpen(true); setTimeout(go); } else go();
  };
  return (
    <div className="m-popbox" ref={box} onKeyDown={key}>
      <button ref={btn} type="button" className={cls} aria-haspopup={menu ? "menu" : "dialog"} aria-expanded={open} aria-label={label} title={title} disabled={disabled} onClick={() => setOpen((o) => !o)}>{button}</button>
      {open && (
        <div className={"m-pop" + (menu ? " m-menu" : "")} role={menu ? "menu" : "dialog"} aria-label={label ?? title}
          onClick={menu ? (e) => { const b = (e.target as HTMLElement).closest("button,a"); if (b && !b.hasAttribute("data-keep")) setOpen(false); } : undefined}>
          {typeof children === "function" ? children(close) : children}
        </div>
      )}
    </div>
  );
}
