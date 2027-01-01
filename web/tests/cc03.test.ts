import { describe, expect, it } from "vitest";
import { buildToolAdjust } from "../src/modules/AssetsMore";

describe("CC03 điều chỉnh công cụ dụng cụ", () => {
  const base = { date: "2026-07-01", cost: 12_000_000, remain: "6.000.000", months: "4", reserve: "6423", note: "BB điều chỉnh 01" };
  it("giữ giá trị gốc, phân bổ = giá trị − còn lại", () => {
    expect(buildToolAdjust(base).body).toMatchObject({ new_cost: 12_000_000, new_accumulated: 6_000_000, months: 4, reserve_account: "6423" });
    expect(buildToolAdjust({ ...base, remain: "0" }).body).toMatchObject({ new_accumulated: 12_000_000 });
  });
  it("kiểm tra dữ liệu", () => {
    expect(buildToolAdjust({ ...base, remain: "" }).error).toMatch(/còn lại/);
    expect(buildToolAdjust({ ...base, remain: "13.000.000" }).error).toMatch(/từ 0 đến/);
    expect(buildToolAdjust({ ...base, months: "0" }).error).toMatch(/số tháng/);
    expect(buildToolAdjust({ ...base, reserve: "" }, true).error).toMatch(/tài khoản đối ứng/);
    expect(buildToolAdjust({ ...base, reserve: "" }).body).toMatchObject({ reserve_account: "" });
    expect(buildToolAdjust({ ...base, note: " " }).error).toMatch(/căn cứ/);
  });
});
