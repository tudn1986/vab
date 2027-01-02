
import { askConfirm } from "./components/Ask";
import { dateMissBlocks, focusDateMiss } from "./datemiss";
import { pickerMissBlocks } from "./pickmiss";

export class ApiError extends Error {
  constructor(public status: number, public code: string, message: string, public details?: { errors?: string[] } & Record<string, unknown>) {
    super(message);
  }
}

let token: string | null = null;
let onExpired: (() => void) | null = null;
let onToken: ((t: string | null) => void) | null = null;
export const setToken = (t: string | null) => {
  if (t !== token) scope = null;
  token = t;
  onToken?.(t);
};
export const onTokenChange = (fn: ((t: string | null) => void) | null) => (onToken = fn);
export const getToken = () => token;
export const onSessionExpired = (fn: () => void) => (onExpired = fn);

type Query = Record<string, string | number | boolean | null | undefined>;

let scope: { branch: string; only: boolean } | null = null;
export const setReportBranch = (s: { branch: string; only: boolean } | null) => (scope = s);
export const reportBranch = () => scope;
export function scoped(q?: Query): Query | undefined {
  if (!scope) return q;
  return { branch: scope.branch, branch_only: scope.only ? "1" : undefined, ...q };
}

function url(path: string, q?: Query) {
  if (!q) return path;
  const s = new URLSearchParams();
  for (const [k, v] of Object.entries(q)) if (v !== undefined && v !== null && v !== "") s.set(k, String(v));
  const t = s.toString();
  return t ? `${path}?${t}` : path;
}

interface GetWatch { pending: Set<Promise<unknown>>; failed: ApiError | null }
const watches = new Set<GetWatch>();
export function watchGets(): { done: () => Promise<ApiError | null> } {
  const w: GetWatch = { pending: new Set(), failed: null };
  watches.add(w);
  return {
    done: async () => {
      for (;;) {
        await new Promise((r) => setTimeout(r, 40));
        if (w.pending.size === 0) break;
        await Promise.allSettled([...w.pending]);
      }
      watches.delete(w);
      return w.failed;
    },
  };
}
const waiting = new Map<string, string>();
const blobIds = new WeakMap<Blob, string>();
const newKey = () => (crypto.randomUUID ? crypto.randomUUID() : `${Date.now()}-${Math.random().toString(16).slice(2)}`);
const NO_ANSWER = new Set([408, 502, 504]);
const BUSY_WAITS = [700, 1500, 3000];

function signature(path: string, body: unknown): string {
  if (!(body instanceof Blob)) return `${path}\n${JSON.stringify(body)}`;
  if (typeof File !== "undefined" && body instanceof File) return `${path}\nfile ${body.name} ${body.size} ${body.lastModified}`;
  let id = blobIds.get(body);
  if (!id) blobIds.set(body, (id = newKey()));
  return `${path}\nblob ${id}`;
}

export const WRITTEN = "vab:written";

async function call<T>(method: string, path: string, body?: unknown, q?: Query, idem?: string, quiet = false): Promise<T> {
  return (await callRes<T>(method, path, body, q, idem, quiet)).data;
}

function callRes<T>(method: string, path: string, body?: unknown, q?: Query, idem?: string, quiet = false): Promise<{ data: T; res: Response }> {
  const p = sendRes<T>(method, path, body, q, idem);
  if (method !== "GET") void p.then(() => { if (typeof window !== "undefined") window.dispatchEvent(new Event(WRITTEN)); }, () => undefined);
  else if (!quiet) for (const w of watches) {
    const t: Promise<unknown> = p.then(() => undefined, (e: unknown) => { if (!w.failed && e instanceof ApiError && (e.status === 0 || e.status >= 500)) w.failed = e; }).then(() => w.pending.delete(t));
    w.pending.add(t);
  }
  return p;
}

async function sendRes<T>(method: string, path: string, body?: unknown, q?: Query, idem?: string, extra?: Record<string, string>): Promise<{ data: T; res: Response }> {
  const preview = !!extra?.["X-VAB-Preview"];
  const miss = pickerMissBlocks(method, path);
  if (miss) throw new ApiError(0, "picker_miss", miss);
  const badDate = preview ? null : dateMissBlocks(method, path);
  if (badDate) { focusDateMiss(); throw new ApiError(0, "date_miss", badDate); }
  const headers: Record<string, string> = {};
  const raw = body instanceof Blob;
  if (body !== undefined) headers["Content-Type"] = raw ? "application/octet-stream" : "application/json";
  if (token) headers.Authorization = `Bearer ${token}`;
  const target = url("/api/v1" + path, method === "GET" ? (path.startsWith("/auth/") ? q : scoped(q)) : q);
  let sig: string | null = null;
  let key = idem;
  if (method === "POST" && !preview && !key && !path.startsWith("/auth/")) {
    sig = signature(target, body);
    key = waiting.get(sig) ?? newKey();
    waiting.set(sig, key);
  }
  if (key) headers["Idempotency-Key"] = key;
  Object.assign(headers, extra);
  const init = { method, headers, body: body === undefined ? undefined : raw ? body : JSON.stringify(body) };
  let res: Response;
  let j: { code?: string; message_vi?: string; details?: { errors?: string[]; can_confirm?: boolean } } | null = null;
  for (let attempt = 0; ; attempt++) {
    try {
      res = await fetch(target, init);
    } catch {
      throw new ApiError(0, "network", "Không kết nối được máy chủ VAB.");
    }
    j = null;
    if (!res.ok) {
      try {
        j = await res.json();
      } catch {
      }
    }
    if (!(res.status === 503 && j?.code === "database_busy" && key && attempt < BUSY_WAITS.length)) break;
    await new Promise((r) => setTimeout(r, BUSY_WAITS[attempt]));
  }
  if (sig !== null && !NO_ANSWER.has(res.status)) waiting.delete(sig);
  if (!res.ok) {
    if (res.status === 401 && token && onExpired) onExpired();
    if (j?.code === "account_missing" && j.details?.can_confirm && !preview && !extra?.["X-Vab-Confirm-Pending"]
      && (await askConfirm("Dòng chưa chọn tài khoản", j.message_vi ?? "", { ok: "Ghi vào TK chờ" }))) {
      return sendRes<T>(method, path, body, q, key, { ...extra, "X-Vab-Confirm-Pending": "1" });
    }
    throw new ApiError(res.status, j?.code ?? `http_${res.status}`, j?.message_vi ?? `Lỗi máy chủ (${res.status})`, j?.details);
  }
  const text = await res.text();
  return { data: (text ? JSON.parse(text) : null) as T, res };
}

export type MatchField = "seller" | "series" | "number";
async function fileRes(p: string, b: unknown, signal?: AbortSignal): Promise<{ blob: Blob; matched: MatchField[] }> {
  const headers: Record<string, string> = { "Content-Type": "application/json" };
  if (token) headers.Authorization = `Bearer ${token}`;
  let res: Response;
  try { res = await fetch(url("/api/v1" + p), { method: "POST", headers, body: JSON.stringify(b), signal }); }
  catch (e) {
    if (e instanceof DOMException && e.name === "AbortError") throw e;
    throw new ApiError(0, "network", "Không kết nối được máy chủ VAB.");
  }
  if (!res.ok) {
    let j: { code?: string; message_vi?: string } | null = null;
    try { j = await res.json(); } catch {  }
    if (res.status === 401 && token && onExpired) onExpired();
    throw new ApiError(res.status, j?.code ?? `http_${res.status}`, j?.message_vi ?? `Không tải được tệp (${res.status})`);
  }
  const matched = (res.headers.get("x-vab-match") ?? "").split(",").map((x) => x.trim()).filter((x): x is MatchField => x === "seller" || x === "series" || x === "number");
  return { blob: await res.blob(), matched };
}

export interface PageResult<T> { rows: T[]; total: number | null; filtered: boolean }

export const api = {
  get: <T>(p: string, q?: Query) => call<T>("GET", p, undefined, q),
  peek: <T>(p: string, q?: Query) => call<T>("GET", p, undefined, q, undefined, true),
  post: <T>(p: string, b?: unknown, idem?: string) => call<T>("POST", p, b ?? {}, undefined, idem),
  put: <T>(p: string, b?: unknown) => call<T>("PUT", p, b ?? {}),
  preview: async <T>(method: "POST" | "PUT", p: string, b?: unknown) => (await sendRes<T>(method, p, b ?? {}, undefined, undefined, { "X-VAB-Preview": "1" })).data,
  ask: async <T>(p: string, b?: unknown) => (await sendRes<T>("POST", p, b ?? {})).data,
  file: async (p: string, b: unknown, signal?: AbortSignal): Promise<Blob> => (await fileRes(p, b, signal)).blob,
  fileMatch: fileRes,
  del: <T>(p: string) => call<T>("DELETE", p),
  upload: <T>(p: string, file: Blob, q?: Query) => call<T>("POST", p, file, q),
  download: async (p: string, name: string, q?: Query, body?: unknown) => {
    const headers: Record<string, string> = {};
    if (token) headers.Authorization = `Bearer ${token}`;
    if (body !== undefined) headers["Content-Type"] = "application/json";
    const res = await fetch(url("/api/v1" + p, body === undefined ? scoped(q) : q), body === undefined ? { headers } : { method: "POST", headers, body: JSON.stringify(body) });
    if (!res.ok) {
      let msg = `Không tải được tệp (${res.status})`;
      try { const j = await res.json(); if (j?.message_vi) msg = j.message_vi; } catch {  }
      throw new ApiError(res.status, `http_${res.status}`, msg);
    }
    const href = URL.createObjectURL(await res.blob());
    const a = document.createElement("a");
    a.href = href;
    a.download = name;
    a.click();
    setTimeout(() => URL.revokeObjectURL(href), 1000);
  },
  page: async <T>(p: string, q?: Query): Promise<PageResult<T>> => {
    const { data, res } = await callRes<T[]>("GET", p, undefined, q);
    const h = res.headers.get("x-total-count");
    return { rows: data ?? [], total: h === null || h === "" ? null : Number(h), filtered: res.headers.get("x-filtered") === "1" };
  },
};

export const errText = (e: unknown) => (e instanceof Error ? e.message : String(e));
export const errLines = (e: unknown) =>
  e instanceof ApiError && e.details?.errors?.length ? `Tệp có ${e.details.errors.length} lỗi, chưa ghi gì:\n${e.details.errors.join("\n")}` : errText(e);
