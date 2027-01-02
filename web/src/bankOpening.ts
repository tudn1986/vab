
export interface BankLite { code: string; bank_name: string; number: string; gl_account: string; active: boolean }

export function banksOf(acc: string, banks: BankLite[]): BankLite[] {
  return acc ? banks.filter((b) => b.active && b.gl_account === acc) : [];
}

export function bankText(acc: string, banks: BankLite[]): string {
  return banksOf(acc, banks).map((b) => `${b.bank_name} ${b.number}`.trim()).join("; ");
}

export function missingBankAccs(present: string[], banks: BankLite[]): string[] {
  const have = new Set(present);
  const out: string[] = [];
  for (const b of banks) {
    if (!b.active || !b.gl_account || have.has(b.gl_account) || out.includes(b.gl_account)) continue;
    out.push(b.gl_account);
  }
  return out.sort();
}

export function sharedBankAccs(banks: BankLite[]): string[] {
  const n = new Map<string, number>();
  for (const b of banks) if (b.active && b.gl_account) n.set(b.gl_account, (n.get(b.gl_account) ?? 0) + 1);
  return [...n].filter(([, c]) => c > 1).map(([a]) => a).sort();
}

export function nextChildCode(parent: string, codes: string[]): string {
  const used = new Set(codes);
  for (let i = 1; i <= 9; i++) if (!used.has(parent + i)) return parent + i;
  for (let i = 10; i <= 99; i++) if (!used.has(parent + i)) return parent + i;
  return "";
}

export function bankAccName(bankName: string, number: string): string {
  return `Tiền gửi ${bankName.trim()} ${number.trim()}`.replace(/\s+/g, " ").trim();
}
