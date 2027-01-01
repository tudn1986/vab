import type { PickItem } from "./components/Picker";

export const DENY_COUNTER = /^(11|131|133|331|3331|911)/;
export type AccLevel = "suggest" | "allow" | "deny";
export function accountLevel(code: string, suggest: RegExp, deny: RegExp = DENY_COUNTER): AccLevel {
  if (deny.test(code)) return "deny";
  return suggest.test(code) ? "suggest" : "allow";
}
export function accountPick(accounts: { code: string; name: string }[], suggest: RegExp, deny: RegExp = DENY_COUNTER): PickItem[] {
  const top: PickItem[] = [];
  const rest: PickItem[] = [];
  const odd: PickItem[] = [];
  for (const a of accounts) {
    const lv = accountLevel(a.code, suggest, deny);
    if (lv === "suggest") top.push({ value: a.code, code: a.code, name: a.name });
    else if (lv === "allow") rest.push({ value: a.code, code: a.code, name: a.name, hint: "ngoài nhóm gợi ý" });
    else odd.push({ value: a.code, code: a.code, name: a.name, hint: "ít dùng, có cảnh báo" });
  }
  return [...top, ...rest, ...odd];
}

export function vatInPick(accounts: { code: string; name: string }[]): PickItem[] {
  const usable = accounts.filter((a) => !/^15[1235678]/.test(a.code));
  return accountPick(usable, /^133/, /^(11|131|33|511|911)/).map((x) => (x.hint === "ngoài nhóm gợi ý" ? { ...x, hint: "không khấu trừ" } : x));
}
