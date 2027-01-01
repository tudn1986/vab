import { SCREENS, type ScreenDef } from "../screens";

export const MENU: [string, string[]][] = [
  ["", ["dashboard"]],
  ["Nghiệp vụ hằng ngày", ["cash", "bank", "buy", "sell", "stock"]],
  ["Theo kỳ", ["costing", "assets", "payroll", "tax"]],
  ["Sổ sách, báo cáo", ["general", "reports"]],
  ["Nền tảng", ["catalog", "system"]],
  ["Hỗ trợ", ["ai", "help"]],
];

const CT = "Chứng từ", CN = "Công nợ, đối chiếu", CK = "Cuối kỳ, kiểm kê", SO = "Sổ", BC = "Báo cáo", KB = "Khai báo", QT = "Quy trình";
export const TAB_GROUPS: Record<string, [string, string][]> = {
  cash: [[CT, "list"], [CK, "count fxissue"], [SO, "book book7a"], [QT, "flow"]],
  bank: [[CT, "list transfer"], ["Khế ước", "loans"], ["Đối chiếu", "rec"], [SO, "book"], [BC, "forecast"], [QT, "flow"]],
  buy: [[CT, "list inbox orders contracts adjust invrecv transit pcost"], [CN, "debt pay payinv match debtinv recon supplier"], [SO, "s31"], [BC, "reports"], [QT, "flow"]],
  sell: [[CT, "list quote orders contracts adjust deferred"], [CN, "debt collect collectinv match debtinv recon customer"], [SO, "s31"], [BC, "orderpl"], [QT, "flow"]],
  stock: [[CT, "in out transfer transit assembly custody"], ["Tồn kho", "summary"], [CK, "stocktake costing provision"], [SO, "card s10"], [BC, "stockreports"], [KB, "norms reasons items"], [QT, "flow"]],
  costing: [["Tính giá thành", "prod lsx stage overhead job asm"], [SO, "s37"]],
  tax: [["Bảng kê", "input output"], ["Tờ khai", "summary gtgt cit tndn returns edit"], [QT, "flow"]],
  assets: [["Thẻ tài sản", "fixed prepaid"], ["Theo kỳ", "runs count recon"], [SO, "year"], [QT, "flow"]],
  payroll: [["Người lao động", "attendance advances leaves employees"], ["Lương, bảo hiểm, thuế", "runs insurance pit"], [KB, "params setting"], [QT, "flow"]],
  general: [[CT, "list pkt recurring advances"], [CK, "fxreval closing alloc compare"], [SO, "journal ledger tb"], [KB, "opening"], [QT, "flow"]],
  reports: [["Danh sách báo cáo", "home"], ["Báo cáo tài chính", "fs b09 b09a tb"], ["Sổ kế toán", "journal ledger detail lines books cash bank dnsn"], ["Báo cáo quản trị", "mgmt dims purchase"], ["Báo cáo thuế, nghiệp vụ", "s61"]],
};

export function modernTabs<T extends { id: string; label: string; dup?: boolean }>(mod: string, tabs: T[]): (T & { group?: string })[] {
  const g = TAB_GROUPS[mod];
  if (!g) return tabs;
  const by = new Map(tabs.map((t) => [t.id, t]));
  const out: (T & { group?: string })[] = [];
  for (const [group, ids] of g) for (const id of ids.split(" ")) { const t = by.get(id); if (t) { out.push({ ...t, group }); by.delete(id); } }
  return [...out, ...by.values()];
}

export const groupOf = (mod: string, id: string) => TAB_GROUPS[mod]?.find(([, ids]) => ids.split(" ").includes(id))?.[0] ?? "";
export const screenOf = (mod: string, id: string): ScreenDef | undefined => SCREENS[mod]?.find((s) => s.id === id);
