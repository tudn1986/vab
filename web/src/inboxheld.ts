let ds: unknown = null;
let dirty = false;
let owner = "";
let epoch = 0;

export function clearHeld() { ds = null; dirty = false; owner = ""; epoch++; }
export function getHeld<T>(company: string): { ds: T | null; dirty: boolean } {
  if (owner !== company) { clearHeld(); owner = company; }
  return { ds: ds as T | null, dirty };
}
export const heldEpoch = () => epoch;
export const peekHeld = (): unknown => ds;
export function setHeld(at: number, d: unknown, isDirty: boolean) {
  if (at !== epoch) return;
  ds = d;
  dirty = !!d && isDirty;
}
export const heldUnsaved = (): string | null => (dirty ? "Danh sách hóa đơn chờ nhập chưa lưu ra tệp." : null);
