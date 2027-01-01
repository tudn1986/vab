import type { VoucherRow } from "./types";

export type BulkMode = "post" | "unpost";
export interface BulkResult { ok: string[]; skipped: string[]; failed: { no: string; message: string }[] }

export function bulkAction(mode: BulkMode, status: string): string | null {
  if (mode === "post") return status === "draft" ? "self_post" : status === "approved" ? "post" : null;
  return status === "posted" ? "unpost" : null;
}

export function bulkOrder(mode: BulkMode, rows: VoucherRow[]): VoucherRow[] {
  const s = [...rows].sort((a, b) => a.posting_date.localeCompare(b.posting_date) || a.voucher_no.localeCompare(b.voucher_no));
  return mode === "post" ? s : s.reverse();
}

export async function runBulk(
  mode: BulkMode,
  rows: VoucherRow[],
  call: (id: string, action: string) => Promise<unknown>,
  onProgress?: (done: number, total: number) => void,
): Promise<BulkResult> {
  const out: BulkResult = { ok: [], skipped: [], failed: [] };
  const list = bulkOrder(mode, rows);
  let n = 0;
  for (const r of list) {
    const a = bulkAction(mode, r.status);
    if (!a) out.skipped.push(r.voucher_no);
    else {
      try {
        await call(r.id, a);
        out.ok.push(r.voucher_no);
      } catch (e) {
        out.failed.push({ no: r.voucher_no, message: e instanceof Error ? e.message : String(e) });
      }
    }
    onProgress?.(++n, list.length);
  }
  return out;
}

export function bulkText(mode: BulkMode, r: BulkResult): string {
  const verb = mode === "post" ? "Đã ghi sổ" : "Đã bỏ ghi";
  const parts = [`${verb} ${r.ok.length} chứng từ.`];
  if (r.skipped.length) parts.push(`Bỏ qua ${r.skipped.length} chứng từ ${mode === "post" ? "đã ghi sổ, chờ duyệt hoặc đã hủy" : "chưa ghi sổ"}.`);
  if (r.failed.length) parts.push(`${r.failed.length} chứng từ không ${mode === "post" ? "ghi sổ" : "bỏ ghi"} được:`);
  return [parts.join(" "), ...r.failed.map((f) => `${f.no}: ${f.message}`)].join("\n");
}

export interface CancelRow { id: string; no: string; date: string; active: boolean }
export async function runBulkCancel(
  rows: CancelRow[],
  call: (id: string) => Promise<unknown>,
  onProgress?: (done: number, total: number) => void,
): Promise<BulkResult> {
  const out: BulkResult = { ok: [], skipped: [], failed: [] };
  const list = [...rows].sort((a, b) => b.date.localeCompare(a.date) || b.no.localeCompare(a.no));
  let n = 0;
  for (const r of list) {
    if (!r.active) out.skipped.push(r.no);
    else {
      try {
        await call(r.id);
        out.ok.push(r.no);
      } catch (e) {
        out.failed.push({ no: r.no, message: e instanceof Error ? e.message : String(e) });
      }
    }
    onProgress?.(++n, list.length);
  }
  return out;
}

export function cancelText(r: BulkResult): string {
  const parts = [`Đã hủy ${r.ok.length} chứng từ.`];
  if (r.skipped.length) parts.push(`Bỏ qua ${r.skipped.length} chứng từ đã hủy trước đó.`);
  if (r.failed.length) parts.push(`${r.failed.length} chứng từ không hủy được:`);
  return [parts.join(" "), ...r.failed.map((f) => `${f.no}: ${f.message}`)].join("\n");
}

export async function allPages<T>(load: (page: number, size: number) => Promise<{ rows: T[]; total: number }>, size: number): Promise<T[]> {
  const out: T[] = [];
  for (let p = 0; p < 1000; p++) {
    const r = await load(p, size);
    out.push(...r.rows);
    if (r.rows.length < size || out.length >= r.total) break;
  }
  return out;
}
