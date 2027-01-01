import { describe, expect, it } from "vitest";
import { readFileSync } from "node:fs";
import { normalizeTaxCode, taxCodeError, validTaxCode } from "../src/taxcode";
import { ITEM_FIELDS, OBJECT_FIELDS, COMPANY_FIELDS, checkExt, shownFields, checkTaxCode } from "../src/modules/CatalogMore";
import { mergeSigners } from "../src/modules/Ledgers";
import { printUnitOf } from "../src/modules/Books";
import { cashSlipHtml, stockSlipHtml } from "../src/print";
import { buildDependent } from "../src/modules/PayrollMore";

describe("SX-01 hộp thoại không cao quá màn hình", () => {
  const css = readFileSync("src/styles.css", "utf8");
  it("hộp giới hạn chiều cao, thân hộp cuộn, đầu và chân không co", () => {
    expect(css).toMatch(/\.modal \{[^}]*max-height: calc\(100vh - 32px\)/);
    expect(css).toMatch(/\.modalbody \{[^}]*overflow: auto/);
    expect(css).toMatch(/\.modalbody \{[^}]*min-height: 0/);
    expect(css).toMatch(/\.modalhead, \.modalfoot \{ flex: none; \}/);
  });
});

describe("SX-02 mã số thuế theo quy tắc của lõi", () => {
  it.each(["0101234567", "0101234567-001", "001234567890"])("nhận %s", (s) => expect(validTaxCode(s)).toBe(true));
  it.each(["010123456", "01012345678", "0101234567-01", "ABC1234567", "0101234567001X"])("từ chối %s", (s) => expect(validTaxCode(s)).toBe(false));
  it("13 số viết liền tự thêm gạch nối; bỏ dấu cách, dấu chấm", () => {
    expect(normalizeTaxCode("0101234567001")).toBe("0101234567-001");
    expect(normalizeTaxCode(" 0101.234.567 ")).toBe("0101234567");
    expect(taxCodeError("0101234567001")).toBe("");
  });
  it("hộ kinh doanh dùng số định danh 12 số lưu được ở đối tượng và thông tin doanh nghiệp", () => {
    expect(taxCodeError("001234567890")).toBe("");
    expect(checkTaxCode("001234567890")).toBe("");
    expect(checkTaxCode("12345")).not.toBe("");
  });
  it("người phụ thuộc nhận số định danh 12 số", () => {
    const b = buildDependent({ name: "Con A", relation: "Con", birth: "2015-01-01", tax: "001234567890", idNo: "", from: "2026-01", to: "" });
    expect(typeof b).toBe("object");
    expect(typeof buildDependent({ name: "Con A", relation: "Con", birth: "", tax: "12345", idNo: "", from: "2026-01", to: "" })).toBe("string");
  });
});

describe("SX-03 ẩn ô chưa có tác dụng (Đợt D hiện lại các ô đã nối vào chứng từ)", () => {
  const hidden = ["discount_account", "return_account"];
  const wired = ["purchase_price", "sale_price", "vat_rate", "revenue_account", "default_warehouse", "min_stock", "max_stock"];
  it("mặt hàng: đủ ô, kể cả TK giảm giá, TK hàng bán trả lại (nối vào chứng từ trả lại, giảm giá ngày 27/12)", () => {
    const keys = shownFields(ITEM_FIELDS).map((f) => f.key);
    for (const k of [...hidden, ...wired, "nature", "group", "conversions", "barcode"]) expect(keys).toContain(k);
  });
  it("đối tượng: Số nợ tối đa hiện lại (cảnh báo khi bán chịu), giữ Số ngày được nợ", () => {
    const keys = shownFields(OBJECT_FIELDS).map((f) => f.key);
    expect(keys).toContain("credit_limit");
    expect(keys).toContain("due_days");
  });
  it("dữ liệu cũ ở ô ẩn không chặn việc cất; ô đã hiện thì kiểm như thường", () => {
    expect(checkExt(ITEM_FIELDS, { discount_account: "abc" })).toBe("");
    expect(checkExt(ITEM_FIELDS, { sale_price: "abc" })).not.toBe("");
  });
});

describe("SX-04 người ký khai một nơi", () => {
  it("Thông tin doanh nghiệp không còn nhóm Người ký", () => {
    expect(COMPANY_FIELDS.some((f) => f.group === "Người ký")).toBe(false);
  });
  it("tên cũ ở Thông tin doanh nghiệp gợi ý vào ô còn trống, không đè tên đã khai", () => {
    const r = { place: "", preparer_name: "", chief_accountant_name: "Lê KTT", director_title: "Giám đốc", director_name: "" };
    const m = mergeSigners(r, { director: "Trần GĐ", chief_accountant: "Cũ", preparer: "Ngô Lập", cashier: "Phạm Quỹ", storekeeper: "Vũ Kho" });
    expect(m.form.director_name).toBe("Trần GĐ");
    expect(m.form.chief_accountant_name).toBe("Lê KTT");
    expect(m.form.preparer_name).toBe("Ngô Lập");
    expect(m.form.cashier).toBe("Phạm Quỹ");
    expect(m.form.storekeeper).toBe("Vũ Kho");
    expect(m.filled.sort()).toEqual(["director_name", "preparer_name"]);
  });
  it("phiếu thu in tên thủ quỹ, phiếu nhập kho in tên thủ kho", () => {
    const u = printUnitOf({ name: "Công ty A", address: "HN", tax_code: "0101234567", signers: { place: "", preparer_name: "", chief_accountant_name: "Lê KTT", director_title: "", director_name: "Trần GĐ" }, cashier: "Phạm Quỹ", storekeeper: "Vũ Kho" });
    const pt = cashSlipHtml({ type: "PT", no: "PT1", date: "2026-12-22", memo: "x", person: null, lines: [{ debit: "1111", credit: "131", amount: 1000, memo: "" }] }, u);
    expect(pt).toContain("Phạm Quỹ");
    expect(pt).toContain("Lê KTT");
    const pn = stockSlipHtml({ kind: "receipt", no: "NK1", date: "2026-12-22", memo: "x", warehouse: "K1", lines: [] }, u);
    expect(pn).toContain("Vũ Kho");
  });
});

describe("SX-06 đặt lại mật khẩu", () => {
  it("hộp sửa người dùng có nút Đặt lại mật khẩu gọi đúng địa chỉ của lõi", () => {
    const src = readFileSync("src/modules/Admin.tsx", "utf8");
    expect(src).toContain("/reset-password");
    expect(src).toContain("Đặt lại mật khẩu");
  });
});
