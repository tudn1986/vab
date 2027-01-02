export interface PickMiss { label: string; text: string; el: HTMLElement | null }
const misses = new Map<symbol, PickMiss>();
export function setPickMiss(k: symbol, m: PickMiss | null) { if (m) misses.set(k, m); else misses.delete(k); }
export const pickerMisses = (): PickMiss[] => [...misses.values()].filter((m) => !m.el || (m.el.isConnected && !m.el.closest(".pane[hidden]")));
export const pickerMissInfo = (): PickMiss | null => pickerMisses()[0] ?? null;
export const pickMissText = (m: PickMiss) => `${m.label ? m.label + ": mã" : "Mã"} "${m.text}" không có trong danh sách chọn. Chọn lại, hoặc xóa trắng ô.`;
export function pickerMiss(): string | null {
  const m = pickerMissInfo();
  return m ? pickMissText(m) : null;
}
const READ_POST = /^\/(auth|ai|gdt|reports)\b|^\/account-pairs\/check$|preview|query/;
export const isWrite = (method: string, path: string) => method !== "GET" && !(method === "POST" && READ_POST.test(path));
export function pickerMissBlocks(method: string, path: string): string | null {
  return isWrite(method, path) ? pickerMiss() : null;
}
