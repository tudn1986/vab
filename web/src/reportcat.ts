import { foldVi } from "./listing";
import { DNSN_BOOKS, SET_BOOKS } from "./modules/Ledgers";
import { MGMT_VIEWS } from "./modules/MgmtReports";
import { PURCHASE_REPORTS } from "./modules/Purchase";
import { statementsFor, type Regime } from "./regime";

export type ReportItem = [string, string];
export type ReportGroup = [string, ReportItem[]];

export function reportCatalog(regime: Regime): ReportGroup[] {
  const fsLinks: ReportItem[] = statementsFor(regime).filter((s) => s.code !== "B03G").map((s) => [`fs?code=${s.code}`, s.code === "B03" ? s.label.replace(", trực tiếp", "") : s.label]);
  return [
    ["Báo cáo tài chính", [...fsLinks, ["b09", "Thuyết minh báo cáo tài chính (B09-DN)"], ["b09a", "Thuyết minh chọn lọc giữa niên độ (B09a-DN)"], ["tb", "Bảng cân đối tài khoản"]]],
    ...(regime === "TT58" ? [["Sổ kế toán doanh nghiệp siêu nhỏ (TT 58)", DNSN_BOOKS.map((k) => [`dnsn?book=${k}`, `${SET_BOOKS[k].form} ${SET_BOOKS[k].title.charAt(0)}${SET_BOOKS[k].title.slice(1).toLowerCase()}`] as ReportItem)] as ReportGroup] : []),
    ["Sổ kế toán tổng hợp", [["journal", "Sổ nhật ký chung (S03a-DN)"], ["books?book=receipts", "Sổ nhật ký thu tiền, chi tiền, mua hàng, bán hàng (S03a1-DN đến S03a4-DN)"], ["ledger", "Sổ cái (S03b-DN)"]]],
    ["Sổ kế toán chi tiết", [["detail", "Sổ chi tiết các tài khoản (S38-DN)"], ["books?book=s35", "Sổ chi tiết bán hàng (S35-DN)"], ["books?book=s36", "Sổ chi phí sản xuất, kinh doanh (S36-DN)"], ["s61", "Sổ theo dõi thuế GTGT (S61-DN)"], ["dims", "Phát sinh theo phòng ban, khoản mục, công trình"], ["lines", "Chi tiết phát sinh theo tài khoản, đối tượng, phòng ban, công trình"]]],
    ["Tiền", [["cash", "Sổ quỹ tiền mặt (S07-DN)"], ["@cash/book7a", "Sổ kế toán chi tiết quỹ tiền mặt (S07a-DN)"], ["bank", "Sổ tiền gửi ngân hàng (S08-DN)"]]],
    ["Mua hàng, bán hàng", [["@buy/debt", "Tổng hợp công nợ phải trả"], ["@sell/debt", "Tổng hợp công nợ phải thu"], ["@sell/s31", "Sổ chi tiết thanh toán với người mua (S31-DN)"], ["@buy/s31", "Sổ chi tiết thanh toán với người bán (S31-DN)"], ["@sell/debtinv", "Chi tiết công nợ phải thu theo hóa đơn"], ["@buy/debtinv", "Chi tiết công nợ phải trả theo hóa đơn"], ["@sell/recon", "Biên bản đối chiếu công nợ phải thu"], ["@buy/recon", "Biên bản đối chiếu công nợ phải trả"], ["@buy/list", "Danh sách chứng từ mua hàng"], ["@sell/list", "Danh sách chứng từ bán hàng"], ...PURCHASE_REPORTS.map(([k, l]) => ["mua:" + k, l] as ReportItem)]],
    ["Kho", [["@stock/summary", "Tổng hợp tồn kho"], ["@stock/card", "Thẻ kho"], ["@stock/s10", "Sổ chi tiết vật liệu, dụng cụ, sản phẩm, hàng hóa (S10-DN)"], ["@stock/stockreports", "Sổ chi tiết nhập xuất, tồn nhiều kho, tuổi tồn, số lô"], ["@stock/costing", "Đối chiếu kho và sổ cái"]]],
    ["Tài sản, tiền lương", [["@assets/fixed", "Sổ tài sản cố định"], ["@assets/recon", "Đối chiếu tài sản với sổ cái"], ["@payroll/runs", "Bảng lương"]]],
    ["Báo cáo quản trị", MGMT_VIEWS.map(([k, l]) => ["mgmt:" + k, l] as ReportItem)],
    ["Thuế", [["@tax/input", "Bảng kê hóa đơn mua vào"], ["@tax/output", "Bảng kê hóa đơn bán ra"], ["@tax/gtgt", "Tờ khai 01/GTGT"], ["@tax/tndn", "Tờ khai quyết toán 03/TNDN"]]],
  ];
}

export function reportTarget(key: string): { mod: string; tab: string; params: Record<string, string> } {
  if (key.startsWith("mgmt:")) return { mod: "reports", tab: "mgmt", params: { view: key.slice(5) } };
  if (key.startsWith("mua:")) return { mod: "reports", tab: "purchase", params: { view: key.slice(4) } };
  const [path, qs = ""] = key.split("?");
  const params = Object.fromEntries(new URLSearchParams(qs));
  if (!path.startsWith("@")) return { mod: "reports", tab: path, params };
  const [m, x] = path.slice(1).split("/");
  return { mod: m, tab: x, params };
}

export const REPORT_ALIASES: Record<string, string> = {
  s35: "books?book=s35", s36: "books?book=s36", nkdb: "books?book=receipts",
  b01: "fs?code=B01", b02: "fs?code=B02", b03: "fs?code=B03",
  s03a: "journal", s03b: "ledger", s07: "cash", s08: "bank", s38: "detail",
};

const RECENT = "vab.rrecent", COUNT = "vab.rcount";
const read = <T,>(k: string, d: T): T => { try { return (JSON.parse(localStorage.getItem(k) || "null") as T) ?? d; } catch { return d; } };

export function recordReport(key: string) {
  try {
    localStorage.setItem(RECENT, JSON.stringify([key, ...read<string[]>(RECENT, []).filter((k) => k !== key)].slice(0, 8)));
    const c = read<Record<string, number>>(COUNT, {});
    c[key] = (c[key] ?? 0) + 1;
    localStorage.setItem(COUNT, JSON.stringify(c));
  } catch {  }
}
export const recentReports = () => read<string[]>(RECENT, []);
export function frequentReports(n = 6): string[] {
  const c = read<Record<string, number>>(COUNT, {});
  return Object.entries(c).filter(([, v]) => v >= 2).sort((a, b) => b[1] - a[1]).slice(0, n).map(([k]) => k);
}

export function findReports(groups: ReportGroup[], q: string): [string, string, string][] {
  const words = foldVi(q).split(/\s+/).filter(Boolean);
  if (!words.length) return [];
  const out: [string, string, string][] = [];
  for (const [g, items] of groups) for (const [k, l] of items) { const t = foldVi(`${l} ${g} ${k}`); if (words.every((w) => t.includes(w))) out.push([k, l, g]); }
  return out;
}
