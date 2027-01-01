import { buildHash } from "./drill";
import { HELP_TOPICS } from "./help/content";
import { findPlaces, fold } from "./places";
import { findReports, reportTarget, type ReportGroup } from "./reportcat";
import { findScreens } from "./screens";

export interface Hit { key: string; label: string; hint: string; hash?: string; report?: string; act?: "vouchers" | "module"; module?: string }
export interface HitGroup { name: string; hits: Hit[] }
interface Obj { id: string; code: string; name: string; kind: string; tax_code?: string | null }

interface Acc { code: string; name: string; active?: boolean }
export function accountHits(q: string, accounts: Acc[]): Hit[] {
  const k = fold(q);
  if (k.length < 3) return [];
  const words = k.split(/\s+/);
  const no = /^\d+$/.test(k);
  return accounts.filter((a) => a.active !== false && (no ? a.code.startsWith(k) : words.every((w) => fold(a.name).includes(w) || a.code === w)))
    .sort((a, b) => a.code.length - b.code.length || a.code.localeCompare(b.code)).slice(0, 4)
    .map((a) => ({ key: "a-" + a.code, label: `${a.code} ${a.name}`, hint: "Sổ cái tài khoản", hash: `/reports/ledger?account=${encodeURIComponent(a.code)}` }));
}

export const looksLikeNo = (q: string) => /\d{3,}/.test(q);

export function quickHits(q: string, modules: { id: string; label: string }[], groups: ReportGroup[], objects: Obj[], accounts: Acc[] = []): HitGroup[] {
  const k = fold(q), raw = q.trim();
  if (!k) return [];
  const mods: Hit[] = modules.filter((m) => fold(m.label).includes(k)).map((m) => ({ key: "m-" + m.id, label: m.label, hint: "Phân hệ", act: "module", module: m.id }));
  const exact = (h: Hit) => (fold(h.label) === k ? 0 : 1);
  const screens: Hit[] = [...mods, ...findScreens(q).map((s) => ({ key: s.id, label: s.label, hint: s.hint, hash: s.hash })), ...findPlaces(q).map((p) => ({ key: p.id, label: p.label, hint: p.hint, hash: p.hash }))]
    .sort((a, b) => exact(a) - exact(b)).slice(0, 8);
  const seen = new Set(screens.map((s) => s.hash));
  const reports: Hit[] = findReports(groups, q).map(([key, l, g]) => { const t = reportTarget(key); return { key: "r-" + key, label: l, hint: g, hash: buildHash(t.mod, t.tab, t.params).replace(/^#/, ""), report: key }; }).filter((r) => !seen.has(r.hash)).slice(0, 6);
  const objs: Hit[] = k.length < 2 ? [] : objects.filter((o) => fold(o.code).includes(k) || fold(o.name).includes(k) || (!!o.tax_code && o.tax_code.includes(raw))).slice(0, 5)
    .map((o) => ({ key: "o-" + o.id, label: `${o.code} ${o.name}`, hint: o.tax_code ?? "", hash: `/catalog/${o.kind === "internal_unit" ? "internal" : o.kind}?q=${encodeURIComponent(o.code)}` }));
  const helps: Hit[] = HELP_TOPICS.filter((t) => fold(t.title).includes(k)).slice(0, 3).map((t) => ({ key: "h-" + t.id, label: t.title, hint: "Hướng dẫn", hash: `/help/${t.id}` }));
  const find: Hit = { key: "v", label: `Tìm chứng từ có "${raw}"`, hint: "Mọi loại, mọi kỳ", act: "vouchers" };
  const out: HitGroup[] = [{ name: "Màn hình", hits: screens }, { name: "Báo cáo, sổ", hits: reports }, { name: "Tài khoản", hits: accountHits(q, accounts) }, { name: "Đối tượng", hits: objs }, { name: "Hướng dẫn", hits: helps }].filter((g) => g.hits.length);
  const v = { name: "Chứng từ", hits: [find] };
  return looksLikeNo(raw) ? [v, ...out] : [...out, v];
}
