import { useEffect, useMemo, useRef, useState } from "react";
import { setPickMiss } from "../pickmiss";
import { usePop } from "../pop";

export interface PickItem { value: string; code: string; name: string; hint?: string }

const fold = (s: string) => s.normalize("NFD").replace(/[\u0300-\u036f]/g, "").replace(/đ/g, "d").replace(/Đ/g, "D").toLowerCase();
const MAX = 60;
const UUID = /^[0-9a-f]{8}-?[0-9a-f]{4}-/i;
export { pickerMiss, pickerMissInfo } from "../pickmiss";

export function onlyMatch(items: PickItem[], text: string): PickItem | undefined {
  const q = fold(text.trim());
  if (!q) return undefined;
  let hit: PickItem | undefined;
  for (const i of items) {
    if (!fold(i.code).startsWith(q) && !(q.length > 1 && fold(i.name).includes(q))) continue;
    if (hit) return undefined;
    hit = i;
  }
  return hit;
}

export function Picker({ items, value, onChange, placeholder, width, autoFocus, invalid, label, warn }: {
  items: PickItem[];
  value: string;
  onChange: (v: string) => void;
  placeholder?: string;
  width?: number | string;
  autoFocus?: boolean;
  invalid?: boolean;
  label?: string;
  warn?: string;
}) {
  const cur = items.find((i) => i.value === value);
  const shown = cur?.code ?? (value && !UUID.test(value) ? value : "");
  const [text, setText] = useState(shown);
  const [open, setOpen] = useState(false);
  const [hi, setHi] = useState(0);
  const [miss, setMiss] = useState("");
  const box = useRef<HTMLDivElement>(null);
  const pop = usePop(open, box, 380, 280);
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useEffect(() => { if (!miss) setText(shown); }, [shown]);
  const key = useRef(Symbol("picker"));
  const inp = useRef<HTMLInputElement>(null);
  const quiet = useRef(!!autoFocus);
  useEffect(() => {
    if (!autoFocus) return;
    const t = setTimeout(() => { const el = inp.current; if (el && document.activeElement !== el && !el.closest("[hidden]")) { quiet.current = true; el.focus(); } }, 0);
    return () => clearTimeout(t);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  const touched = () => box.current?.dispatchEvent(new CustomEvent("vab-edit", { bubbles: true }));
  useEffect(() => {
    const k = key.current;
    setPickMiss(k, miss ? { label: label ?? "", text: miss, el: inp.current } : null);
    return () => setPickMiss(k, null);
  }, [miss, label]);

  const all = useMemo(() => {
    const q = fold(text.trim());
    return q && q !== fold(shown) ? items.filter((i) => fold(i.code).startsWith(q) || fold(i.name).includes(q)) : items;
  }, [items, text, shown]);
  const list = all.slice(0, MAX);
  const more = all.length - list.length;

  const moved = useRef(false);
  const same = fold(text.trim()) === fold(shown);
  const at = same && !moved.current ? list.findIndex((i) => i.value === value) : hi;
  useEffect(() => { if (open) box.current?.querySelector(".pickrow.hi")?.scrollIntoView?.({ block: "nearest" }); }, [at, open]);

  const pick = (i: PickItem | undefined) => {
    if (!i) return;
    if (i.value !== value) touched();
    onChange(i.value);
    setText(i.code);
    setMiss("");
    setOpen(false);
  };

  return (
    <div className={"picker" + (warn && !miss ? " warn" : "")} ref={box} style={{ width }} onBlur={(e) => {
      if (!box.current?.contains(e.relatedTarget as Node)) {
        setOpen(false);
        const t = text.trim();
        const exact = items.find((i) => i.code.toLowerCase() === t.toLowerCase());
        const one = onlyMatch(items, t);
        if (exact) { setMiss(""); if (exact.value !== value) onChange(exact.value); }
        else if (t && t === shown) setMiss("");
        else if (!t) { setMiss(""); if (value) onChange(""); }
        else if (one) { pick(one); }
        else { setMiss(t); if (value) onChange(""); }
      }
    }}>
      <input
        ref={inp}
        className={invalid || miss ? "invalid" : ""}
        value={text}
        autoFocus={autoFocus}
        placeholder={placeholder}
        aria-label={label}
        aria-invalid={miss ? true : undefined}
        title={miss ? `Không có mã "${miss}" trong danh mục. Chọn lại trong danh sách.` : warn ? `${warn}${cur ? ` (${cur.code} - ${cur.name})` : ""}` : cur ? `${cur.code} - ${cur.name}` : ""}
        aria-description={warn && !miss ? warn : undefined}
        onFocus={(e) => { e.target.select(); setHi(0); moved.current = false; if (quiet.current) { quiet.current = false; return; } setOpen(true); }}
        onClick={() => setOpen(true)}
        onChange={(e) => { setText(e.target.value); setMiss(""); setOpen(true); setHi(0); moved.current = false; }}
        onKeyDown={(e) => {
          if (e.key === "ArrowDown") { if (open) { setHi(Math.min(at + 1, list.length - 1)); moved.current = true; } else setOpen(true); e.preventDefault(); }
          else if (e.key === "ArrowUp") { setHi(Math.max(at - 1, 0)); moved.current = true; e.preventDefault(); }
          else if (e.key === "Enter" && !e.ctrlKey && open && same && !moved.current) { setOpen(false); e.preventDefault(); }
          else if (e.key === "Enter" && !e.ctrlKey && open && list[at]) { pick(list[at]); e.preventDefault(); }
          else if (e.key === "Escape" && open) { setOpen(false); e.stopPropagation(); }
        }}
      />
      {open && list.length > 0 && (
        <div className="picklist" style={pop} tabIndex={-1}>
          {warn && !miss && <div className="pickwarn">{warn}</div>}
          {list.map((i, n) => (
            <div key={i.value} className={"pickrow" + (n === at ? " hi" : "")} onMouseDown={(e) => { e.preventDefault(); pick(i); }}>
              <span className="pcode">{i.code}</span>
              <span className="pname">{i.name}</span>
              {i.hint && <span className="phint">{i.hint}</span>}
            </div>
          ))}
          {more > 0 && <div className="pickmore">Còn {more} kết quả, gõ thêm để lọc</div>}
        </div>
      )}
    </div>
  );
}
