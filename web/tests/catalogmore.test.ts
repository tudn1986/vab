import { describe, expect, it } from "vitest";
import { checkExt, checkInvoiceLines, checkTaxCode, cleanExt, invoiceRecon, ITEM_FIELDS, OBJECT_FIELDS, previewNumber, type InvLine } from "../src/modules/CatalogMore";

describe("thông tin thêm", () => {
  it("bỏ trường rỗng, cắt khoảng trắng", () => {
    expect(cleanExt({ phone: " 0912 ", email: "", note: "  " })).toEqual({ phone: "0912" });
  });
  it("báo số và email sai", () => {
    expect(checkExt(OBJECT_FIELDS, { due_days: "ba mươi" })).toMatch(/Số ngày được nợ/);
    expect(checkExt(OBJECT_FIELDS, { email: "khong-dung" })).toMatch(/Email/);
    expect(checkExt(OBJECT_FIELDS, { email: "a@b.vn", due_days: "30", credit_limit: "50000000" })).toBe("");
    expect(checkExt(ITEM_FIELDS, { sale_price: "15000", min_stock: "2,5" })).toBe("");
  });
  it("mã số thuế 10 số hoặc 10-3", () => {
    expect(checkTaxCode("")).toBe("");
    expect(checkTaxCode("0101234567")).toBe("");
    expect(checkTaxCode("0101234567-001")).toBe("");
    expect(checkTaxCode("01012")).not.toBe("");
  });
});

describe("mẫu đánh số chứng từ", () => {
  it("thay năm, tháng, số thứ tự", () => {
    expect(previewNumber("PT{yy}{mm}-{seq:4}", "2026-12-15", 7)).toEqual({ text: "PT2612-0007", error: "" });
    expect(previewNumber("{yyyy}/HD{seq:3}", "2027-01-02", 12).text).toBe("2027/HD012");
  });
  it("báo mẫu sai", () => {
    expect(previewNumber("PT{yy}", "2026-12-15", 1).error).toMatch(/seq/);
    expect(previewNumber("PT{seq:4", "2026-12-15", 1).error).toMatch(/Thiếu/);
    expect(previewNumber("PT{dd}{seq:4}", "2026-12-15", 1).error).toMatch(/Không hiểu/);
    expect(previewNumber("PT{seq:11}", "2026-12-15", 1).error).toMatch(/1 đến 10/);
  });
});

describe("công nợ đầu kỳ theo hóa đơn", () => {
  const objs = new Set(["KH01", "KH02"]);
  const l = (p: Partial<InvLine>): InvLine => ({ k: "x", obj: "KH01", no: "0000123", date: "2025-12-10", due: "", amount: 1000, note: "", ...p });
  it("kiểm tra đối tượng, ngày, số tiền, trùng", () => {
    expect(checkInvoiceLines([l({})], objs, "2026-01-01")).toBe("");
    expect(checkInvoiceLines([l({ obj: "" })], objs, "2026-01-01")).toMatch(/chọn đối tượng/);
    expect(checkInvoiceLines([l({ obj: "X" })], objs, "2026-01-01")).toMatch(/không có đối tượng/);
    expect(checkInvoiceLines([l({ date: "2026-02-01" })], objs, "2026-01-01")).toMatch(/không sau ngày bắt đầu/);
    expect(checkInvoiceLines([l({ due: "2025-11-01" })], objs, "2026-01-01")).toMatch(/hạn thanh toán/);
    expect(checkInvoiceLines([l({ amount: 0 })], objs, "2026-01-01")).toMatch(/lớn hơn 0/);
    expect(checkInvoiceLines([l({}), l({ k: "y" })], objs, "2026-01-01")).toMatch(/trùng/);
  });
  it("đối chiếu với số dư theo đối tượng", () => {
    const r = invoiceRecon([{ obj: "KH01", amount: 3000 }, { obj: "KH01", amount: 2000 }, { obj: "KH02", amount: 1000 }], new Map([["KH01", 5000], ["KH03", 700]]));
    expect(r).toEqual([
      { obj: "KH02", invoices: 1000, balance: 0, diff: 1000 },
      { obj: "KH03", invoices: 0, balance: 700, diff: -700 },
    ]);
  });
});
