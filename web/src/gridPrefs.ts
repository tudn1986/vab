export interface GridView { name: string; hide: string[]; w: Record<string, number>; flt?: Record<string, string> }
export interface GridPref { hide: string[]; w: Record<string, number>; views?: GridView[] }
import { getPref, setPref } from "./prefs";

const KEY = "vab.m.grid", FILTER = "vab.m.gridfilter", MAX = 80;
type All = Record<string, GridPref>;
const old = (): All => { try { return JSON.parse(localStorage.getItem(KEY) || "{}") as All; } catch { return {}; } };
const read = (): All => getPref<All>("grid") ?? old();

export const prefKey = (user: string, titles: string[]) => `${user}|${(typeof location === "undefined" ? "" : location.hash).replace(/\?.*$/, "")}|${titles.join("~")}`;
export const loadPref = (k: string): GridPref => { const p = read()[k]; return { hide: p?.hide ?? [], w: p?.w ?? {}, ...(p?.views?.length ? { views: p.views } : {}) }; };
export function savePref(k: string, p: GridPref) {
  const all = { ...read() };
  delete all[k];
  if (p.hide.length || Object.keys(p.w).length || p.views?.length) all[k] = p;
  setPref("grid", Object.fromEntries(Object.entries(all).slice(-MAX)));
}
export const filterOn = () => { try { return localStorage.getItem(FILTER) === "1"; } catch { return false; } };
export const setFilterOn = (on: boolean) => { try { localStorage.setItem(FILTER, on ? "1" : "0"); } catch {  } };
