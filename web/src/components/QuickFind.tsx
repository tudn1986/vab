import { useEffect, useMemo, useRef, useState, type KeyboardEvent, type RefObject } from "react";
import { useDismiss } from "../a11y";
import { api } from "../api";
import { dmy, money } from "../format";
import { quickHits, type Hit, type HitGroup } from "../quickfind";
import { useRegime } from "../regime";
import { recordReport, reportCatalog } from "../reportcat";
import { useApp, VOUCHER_TYPES } from "../store";
import type { VoucherRow } from "../types";
import { Icon } from "./Icons";

const TYPES = ["PT", "PC", "BC", "BN", "PKT"].join(",");

export function QuickFind({ inputRef, modules, onModule, onVouchers }: { inputRef: RefObject<HTMLInputElement | null>; modules: { id: string; label: string }[]; onModule: (id: string) => void; onVouchers: (q: string) => void }) {
  const { objects, accounts, openVoucher } = useApp();
  const regime = useRegime();
  const [q, setQ] = useState("");
  const [open, setOpen] = useState(false);
  const [at, setAt] = useState(0);
  const [found, setFound] = useState<{ q: string; rows: VoucherRow[] }>({ q: "", rows: [] });
  const box = useRef<HTMLDivElement>(null);
  useDismiss(open, () => setOpen(false), box);
  const cats = useMemo(() => reportCatalog(regime), [regime]);
  const word = q.trim();
  useEffect(() => {
    if (word.length < 2) return;
    let live = true;
    const t = setTimeout(() => { api.page<VoucherRow>("/vouchers", { types: TYPES, q: word, limit: 5, offset: 0 }).then((r) => { if (live) setFound({ q: word, rows: r.rows.slice(0, 5) }); }, () => { if (live) setFound({ q: word, rows: [] }); }); }, 250);
    return () => { live = false; clearTimeout(t); };
  }, [word]);
  const groups: (HitGroup & { rows?: VoucherRow[] })[] = useMemo(() => quickHits(q, modules, cats, objects ?? [], accounts ?? []), [q, modules, cats, objects, accounts]);
  const vouchers = found.q === word ? found.rows : [];
  const flat: { hit?: Hit; v?: VoucherRow }[] = groups.flatMap((g) => [...g.hits.map((hit) => ({ hit })), ...(g.name === "Chứng từ" ? vouchers.map((v) => ({ v })) : [])]);
  const close = () => { setOpen(false); setQ(""); setAt(0); inputRef.current?.blur(); };
  const run = (x?: { hit?: Hit; v?: VoucherRow }) => {
    if (!x) return;
    if (x.v) openVoucher({ type: x.v.voucher_type, id: x.v.id });
    else if (x.hit!.act === "vouchers") onVouchers(word);
    else if (x.hit!.act === "module") onModule(x.hit!.module!);
    else { if (x.hit!.report) recordReport(x.hit!.report); location.hash = x.hit!.hash!; }
    close();
  };
  const key = (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.key === "Escape") { e.preventDefault(); if (q) { setQ(""); setAt(0); } else inputRef.current?.blur(); setOpen(false); return; }
    if (!word) return;
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault(); setOpen(true);
      const n = Math.max(0, Math.min(flat.length - 1, at + (e.key === "ArrowDown" ? 1 : -1)));
      setAt(n);
      box.current?.querySelectorAll<HTMLElement>("[role=option]")[n]?.scrollIntoView?.({ block: "nearest" });
    } else if (e.key === "Enter") { e.preventDefault(); if (e.ctrlKey) run({ hit: { key: "v", label: "", hint: "", act: "vouchers" } }); else run(flat[at]); }
  };
  let i = -1;
  const row = (x: { hit?: Hit; v?: VoucherRow }) => {
    i++;
    const n = i, on = n === at;
    return (
      <button key={x.v ? "vc-" + x.v.id : x.hit!.key} id={`qf-${n}`} type="button" role="option" aria-selected={on} tabIndex={-1} className={on ? "on" : ""} onMouseMove={() => { if (at !== n) setAt(n); }} onMouseDown={(e) => e.preventDefault()} onClick={() => run(x)}>
        <span className="qlabel">{x.v ? <><b>{x.v.voucher_no}</b> {x.v.memo}</> : x.hit!.label}</span>
        <span className="qhint">{x.v ? `${VOUCHER_TYPES[x.v.voucher_type]?.name ?? x.v.voucher_type} · ${dmy(x.v.posting_date)} · ${money(x.v.total)}` : x.hit!.hint}</span>
      </button>
    );
  };
  return (
    <div className="topsearch" ref={box}>
      <Icon name="search" size={16} />
      <input ref={inputRef} value={q} role="combobox" aria-expanded={open && !!word} aria-controls="qf-list" aria-activedescendant={open && word ? `qf-${at}` : undefined} autoComplete="off"
        aria-label="Tìm chứng từ, báo cáo, danh mục, thiết lập, hướng dẫn" placeholder="Tìm chứng từ, báo cáo, danh mục (Ctrl+K)"
        onChange={(e) => { setQ(e.target.value); setAt(0); setOpen(true); }} onFocus={() => { if (word) setOpen(true); }} onKeyDown={key} />
      {open && word && (
        <div className="quickfind" id="qf-list" role="listbox" aria-label="Kết quả tìm">
          {groups.map((g) => (
            <div key={g.name} role="group" aria-label={g.name}>
              <div className="qhead">{g.name}</div>
              {g.hits.map((hit) => row({ hit }))}
              {g.name === "Chứng từ" && vouchers.map((v) => row({ v }))}
            </div>
          ))}
          <div className="qfoot">↑ ↓ chọn · Enter mở · Ctrl+Enter tìm chứng từ · Esc đóng</div>
        </div>
      )}
    </div>
  );
}
