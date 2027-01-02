import { useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { useEscape } from "../../a11y";
import { api } from "../../api";
import { Icon } from "../../components/Icons";
import { MODULES, quickBackup } from "../../components/Shell";
import { StockSlipDialog } from "../../components/StockSlip";
import { dmy, money } from "../../format";
import { useRegime } from "../../regime";
import { recordReport, reportCatalog } from "../../reportcat";
import type { SlipKind } from "../../stockdoc";
import { useApp, VOUCHER_TYPES } from "../../store";
import type { VoucherRow } from "../../types";
import { can } from "../access";
import { VOUCHER_FN } from "../../modules/VoucherList";
import { paletteHits, type PHit } from "../palette";

interface Row { hit?: PHit; v?: VoucherRow }

export function Palette({ module, tab, onModule, onVouchers, onAssistant, onClose }: { module: string; tab: string; onModule: (id: string) => void; onVouchers: (q: string) => void; onAssistant: () => void; onClose: () => void }) {
  const { me, objects, accounts, openVoucher, openTrade } = useApp();
  const regime = useRegime();
  const [q, setQ] = useState("");
  const [sel, setSel] = useState("");
  const [slip, setSlip] = useState<SlipKind | null>(null);
  const [found, setFound] = useState<{ q: string; rows: VoucherRow[] }>({ q: "", rows: [] });
  const list = useRef<HTMLDivElement>(null);
  const back = useRef(document.activeElement as HTMLElement | null);
  useEffect(() => () => { back.current?.focus?.({ preventScroll: true }); }, []);
  useEscape(onClose, !slip);
  const word = q.trim();
  const types = Object.keys(VOUCHER_FN).filter((t) => can(me, VOUCHER_FN[t])).join(",");
  useEffect(() => {
    if (word.length < 2 || !types) return;
    let live = true;
    const t = setTimeout(() => { api.page<VoucherRow>("/vouchers", { types, q: word, limit: 5, offset: 0 }).then((r) => { if (live) setFound({ q: word, rows: r.rows.slice(0, 5) }); }, () => { if (live) setFound({ q: word, rows: [] }); }); }, 250);
    return () => { live = false; clearTimeout(t); };
  }, [word, types]);
  const reports = useMemo(() => reportCatalog(regime), [regime]);
  const groups = useMemo(() => paletteHits(q, { me, modules: MODULES, reports, objects: objects ?? [], accounts: accounts ?? [], module, tab }), [q, me, reports, objects, accounts, module, tab]);
  const vouchers = found.q === word && word ? found.rows : [];
  const flat: Row[] = groups.flatMap((g) => [...g.hits.map((hit) => ({ hit })), ...(g.name === "Chứng từ" ? vouchers.map((v) => ({ v })) : [])]);
  const keyOf = (x: Row) => (x.v ? "vc-" + x.v.id : x.hit!.key);
  const at = Math.max(0, flat.findIndex((x) => keyOf(x) === sel));
  const run = (x?: Row) => {
    if (!x) return;
    const h = x.hit;
    if (h?.act === "slip") { setSlip(h.arg as SlipKind); return; }
    back.current = null;
    onClose();
    if (x.v) openVoucher({ type: x.v.voucher_type, id: x.v.id });
    else if (h!.act === "vouchers") onVouchers(word);
    else if (h!.act === "module") onModule(h!.arg!);
    else if (h!.act === "voucher") openVoucher({ type: h!.arg! });
    else if (h!.act === "trade") openTrade({ kind: h!.arg as "purchase" | "sale" });
    else if (h!.act === "backup") quickBackup(false);
    else if (h!.act === "assistant") onAssistant();
    else { if (h!.report) recordReport(h!.report); location.hash = h!.hash!; }
  };
  const key = (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const n = Math.max(0, Math.min(flat.length - 1, at + (e.key === "ArrowDown" ? 1 : -1)));
      if (flat[n]) setSel(keyOf(flat[n]));
      list.current?.querySelectorAll<HTMLElement>("[role=option]")[n]?.scrollIntoView?.({ block: "nearest" });
    } else if (e.key === "Enter") { e.preventDefault(); if (e.ctrlKey) { if (word) run({ hit: { key: "v", label: "", hint: "", act: "vouchers" } }); } else run(flat[at]); }
    else if (e.key === "Tab") e.preventDefault();
  };
  if (slip) return <StockSlipDialog kind={slip} onClose={onClose} />;
  let i = -1;
  const row = (x: Row) => {
    const n = ++i, on = n === at;
    return (
      <button key={keyOf(x)} id={`pal-${n}`} type="button" role="option" aria-selected={on} tabIndex={-1} className={on ? "on" : ""} onMouseMove={() => { if (at !== n) setSel(keyOf(x)); }} onMouseDown={(e) => e.preventDefault()} onClick={() => run(x)}>
        <span>{x.v ? <><b>{x.v.voucher_no}</b> {x.v.memo}</> : x.hit!.label}</span>
        <small>{x.v ? `${VOUCHER_TYPES[x.v.voucher_type]?.name ?? x.v.voucher_type} · ${dmy(x.v.posting_date)} · ${money(x.v.total)}` : x.hit!.hint}</small>
      </button>
    );
  };
  return (
    <div className="m-palwrap" onMouseDown={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div className="m-palette" role="dialog" aria-modal="true" aria-label="Tìm mọi thứ">
        <div className="m-palfind"><Icon name="search" size={17} />
          <input autoFocus value={q} role="combobox" aria-expanded="true" aria-controls="pal-list" aria-activedescendant={flat.length ? `pal-${at}` : undefined} autoComplete="off" aria-label="Tìm phân hệ, chứng từ, báo cáo, danh mục, hướng dẫn, thao tác"
            placeholder="Tìm phân hệ, chứng từ, báo cáo, danh mục, thao tác" onChange={(e) => { setQ(e.target.value); setSel(""); }} onKeyDown={key} /></div>
        <div className="m-pallist" id="pal-list" role="listbox" aria-label="Kết quả tìm" ref={list}>
          {groups.map((g) => (
            <div key={g.name} role="group" aria-label={g.name}>
              <h6>{g.name}</h6>
              {g.hits.map((hit) => row({ hit }))}
              {g.name === "Chứng từ" && vouchers.map((v) => row({ v }))}
            </div>
          ))}
        </div>
        <div className="m-palfoot"><kbd>↑</kbd> <kbd>↓</kbd> chọn <kbd>Enter</kbd> mở <kbd>Ctrl Enter</kbd> tìm chứng từ <kbd>Esc</kbd> đóng</div>
      </div>
    </div>
  );
}
