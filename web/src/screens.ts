import { fold } from "./places";

export interface ScreenDef {
  id: string; label: string;
  group?: string;
  dup?: boolean;
  keys?: string;
}
const D = "Chứng từ", N = "Công nợ", S = "Sổ, báo cáo", K = "Cuối kỳ", T = "Thiết lập", B = "Báo cáo";
const F: ScreenDef = { id: "flow", label: "Quy trình" };

export const SCREENS: Record<string, ScreenDef[]> = {
  cash: [F, { id: "list", label: "Thu, chi tiền", group: D, keys: "pt pc phieu thu chi" }, { id: "book", label: "Sổ quỹ tiền mặt", group: S, keys: "s07 111" }, { id: "book7a", label: "Sổ chi tiết quỹ", group: S, keys: "s07a" }, { id: "count", label: "Kiểm kê quỹ", group: K }, { id: "fxissue", label: "Tính tỷ giá xuất quỹ", group: K, keys: "ngoai te" }],
  bank: [F, { id: "list", label: "Thu, chi tiền gửi", group: D, keys: "bc bn bao no bao co" }, { id: "book", label: "Sổ tiền gửi ngân hàng", group: S, keys: "s08 112" }, { id: "rec", label: "Đối chiếu ngân hàng", group: K, keys: "sao ke" }, { id: "transfer", label: "Chuyển tiền nội bộ", group: D }, { id: "loans", label: "Khế ước vay, cho vay", group: D, keys: "341 128 lai vay" }, { id: "forecast", label: "Dự báo dòng tiền", group: B }],
  buy: [F,
    { id: "list", label: "Chứng từ mua hàng", group: D }, { id: "inbox", label: "Hóa đơn chờ nhập", group: D, keys: "hddt xml" }, { id: "debt", label: "Công nợ phải trả", group: N, keys: "331" }, { id: "pay", label: "Trả tiền nhà cung cấp", group: N, keys: "ncc" }, { id: "reports", label: "Báo cáo", group: B },
    { id: "orders", label: "Đơn mua hàng", group: D }, { id: "contracts", label: "Hợp đồng mua", group: D }, { id: "adjust", label: "Trả lại, giảm giá", group: D, keys: "hang mua" }, { id: "invrecv", label: "Nhận hóa đơn", group: D }, { id: "transit", label: "Hàng đi đường", group: D, keys: "151" }, { id: "pcost", label: "Chi phí mua hàng", group: D },
    { id: "payinv", label: "Trả tiền theo hóa đơn", group: N }, { id: "match", label: "Đối trừ chứng từ", group: N, keys: "bu tru" }, { id: "s31", label: "Sổ chi tiết công nợ", group: N, keys: "s31" }, { id: "debtinv", label: "Công nợ theo hóa đơn", group: N, keys: "tuoi no" }, { id: "recon", label: "Đối chiếu công nợ", group: N, keys: "bien ban" },
    { id: "supplier", label: "Nhà cung cấp", dup: true }],
  sell: [F,
    { id: "list", label: "Chứng từ bán hàng", group: D }, { id: "quote", label: "Báo giá", group: D }, { id: "orders", label: "Đơn bán hàng", group: D }, { id: "debt", label: "Công nợ phải thu", group: N, keys: "131" }, { id: "collect", label: "Thu tiền khách hàng", group: N, keys: "kh" },
    { id: "contracts", label: "Hợp đồng bán", group: D }, { id: "adjust", label: "Trả lại, giảm giá", group: D, keys: "hang ban" }, { id: "deferred", label: "Doanh thu chưa thực hiện", group: D, keys: "3387" },
    { id: "collectinv", label: "Thu tiền theo hóa đơn", group: N }, { id: "match", label: "Đối trừ chứng từ", group: N, keys: "bu tru" }, { id: "s31", label: "Sổ chi tiết công nợ", group: N, keys: "s31" }, { id: "debtinv", label: "Công nợ theo hóa đơn", group: N, keys: "tuoi no" }, { id: "recon", label: "Đối chiếu công nợ", group: N, keys: "bien ban" },
    { id: "orderpl", label: "Lãi lỗ theo đơn hàng", group: B },
    { id: "customer", label: "Khách hàng", dup: true }],
  stock: [F,
    { id: "in", label: "Nhập kho", group: D, keys: "pnk" }, { id: "out", label: "Xuất kho", group: D, keys: "pxk" }, { id: "transfer", label: "Chuyển kho", group: D }, { id: "summary", label: "Tổng hợp tồn kho", group: S, keys: "nhap xuat ton s11" }, { id: "card", label: "Thẻ kho", group: S, keys: "s12" }, { id: "costing", label: "Tính giá xuất kho", group: K, keys: "gia von 632" },
    { id: "transit", label: "Hàng đang chuyển kho", group: D }, { id: "assembly", label: "Lắp ráp, tháo dỡ", group: D }, { id: "custody", label: "Hàng giữ hộ, gia công", group: D },
    { id: "s10", label: "Sổ chi tiết vật tư hàng hóa", group: S, keys: "s10" }, { id: "stockreports", label: "Báo cáo kho", group: S },
    { id: "stocktake", label: "Kiểm kê", group: K, keys: "kho" }, { id: "provision", label: "Dự phòng giảm giá", group: K, keys: "2294" },
    { id: "norms", label: "Định mức vật liệu", group: T }, { id: "reasons", label: "Loại nghiệp vụ kho", group: T },
    { id: "items", label: "Vật tư hàng hóa, kho (ở Danh mục)", dup: true }],
  costing: [{ id: "prod", label: "Giá thành sản xuất", keys: "154" }, { id: "lsx", label: "Lệnh sản xuất" }, { id: "stage", label: "Nhiều công đoạn", keys: "gia thanh" }, { id: "overhead", label: "Phân bổ chi phí chung", keys: "627" }, { id: "job", label: "Công trình, hợp đồng", keys: "gia thanh" }, { id: "s37", label: "Thẻ tính giá thành (S37)" }, { id: "asm", label: "Lắp ráp, tháo dỡ", dup: true }],
  tax: [F, { id: "input", label: "Bảng kê mua vào", keys: "gtgt 133" }, { id: "output", label: "Bảng kê bán ra", keys: "gtgt 3331" }, { id: "summary", label: "Tổng hợp, khấu trừ GTGT" }, { id: "gtgt", label: "Tờ khai 01/GTGT", keys: "to khai thue" }, { id: "cit", label: "Thuế TNDN tạm tính" }, { id: "tndn", label: "Quyết toán TNDN", keys: "03" }, { id: "returns", label: "Tờ khai đã lưu" }, { id: "edit", label: "Sửa số liệu tờ khai", keys: "sua so to khai bang ke" }],
  assets: [F, { id: "fixed", label: "Tài sản cố định", keys: "tscd 211" }, { id: "prepaid", label: "Công cụ dụng cụ, chi phí trả trước", keys: "ccdc 242" }, { id: "runs", label: "Khấu hao, phân bổ", keys: "214" }, { id: "year", label: "Bảng theo năm", keys: "khau hao" }, { id: "recon", label: "Đối chiếu sổ cái", keys: "tai san" }, { id: "count", label: "Kiểm kê tài sản" }],
  payroll: [F, { id: "attendance", label: "Chấm công" }, { id: "runs", label: "Bảng lương", keys: "334" }, { id: "advances", label: "Tạm ứng", keys: "luong" }, { id: "insurance", label: "Bảo hiểm", keys: "bhxh 338" }, { id: "pit", label: "Thuế TNCN", keys: "thu nhap ca nhan 3335" }, { id: "leaves", label: "Nghỉ dài ngày" }, { id: "employees", label: "Hồ sơ lương", keys: "nhan vien" }, { id: "params", label: "Tham số lương" }, { id: "setting", label: "Thiết lập", keys: "luong" }],
  general: [F,
    { id: "pkt", label: "Chứng từ nghiệp vụ khác", group: D, keys: "pkt" }, { id: "list", label: "Tất cả chứng từ", group: D }, { id: "journal", label: "Sổ nhật ký chung", group: S, keys: "s03a nkc" }, { id: "ledger", label: "Sổ cái", group: S, keys: "s03b" }, { id: "tb", label: "Bảng cân đối tài khoản", group: S, keys: "phat sinh s06 cdps" }, { id: "fxreval", label: "Đánh giá lại ngoại tệ", group: K, keys: "danh gia lai chenh lech ty gia ngoai te 413 515 635 usd cuoi ky" }, { id: "closing", label: "Kết chuyển, khóa sổ", group: K, keys: "911 cuoi ky" },
    { id: "recurring", label: "Chứng từ định kỳ", group: D }, { id: "advances", label: "Quyết toán tạm ứng", group: D, keys: "141" }, { id: "alloc", label: "Phân bổ chi phí", group: K }, { id: "compare", label: "Số so sánh, hồi tố", group: K }, { id: "opening", label: "Số dư ban đầu", group: T, keys: "dau ky" }],
  reports: [
    { id: "home", label: "Danh sách báo cáo" }, { id: "fs", label: "Báo cáo tài chính", group: "Báo cáo tài chính", keys: "bctc" }, { id: "b09", label: "Thuyết minh BCTC", group: "Báo cáo tài chính", keys: "b09" }, { id: "detail", label: "Sổ chi tiết tài khoản", group: S, keys: "s38" }, { id: "mgmt", label: "Báo cáo quản trị", group: "Quản trị", keys: "pnl lai lo" },
    { id: "b09a", label: "Thuyết minh giữa niên độ", group: "Báo cáo tài chính", keys: "b09a" },
    { id: "lines", label: "Chi tiết phát sinh", group: S }, { id: "books", label: "Nhật ký đặc biệt, S35, S36", group: S }, { id: "s61", label: "Sổ thuế GTGT", group: S, keys: "s61" },
    { id: "dims", label: "Theo phòng ban, công trình", group: "Quản trị" }, { id: "purchase", label: "Báo cáo mua hàng", group: "Quản trị" },
    { id: "tb", label: "Bảng cân đối tài khoản", dup: true }, { id: "journal", label: "Sổ nhật ký chung", dup: true }, { id: "ledger", label: "Sổ cái", dup: true }, { id: "cash", label: "Sổ quỹ", dup: true }, { id: "bank", label: "Sổ tiền gửi", dup: true }],
};
export const MODULE_NAME: Record<string, string> = { cash: "Tiền mặt", bank: "Tiền gửi", buy: "Mua hàng", sell: "Bán hàng", stock: "Kho", costing: "Giá thành", assets: "Tài sản", payroll: "Tiền lương", tax: "Thuế", general: "Tổng hợp", reports: "Báo cáo" };

export interface Found { id: string; label: string; hint: string; hash: string }
export function findScreens(q: string): Found[] {
  const words = fold(q).split(/\s+/).filter(Boolean);
  if (!words.length) return [];
  const all = words.join(" ");
  const out: { x: Found; rank: number }[] = [];
  for (const [mod, list] of Object.entries(SCREENS)) for (const s of list) {
    if (s.dup) continue;
    const name = fold(s.label), text = `${name} ${fold(MODULE_NAME[mod])} ${s.keys ?? ""}`;
    if (!words.every((w) => text.includes(w))) continue;
    out.push({ rank: name === all ? 0 : name.startsWith(all) ? 1 : name.includes(all) ? 2 : (s.keys ?? "").split(" ").includes(all) ? 1 : 3, x: { id: `${mod}/${s.id}`, label: s.id === "flow" ? `Quy trình ${MODULE_NAME[mod].toLowerCase()}` : s.label, hint: MODULE_NAME[mod], hash: `/${mod}/${s.id}` } });
  }
  return out.sort((a, b) => a.rank - b.rank).map((o) => o.x);
}
