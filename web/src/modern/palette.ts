import { buildHash } from "../drill";
import { HELP_TOPICS } from "../help/content";
import { findCatalogs, findSettings, fold } from "../places";
import { accountHits, looksLikeNo } from "../quickfind";
import { findReports, frequentReports, reportTarget, type ReportGroup } from "../reportcat";
import { findScreens, SCREENS } from "../screens";
import type { Me } from "../types";
import { can, canModule, canView } from "./access";
import { groupOf, modernTabs } from "./nav";

export type Act = "module" | "vouchers" | "voucher" | "trade" | "slip" | "classic" | "backup" | "assistant";
export interface PHit { key: string; label: string; hint: string; hash?: string; act?: Act; arg?: string; report?: string }
export interface PGroup { name: string; hits: PHit[] }
export const GROUPS = ["Phân hệ và chức năng", "Chứng từ", "Báo cáo và sổ", "Danh mục", "Hướng dẫn", "Thao tác nhanh"] as const;

const DO: [string, string, Act, string, string][] = [
  ["Lập phiếu thu", "thu tien pt", "voucher", "PT", "cash_receipt"],
  ["Lập phiếu chi", "chi tien pc", "voucher", "PC", "cash_payment"],
  ["Lập thu tiền gửi", "bao co bc ngan hang", "voucher", "BC", "bank_credit"],
  ["Lập chi tiền gửi", "bao no uy nhiem chi unc bn ngan hang", "voucher", "BN", "bank_debit"],
  ["Lập chứng từ mua hàng", "mua hang hoa don dau vao", "trade", "purchase", "purchase"],
  ["Lập chứng từ bán hàng", "ban hang hoa don dau ra", "trade", "sale", "sale"],
  ["Lập chứng từ nghiệp vụ khác", "but toan pkt", "voucher", "PKT", "general_journal"],
  ["Lập phiếu nhập kho", "nhap kho nk", "slip", "receipt", "stock"],
  ["Lập phiếu xuất kho", "xuat kho xk", "slip", "issue", "stock"],
  ["Lập phiếu chuyển kho", "chuyen kho dieu chuyen", "slip", "transfer", "stock"],
  ["Mở Trợ lý AI", "tro ly ai hoi", "assistant", "", ""],
  ["Sao lưu ngay", "sao luu backup", "backup", "", "admin"],
];

interface Obj { id: string; code: string; name: string; kind: string; tax_code?: string | null }
export interface Ctx { me: Pick<Me, "is_admin" | "grants">; modules: { id: string; label: string }[]; reports: ReportGroup[]; objects: Obj[]; accounts?: { code: string; name: string; active?: boolean }[]; module: string; tab: string }

const quick = (c: Ctx, k: string): PHit[] => {
  const words = k.split(/\s+/).filter(Boolean);
  return DO.filter(([l, keys, , , fn]) => (!fn || (fn === "admin" ? c.me.is_admin : can(c.me, fn, 2))) && words.every((w) => fold(l).includes(w) || keys.split(" ").some((x) => x.startsWith(w))))
    .map(([label, , act, arg]) => ({ key: `do-${act}-${arg}`, label, hint: "", act, arg }));
};
const seen = (c: Ctx, hash: string) => { const [m, t = ""] = hash.replace(/^#?\//, "").split("?")[0].split("/"); return canView(c.me, m, t); };

export function paletteHits(q: string, c: Ctx): PGroup[] {
  const k = fold(q), raw = q.trim();
  const out = new Map<string, PHit[]>(GROUPS.map((g) => [g, []]));
  if (!k) {
    const mod = c.modules.find((m) => m.id === c.module);
    out.set(GROUPS[0], modernTabs(c.module, (SCREENS[c.module] ?? []).filter((s) => !s.dup)).filter((s) => s.id !== c.tab && canView(c.me, c.module, s.id)).slice(0, 5)
      .map((s) => ({ key: `n-${s.id}`, label: s.label, hint: `${mod?.label ?? ""}${groupOf(c.module, s.id) ? `, ${groupOf(c.module, s.id)}` : ""}`, hash: `/${c.module}/${s.id}` })));
    const label = new Map(c.reports.flatMap(([, xs]) => xs));
    out.set(GROUPS[2], frequentReports(4).filter((r) => label.has(r)).map((r) => { const t = reportTarget(r); return { key: "r-" + r, label: label.get(r)!, hint: "Hay dùng", hash: buildHash(t.mod, t.tab, t.params).replace(/^#/, ""), report: r }; }).filter((h) => seen(c, h.hash!)));
    out.set(GROUPS[5], quick(c, "").slice(0, 7));
  } else {
    const mods: PHit[] = c.modules.filter((m) => fold(m.label).includes(k) && canModule(c.me, m.id)).map((m) => ({ key: "m-" + m.id, label: m.label, hint: "Phân hệ", act: "module", arg: m.id }));
    const screens: PHit[] = findScreens(q).filter((s) => seen(c, s.hash)).map((s) => { const [m, t] = s.hash.slice(1).split("/"); return { key: s.id, label: s.label, hint: `${s.hint}${groupOf(m, t) ? `, ${groupOf(m, t)}` : ""}`, hash: s.hash }; });
    const sets: PHit[] = findSettings(q).map((e) => ({ key: "s-" + e.id, label: e.label, hint: `Thiết lập, ${e.group}`, hash: `/system/${e.id}` })).filter((h) => seen(c, h.hash!));
    const exact = (h: PHit) => (fold(h.label) === k ? 0 : 1);
    const top = [...mods, ...screens, ...sets].sort((a, b) => exact(a) - exact(b)).slice(0, 7);
    out.set(GROUPS[0], top);
    out.set(GROUPS[1], [{ key: "v", label: `Tìm chứng từ có "${raw}"`, hint: "Mọi loại, mọi kỳ", act: "vouchers" }]);
    const had = new Set(top.map((h) => h.hash));
    const books: PHit[] = findReports(c.reports, q).map(([key, l, g]) => { const t = reportTarget(key); return { key: "r-" + key, label: l, hint: g, hash: buildHash(t.mod, t.tab, t.params).replace(/^#/, ""), report: key }; }).filter((h) => !had.has(h.hash) && seen(c, h.hash)).slice(0, 6);
    out.set(GROUPS[2], [...(canView(c.me, "reports", "ledger") ? accountHits(q, c.accounts ?? []) : []), ...books]);
    const cats: PHit[] = findCatalogs(q).map((e) => ({ key: "c-" + e.id, label: e.label, hint: `Danh mục, ${e.group}`, hash: `/catalog/${e.id}` })).filter((h) => seen(c, h.hash!)).slice(0, 4);
    const objs: PHit[] = k.length < 2 || !can(c.me, "objects") ? [] : c.objects.filter((o) => fold(o.code).includes(k) || fold(o.name).includes(k) || (!!o.tax_code && o.tax_code.includes(raw))).slice(0, 5)
      .map((o) => ({ key: "o-" + o.id, label: `${o.code} ${o.name}`, hint: o.tax_code ? `MST ${o.tax_code}` : "Đối tượng", hash: `/catalog/${o.kind === "internal_unit" ? "internal" : o.kind}?q=${encodeURIComponent(o.code)}` }));
    out.set(GROUPS[3], [...cats, ...objs]);
    out.set(GROUPS[4], HELP_TOPICS.filter((t) => fold(t.title).includes(k)).slice(0, 3).map((t) => ({ key: "h-" + t.id, label: t.title, hint: "Hướng dẫn", hash: `/help/${t.id}` })));
    out.set(GROUPS[5], quick(c, k).slice(0, 6));
  }
  const l = GROUPS.map((name) => ({ name, hits: out.get(name)! })).filter((g) => g.hits.length);
  if (k && looksLikeNo(raw)) l.sort((a, b) => Number(b.name === "Chứng từ") - Number(a.name === "Chứng từ"));
  else if (k && k.startsWith("lap ")) l.sort((a, b) => Number(b.name === "Thao tác nhanh") - Number(a.name === "Thao tác nhanh"));
  return l;
}
