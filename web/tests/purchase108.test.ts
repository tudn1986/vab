import { describe, expect, it } from "vitest";
import { cbpgAccountError, docTypeName, inferDocType, payMethodName } from "../src/components/TradeForm";
import { lineFromPurchase, type PickRow } from "../src/modules/Adjust";
import type { TradeLineIn } from "../src/types";

const ln = (p: Partial<TradeLineIn>): TradeLineIn => ({ amount: 1_000_000, ...p });

describe("lô 108: loại chứng từ mua", () => {
  it("giữ loại đã lưu, suy ra loại của chứng từ kiểu cũ", () => {
    expect(inferDocType({ doc_type: "service", lines: [ln({ item: "H1" })], customs: null })).toBe("service");
    expect(inferDocType({ lines: [ln({ item: "H1", mode: "stock" }), ln({ item: "H2", mode: "transit" })], customs: null })).toBe("domestic_stock");
    expect(inferDocType({ lines: [ln({ item: "H1", mode: "direct" })], customs: null })).toBe("domestic_direct");
    expect(inferDocType({ lines: [ln({ account: "6428" })], customs: null })).toBe("service");
    expect(inferDocType({ lines: [ln({ item: "H1" })], customs: { form_no: "", series: "", number: "TK1", date: "2026-03-01" } })).toBe("import_stock");
    expect(inferDocType({ lines: [ln({ item: "H1", mode: "direct", import_duty: 5 })], customs: null })).toBe("import_direct");
    expect(inferDocType({ lines: [ln({ item: "H1" }), ln({ item: "H2", mode: "direct" })], customs: null })).toBe("");
  });
  it("tên loại và phương thức thanh toán như MISA AMIS", () => {
    expect(docTypeName("import_stock")).toBe("Mua hàng nhập khẩu nhập kho");
    expect(docTypeName("")).toBe("");
    expect(payMethodName("check_transfer", "bank")).toBe("Séc chuyển khoản");
    expect(payMethodName("", "bank")).toBe("Tiền gửi");
  });
});

describe("lô 108: lấy dòng từ chứng từ mua gốc", () => {
  const row = (p: Partial<PickRow>): PickRow => ({ key: "v#0", vno: "MH001", date: "2026-03-05", inv: null, desc: "Hàng H1", item: "H1", wh: "K1", mode: "stock", account: "", vat: "10", base: 10_000_000, qty: 10, ...p });
  it("trả lại theo số lượng, giá mua gốc", () => {
    const l = lineFromPurchase("purchase_return", row({}), 3);
    expect(typeof l).toBe("object");
    if (typeof l === "string") return;
    expect([l.amount, l.item, l.wh, l.qty, l.vat, l.account]).toEqual([3_000_000, "H1", "K1", "3", "10", ""]);
    expect(lineFromPurchase("purchase_return", row({}), 11)).toMatch(/lớn hơn số đã mua/);
  });
  it("giảm giá theo đơn giá giảm nhân số lượng đã mua", () => {
    const l = lineFromPurchase("purchase_discount", row({}), 50_000);
    if (typeof l === "string") throw new Error(l);
    expect([l.amount, l.item, l.qty]).toEqual([500_000, "H1", ""]);
    expect(lineFromPurchase("purchase_discount", row({}), 2_000_000)).toMatch(/lớn hơn giá trị/);
  });
  it("dòng dùng ngay hoặc dịch vụ ghi giảm TK chi phí, không qua kho", () => {
    const d = lineFromPurchase("purchase_return", row({ mode: "direct", account: "6428", wh: "" }), 2);
    if (typeof d === "string") throw new Error(d);
    expect([d.item, d.account, d.amount]).toEqual(["", "6428", 2_000_000]);
    const s = lineFromPurchase("purchase_discount", row({ item: "", account: "6427", qty: 0, base: 800_000 }), 300_000);
    if (typeof s === "string") throw new Error(s);
    expect([s.item, s.account, s.amount]).toEqual(["", "6427", 300_000]);
  });
});

describe("lô 108: TK thuế chống bán phá giá do kế toán chọn", () => {
  const leaf = (c: string) => ["3339", "33391", "3332"].includes(c);
  it("bỏ trống hoặc TK chi tiết thì được, TK không có hoặc TK tổng hợp thì báo lỗi", () => {
    expect(cbpgAccountError("", leaf)).toBeNull();
    expect(cbpgAccountError("33391", leaf)).toBeNull();
    expect(cbpgAccountError("6428", leaf)).toMatch(/không phải TK chi tiết|không phải TK c/);
    expect(cbpgAccountError("333", leaf)).toMatch(/không phải TK chi tiết/);
  });
});
