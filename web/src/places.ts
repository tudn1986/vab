
export interface CatalogMeta {
  id: string;
  label: string;
  group: string;
  perm: string;
  need?: number;
  importKind?: string;
  merge?: boolean;
  keys?: string;
}

const G = {
  obj: "Đối tượng", item: "Vật tư, hàng hóa, kho", acc: "Tài khoản", bank: "Ngân hàng và tiền",
  cost: "Chi phí và phân tích", org: "Tổ chức", asset: "Tài sản", other: "Khác",
} as const;
export const CATALOG_GROUPS: string[] = Object.values(G);

export const CATALOG_META: CatalogMeta[] = [
  { id: "customer", label: "Khách hàng", group: G.obj, perm: "objects", importKind: "objects", merge: true, keys: "kh khach mua" },
  { id: "supplier", label: "Nhà cung cấp", group: G.obj, perm: "objects", importKind: "objects", merge: true, keys: "ncc ban" },
  { id: "employee", label: "Nhân viên", group: G.obj, perm: "objects", importKind: "objects", merge: true, keys: "nv" },
  { id: "other", label: "Đối tượng khác", group: G.obj, perm: "objects", importKind: "objects", merge: true },
  { id: "object_group", label: "Nhóm khách hàng, nhà cung cấp", group: G.obj, perm: "objects", keys: "nhom kh ncc" },
  { id: "items", label: "Vật tư, hàng hóa, dịch vụ", group: G.item, perm: "stock", importKind: "stock-items", merge: true, keys: "vthh mat hang san pham" },
  { id: "item_group", label: "Nhóm vật tư, hàng hóa", group: G.item, perm: "objects" },
  { id: "unit", label: "Đơn vị tính", group: G.item, perm: "objects", keys: "dvt" },
  { id: "warehouses", label: "Kho", group: G.item, perm: "stock" },
  { id: "accounts", label: "Hệ thống tài khoản", group: G.acc, perm: "accounts", keys: "tk tai khoan" },
  { id: "closing_pairs", label: "Cặp kết chuyển", group: G.acc, perm: "period_closing", need: 2, keys: "ket chuyen cuoi ky 911" },
  { id: "account_pairs", label: "Cặp tài khoản Nợ, Có", group: G.acc, perm: "account_override", need: 32, keys: "quy tac cap tai khoan no co canh bao chan do ra soat dinh khoan" },
  { id: "default_accounts", label: "Tài khoản ngầm định", group: G.acc, perm: "settings", need: 4, keys: "tk ngam dinh mac dinh doanh thu chi phi" },
  { id: "banks", label: "Tài khoản ngân hàng", group: G.bank, perm: "objects", keys: "tknh so tai khoan" },
  { id: "bank", label: "Ngân hàng", group: G.bank, perm: "objects" },
  { id: "currencies", label: "Loại tiền", group: G.bank, perm: "currencies", keys: "ngoai te usd" },
  { id: "rates", label: "Tỷ giá", group: G.bank, perm: "currencies", importKind: "rates", keys: "ty gia ngoai te" },
  { id: "cashitems", label: "Mục thu, chi", group: G.bank, perm: "settings", need: 4 },
  { id: "expense_item", label: "Khoản mục chi phí", group: G.cost, perm: "objects" },
  { id: "cost_object", label: "Đối tượng tập hợp chi phí", group: G.cost, perm: "objects" },
  { id: "project", label: "Công trình, dự án", group: G.cost, perm: "objects" },
  { id: "contract", label: "Hợp đồng", group: G.cost, perm: "objects" },
  { id: "statistic", label: "Mã thống kê", group: G.cost, perm: "objects" },
  { id: "branches", label: "Chi nhánh", group: G.org, perm: "settings", need: 4, keys: "co cau to chuc" },
  { id: "department", label: "Phòng ban", group: G.org, perm: "objects" },
  { id: "employee_group", label: "Tổ, nhóm nhân viên", group: G.org, perm: "objects" },
  { id: "internal", label: "Đơn vị nội bộ", group: G.org, perm: "objects" },
  { id: "asset_category", label: "Loại tài sản cố định", group: G.asset, perm: "objects", keys: "tscd" },
  { id: "tool_category", label: "Loại công cụ dụng cụ", group: G.asset, perm: "objects", keys: "ccdc" },
  { id: "payment_term", label: "Điều khoản thanh toán", group: G.other, perm: "objects" },
  { id: "shipping_method", label: "Phương thức vận chuyển", group: G.other, perm: "objects" },
];

export const CATALOG_ALIASES: Record<string, string> = { dims: "department", lists: "unit", "": "home" };

export function catalogMeta(id: string): CatalogMeta | undefined {
  return CATALOG_META.find((e) => e.id === (CATALOG_ALIASES[id] ?? id));
}

export const fold = (s: string) => s.normalize("NFD").replace(/[\u0300-\u036f]/g, "").replace(/đ/g, "d").replace(/Đ/g, "D").toLowerCase().trim();

export function findCatalogs(q: string): CatalogMeta[] {
  const k = fold(q);
  if (!k) return [];
  return CATALOG_META.filter((e) => fold(e.label).includes(k) || fold(e.group).includes(k) || (e.keys ?? "").split(" ").some((w) => w.startsWith(k)));
}

export type LockLevel = "locked" | "dated" | "control" | "free";
export const LOCK_LABEL: Record<LockLevel, string> = {
  locked: "Khóa sau khi có chứng từ", dated: "Đổi theo mốc ngày áp dụng", control: "Đổi ngay, ảnh hưởng kiểm soát", free: "Đổi ngay",
};

export interface SettingMeta { id: string; label: string; group: string; desc: string; lock?: LockLevel; keys?: string; owner: string }

const S = { biz: "Doanh nghiệp", regime: "Chế độ và sổ sách", ctl: "Kiểm soát", users: "Người dùng và quyền", mod: "Theo phân hệ", data: "Dữ liệu" } as const;
export const SETTING_GROUPS: string[] = Object.values(S);

export const SETTING_META: SettingMeta[] = [
  { id: "company", label: "Thông tin doanh nghiệp", group: S.biz, desc: "Tên, mã số thuế, địa chỉ in trên chứng từ, sổ, báo cáo", lock: "free", owner: "Quản trị, KTT", keys: "mst ten cong ty dia chi" },
  { id: "signers", label: "Người ký, nơi lập", group: S.biz, desc: "Người lập biểu, kế toán trưởng, người đại diện, thủ quỹ, thủ kho", lock: "free", owner: "Quản trị, KTT", keys: "ky giam doc ke toan truong thu quy thu kho" },
  { id: "regime", label: "Chế độ kế toán, năm tài chính", group: S.regime, desc: "Thông tư áp dụng, tháng bắt đầu năm tài chính, ngày bắt đầu ghi sổ", lock: "locked", owner: "KTT", keys: "tt 99 200 133 nam tai chinh" },
  { id: "vat", label: "Thuế GTGT", group: S.regime, desc: "Phương pháp tính thuế, kỳ kê khai tháng hoặc quý", lock: "dated", owner: "KTT", keys: "gtgt vat ky ke khai thang quy khau tru" },
  { id: "currency", label: "Tiền tệ, tỷ giá", group: S.regime, desc: "Đồng tiền hạch toán, ngoại tệ, tỷ giá xuất quỹ", lock: "locked", owner: "KTT", keys: "ngoai te ty gia vnd usd" },
  { id: "stockcost", label: "Kho, giá vốn", group: S.regime, desc: "Cách tính giá xuất kho theo mặt hàng, tài khoản kho, giá vốn", lock: "free", owner: "KTT", keys: "gia von binh quan fifo dich danh" },
  { id: "numbering", label: "Đánh số chứng từ", group: S.regime, desc: "Mẫu số chứng từ theo loại, đặt lại theo năm, tháng", lock: "free", owner: "KTT", keys: "so chung tu" },
  { id: "review", label: "Ký duyệt mẫu biểu", group: S.regime, desc: "Điểm kế toán trưởng rà soát và ký trên mẫu biểu", lock: "free", owner: "KTT" },
  { id: "policies", label: "Quy tắc chặn, cảnh báo", group: S.ctl, desc: "Chặn hay chỉ cảnh báo khi ghi sổ; tồn quỹ âm; TK chênh lệch số dư đầu kỳ", lock: "control", owner: "KTT", keys: "kiem soat chan canh bao ton quy am 3388" },
  { id: "periods", label: "Kỳ đã khóa", group: S.ctl, desc: "Khóa, mở khóa sổ theo kỳ (ở Tổng hợp)", lock: "control", owner: "KTT", keys: "khoa so" },
  { id: "users", label: "Người dùng", group: S.users, desc: "Thêm, ngừng người dùng, đặt lại mật khẩu", lock: "free", owner: "Quản trị", keys: "mat khau" },
  { id: "roles", label: "Vai trò và quyền", group: S.users, desc: "Quyền theo chức năng của từng vai trò", lock: "free", owner: "Quản trị", keys: "phan quyen" },
  { id: "payroll", label: "Tiền lương", group: S.mod, desc: "Tham số lương (theo mốc), thiết lập bảng lương", lock: "dated", owner: "KTT", keys: "luong bhxh" },
  { id: "gdt", label: "Cổng hóa đơn điện tử", group: S.mod, desc: "Tài khoản đăng nhập Cổng thuế, nhịp tra cứu, thử lại khi bị chặn, hóa đơn đối ứng ngoài kỳ", lock: "free", owner: "KTT, quản trị", keys: "hoa don dien tu cong thue tra cuu gdt tai khoan mat khau dang nhap" },
  { id: "ai", label: "Trợ lý AI", group: S.mod, desc: "Mô hình, khóa truy cập, kỹ năng của trợ lý (ở Trợ lý AI)", lock: "free", owner: "Quản trị", keys: "ai tro ly" },
  { id: "import", label: "Nhập từ Excel", group: S.data, desc: "Nhập danh mục, số dư, chứng từ từ tệp Excel", owner: "Quản trị", keys: "excel" },
  { id: "backup", label: "Sao lưu, phục hồi, kiểm tra", group: S.data, desc: "Sao lưu tự động, sao lưu ngay, tải về, quay về bản cũ, kiểm tra sổ", owner: "Quản trị", keys: "sao luu phuc hoi toan ven" },
  { id: "audit", label: "Nhật ký truy cập", group: S.data, desc: "Ai đã làm gì, khi nào", owner: "Quản trị", keys: "nhat ky lich su" },
];

export const SETTING_ALIASES: Record<string, string> = { "": "home" };
export function settingMeta(id: string): SettingMeta | undefined {
  return SETTING_META.find((e) => e.id === (SETTING_ALIASES[id] ?? id));
}
export function findSettings(q: string): SettingMeta[] {
  const k = fold(q);
  if (!k) return [];
  return SETTING_META.filter((e) => fold(e.label).includes(k) || fold(e.desc).includes(k) || fold(e.group).includes(k) || (e.keys ?? "").split(" ").some((w) => w.startsWith(k)));
}

export interface Place { id: string; label: string; hint: string; hash: string }
export function findPlaces(q: string): Place[] {
  return [
    ...findCatalogs(q).map((e) => ({ id: "c-" + e.id, label: e.label, hint: `Danh mục, ${e.group}`, hash: `/catalog/${e.id}` })),
    ...findSettings(q).map((e) => ({ id: "s-" + e.id, label: e.label, hint: `Thiết lập, ${e.group}`, hash: `/system/${e.id}` })),
  ];
}
