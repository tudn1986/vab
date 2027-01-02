import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { MODULES } from "../src/components/Shell";
import { can, canModule, canView, firstOpen, lockOf, lockText, needOf } from "../src/modern/access";
import { bigGroups } from "../src/modern/components/ReportHome";
import { rangeText } from "../src/modern/components/Range";
import { sentence } from "../src/modern/components/Report";
import { overdue } from "../src/modern/components/Dashboard";
import { groupOf, MENU, modernTabs, TAB_GROUPS } from "../src/modern/nav";
import { paletteHits, type Ctx } from "../src/modern/palette";
import { FUNCTIONS } from "../src/modules/Admin";
import { CATALOG_META, SETTING_META } from "../src/places";
import { reportCatalog } from "../src/reportcat";
import { SCREENS } from "../src/screens";
import { MODERN_DEFAULT } from "../src/skin";
// @ts-expect-error công cụ viết bằng JavaScript thuần, không có khai báo kiểu
import { lowContrast, MODERN_PAIRS, outsideSkin } from "../tools/check-ui.mjs";

const G = (o: Record<string, number>) => ({ is_admin: false, grants: Object.entries(o).map(([f, a]) => ({ function: f, actions: a })) });

describe("menu và tab của Modern", () => {
  it("menu có đủ các phân hệ của Classic, mỗi phân hệ một lần", () => {
    const ids = MENU.flatMap(([, l]) => l);
    expect([...ids].sort()).toEqual(MODULES.map((m) => m.id).sort());
    expect(new Set(ids).size).toBe(ids.length);
  });
  it("mọi trang con đều được xếp vào một nhóm; nhóm không nêu trang không có thật", () => {
    for (const [mod, list] of Object.entries(SCREENS)) {
      if (!TAB_GROUPS[mod]) continue;
      const own = TAB_GROUPS[mod].flatMap(([, x]) => x.split(" "));
      const real = [...list.map((s) => s.id), ...(mod === "reports" ? ["dnsn"] : [])];
      expect(own.filter((id) => !real.includes(id)), mod).toEqual([]);
      expect(real.filter((id) => !own.includes(id)), mod).toEqual([]);
      expect(new Set(own).size, mod).toBe(own.length);
    }
  });
  it("xếp lại không làm mất trang, trang chưa xếp nhóm đứng cuối", () => {
    const t = modernTabs("cash", [{ id: "flow", label: "Quy trình" }, { id: "la", label: "Màn mới" }, { id: "list", label: "Thu, chi" }]);
    expect(t.map((x) => x.id)).toEqual(["list", "flow", "la"]);
    expect(groupOf("cash", "book")).toBe("Sổ");
  });
  it("màn mở đầu của từng phân hệ có thật (câu 4 biên bản: Kho mở Tổng hợp tồn, Tổng hợp mở Tất cả chứng từ)", () => {
    for (const [m, t] of Object.entries(MODERN_DEFAULT)) expect(SCREENS[m].some((s) => s.id === t), `${m}/${t}`).toBe(true);
    expect(MODERN_DEFAULT.stock).toBe("summary");
    expect(MODERN_DEFAULT.general).toBe("list");
  });
});

describe("quyền xem", () => {
  it("mỗi màn cần một chức năng có thật của lõi", () => {
    const fns = new Set([...FUNCTIONS.map(([f]) => f), "*", "admin"]);
    const all: [string, string][] = [["dashboard", ""], ...Object.entries(SCREENS).flatMap(([m, l]) => l.map((s): [string, string] => [m, s.id])), ...CATALOG_META.map((c): [string, string] => ["catalog", c.id]), ...SETTING_META.map((s): [string, string] => ["system", s.id])];
    for (const [m, id] of all) for (const f of needOf(m, id)) expect(fns.has(f), `${m}/${id}: ${f}`).toBe(true);
  });
  it("quản trị, hoặc lõi cũ không trả bảng quyền: không khóa gì ở giao diện", () => {
    expect(canView({ is_admin: true, grants: [] }, "system", "backup")).toBe(true);
    expect(canView({ is_admin: false }, "general", "closing")).toBe(true);
  });
  it("thủ quỹ: vào được Tiền mặt, không vào được Mua hàng; câu khóa nói rõ quyền nào, ai cấp", () => {
    const tq = G({ cash_receipt: 1, cash_books: 1 });
    expect(canModule(tq, "cash")).toBe(true);
    expect(canModule(tq, "payroll")).toBe(false);
    expect(canView(tq, "cash", "list")).toBe(true);
    expect(canView(tq, "general", "closing")).toBe(false);
    expect(lockText("general", "closing")).toBe("Cần quyền Kết chuyển cuối kỳ: Xem. Người quản trị dữ liệu cấp quyền ở Thiết lập, Vai trò và quyền.");
    expect(firstOpen(tq, "cash", "list", ["list", "book"])).toBe("list");
    expect(firstOpen(G({ cash_books: 1 }), "cash", "list", ["list", "count", "book"])).toBe("count");
  });
  it("chức năng con theo cha khi chưa đặt riêng; nút khóa theo việc", () => {
    expect(can(G({ trade: 3 }), "purchase", 2)).toBe(true);
    expect(can(G({ trade: 3, purchase: 1 }), "purchase", 2)).toBe(false);
    expect(lockOf(G({ cash_receipt: 1 }), ["cash_receipt"], 2)).toBe("Cần quyền Thu tiền mặt: Thêm.");
    expect(lockOf(G({ cash_receipt: 3 }), ["cash_receipt"], 2)).toBe("");
  });
});

describe("ô tìm Ctrl+K", () => {
  const ctx = (me: Ctx["me"]): Ctx => ({ me, modules: MODULES, reports: reportCatalog("TT99"), objects: [{ id: "1", code: "KH01", name: "Công ty An Phát", kind: "customer", tax_code: "0101234567" }], module: "cash", tab: "list" });
  const admin = ctx({ is_admin: true, grants: [] });
  const names = (q: string, c = admin) => paletteHits(q, c).map((g) => g.name);
  it("nhóm theo thứ tự cố định; số chứng từ đưa nhóm Chứng từ lên đầu; câu lệnh đưa Thao tác nhanh lên đầu", () => {
    expect(names("kho")).toEqual(["Phân hệ và chức năng", "Chứng từ", "Báo cáo và sổ", "Danh mục", "Hướng dẫn", "Thao tác nhanh"]);
    expect(names("PC2026-00179")[0]).toBe("Chứng từ");
    expect(names("lap phieu thu")[0]).toBe("Thao tác nhanh");
  });
  it("tìm được sổ, danh mục, đối tượng theo mã số thuế, thao tác", () => {
    const all = (q: string) => paletteHits(q, admin).flatMap((g) => g.hits.map((h) => h.label));
    expect(all("so cai")).toContain("Sổ cái");
    expect(all("0101234567")).toContain("KH01 Công ty An Phát");
    expect(all("classic")).not.toContain("Chuyển sang VAB Classic");
    expect(all("xuat kho")).toContain("Lập phiếu xuất kho");
  });
  it("không gợi ý màn, thao tác mà người dùng không có quyền", () => {
    const tq = ctx(G({ cash_receipt: 1 }));
    const all = (q: string) => paletteHits(q, tq).flatMap((g) => g.hits.map((h) => h.label));
    expect(all("phieu chi")).not.toContain("Lập phiếu chi");
    expect(all("phieu thu")).not.toContain("Lập phiếu thu");
    expect(all("bang luong")).not.toContain("Bảng lương");
    expect(all("sao luu")).not.toContain("Sao lưu ngay");
  });
  it("chưa gõ: màn cùng phân hệ và thao tác nhanh, không có màn đang mở", () => {
    const g = paletteHits("", admin);
    expect(g[0].hits.map((h) => h.hash)).not.toContain("/cash/list");
    expect(g.at(-1)!.name).toBe("Thao tác nhanh");
  });
});

describe("chữ và số trên báo cáo", () => {
  it("tên báo cáo in hoa thành chữ thường, giữ chữ viết tắt, mã mẫu", () => {
    expect(sentence("SỔ CÁI")).toBe("Sổ cái");
    expect(sentence("BẢNG KÊ THUẾ GTGT ĐẦU VÀO")).toBe("Bảng kê thuế GTGT đầu vào");
    expect(sentence("SỔ CHI TIẾT TÀI KHOẢN 131")).toBe("Sổ chi tiết tài khoản 131");
    expect(sentence("Bảng cân đối tài khoản")).toBe("Bảng cân đối tài khoản");
  });
  it("khoảng ngày cùng năm chỉ ghi năm một lần", () => {
    expect(rangeText({ from: "2026-12-01", to: "2026-12-31" })).toBe("01/12 – 31/12/2026");
    expect(rangeText({ from: "2025-12-01", to: "2026-01-31" })).toBe("01/12/2025 – 31/01/2026");
    expect(rangeText({ from: "2026-12-27", to: "2026-12-27" })).toBe("27/12/2026");
  });
  it("số khách quá hạn không tính cột Chưa đến hạn", () => {
    const row = (b: number[]) => ({ object_code: "", object_name: "", buckets: b, open: 0, unapplied: 0 });
    expect(overdue({ account: "131", as_of: "", owed_side: "", labels: [], rows: [row([5, 0, 0]), row([0, 3, 4]), row([1, 0, 2])], total: row([]) })).toEqual({ n: 2, sum: 9 });
    expect(overdue(null)).toEqual({ n: 0, sum: 0 });
  });
  it("danh mục báo cáo chia đúng bốn nhóm, không mất báo cáo nào", () => {
    const all = reportCatalog("TT99"), big = bigGroups(all);
    expect(big.map(([n]) => n)).toEqual(["Báo cáo tài chính", "Sổ kế toán", "Báo cáo quản trị", "Báo cáo thuế"]);
    expect(big.flatMap(([, l]) => l.flatMap(([, x]) => x)).length).toBe(all.flatMap(([, x]) => x).length);
  });
});

describe("CSS của Modern", () => {
  it("mọi luật nằm dưới .skin-modern; bắt luật lọt ra ngoài", () => {
    expect(outsideSkin(readFileSync("src/modern/styles/modern.css", "utf8"))).toEqual([]);
    expect(outsideSkin(".skin-modern .a, .b { color: red; }")).toHaveLength(1);
  });
  it("cặp màu đạt tương phản; hạ một màu là bị bắt", () => {
    const t = readFileSync("src/modern/styles/tokens.css", "utf8");
    expect(lowContrast(t, MODERN_PAIRS)).toEqual([]);
    expect(lowContrast(t.replace("--m-text-2: #4b5b66", "--m-text-2: #a0a8ae"), MODERN_PAIRS).length).toBeGreaterThan(0);
  });
});
