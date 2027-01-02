import { useSyncExternalStore } from "react";
import type { ModernModule } from "./modern";

export type Skin = "classic" | "modern";
export const SKIN_KEY = "vab.ui.skin";
export const SKIN_CLASS = "skin-modern";
export const SKIN_NAME: Record<Skin, string> = { classic: "VAB Classic", modern: "VAB Modern" };

export function savedSkin(): Skin {
  try {
    if (localStorage.getItem(SKIN_KEY) !== "modern") localStorage.setItem(SKIN_KEY, "modern");
  } catch {  }
  return "modern";
}

let current: Skin = "classic";
let mod: ModernModule | null = null;
const subs = new Set<() => void>();

export const skin = () => current;
export const modern = () => (current === "modern" ? mod : null);

function show(s: Skin) {
  current = s;
  if (typeof document !== "undefined") document.documentElement.classList.toggle(SKIN_CLASS, s === "modern");
  subs.forEach((f) => f());
}

const loadModern = () => import("./modern").then((m) => (mod = m.default));

export function initSkin(): Promise<void> {
  savedSkin();
  return loadModern().then(() => show("modern"), () => show("classic"));
}

export async function setSkin(s: Skin): Promise<string> {
  if (s === "modern" && !mod) {
    try { await loadModern(); } catch { return "Chưa tải được VAB Modern. Kiểm tra kết nối tới máy chủ VAB rồi chọn lại; hiện vẫn dùng VAB Classic."; }
  }
  try { localStorage.setItem(SKIN_KEY, s); } catch {  }
  if (s !== current) show(s);
  return "";
}

const subscribe = (f: () => void) => { subs.add(f); return () => { subs.delete(f); }; };
export const useSkin = (): Skin => useSyncExternalStore(subscribe, skin, () => "classic");
export const useModern = () => { useSkin(); return modern(); };

export const MODERN_DEFAULT: Record<string, string> = { cash: "list", bank: "list", buy: "list", sell: "list", stock: "summary", assets: "fixed", payroll: "runs", tax: "input", general: "list" };
