import { describe, expect, it } from "vitest";
import { backupLabel, suggestCode, validCode } from "../src/components/RestoreBackup";

process.env.TZ = "UTC";

describe("phục hồi bản sao lưu", () => {
  it("đọc thời điểm từ tên tệp", () => {
    expect(backupLabel("cty-20261124-0830.vab")).toBe("24/11/2026 08:30");
    expect(backupLabel("cty-20261124-0830-before-restore.vab")).toBe("24/11/2026 08:30 (trước khi phục hồi)");
    expect(backupLabel("la.vab")).toBe("la.vab");
  });
  it("gợi ý mã dữ liệu hợp lệ", () => {
    expect(suggestCode("cty-abc-20261124-0830.vab")).toBe("cty-abc-ph-202611240830");
    expect(validCode(suggestCode("x".repeat(60) + "-20261124-0830.vab"))).toBe(true);
    expect(validCode("cty 2")).toBe(false);
    expect(validCode("")).toBe(false);
  });
});
