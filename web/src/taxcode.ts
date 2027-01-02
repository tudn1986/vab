
export function normalizeTaxCode(s: string): string {
  const t = s.trim().replace(/[\s.]/g, "");
  if (/^\d{13}$/.test(t)) return `${t.slice(0, 10)}-${t.slice(10)}`;
  return t;
}

export function validTaxCode(s: string): boolean {
  return /^(\d{10}|\d{12}|\d{10}-\d{3})$/.test(normalizeTaxCode(s));
}

export const TAX_CODE_HINT = "10 số, 10 số-3 số hoặc 12 số";

export function taxCodeError(s: string, opts?: { personal?: boolean; noPersonal?: boolean }): string {
  const t = normalizeTaxCode(s);
  if (!t) return "";
  if (opts?.noPersonal) return /^(\d{10}|\d{10}-\d{3})$/.test(t) ? "" : "Mã số thuế gồm 10 số, hoặc 10 số-3 số với đơn vị phụ thuộc.";
  if (validTaxCode(t)) return "";
  return opts?.personal
    ? "Mã số thuế gồm 10 số, hoặc số định danh cá nhân 12 số."
    : "Mã số thuế gồm 10 số, 10 số-3 số (đơn vị phụ thuộc) hoặc 12 số (số định danh của cá nhân, hộ kinh doanh).";
}
