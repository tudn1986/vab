import { describe, expect, it } from "vitest";
import { margin } from "../src/modules/OrderProfit";

describe("lãi lỗ theo đơn", () => {
  it("tỷ suất lãi gộp một chữ số thập phân, trống khi chưa có doanh thu", () => {
    expect(margin({ revenue: 400_000, profit: 360_000 })).toBe("90%");
    expect(margin({ revenue: 300_000, profit: 100_000 })).toBe("33,3%");
    expect(margin({ revenue: 0, profit: 0 })).toBe("");
  });
});
