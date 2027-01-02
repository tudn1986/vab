import { SCREENS } from "../screens";
import { CATALOG_META, SETTING_META } from "../places";
import { ACTIONS, effectiveGrant, FUNCTIONS } from "../modules/Admin";
import type { Me } from "../types";

const VOUCHER = "cash_receipt cash_payment bank_credit bank_debit general_journal";
const DEBT = new Set("debt payinv collectinv match s31 debtinv recon".split(" "));
const NEED: Record<string, string> = {
  "dashboard/": "*",
  "cash/list": "cash_receipt cash_payment", "cash/book": "cash_books", "cash/book7a": "reports", "cash/count": "cash_books", "cash/fxissue": "period_closing",
  "bank/list": "bank_credit bank_debit", "bank/book": "cash_books", "bank/rec": "cash_books", "bank/transfer": "cash_payment bank_debit", "bank/loans": "bank_credit", "bank/forecast": "cash_books",
  "buy/contracts": "purchase", "buy/pay": "cash_payment bank_debit", "buy/reports": "reports", "buy/supplier": "objects",
  "sell/contracts": "sale", "sell/collect": "cash_receipt bank_credit", "sell/deferred": "depreciation", "sell/customer": "objects",
  "stock/costing": "stock_costing", "costing/lsx": "stock", "costing/asm": "stock", "costing/job": "reports",
  "tax/input": "tax_reports", "tax/output": "tax_reports", "tax/summary": "tax_reports", "tax/gtgt": "tax_reports", "tax/returns": "tax_returns",
  "assets/runs": "depreciation", "payroll/attendance": "attendance", "payroll/leaves": "attendance", "payroll/employees": "employees", "payroll/pit": "pit_reports",
  "general/pkt": "general_journal", "general/list": VOUCHER, "general/closing": "period_closing", "general/fxreval": "fx_revaluation", "general/recurring": "general_journal", "general/advances": "general_journal", "general/alloc": "general_journal",
  "general/compare": "financial_statements", "general/opening": "opening_balance",
  "reports/fs": "financial_statements", "reports/b09": "financial_statements", "reports/b09a": "financial_statements", "reports/s61": "tax_reports", "reports/cash": "cash_books", "reports/bank": "cash_books",
  "reports/home": "reports financial_statements cash_books debt_reports tax_reports",
  "catalog/home": "*", "catalog/accounts": "*", "catalog/closing_pairs": "period_closing", "catalog/account_pairs": "accounts", "catalog/default_accounts": "settings", "catalog/currencies": "currencies", "catalog/rates": "currencies", "catalog/cashitems": "*", "catalog/branches": "*",
  "system/home": "*", "system/company": "*", "system/signers": "settings", "system/regime": "*", "system/vat": "settings", "system/currency": "*", "system/stockcost": "stock", "system/numbering": "number_rules", "system/review": "reports", "system/policies": "settings", "system/periods": "*",
  "system/users": "users", "system/roles": "roles", "system/payroll": "payroll", "system/gdt": "settings", "system/ai": "admin", "system/import": "*", "system/backup": "admin", "system/audit": "audit_log", "system/password": "*",
  "ai/drafts": "ai_assistant", "ai/skills": "ai_skills", "ai/plugins": "ai_skills", "ai/memory": "ai_assistant", "ai/logs": "ai_assistant", "ai/settings": "admin",
};
const BY_MODULE: Record<string, string> = { buy: "trade", sell: "trade", stock: "stock", costing: "period_closing", tax: "period_closing", assets: "assets", payroll: "payroll", general: "reports", reports: "reports", catalog: "objects" };

export function needOf(mod: string, id: string): string[] {
  const n = NEED[`${mod}/${id}`];
  if (n) return n.split(" ");
  if (id === "flow" || mod === "help") return ["*"];
  if ((mod === "buy" || mod === "sell") && DEBT.has(id)) return ["debt_reports"];
  return [BY_MODULE[mod] ?? "*"];
}

type Who = Pick<Me, "is_admin"> & { grants?: Me["grants"] };
const maps = new WeakMap<object, Record<string, number>>();
export function rights(me: Who, fn: string): number {
  if (me.is_admin || !me.grants) return 0xffff;
  let m = maps.get(me.grants);
  if (!m) { m = Object.fromEntries(me.grants.map((g) => [g.function, g.actions])); maps.set(me.grants, m); }
  return effectiveGrant(m, fn);
}
export const can = (me: Who, fn: string, bit = 1) => (rights(me, fn) & bit) !== 0;
export function canView(me: Who, mod: string, id: string): boolean {
  return needOf(mod, id).some((f) => f === "*" || (f === "admin" ? me.is_admin || !me.grants : can(me, f)));
}

const FN: Record<string, string> = { ...Object.fromEntries(FUNCTIONS), admin: "Quản trị dữ liệu" };
export function lockText(mod: string, id: string, bit = 1): string {
  const act = ACTIONS.find(([b]) => b === bit)?.[1] ?? "Xem";
  const fns = needOf(mod, id).filter((f) => f !== "*");
  if (fns[0] === "admin") return "Chỉ người quản trị dữ liệu mở được màn này.";
  return `Cần quyền ${fns.map((f) => FN[f] ?? f).join(" hoặc ")}: ${act}. Người quản trị dữ liệu cấp quyền ở Thiết lập, Vai trò và quyền.`;
}
export const lockView = (me: Who, mod: string, id: string) => (canView(me, mod, id) ? "" : lockText(mod, id));
export function lockOf(me: Who, fns: string[], bit: number): string {
  if (fns.some((f) => can(me, f, bit))) return "";
  return `Cần quyền ${fns.map((f) => FN[f] ?? f).join(" hoặc ")}: ${ACTIONS.find(([b]) => b === bit)?.[1] ?? ""}.`;
}

export function screensOf(mod: string): string[] {
  if (mod === "dashboard") return [""];
  if (mod === "catalog") return CATALOG_META.map((c) => c.id);
  if (mod === "system") return SETTING_META.map((s) => s.id);
  if (mod === "ai") return ["drafts", "skills", "plugins", "memory", "logs", "settings"];
  return (SCREENS[mod] ?? []).filter((s) => s.id !== "flow" && !s.dup).map((s) => s.id);
}
export const canModule = (me: Who, mod: string) => { const l = screensOf(mod); return l.length === 0 || l.some((id) => canView(me, mod, id)); };
export function firstOpen(me: Who, mod: string, want: string, order: string[]): string {
  return !want || canView(me, mod, want) ? want : order.find((id) => id !== "flow" && canView(me, mod, id)) ?? want;
}
