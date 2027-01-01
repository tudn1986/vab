import { describe, expect, it } from "vitest";
import { FUNCTIONS, PARENT, effectiveGrant, flipGrant, mapToGrants } from "../src/modules/Admin";

describe("phân quyền chi tiết", () => {
  it("chức năng con đứng ngay sau chức năng cha", () => {
    const codes = FUNCTIONS.map(([f]) => f);
    for (const [c, p] of Object.entries(PARENT)) {
      const i = codes.indexOf(c);
      expect(i).toBeGreaterThan(codes.indexOf(p));
      expect(codes.slice(codes.indexOf(p) + 1, i).every((x) => PARENT[x] === p)).toBe(true);
    }
  });
  it("chưa đặt riêng thì theo cha, đặt riêng thì giữ cả khi bỏ hết", () => {
    let m: Record<string, number> = { trade: 1 | 2 | 4 };
    expect(effectiveGrant(m, "sale")).toBe(7);
    m = flipGrant(m, "sale", 2);
    expect(m.sale).toBe(5);
    m = flipGrant(m, "sale", 1);
    expect(m.sale).toBe(0);
    expect(effectiveGrant(m, "sale")).toBe(0);
    expect(effectiveGrant(m, "purchase")).toBe(7);
    expect(mapToGrants(m)).toEqual([{ function: "trade", actions: 7 }, { function: "sale", actions: 0 }]);
    m = flipGrant({}, "trade", 2);
    expect(m.trade).toBe(3);
  });
});
