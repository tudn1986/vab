import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";

export function Act({ note, children }: { note?: ReactNode; children: ReactNode }) {
  const at = useRef<HTMLSpanElement>(null);
  const [host, setHost] = useState<Element | null>(null);
  useLayoutEffect(() => { const e = at.current; setHost(e && !e.closest(".modal, .m-over, .catframe.readonly") ? e.closest(".page")?.querySelector(":scope > .m-act") ?? null : null); }, []);
  return (
    <>
      <span ref={at} hidden />
      {host ? createPortal(<div className="m-actrow">{note && <span className="m-actnote">{note}</span>}<div className="spacer" />{children}</div>, host) : children}
    </>
  );
}
