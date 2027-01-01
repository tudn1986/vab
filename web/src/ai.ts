import { api } from "./api";

export interface AiStatus {
  enabled: boolean; configured: boolean; provider: string; model: string;
  can_use: boolean; can_skills: boolean; can_create_skill: boolean; can_approve: boolean; is_admin: boolean;
  monthly_token_quota: number; tokens_this_month: number; max_drafts_per_turn: number;
}
export interface AiSetting {
  enabled: boolean; provider: string; base_url: string; model: string; has_key: boolean;
  monthly_token_quota: number; max_drafts_per_turn: number; mask_pii: boolean;
  ai_role_grants: Record<string, number>; updated_at: string;
}
export interface Conversation { id: number; title: string; created_at: string; updated_at: string }
export interface AiMessage { id: number; role: "user" | "assistant" | "error"; text: string; turn_id: number | null; payload: MsgPayload; created_at: string }
export interface MsgPayload {
  files?: { id: number; name: string; sha256: string }[];
  skill?: string | null;
  question?: { question: string; choices: string[] } | null;
  previews?: number[];
  findings?: Finding[];
  suggestions?: Record<string, unknown>[];
  error?: boolean;
  tools?: string[];
}
export interface Finding { code: string; severity: string; text: string; link: string }
export interface FileMeta { id: number; conversation_id: number | null; name: string; total: number; received: number; sha256: string; complete: boolean; created_at: string }
export interface Check { code: string; ok: boolean; note: string; blocking: boolean }
export interface PreviewLine { debit: string; credit: string; amount: number; source: string; memo: string; debit_object: string; credit_object: string }
export interface PreviewVoucher { voucher_type: string; date: string; memo: string; object: string; lines: PreviewLine[]; total: number }
export interface PreviewInvoice {
  direction: string; file_label: string; file_sha256: string; part: string; series: string; number: string; date: string;
  seller: string; seller_tax_code: string; buyer: string; buyer_tax_code: string; net: number | null; vat: number | null; gross: number | null;
}
export interface Preview { kind: string; title: string; vouchers: PreviewVoucher[]; invoices: PreviewInvoice[]; checks: Check[]; file_sha: string[]; skill: string; preview_only: boolean }
export interface PreviewRow { id: number; turn_id: number; conversation_id: number; kind: string; payload: Preview; status: "open" | "drafted" | "discarded"; created_at: string }
export interface ConvDetail { id: number; messages: AiMessage[]; files: FileMeta[]; previews: PreviewRow[]; running_turn: number | null }
export interface TurnRow {
  id: number; conversation_id: number; username: string; status: "running" | "done" | "error" | "abandoned"; request: string; skill: string;
  model: string; provider: string; tokens_in: number; tokens_out: number; error: string; started_at: string; finished_at: string;
}
export interface ToolCall { seq: number; tool: string; input: unknown; ok: boolean; summary: string }
export interface DraftRow {
  id: number; preview_id: number; kind: "voucher" | "invoice"; voucher_id: string | null; einvoice_id: number | null; label: string; amount: number;
  file_sha: string; skill: string; conversation_id: number; username: string; created_at: string; voucher_status: string;
}
export interface SkillRow {
  id: number; name: string; version: string; scope: "system" | "company" | "personal"; owner_key: string; owner: string; plugin_id: number | null; plugin: string;
  status: "draft" | "testing" | "pending" | "active" | "retired"; description: string; allowed_tools: string[];
  created_by: string; created_at: string; updated_at: string; approved_by: string; approved_at: string;
}
export interface SkillDetail { skill: SkillRow; skill_md: string; files: { path: string; size: number; text: string | null }[]; warnings: string[]; errors: string[]; can_edit: boolean; can_approve: boolean }
export interface PluginRow { id: number; name: string; version: string; scope: string; status: string; description: string; readme: string; installed_by: string; installed_at: string; approved_by: string; approved_at: string; skills: number }
export interface Memory { company: string; company_updated_at: string; user: string; user_updated_at: string; can_edit_company: boolean }

export const SKILL_STATUS: Record<string, string> = { draft: "Soạn", testing: "Chạy thử", pending: "Chờ duyệt", active: "Đang dùng", retired: "Ngừng dùng" };
export const SCOPE_LABEL: Record<string, string> = { system: "Hệ thống", company: "Công ty", personal: "Cá nhân" };
export const FILE_ACCEPT = ".xlsx,.xls,.csv,.xml,.zip,.pdf";
export const CHUNK = 512 * 1024;

const K256 = (() => {
  const out: number[] = [];
  for (let n = 2; out.length < 64; n++) { let p = true; for (let d = 2; d * d <= n; d++) if (n % d === 0) { p = false; break; } if (p) out.push(n); }
  return out;
})();
const frac32 = (x: number) => Math.floor((x - Math.floor(x)) * 2 ** 32) >>> 0;
export function sha256(m: Uint8Array): ArrayBuffer {
  const k = K256.map((p) => frac32(Math.cbrt(p)));
  const h = K256.slice(0, 8).map((p) => frac32(Math.sqrt(p)));
  const b = new Uint8Array(((m.length + 72) >> 6) << 6);
  b.set(m); b[m.length] = 0x80;
  const v = new DataView(b.buffer);
  v.setUint32(b.length - 8, Math.floor(m.length / 2 ** 29)); v.setUint32(b.length - 4, (m.length << 3) >>> 0);
  const w = new Uint32Array(64), r = (x: number, n: number) => (x >>> n) | (x << (32 - n));
  for (let o = 0; o < b.length; o += 64) {
    for (let i = 0; i < 64; i++) w[i] = i < 16 ? v.getUint32(o + i * 4) : w[i - 16] + (r(w[i - 15], 7) ^ r(w[i - 15], 18) ^ (w[i - 15] >>> 3)) + w[i - 7] + (r(w[i - 2], 17) ^ r(w[i - 2], 19) ^ (w[i - 2] >>> 10));
    let [a, c, d, e, f, g, x, y] = h;
    for (let i = 0; i < 64; i++) {
      const t = (y + (r(f, 6) ^ r(f, 11) ^ r(f, 25)) + ((f & g) ^ (~f & x)) + k[i] + w[i]) | 0;
      const u = ((r(a, 2) ^ r(a, 13) ^ r(a, 22)) + ((a & c) ^ (a & d) ^ (c & d))) | 0;
      y = x; x = g; g = f; f = (e + t) | 0; e = d; d = c; c = a; a = (t + u) | 0;
    }
    [a, c, d, e, f, g, x, y].forEach((n, i) => { h[i] = (h[i] + n) >>> 0; });
  }
  const out = new DataView(new ArrayBuffer(32));
  h.forEach((n, i) => out.setUint32(i * 4, n));
  return out.buffer as ArrayBuffer;
}

export async function sha256Hex(b: Blob): Promise<string> {
  const buf = await b.arrayBuffer();
  const h = globalThis.crypto?.subtle ? await crypto.subtle.digest("SHA-256", buf) : sha256(new Uint8Array(buf));
  return [...new Uint8Array(h)].map((x) => x.toString(16).padStart(2, "0")).join("");
}

export async function uploadFile(file: File, conversationId: number | null, onProgress?: (done: number) => void): Promise<FileMeta> {
  if (file.size === 0) throw new Error(`Tệp ${file.name} rỗng.`);
  const { id } = await api.post<{ id: number }>("/ai/files", { name: file.name, total: file.size, conversation_id: conversationId });
  let meta: FileMeta | null = null;
  for (let off = 0; off < file.size; off += CHUNK) {
    meta = await api.upload<FileMeta>(`/ai/files/${id}/chunk`, file.slice(off, off + CHUNK));
    onProgress?.(Math.min(file.size, off + CHUNK));
  }
  if (!meta?.complete) throw new Error(`Tệp ${file.name} chưa gửi đủ.`);
  return meta;
}

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

export async function waitTurn(id: number, stop?: () => boolean): Promise<TurnRow> {
  for (let i = 0; i < 400; i++) {
    const t = await api.get<{ turn: TurnRow }>(`/ai/turns/${id}`);
    if (t.turn.status !== "running" || stop?.()) return t.turn;
    await sleep(1500);
  }
  throw new Error("Trợ lý trả lời quá lâu; mở lại cuộc trò chuyện sau ít phút.");
}

export const sevLabel = (s: string) => (s === "cao" ? "Cao" : s === "thap" ? "Thấp" : "Trung bình");
