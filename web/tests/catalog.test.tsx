import { describe, expect, it } from "vitest";
import { checkSubAccount, roleText } from "../src/modules/Catalog";
import type { AccObject } from "../src/types";

describe("tài khoản chi tiết", () => {
  it("nhận số bắt đầu bằng TK cha và dài hơn", () => {
    expect(checkSubAccount("1121", "11211")).toBe("");
    expect(checkSubAccount("6421", "64211001")).toBe("");
  });
  it("từ chối số sai", () => {
    expect(checkSubAccount("1121", "1121")).toMatch(/bắt đầu bằng 1121/);
    expect(checkSubAccount("1121", "1131")).toMatch(/bắt đầu bằng 1121/);
    expect(checkSubAccount("1121", "1121 1")).toMatch(/chữ số/);
    expect(checkSubAccount("6421", "6421A")).toMatch(/chữ số/);
    expect(checkSubAccount("6421", "642112345")).toMatch(/3 đến 8/);
    expect(checkSubAccount("", "11211")).toMatch(/tổng hợp/);
  });
});

describe("vai trò đối tượng", () => {
  const o: AccObject = { id: "1", code: "A", name: "A", kind: "customer", tax_code: "", address: "", active: true, roles: [{ role: "supplier", active: true }, { role: "employee", active: false }] };
  it("ghép vai trò đang dùng", () => expect(roleText(o)).toBe("Khách hàng, Nhà cung cấp"));
});
