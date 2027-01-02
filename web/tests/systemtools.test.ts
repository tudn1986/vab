import { describe, expect, it } from "vitest";
import { checkNewPassword, IMPORT_KINDS } from "../src/modules/SystemTools";

describe("đổi mật khẩu", () => {
  it("kiểm tra trước khi gửi", () => {
    expect(checkNewPassword("", "abcdefgh", "abcdefgh")).toMatch(/hiện tại/);
    expect(checkNewPassword("old12345", "short", "short")).toMatch(/8 ký tự/);
    expect(checkNewPassword("old12345", "old12345", "old12345")).toMatch(/khác/);
    expect(checkNewPassword("old12345", "new12345", "new12346")).toMatch(/không khớp/);
    expect(checkNewPassword("old12345", "new12345", "new12345")).toBe("");
  });
});

describe("nhập khẩu", () => {
  it("chỉ dùng các loại lõi nhận", () => {
    const core = ["rates", "objects", "opening", "stock-items", "stock-opening", "assets", "employees", "vouchers", "bank-statement", "dependents", "attendance", "leaves"];
    for (const k of IMPORT_KINDS) expect(core).toContain(k.kind);
    expect(new Set(IMPORT_KINDS.map((k) => k.kind)).size).toBe(IMPORT_KINDS.length);
  });
});
