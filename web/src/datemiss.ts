import { isWrite } from "./pickmiss";

export interface DateMiss { text: string; range?: string; frac?: boolean; el: HTMLInputElement | null }
const misses = new Map<symbol, DateMiss>();
export function setDateMiss(k: symbol, m: DateMiss | null) { if (m) misses.set(k, m); else misses.delete(k); }

export function dateMisses(): DateMiss[] {
  if (!misses.size || typeof document === "undefined") return [];
  const boxes = Array.from(document.querySelectorAll<HTMLElement>(".modal")).filter((b) => !b.closest(".overlay.ask") && !b.closest("[hidden]"));
  const top = boxes[boxes.length - 1];
  return [...misses.values()].filter((m) => m.el?.isConnected && !m.el.closest("[hidden]") && !(top && !top.contains(m.el)));
}
export const dateMissInfo = (): DateMiss | null => dateMisses()[0] ?? null;

export const dateMissText = (m: Pick<DateMiss, "text" | "range" | "frac">) =>
  m.frac ? `"${m.text}" có phần lẻ. VND không dùng số lẻ, gõ lại số nguyên.` : m.range ? `Ngày ${m.text} ngoài khoảng cho phép (${m.range}).` : `"${m.text}" không phải ngày hợp lệ. Gõ dd/mm/yyyy, ví dụ 15/12/2026.`;

function labelOf(el: HTMLInputElement | null): string {
  const own = el?.getAttribute("aria-label");
  if (own) return own;
  const box = el?.closest(".dateinput");
  for (let p = box?.previousElementSibling; p; p = p.previousElementSibling) if (p.tagName === "LABEL") return p.textContent?.trim() ?? "";
  return "";
}

export function dateMissFull(m: DateMiss): string {
  const l = labelOf(m.el);
  return `${l ? l + ": " : ""}${dateMissText(m)}`;
}
export function dateMiss(): string | null {
  const m = dateMissInfo();
  return m ? dateMissFull(m) : null;
}

export function focusDateMiss() {
  const el = dateMissInfo()?.el;
  if (!el) return;
  el.focus();
  el.select?.();
}

export function dateMissBlocks(method: string, path: string): string | null {
  return isWrite(method, path) && path !== "/system/shutdown" ? dateMiss() : null;
}
