
import { getToken } from "./api";

const NAME = "vab-session";
export interface Handoff { token: string; data: string }

let chan: BroadcastChannel | null = null;
let bound = false;
let provider: (() => Handoff | null) | null = null;
let onLogout: ((data: string) => void) | null = null;
let onEnd: ((data: string) => void) | null = null;

function ch(): BroadcastChannel | null {
  if (typeof BroadcastChannel === "undefined") return null;
  if (!chan) chan = new BroadcastChannel(NAME);
  if (!bound) {
    bound = true;
    chan.addEventListener("message", (e: MessageEvent) => {
      const m = e.data as { t?: string; id?: string; data?: string; sid?: string } | null;
      if (m?.t === "ask") {
        const h = provider?.();
        if (h && (!m.data || m.data === h.data)) chan?.postMessage({ t: "give", to: m.id, token: h.token, data: h.data });
      } else if ((m?.t === "logout" || m?.t === "expired") && m.data) {
        if (m.sid && m.sid !== sidOf(getToken())) return;
        (m.t === "logout" ? onLogout : onEnd)?.(m.data);
      }
    });
  }
  return chan;
}

export function provideSession(fn: (() => Handoff | null) | null, logout: ((data: string) => void) | null, expired?: ((data: string) => void) | null) {
  provider = fn;
  onLogout = logout;
  onEnd = expired ?? null;
  ch();
}

export function askSession(ms = 500, data = ""): Promise<Handoff | null> {
  const c = ch();
  if (!c) return Promise.resolve(null);
  const id = Math.random().toString(36).slice(2);
  return new Promise((resolve) => {
    const f = (e: MessageEvent) => {
      const m = e.data as { t?: string; to?: string; token?: string; data?: string } | null;
      if (m?.t !== "give" || m.to !== id || !m.token || !m.data) return;
      c.removeEventListener("message", f);
      clearTimeout(timer);
      resolve({ token: m.token, data: m.data });
    };
    c.addEventListener("message", f);
    const timer = setTimeout(() => { c.removeEventListener("message", f); resolve(null); }, ms);
    c.postMessage({ t: "ask", id, data });
  });
}

export function askSessions(ms = 500): Promise<Handoff[]> {
  const c = ch();
  if (!c) return Promise.resolve([]);
  const id = Math.random().toString(36).slice(2);
  return new Promise((resolve) => {
    const got = new Map<string, Handoff>();
    const f = (e: MessageEvent) => {
      const m = e.data as { t?: string; to?: string; token?: string; data?: string } | null;
      if (m?.t === "give" && m.to === id && m.token && m.data && !got.has(m.data)) got.set(m.data, { token: m.token, data: m.data });
    };
    c.addEventListener("message", f);
    setTimeout(() => { c.removeEventListener("message", f); resolve([...got.values()]); }, ms);
    c.postMessage({ t: "ask", id, data: "" });
  });
}

const KEEP = "vab.keep";
export function keepSession(h: Handoff | null) {
  try { if (h) sessionStorage.setItem(KEEP, JSON.stringify(h)); else sessionStorage.removeItem(KEEP); } catch {  }
}
export function keptSession(): Handoff | null {
  try { const h = JSON.parse(sessionStorage.getItem(KEEP) || "null") as Handoff | null; return h?.token && h.data ? h : null; } catch { return null; }
}

export function announceLogout(data: string, sid: string) {
  if (!sid) return;
  try { ch()?.postMessage({ t: "logout", data, sid }); } catch {  }
}

export function announceExpired(data: string, sid: string) {
  if (!sid) return;
  try { ch()?.postMessage({ t: "expired", data, sid }); } catch {  }
}

export const sidOf = (token: string | null) => (token ? sha256(token).slice(0, 8) : "");

export function sha256(text: string): string {
  const rr = (x: number, n: number) => (x >>> n) | (x << (32 - n));
  const K: number[] = [], H: number[] = [];
  const frac = (x: number) => ((x - Math.floor(x)) * 2 ** 32) | 0;
  for (let n = 2; K.length < 64; n++) {
    let prime = true;
    for (let d = 2; d * d <= n; d++) if (n % d === 0) { prime = false; break; }
    if (!prime) continue;
    if (H.length < 8) H.push(frac(Math.sqrt(n)));
    K.push(frac(Math.cbrt(n)));
  }
  const bytes = new TextEncoder().encode(text);
  const buf = new Uint8Array((((bytes.length + 8) >> 6) + 1) << 6);
  buf.set(bytes);
  buf[bytes.length] = 0x80;
  const view = new DataView(buf.buffer);
  view.setUint32(buf.length - 8, Math.floor(bytes.length / 2 ** 29));
  view.setUint32(buf.length - 4, (bytes.length << 3) >>> 0);
  const w = new Int32Array(64);
  for (let at = 0; at < buf.length; at += 64) {
    for (let i = 0; i < 64; i++) {
      if (i < 16) { w[i] = view.getInt32(at + i * 4); continue; }
      const a = w[i - 15], b = w[i - 2];
      w[i] = w[i - 16] + (rr(a, 7) ^ rr(a, 18) ^ (a >>> 3)) + w[i - 7] + (rr(b, 17) ^ rr(b, 19) ^ (b >>> 10));
    }
    let [a, b, c, d, e, f, g, h] = H;
    for (let i = 0; i < 64; i++) {
      const t1 = (h + (rr(e, 6) ^ rr(e, 11) ^ rr(e, 25)) + ((e & f) ^ (~e & g)) + K[i] + w[i]) | 0;
      const t2 = ((rr(a, 2) ^ rr(a, 13) ^ rr(a, 22)) + ((a & b) ^ (a & c) ^ (b & c))) | 0;
      h = g; g = f; f = e; e = (d + t1) | 0; d = c; c = b; b = a; a = (t1 + t2) | 0;
    }
    [a, b, c, d, e, f, g, h].forEach((v, i) => { H[i] = (H[i] + v) | 0; });
  }
  return H.map((x) => (x >>> 0).toString(16).padStart(8, "0")).join("");
}

export const wantedData = () => (typeof location === "undefined" ? "" : new URLSearchParams(location.search).get("d") ?? "");
function searchFor(data: string): string {
  const q = new URLSearchParams(location.search);
  if (data) q.set("d", data);
  const s = q.toString();
  return s ? `?${s}` : "";
}
export function rememberData(data: string) {
  const d = wantedData();
  if (d && data && d !== data) history.replaceState(history.state, "", `${location.pathname}${searchFor(data)}${location.hash}`);
}

export const MAX_WINDOWS = 6;
const wins: Window[] = [];
const SIZE_KEY = "vab.win";
export const isChildWindow = () => typeof window !== "undefined" && window.name.startsWith("vab-win-");

export function openSeparate(hash: string, key: string, data = ""): string | null {
  for (let i = wins.length - 1; i >= 0; i--) if (wins[i].closed) wins.splice(i, 1);
  if (wins.length >= MAX_WINDOWS) return `Đang mở ${MAX_WINDOWS} cửa sổ riêng. Đóng bớt một cửa sổ rồi mở tiếp.`;
  let w = 1100, h = 800;
  try { const s = JSON.parse(localStorage.getItem(SIZE_KEY) || "null") as { w?: number; h?: number } | null; if (s?.w && s?.h) { w = s.w; h = s.h; } } catch {  }
  const name = `vab-win-${`${data ? `${data}-` : ""}${key}`.replace(/[^A-Za-z0-9_-]/g, "_")}`;
  const win = window.open(`${location.pathname}${searchFor(data)}${hash}`, name, `popup,width=${w},height=${h}`);
  if (!win) return "Trình duyệt chặn cửa sổ bật lên. Cho phép cửa sổ bật lên với trang này rồi bấm lại.";
  wins.push(win);
  return null;
}

export function rememberWindowSize() {
  if (!isChildWindow()) return;
  window.addEventListener("beforeunload", () => {
    try { localStorage.setItem(SIZE_KEY, JSON.stringify({ w: window.outerWidth, h: window.outerHeight })); } catch {  }
  });
}

const PDF_KEY = "vab.pdfwin";
export const PDF_MIN = { w: 480, h: 600 };
const PDF_DEFAULT = { w: 900, h: 820 };

export const pdfWindowName = (data: string) => `vab-pdf-${data.replace(/[^A-Za-z0-9_-]/g, "_")}`;
export const isPdfWindow = () => typeof window !== "undefined" && window.name.startsWith("vab-pdf-");

interface Box { w: number; h: number; x?: number; y?: number }
function pdfBox(): Box {
  let s: Partial<Box> | null = null;
  try { s = JSON.parse(localStorage.getItem(PDF_KEY) || "null") as Partial<Box> | null; } catch {  }
  const n = (v: unknown) => (typeof v === "number" && Number.isFinite(v) ? Math.round(v) : undefined);
  const w = n(s?.w), h = n(s?.h), x = n(s?.x), y = n(s?.y);
  return {
    w: Math.max(PDF_MIN.w, w ?? PDF_DEFAULT.w), h: Math.max(PDF_MIN.h, h ?? PDF_DEFAULT.h),
    ...(x !== undefined && y !== undefined && x >= 0 && y >= 0 && x < (window.screen?.availWidth || 1e9) - 100 && y < (window.screen?.availHeight || 1e9) - 100 ? { x, y } : {}),
  };
}

export const pdfHash = (data: string, key: string) => `#/xem-hoa-don?${new URLSearchParams({ d: data, k: key })}`;
export function readPdfHash(h: string = location.hash): { data: string; key: string } | null {
  const [path, query = ""] = h.replace(/^#/, "").split("?");
  if (path !== "/xem-hoa-don") return null;
  const q = new URLSearchParams(query);
  return { data: q.get("d") ?? "", key: q.get("k") ?? "" };
}

export function openPdfWindow(data: string, key: string): Window | null {
  const b = pdfBox();
  const feat = `popup,width=${b.w},height=${b.h}${b.x !== undefined ? `,left=${b.x},top=${b.y}` : ""}`;
  let win: Window | null = null;
  try { win = window.open(`${location.pathname}${location.search}${pdfHash(data, key)}`, pdfWindowName(data), feat); } catch { win = null; }
  if (!win || win.closed) return null;
  try { win.focus(); } catch {  }
  return win;
}

export function rememberPdfBox(): () => void {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const save = () => {
    clearTimeout(timer);
    try { localStorage.setItem(PDF_KEY, JSON.stringify({ w: window.outerWidth, h: window.outerHeight, x: window.screenX, y: window.screenY })); } catch {  }
  };
  const later = () => { clearTimeout(timer); timer = setTimeout(save, 300); };
  window.addEventListener("resize", later);
  window.addEventListener("beforeunload", save);
  window.addEventListener("pagehide", save);
  return () => { clearTimeout(timer); window.removeEventListener("resize", later); window.removeEventListener("beforeunload", save); window.removeEventListener("pagehide", save); };
}
