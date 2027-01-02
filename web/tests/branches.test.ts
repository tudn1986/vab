import { describe, expect, it } from "vitest";
import { branchTree, checkBranch, type Branch } from "../src/modules/Branches";

const b = (code: string, parent: string, is_head = false): Branch => ({
  id: code, code, name: code, parent, is_head, independent: false, tax_code: "", address: "", note: "", active: true, vouchers: 0,
});

describe("DM18 cơ cấu tổ chức", () => {
  it("xếp cây: trụ sở chính, đơn vị, đơn vị trực thuộc", () => {
    const rows = branchTree([b("CN2", "TSC"), b("CN1A", "CN1"), b("TSC", "", true), b("CN1", "TSC")]);
    expect(rows.map((r) => `${r.b.code}:${r.level}`)).toEqual(["TSC:0", "CN1:1", "CN1A:2", "CN2:1"]);
  });
  it("đơn vị có cấp trên không còn trong danh sách vẫn hiện", () => {
    expect(branchTree([b("TSC", "", true), b("X", "MISSING")]).map((r) => r.b.code)).toEqual(["TSC", "X"]);
  });
  it("kiểm tra dữ liệu nhập", () => {
    expect(checkBranch({ code: "CN1", name: "Chi nhánh 1", tax_code: "0101234567-001" })).toBe("");
    expect(checkBranch({ code: "", name: "A", tax_code: "" })).toMatch(/Mã chi nhánh/);
    expect(checkBranch({ code: "CN 1", name: "A", tax_code: "" })).toMatch(/khoảng trắng/);
    expect(checkBranch({ code: "CN1", name: " ", tax_code: "" })).toMatch(/tên/);
    expect(checkBranch({ code: "CN1", name: "A", tax_code: "12345" })).toMatch(/Mã số thuế/);
  });
});
