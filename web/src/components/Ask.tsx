import { useEffect, useRef, useState } from "react";
import { Icon } from "./Icons";

interface Req {
  title: string;
  message: string;
  reason: boolean;
  ok: string;
  danger: boolean;
  alt?: string;
  cancel?: string;
  details?: string[];
  warnings?: string[];
  noEnter?: boolean;
  resolve: (v: string | null) => void;
}
let push: ((r: Req) => void) | null = null;

const open = (r: Omit<Req, "resolve">) =>
  new Promise<string | null>((resolve) => {
    if (!push) { resolve(r.reason ? null : window.confirm(r.message) ? "" : null); return; }
    push({ ...r, resolve });
  });

export async function askConfirm(title: string, message: string, opt: { ok?: string; danger?: boolean; warnings?: string[] } = {}): Promise<boolean> {
  return (await open({ title, message, reason: false, ok: opt.ok ?? "Đồng ý", danger: !!opt.danger, warnings: opt.warnings })) !== null;
}

export const askWide = askConfirm;

export function askReason(title: string, message: string, opt: { ok?: string } = {}): Promise<string | null> {
  return open({ title, message, reason: true, ok: opt.ok ?? "Hủy chứng từ", danger: true });
}

export const REASON_MAX = 200;

export function askCancelReason(title: string, message: string, opt: { details?: string[]; warnings?: string[] } = {}): Promise<string | null> {
  return open({ title, message, reason: true, ok: "Hủy chứng từ", danger: true, cancel: "Không hủy", details: opt.details, warnings: opt.warnings, noEnter: true });
}

const ALT = "\u0000alt";
export async function askChoice(title: string, message: string, opt: { ok: string; alt?: string; cancel?: string; danger?: boolean }): Promise<"ok" | "alt" | null> {
  const r = await open({ title, message, reason: false, ok: opt.ok, danger: !!opt.danger, alt: opt.alt, cancel: opt.cancel });
  return r === null ? null : r === ALT ? "alt" : "ok";
}

export function AskHost() {
  const [req, setReq] = useState<Req | null>(null);
  const [text, setText] = useState("");
  const [err, setErr] = useState("");
  const inputRef = useRef<HTMLInputElement>(null);
  const okRef = useRef<HTMLButtonElement>(null);
  const cancelRef = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    push = (r) => { setText(""); setErr(""); setReq(r); };
    return () => { push = null; };
  }, []);
  const done = (v: string | null) => { req?.resolve(v); setReq(null); };
  const submit = () => {
    if (!req) return;
    if (req.reason) {
      const t = text.trim();
      if (!t) { setErr("Cần nhập lý do."); inputRef.current?.focus(); return; }
      done(t);
    } else done("");
  };
  useEffect(() => {
    if (!req) return;
    (req.reason ? inputRef.current : req.danger ? cancelRef.current : okRef.current)?.focus();
    const k = (e: KeyboardEvent) => {
      if (e.key === "Escape") { e.preventDefault(); e.stopImmediatePropagation(); done(null); }
      else if (e.ctrlKey && (e.key.toLowerCase() === "s" || e.key === "Insert" || e.key === "Enter")) { e.preventDefault(); e.stopImmediatePropagation(); }
    };
    window.addEventListener("keydown", k, true);
    return () => window.removeEventListener("keydown", k, true);
  });
  if (!req) return null;
  return (
    <div className="overlay ask">
      <form className="modal" role="alertdialog" aria-modal="true" aria-label={req.title} onSubmit={(e) => { e.preventDefault(); submit(); }}>
        <div className="modalhead">
          <div className="modaltitle">{req.title}</div>
          <button type="button" className="iconbtn" onClick={() => done(null)} title="Đóng (Esc)"><Icon name="close" /></button>
        </div>
        <div className="modalbody">
          <p className="u-mt-0">{req.message}</p>
          {req.details?.map((d) => <p key={d} className="u-m-4-0">{d}</p>)}
          {req.warnings?.map((w) => <div key={w} className="alert warn">{w}</div>)}
          {req.reason && (
            <div className="frow">
              <label>{req.noEnter ? "Lý do hủy (bắt buộc)" : "Lý do"}</label>
              <input ref={inputRef} className="grow" value={text} maxLength={REASON_MAX} onChange={(e) => { setText(e.target.value); setErr(""); }}
                onKeyDown={(e) => { if (req.noEnter && e.key === "Enter") e.preventDefault(); }} />
            </div>
          )}
          {req.reason && <div className="muted small u-ta-right">{text.length}/{REASON_MAX}</div>}
          {err && <div className="alert err">{err}</div>}
        </div>
        <div className="modalfoot">
          <button ref={cancelRef} type="button" className="btn ghost" onClick={() => done(null)}>{req.cancel ?? "Thôi"}</button>
          {req.alt && <button type="button" className="btn" onClick={() => done(ALT)}>{req.alt}</button>}
          <button ref={okRef} type="submit" className={"btn " + (req.danger ? "dangerfill" : "primary")}>{req.ok}</button>
        </div>
      </form>
    </div>
  );
}
