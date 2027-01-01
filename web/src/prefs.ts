import { useSyncExternalStore } from "react";
import { api } from "./api";

export type PrefKey = "grid" | "period";
const LOCAL = "vab.pref.";
let mem: Partial<Record<PrefKey, unknown>> = {};
let owner = "";
const subs = new Set<() => void>();
const timers = new Map<PrefKey, ReturnType<typeof setTimeout>>();
const tell = () => subs.forEach((f) => f());
const localKey = (k: PrefKey) => `${LOCAL}${owner}.${k}`;

const parse = (s: string | null | undefined): unknown => { if (!s) return undefined; try { return JSON.parse(s) as unknown; } catch { return undefined; } };

export async function loadPrefs(user: string): Promise<void> {
  owner = user;
  mem = {};
  for (const k of ["grid", "period"] as PrefKey[]) { try { const v = parse(localStorage.getItem(localKey(k))); if (v !== undefined) mem[k] = v; } catch {  } }
  tell();
  try {
    const got = await api.get<Record<string, string>>("/me/prefs");
    if (owner !== user || !got || typeof got !== "object") return;
    for (const k of ["grid", "period"] as PrefKey[]) {
      if (timers.has(k)) continue;
      const v = parse(got[k]);
      if (v !== undefined) { mem[k] = v; keep(k); }
    }
    tell();
  } catch {  }
}
export function dropPrefs() {
  timers.forEach((t) => clearTimeout(t));
  timers.clear();
  mem = {}; owner = "";
  tell();
}
function keep(k: PrefKey) { try { localStorage.setItem(localKey(k), JSON.stringify(mem[k])); } catch {  } }

export const getPref = <T,>(k: PrefKey): T | undefined => mem[k] as T | undefined;
export function setPref(k: PrefKey, v: unknown) {
  mem[k] = v;
  keep(k);
  tell();
  if (!owner) return;
  clearTimeout(timers.get(k));
  timers.set(k, setTimeout(() => {
    timers.delete(k);
    void api.put(`/me/prefs/${k}`, { value: JSON.stringify(mem[k] ?? null) }).catch(() => undefined);
  }, 1000));
}
export function usePref<T>(k: PrefKey): T | undefined {
  return useSyncExternalStore((f) => { subs.add(f); return () => { subs.delete(f); }; }, () => getPref<T>(k));
}
