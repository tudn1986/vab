import { useRef, useState, type KeyboardEvent, type PointerEvent, type ReactNode } from "react";
import { api } from "../api";
import { useLoad } from "../store";
import { dmy, moneyZ } from "../format";
import type { DebtDoc, DebtDocs } from "../types";
import { Icon } from "./Icons";
import type { InboxRow } from "../modules/Inbox";
import { invoiceHtml, invoiceModel } from "../modules/InvoiceView";

const OPEN_KEY = "vab.recon.open";
const W_KEY = "vab.recon.w";
export const RECON_MIN = 380;
export const RECON_MAX = 620;
export function readRecon(): boolean {
  try { return localStorage.getItem(OPEN_KEY) === "1"; } catch { return false; }
}
export function saveRecon(on: boolean) {
  try { localStorage.setItem(OPEN_KEY, on ? "1" : "0"); } catch {  }
}
const clamp = (w: number) => Math.max(RECON_MIN, Math.min(RECON_MAX, Math.round(w)));
function readWidth(): number {
  try { const n = Number(localStorage.getItem(W_KEY)); return n ? clamp(n) : 440; } catch { return 440; }
}

export function ReconPanel({ title, onClose, children }: { title: string; onClose: () => void; children: ReactNode }) {
  const [w, setW] = useState(readWidth);
  const set = (n: number) => { const v = clamp(n); setW(v); try { localStorage.setItem(W_KEY, String(v)); } catch {  } };
  const drag = useRef<{ x: number; w: number } | null>(null);
  const down = (e: PointerEvent<HTMLDivElement>) => {
    drag.current = { x: e.clientX, w };
    e.currentTarget.setPointerCapture?.(e.pointerId);
  };
  const move = (e: PointerEvent<HTMLDivElement>) => { if (drag.current) set(drag.current.w + (drag.current.x - e.clientX)); };
  const up = () => { drag.current = null; };
  const key = (e: KeyboardEvent<HTMLDivElement>) => {
    const step = e.shiftKey ? 60 : 20;
    if (e.key === "ArrowLeft") { e.preventDefault(); set(w + step); }
    else if (e.key === "ArrowRight") { e.preventDefault(); set(w - step); }
    else if (e.key === "Home") { e.preventDefault(); set(RECON_MAX); }
    else if (e.key === "End") { e.preventDefault(); set(RECON_MIN); }
  };
  return (
    <aside className="recon" style={{ width: w }} aria-label={title}>
      <div className="splitter" role="separator" aria-orientation="vertical" aria-label="Thanh chia chứng từ và khung đối chiếu (mũi tên trái, phải để đổi độ rộng)"
        aria-valuemin={RECON_MIN} aria-valuemax={RECON_MAX} aria-valuenow={w} tabIndex={0}
        onKeyDown={key} onPointerDown={down} onPointerMove={move} onPointerUp={up} onPointerCancel={up} />
      <div className="reconbox">
        <div className="reconhead">
          <span>{title}</span>
          <button type="button" className="iconbtn" aria-label="Đóng khung đối chiếu" title="Đóng khung đối chiếu" onClick={onClose}><Icon name="close" size={14} /></button>
        </div>
        <div className="reconbody">{children}</div>
      </div>
    </aside>
  );
}

export function OpenDebts({ account, object, name, date, onPick, readOnly, hint }: {
  account: string; object: string; name: string; date: string; onPick?: (d: DebtDoc) => void; readOnly?: boolean; hint?: string;
}) {
  const [picked, setPicked] = useState<Set<string>>(new Set());
  const load = useLoad(() => (account && object ? api.get<DebtDocs>("/partners/open-docs", { account, object, as_of: date }) : Promise.resolve(null)), [account, object, date]);
  if (!account || !object) return <p className="muted">{hint ?? "Chọn tài khoản công nợ và đối tượng trên dòng đang nhập để xem công nợ."}</p>;
  if (load.error) return <div className="alert err">{load.error}</div>;
  const d = load.data;
  const open = (d?.raises ?? []).filter((x) => x.open > 0);
  const total = open.reduce((s, x) => s + x.open, 0);
  const advance = (d?.settles ?? []).filter((x) => x.open > 0).reduce((s, x) => s + x.open, 0);
  return (
    <div className="opendebts">
      <div className="balstrip">
        <span><b>{object}</b> {name || d?.object_name}</span>
        <span>TK {account} đến {dmy(date)}: còn nợ <b>{load.loading ? "…" : moneyZ(total)}</b>{advance > 0 && <> · đã trả trước {moneyZ(advance)}</>}</span>
      </div>
      {load.loading ? <p className="muted">Đang tải…</p> : !open.length ? <p className="muted">Không còn chứng từ nợ.</p> : (
        <table className="grid compact">
          <thead><tr><th>Ngày</th><th>Chứng từ</th><th>Hóa đơn</th><th className="num">Còn nợ</th>{onPick && !readOnly && <th />}</tr></thead>
          <tbody>
            {open.map((x) => (
              <tr key={x.doc_ref} title={x.memo}>
                <td>{dmy(x.date)}</td>
                <td>{x.voucher_no}</td>
                <td>{x.invoice_no}</td>
                <td className="num">{moneyZ(x.open)}</td>
                {onPick && !readOnly && (
                  <td><button type="button" className="btn small" disabled={picked.has(x.doc_ref)}
                    onClick={() => { onPick(x); setPicked((s) => new Set(s).add(x.doc_ref)); }}>{picked.has(x.doc_ref) ? "Đã thêm" : "Thêm dòng"}</button></td>
                )}
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </div>
  );
}

export function InvoiceSide({ row, net, vat }: { row: InboxRow; net: number; vat: number }) {
  const m = invoiceModel(row);
  const num = (s: string) => Number(String(s).replace(/\./g, "").replace(",", ".")) || 0;
  const rows: [string, number, number][] = [["Tiền hàng", num(m.net), net], ["Tiền thuế GTGT", num(m.vat), vat]];
  return (
    <div className="invside">
      <table className="grid compact">
        <thead><tr><th /><th className="num">Hóa đơn</th><th className="num">Đang nhập</th></tr></thead>
        <tbody>
          {rows.map(([l, a, b]) => (
            <tr key={l} className={a !== b ? "diff" : undefined}><td>{l}</td><td className="num">{moneyZ(a)}</td><td className="num">{moneyZ(b)}</td></tr>
          ))}
        </tbody>
      </table>
      <iframe title="Bản thể hiện hóa đơn" srcDoc={invoiceHtml(m)} sandbox="allow-same-origin" />
    </div>
  );
}
