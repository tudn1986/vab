import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { useEscape } from "../../a11y";
import { api, errText } from "../../api";
import { Icon } from "../../components/Icons";
import { dmy, moneyZ, STATUS_LABEL } from "../../format";
import { findVoucher, useOpenRow } from "../../modules/Books";

import type { VoucherView } from "../../types";

interface Ref { voucher_no: string; voucher_id: string | null; voucher_type: string | null }
const refOf = (a: Element | null | undefined): Ref | null => { const d = (a as HTMLElement | null | undefined)?.dataset; return d?.vno ? { voucher_no: d.vno, voucher_id: d.vid ?? null, voucher_type: d.vtype ?? null } : null; };
const TAG = "a[data-vno]";
const pick = (t: Element | null): Ref | null => (t?.closest(".modal, .m-over") ? null : refOf(t?.closest(TAG)) ?? refOf((t?.closest("tr") ?? t?.closest("table.grid")?.querySelector("tbody tr.sel"))?.querySelector(TAG)));

function Body({ at, onClose }: { at: Ref; onClose: () => void }) {
  const [v, setV] = useState<VoucherView | null>(null);
  const [err, setErr] = useState("");
  const open = useOpenRow();
  useEffect(() => {
    let live = true;
    setErr("");
    const t = setTimeout(async () => {
      const f = await findVoucher(at);
      if (!f) { if (live) setErr(`Không tìm thấy chứng từ ${at.voucher_no}.`); return; }
      api.get<VoucherView>(`/vouchers/${f.id}`).then((r) => live && setV(r), (e) => live && (setV(null), setErr(errText(e))));
    }, 150);
    return () => { live = false; clearTimeout(t); };
  }, [at]);
  const d = v?.voucher;
  return (
    <aside className="m-drawer m-peek" aria-label={`Xem nhanh ${at.voucher_no}`} aria-busy={!v && !err}>
      <header><h2>{at.voucher_no}</h2><button type="button" className="btn small" onClick={() => void open(at)}>Mở chứng từ</button><button type="button" className="m-ib" aria-label="Đóng xem nhanh" title="Đóng (Esc)" onClick={onClose}><Icon name="close" size={14} /></button></header>
      <div className="m-drawbody">
        {err && <div className="alert warn">{err}</div>}
        {!d && !err && <p className="gridnote">Đang tải…</p>}
        {d && <>
          <dl>
            <dt>Ngày hạch toán</dt><dd>{dmy(d.posting_date)}</dd>
            <dt>Ngày chứng từ</dt><dd>{dmy(d.voucher_date)}</dd>
            {d.memo && <><dt>Diễn giải</dt><dd>{d.memo}</dd></>}
            <dt>Trạng thái</dt><dd><span className={"badge " + (v?.unposted ? "unposted" : d.status)}>{v?.unposted ? "Bỏ ghi" : STATUS_LABEL[d.status]}</span></dd>
          </dl>
          <table className="grid dense">
            <thead><tr><th>TK Nợ</th><th>TK Có</th><th className="u-ta-right">Số tiền</th><th>Diễn giải</th></tr></thead>
            <tbody>{d.lines.map((l, i) => <tr key={i}><td>{l.debit_account}</td><td>{l.credit_account}</td><td className="u-ta-right num">{moneyZ(l.amount.amount)}</td><td>{l.memo}</td></tr>)}</tbody>
            <tfoot><tr><td colSpan={2}>Cộng {d.lines.length} dòng</td><td className="u-ta-right num">{moneyZ(d.lines.reduce((s, l) => s + l.amount.amount, 0))}</td><td /></tr></tfoot>
          </table>
        </>}
      </div>
    </aside>
  );
}

export function PeekArea({ cls, resetKey, children }: { cls: string; resetKey: string; children: ReactNode }) {
  const [at, setAt] = useState<Ref | null>(null);
  const back = useRef<HTMLElement | null>(null);
  const close = useCallback(() => { setAt(null); back.current?.focus?.({ preventScroll: true }); }, []);
  useEscape(close, !!at);
  useEffect(() => { setAt(null); }, [resetKey]);
  const follow = (t: Element | null) => { const r = pick(t); if (r) setAt((o) => (o && o.voucher_no === r.voucher_no && o.voucher_id === r.voucher_id ? o : r)); };
  const area = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const el = area.current;
    const flip = (e: Event) => {
      const t = e.target as Element;
      setAt((o) => { if (o) return null; back.current = t as HTMLElement; return pick(t) ?? refOf(t.querySelector(`tbody ${TAG}`)); });
    };
    el?.addEventListener("vab-peek", flip);
    return () => el?.removeEventListener("vab-peek", flip);
  }, []);
  return (
    <div className="m-peekarea" ref={area}>
      <div className={cls}
        onKeyDownCapture={(e) => {
          const t = e.target as Element;
          if (e.key !== "Enter" || !e.shiftKey || t.closest(".m-list, input, select, textarea")) return;
          const r = pick(t);
          if (r) { e.preventDefault(); e.stopPropagation(); back.current = t as HTMLElement; setAt(r); }
        }}
        onKeyUp={at ? (e) => { if (e.key.startsWith("Arrow") || e.key === "Home" || e.key === "End") follow(e.target as Element); } : undefined}
        onClick={at ? (e) => { const t = e.target as Element; if (!t.closest("a, button, .m-list")) follow(t); } : undefined}>
        {children}
      </div>
      {at && <Body at={at} onClose={close} />}
    </div>
  );
}
