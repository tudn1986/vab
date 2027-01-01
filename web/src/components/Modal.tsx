import { ColumnPick } from "../columnpick";
import { createContext, useContext, useEffect, useId, useRef, type FormEvent, type KeyboardEvent, type MouseEvent, type ReactNode } from "react";
import { Icon } from "./Icons";
import { useEscape, useNavGuard } from "../a11y";
import { useModern } from "../skin";
import { askConfirm } from "./Ask";
import { toast } from "./Toast";

const FOCUSABLE = 'a[href],a[tabindex="0"],button:not([disabled]),input:not([disabled]):not([type="hidden"]):not([tabindex="-1"]),select:not([disabled]),textarea:not([disabled]),[tabindex="0"]';

export const SidePanel = createContext(false);
const Nested = createContext(false);

const notSave = (b: HTMLButtonElement) => b.dataset.save === undefined && (b.dataset.nosave !== undefined || /ghi sổ/i.test(b.textContent ?? ""));
const SKIP = ".modalfoot, [data-noguard], input[type='search']";
const SAVERS = /^(Cất|Lưu|Ghi)/;
const CLOSERS = ["Đóng", "Hủy", "Thôi", "Bỏ qua"];

export function Modal({ title, onClose, children, footer, wide, guard, changed }: { title: ReactNode; onClose: () => void; children: ReactNode; footer?: ReactNode; wide?: boolean | "xl"; guard?: boolean; changed?: boolean }) {
  const side = useContext(SidePanel);
  const M = useModern();
  const nested = useContext(Nested);
  const dock = !!M && !!wide && !nested ? " m-dock" : "";
  const dirty = useRef(false);
  const tried = useRef(false);
  const box = useRef<HTMLDivElement>(null);
  const mainBtn = () => box.current?.querySelector<HTMLButtonElement>(":scope > .modalfoot .btn.primary, :scope > .modalfoot .btn.danger:not(.ghost)");
  const unsaved = () => {
    if (guard === false) return false;
    if (changed !== undefined) return changed;
    if (!dirty.current && !(tried.current && box.current?.querySelector(":scope > .modalbody .alert.err"))) return false;
    if (side || guard) return true;
    const b = mainBtn();
    return !!b && b.textContent?.trim() !== "Đóng";
  };
  const close = () => {
    if (!unsaved()) { onClose(); return; }
    void askConfirm("Đóng mà chưa cất?", "Các thay đổi vừa nhập chưa được cất sẽ mất.", { ok: "Bỏ thay đổi", danger: true }).then((ok) => { if (ok) onClose(); });
  };
  useEscape(close);
  useNavGuard(unsaved, "Khung nhập đang có thay đổi chưa cất. Rời trang thì các thay đổi sẽ mất.");
  const id = useId();
  useEffect(() => {
    const el = box.current;
    const mark = (e: Event) => { if (!(e.target as HTMLElement).closest(SKIP)) dirty.current = true; };
    el?.addEventListener("vab-edit", mark);
    return () => el?.removeEventListener("vab-edit", mark);
  }, []);
  const touch = (e: FormEvent<HTMLDivElement>) => { if (!(e.target as HTMLElement).closest?.(SKIP)) dirty.current = true; };
  useEffect(() => {
    const prev = document.activeElement as HTMLElement | null;
    if (box.current && !box.current.contains(document.activeElement)) box.current.focus();
    return () => { if (prev && prev !== document.body && document.contains(prev)) prev.focus?.(); };
  }, []);
  const keys = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.ctrlKey && !e.shiftKey && !e.altKey && e.key.toLowerCase() === "s") {
      const b = box.current?.querySelector<HTMLButtonElement>(":scope > .modalfoot .btn[data-save]") ?? box.current?.querySelector<HTMLButtonElement>(":scope > .modalfoot .btn.primary");
      if (b && notSave(b)) { e.preventDefault(); e.stopPropagation(); toast(`Ctrl+S chỉ để Cất. Ở hộp này không có Cất riêng: muốn làm thì bấm nút ${b.textContent?.trim()}.`, "info"); return; }
      if (b) { e.preventDefault(); e.stopPropagation(); const f = document.activeElement as HTMLElement | null; f?.blur?.(); setTimeout(() => { if (box.current && !box.current.contains(document.activeElement)) (f?.isConnected ? f : box.current).focus(); if (!b.disabled) b.click(); }, 0); }
      return;
    }
    if (e.key !== "Tab" || !box.current) return;
    const l = Array.from(box.current.querySelectorAll<HTMLElement>(FOCUSABLE)).filter((x) => x.offsetParent !== null);
    if (!l.length) return;
    const a = l[0], b = l[l.length - 1];
    if (e.shiftKey && (document.activeElement === a || document.activeElement === box.current)) { e.preventDefault(); b.focus(); }
    else if (!e.shiftKey && document.activeElement === b) { e.preventDefault(); a.focus(); }
  };
  const footClick = (e: MouseEvent<HTMLDivElement>) => {
    const t = (e.target as HTMLElement).closest("button");
    if (!t) return;
    if (t.dataset.keep !== undefined) return;
    if (t === mainBtn() || t.classList.contains("primary") || SAVERS.test(t.textContent?.trim() ?? "")) { tried.current = dirty.current || tried.current; dirty.current = false; return; }
    if (CLOSERS.includes(t.textContent?.trim() ?? "") && unsaved()) { e.preventDefault(); e.stopPropagation(); close(); }
  };
  return (
    <div className={"overlay" + (side ? " side" : "") + dock}>
      <div ref={box} className={"modal" + (wide ? " wide" : "") + (wide === "xl" ? " xl" : "") + (side ? " side" : "") + dock} role="dialog" aria-modal="true" aria-labelledby={id} tabIndex={-1} onKeyDown={keys}
        onInput={touch} onChange={touch}>
        <div className="modalhead">
          <div className="modaltitle" id={id}>{title}</div>
          <button className="iconbtn" onClick={close} title="Đóng (Esc)" aria-label="Đóng"><Icon name="close" /></button>
        </div>
        <Nested.Provider value={true}><ColumnPick.Provider value={null}><SidePanel.Provider value={false}>
          <div className="modalbody">{children}</div>
          {footer && <div className="modalfoot" onClickCapture={footClick}>{footer}</div>}
        </SidePanel.Provider></ColumnPick.Provider></Nested.Provider>
      </div>
    </div>
  );
}
