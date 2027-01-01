import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api, errText } from "../api";
import { addLookup, getBridge, heldRows } from "../gdtheld";
import type { InboxRow } from "../modules/Inbox";
import { givenOf, oldPayload, readShowOnly, sameSeller, saveShowOnly, toFetch, type FormLine, type SugAnswer, type SugConfirm } from "../suggest";

export interface SuggestState {
  on: boolean; busy: boolean; answer: SugAnswer | null; error: string;
  showOnly: boolean; setShowOnly: (v: boolean) => void;
  confirm: (c: SugConfirm) => void;
  old: { total: number; ready: number; fetchable: number };
  fetchOld: () => Promise<void>;
  openFile: (f: File) => Promise<void>;
  note: string;
}

const readText = (f: Blob) => new Promise<string>((res, rej) => { const r = new FileReader(); r.onload = () => res(String(r.result ?? "")); r.onerror = () => rej(r.error); r.readAsText(f); });

export function useSuggest({ on, source, lines, onAnswer, docMode = "" }: { on: boolean; source?: InboxRow; lines: FormLine[]; onAnswer: (a: SugAnswer) => void;  docMode?: string }): SuggestState {
  const [answer, setAnswer] = useState<SugAnswer | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState("");
  const [showOnly, setShow] = useState(readShowOnly);
  const [confirmed, setConfirmed] = useState<SugConfirm[]>([]);
  const [rev, setRev] = useState(0);
  const seq = useRef(0);
  const first = useRef(true);
  const given = useMemo(() => JSON.stringify(givenOf(lines, docMode)), [lines, docMode]);
  const cb = useRef(onAnswer);
  cb.current = onAnswer;
  const active = on && !!source;

  const pool = useMemo(() => (active && source ? sameSeller(heldRows(), source) : []), [active, source, rev]); // eslint-disable-line react-hooks/exhaustive-deps
  const old = useMemo(() => ({ total: pool.length, ready: pool.filter((r) => r.detail || r.xml).length, fetchable: toFetch(pool).length }), [pool]);

  useEffect(() => {
    const bridge = getBridge();
    if (!active || !source || !bridge) return;
    const my = ++seq.current;
    setBusy(true);
    const t = setTimeout(() => {
      first.current = false;
      api.post<SugAnswer>("/gdt/suggest", { invoice: bridge.pack(source), old: oldPayload(pool, bridge.pack), confirmed, given: JSON.parse(given), show_only: showOnly })
        .then((a) => { if (my !== seq.current) return; if (!Array.isArray(a?.lines)) throw new Error("Lõi trả về gợi ý không đọc được."); setAnswer(a); setError(""); cb.current(a); }).catch((e) => { if (my === seq.current) setError(errText(e)); })
        .finally(() => { if (my === seq.current) setBusy(false); });
    }, first.current ? 0 : 250);
    return () => clearTimeout(t);
  }, [active, source, given, showOnly, confirmed, pool]);
  useEffect(() => () => { seq.current++; }, []);

  const setShowOnly = useCallback((v: boolean) => { saveShowOnly(v); setShow(v); }, []);
  const confirm = useCallback((c: SugConfirm) => setConfirmed((x) => [...x, c]), []);
  const fetchOld = async () => {
    const bridge = getBridge();
    const todo = toFetch(pool);
    if (!bridge || !todo.length) return;
    let ok = 0;
    for (const r of todo) {
      setNote(`Đang lấy hóa đơn cũ ${ok + 1}/${todo.length} từ Cổng…`);
      try { addLookup([{ ...r, detail: await bridge.detail(r, setNote) }]); ok++; } catch (e) { setNote(`Đã lấy ${ok}/${todo.length} hóa đơn. ${errText(e)}`); setRev((x) => x + 1); return; }
    }
    setNote(`Đã lấy dòng hàng của ${ok} hóa đơn cũ.`);
    setRev((x) => x + 1);
  };
  const openFile = async (f: File) => {
    const bridge = getBridge();
    if (!bridge || !source) return;
    try {
      const r = bridge.read(await readText(f));
      const mine = sameSeller(r.invoices, source);
      addLookup(r.invoices.filter((x) => x.direction === "purchase"));
      setNote(mine.length ? `Tệp ${f.name}: ${mine.length} hóa đơn cùng nhà cung cấp. Tệp chỉ dùng để tra cứu, không đổi danh sách đang mở.` : `Tệp ${f.name} không có hóa đơn nào của nhà cung cấp này.`);
      setRev((x) => x + 1);
    } catch (e) { setNote(e instanceof SyntaxError ? "Tệp không phải JSON hợp lệ." : errText(e)); }
  };
  return { on: active, busy, answer, error, showOnly, setShowOnly, confirm, old, fetchOld, openFile, note };
}
