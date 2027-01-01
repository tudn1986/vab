import { useState } from "react";
import { api } from "./api";
import { DENY_COUNTER } from "./accpick";
import type { PairFinding, PairMode, PairRule } from "./pairs";
import { useLoad } from "./store";

export interface AccModes { missing: PairMode; klass: PairMode; debit: string; credit: string }
export const ACC_MODES: AccModes = { missing: "ask", klass: "warn", debit: "1381", credit: "3381" };

export function modesOf(rules: Pick<PairRule, "kind" | "mode" | "doc_type">[] | null | undefined, defaults: string | null | undefined): AccModes {
  const of = (k: string) => rules?.find((r) => r.kind === k && !r.doc_type)?.mode ?? "warn";
  let d: Record<string, unknown> = {};
  try { d = defaults ? (JSON.parse(defaults) as Record<string, unknown>) ?? {} : {}; } catch {  }
  const code = (k: string, own: string) => (typeof d[k] === "string" && (d[k] as string).trim() ? (d[k] as string).trim() : own);
  return { missing: of("account_missing") === "block" ? "block" : "ask", klass: of("account_class"), debit: code("pending_debit", ACC_MODES.debit), credit: code("pending_credit", ACC_MODES.credit) };
}

export function useAccModes(): AccModes {
  const rules = useLoad(() => api.get<PairRule[]>("/account-pairs/rules").catch(() => null), []).data;
  const def = useLoad(() => api.get<{ value: string }>("/settings/default-accounts").then((r) => r.value).catch(() => ""), []).data;
  return modesOf(rules, def);
}

export function missWarn(m: AccModes, side: "debit" | "credit", what: string): string {
  return m.missing === "block" ? `Chưa chọn ${what}. Quy tắc đang đặt mức Chặn nên chưa ghi sổ được.` : `Chưa chọn ${what}. Bỏ trống thì khi ghi sổ phải xác nhận để dòng tạm vào TK ${m[side]}, sửa lại chứng từ sau.`;
}
export const waitWarn = (m: AccModes, code: string) => (code && (code === m.debit || code === m.credit) ? `TK ${code} đang dùng làm TK chờ xử lý: chọn lại tài khoản đúng nếu dòng này còn chờ.` : "");
export const classWarn = (m: AccModes, code: string, deny: RegExp = DENY_COUNTER) => (code && m.klass !== "allow" && deny.test(code) ? `TK ${code} ít dùng ở ô này. Kiểm tra lại trước khi ghi sổ.` : "");

export const tipText = (f: PairFinding) => (f.mode === "block" ? "Bị chặn. " : "") + f.message.replace(/^Dòng \d+: (.)/, (_, c: string) => c.toUpperCase());

export function cellWarn(fs: PairFinding[], line: number, fields: string[], code: string, item = ""): string {
  const hit = fs.filter((f) => {
    if (f.mode === "allow") return false;
    if (f.field) return (f.line ?? 0) === line && fields.includes(f.field);
    if (f.line && f.line !== line) return false;
    if (f.item && item && f.item !== item) return false;
    return !!code && (f.debit === code || f.credit === code);
  });
  return [...new Set(hit.map(tipText))].join(" ");
}

export interface AccCell {
  line?: number;
  fields: string[];
  code: string;
  item?: string;
  side?: "debit" | "credit";
  what?: string;
  used?: boolean;
  deny?: RegExp;
}
export function useAccWarn() {
  const modes = useAccModes();
  const [found, setFound] = useState<PairFinding[]>([]);
  const cell = ({ line = 0, fields, code, item = "", side, what = "tài khoản", used = true, deny }: AccCell): string => {
    if (!code && side && used) return missWarn(modes, side, what);
    return (deny ? classWarn(modes, code, deny) : "") || cellWarn(found, line, fields, code, item);
  };
  const mustPick = modes.missing === "block";
  const blankHint = (side: "debit" | "credit") => (mustPick ? "Chọn TK" : `Chọn TK, hoặc tạm ${modes[side]}`);
  return { modes, found, setFound, cell, mustPick, blankHint };
}
