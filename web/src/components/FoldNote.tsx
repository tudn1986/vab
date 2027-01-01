import { useState, type CSSProperties, type ReactNode } from "react";
import { useModern } from "../skin";
import { useApp } from "../store";

export function FoldNote({ id, label, style, children }: { id: string; label: string; style?: CSSProperties; children: ReactNode }) {
  const M = useModern();
  const { me } = useApp();
  const key = `vab.m.note.${me.username}.${id}`;
  const [shut, setShut] = useState(() => { try { return localStorage.getItem(key) === "1"; } catch { return false; } });
  if (!M) return <div className="alert warn" style={style}>{children}</div>;
  const flip = () => { try { if (shut) localStorage.removeItem(key); else localStorage.setItem(key, "1"); } catch {  } setShut(!shut); };
  return shut
    ? <button type="button" className="m-notefold" aria-expanded={false} onClick={flip}>{label}: xem lại</button>
    : <div className="alert warn m-note" style={style}><span>{children}</span><button type="button" className="btn small" aria-expanded onClick={flip}>Thu gọn</button></div>;
}
