import { describe, expect, it } from "vitest";
import { buildIncrease, increaseText } from "../src/modules/AssetIncrease";

describe("ghi tăng tài sản từ thẻ", () => {
  it("cần TK nguồn khác TK nguyên giá", () => {
    expect(buildIncrease({ on: true, source: "", object: "", date: "" }, "2112", true).error).toMatch(/TK ghi Có/);
    expect(buildIncrease({ on: true, source: "", object: "", date: "" }, "2112").body).toMatchObject({ source_account: "" });
    expect(buildIncrease({ on: true, source: "2112", object: "", date: "" }, "2112").error).toMatch(/trùng/);
  });
  it("mua chịu qua 331 cần nhà cung cấp", () => {
    expect(buildIncrease({ on: true, source: "331", object: "", date: "" }, "2112").error).toMatch(/nhà cung cấp/);
    expect(buildIncrease({ on: true, source: "331", object: "NCC-A", date: "2026-03-15" }, "2112").body)
      .toEqual({ source_account: "331", object_code: "NCC-A", date: "2026-03-15", memo: "" });
  });
  it("ngày để trống thì lõi lấy ngày bắt đầu sử dụng", () => {
    expect(buildIncrease({ on: true, source: "1121", object: "", date: "" }, "").body).toMatchObject({ date: null });
  });
  it("mô tả dòng đã ghi tăng có số chứng từ", () => {
    const t = increaseText({ date: "2026-03-15", source_account: "331", object_code: "NCC-A", amount: 120000000, voucher_id: "x", voucher_no: "PKT00012", created_by: "u" });
    expect(t).toContain("Có TK 331 (NCC-A)");
    expect(t).toContain("PKT00012");
  });
});
