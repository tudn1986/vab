import { useLayoutEffect, useRef, useState, type PointerEvent as RPointer } from "react";
import { Icon } from "../../components/Icons";
import type { GridToolsProps } from "../types";
import { Pop } from "./Pop";

export function GridTools({ filter, cols, toggle, reset, changed, peek, views }: GridToolsProps) {
  const off = cols.filter((c) => !c.on).length;
  const mark = useRef<HTMLSpanElement>(null);
  useLayoutEffect(() => {
    const bar = mark.current?.closest<HTMLElement>(".toolbar");
    if (!bar) return;
    const fit = () => {
      bar.classList.remove("m-tight");
      const mid = [...bar.children].filter((e) => (e as HTMLElement).offsetHeight > 0).map((e) => { const r = e.getBoundingClientRect(); return r.top + r.height / 2; });
      if (mid.length && Math.max(...mid) - Math.min(...mid) > 18) bar.classList.add("m-tight");
    };
    fit();
    if (typeof ResizeObserver === "undefined") return;
    let w = bar.clientWidth;
    const ro = new ResizeObserver(() => { if (bar.clientWidth !== w) { w = bar.clientWidth; fit(); } });
    ro.observe(bar);
    return () => ro.disconnect();
  });
  return (
    <>
      <span ref={mark} hidden />
      {peek && <button type="button" className="btn t" title="Xem nhanh chứng từ của dòng đang chọn, không rời màn (Shift+Enter)" onClick={peek}><Icon name="eye" size={13} /><span className="m-lb">Xem nhanh</span></button>}
      {filter && <button type="button" className={"btn t" + (filter.on || filter.active ? " on" : "")} aria-pressed={filter.on} title={filter.active ? "Ẩn hàng lọc và bỏ các điều kiện đang lọc" : filter.on ? "Ẩn hàng lọc dưới tiêu đề cột" : "Hiện hàng lọc dưới tiêu đề cột"} onClick={filter.flip}><Icon name="filter" size={13} /><span className="m-lb">Lọc cột</span></button>}
      {cols.length > 2 && (
        <Pop right cls={"btn t" + (off ? " on" : "")} title="Chọn cột hiện trên bảng này" button={<><Icon name="columns" size={13} /><span className="m-lb">Cột</span>{off ? ` (ẩn ${off})` : ""} <Icon name="down" size={12} /></>}>
          <h6>Cột hiện trên bảng</h6>
          {cols.map((c) => <button key={c.key} type="button" role="menuitemcheckbox" data-keep="" aria-checked={c.on} disabled={c.must} title={c.must ? "Cột bắt buộc, không ẩn được" : undefined} onClick={() => toggle(c.key)}><span className="m-tick" aria-hidden="true">{c.on ? "✓" : ""}</span>{c.title}</button>)}
          <hr />
          <button type="button" role="menuitem" disabled={!changed} onClick={reset}>Về mặc định: đủ cột, độ rộng gốc</button>
          {views && <Views {...views} />}
          <p className="m-popnote">Tệp Excel và bản in vẫn đủ cột. Kéo mép phải tiêu đề để đổi độ rộng, nhấp đúp để vừa chữ.</p>
        </Pop>
      )}
    </>
  );
}

function Views({ names, apply, save, remove }: NonNullable<GridToolsProps["views"]>) {
  const [name, setName] = useState("");
  const add = () => { if (name.trim()) { save(name.trim()); setName(""); } };
  return (
    <>
      <h6>Mẫu hiển thị</h6>
      {names.map((n) => (
        <div key={n} className="m-viewrow">
          <button type="button" role="menuitem" title={`Xem theo mẫu ${n}`} onClick={() => apply(n)}>{n}</button>
          <button type="button" className="iconbtn" data-keep="" aria-label={`Xóa mẫu ${n}`} title={`Xóa mẫu ${n}`} onClick={() => remove(n)}><Icon name="trash" size={12} /></button>
        </div>
      ))}
      <div className="m-viewrow">
        <input aria-label="Tên mẫu hiển thị" placeholder="Tên mẫu" maxLength={40} value={name} onChange={(e) => setName(e.target.value)} onKeyDown={(e) => { if (e.key === "Enter") { e.preventDefault(); e.stopPropagation(); add(); } }} />
        <button type="button" data-keep="" disabled={!name.trim()} title="Lưu cột ẩn, độ rộng cột và điều kiện lọc đang dùng thành mẫu" onClick={add}>Lưu mẫu</button>
      </div>
      <hr />
    </>
  );
}

export function Grip({ title, set }: { title: string; set: (w: number | null) => void }) {
  const from = useRef<{ x: number; w: number } | null>(null);
  const width = (el: HTMLElement) => el.closest("th")!.getBoundingClientRect().width;
  const clamp = (w: number) => Math.max(48, Math.min(900, Math.round(w)));
  const fit = (el: HTMLElement) => {
    const th = el.closest("th")!, i = th.cellIndex, tb = th.closest("table")!;
    const r = document.createRange();
    const need = [th, ...[...tb.tBodies].flatMap((b) => [...b.rows]).slice(0, 300).map((x) => x.cells[i])].filter((c) => c && c.colSpan === 1).map((c) => { r.selectNodeContents(c); return r.getBoundingClientRect().width; });
    set(clamp(Math.max(48, ...need) + 20));
  };
  const move = (e: RPointer<HTMLSpanElement>) => { if (from.current) set(clamp(from.current.w + e.clientX - from.current.x)); };
  return (
    <span className="m-grip noprint" role="separator" aria-orientation="vertical" aria-label={`Độ rộng cột ${title}`} tabIndex={-1}
      onPointerDown={(e) => { e.preventDefault(); e.stopPropagation(); from.current = { x: e.clientX, w: width(e.currentTarget) }; e.currentTarget.setPointerCapture?.(e.pointerId); }}
      onPointerMove={move} onPointerUp={() => { from.current = null; }} onPointerCancel={() => { from.current = null; }}
      onClick={(e) => e.stopPropagation()} onDoubleClick={(e) => { e.stopPropagation(); fit(e.currentTarget); }}
      onKeyDown={(e) => { if (e.key === "ArrowLeft" || e.key === "ArrowRight") { e.preventDefault(); e.stopPropagation(); set(clamp(width(e.currentTarget) + (e.key === "ArrowRight" ? 16 : -16))); } }} />
  );
}
