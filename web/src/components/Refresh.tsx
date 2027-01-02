import { useEffect, useRef, useState } from "react";
import { navBlocked } from "../a11y";
import { WRITTEN } from "../api";
import { useApp } from "../store";
import { askConfirm } from "./Ask";
import { Icon } from "./Icons";
import { toast } from "./Toast";

const NOT_ENTRY = ".toolbar, .searchbox, .rangebar, .filterrow, .cattree, .pager, .fchips, .overlay, .modal, .stattabs";
export function isEntry(t: EventTarget | null): boolean {
  const el = t as HTMLElement | null;
  if (!el?.closest || el.closest(NOT_ENTRY)) return false;
  return !(el.getAttribute("type") === "checkbox" && el.closest("table.grid"));
}

const clock = () => new Date().toLocaleTimeString("vi-VN", { hour: "2-digit", minute: "2-digit" });

const entries = new Set<object>();

export function RefreshButton({ scope }: { scope: string }) {
  const { refresh } = useApp();
  const box = useRef<HTMLDivElement>(null);
  const me = useRef<object>({});
  const live = useRef(true);
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState("");
  useEffect(() => { const k = me.current; live.current = true; return () => { live.current = false; entries.delete(k); }; }, []);
  useEffect(() => { entries.delete(me.current); setNote(""); }, [scope]);
  useEffect(() => {
    const page = box.current?.closest(".page");
    if (!page) return;
    const input = (e: Event) => { if (isEntry(e.target)) entries.add(me.current); };
    const written = () => { entries.delete(me.current); };
    page.addEventListener("input", input, true);
    window.addEventListener(WRITTEN, written);
    return () => { page.removeEventListener("input", input, true); window.removeEventListener(WRITTEN, written); };
  }, []);

  const run = async () => {
    const blocked = navBlocked();
    if (blocked || entries.size) {
      const what = blocked ? blocked.replace(/ Rời trang.*$/, "") : entries.has(me.current) ? "Màn này có phần vừa nhập chưa cất." : "Một thẻ khác đang có phần vừa nhập chưa cất.";
      if (!(await askConfirm("Cập nhật khi chưa cất?", `${what} Cập nhật thì phần này có thể mất.`, { ok: "Cập nhật", danger: true }))) return;
    }
    setBusy(true);
    setNote("");
    const err = await refresh();
    if (!err) entries.clear();
    if (!live.current) return;
    setBusy(false);
    setNote(err ? "Chưa cập nhật được" : `Đã cập nhật ${clock()}`);
    if (err) toast(`Chưa cập nhật được số liệu: ${err}`, "err");
  };
  return (
    <div className="refresh noprint" ref={box}>
      <span className="muted small" role="status">{busy ? "Đang cập nhật…" : note}</span>
      <button type="button" className={"btn" + (busy ? " busy" : "")} disabled={busy} aria-busy={busy} onClick={() => void run()} title="Lấy lại số liệu mới nhất, giữ nguyên kỳ và bộ lọc đang chọn"><Icon name="refresh" size={15} /> Cập nhật</button>
    </div>
  );
}
