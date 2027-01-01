import { describe, expect, it } from "vitest";
import { pairsToRows, rowsToPairs, sameAs } from "../src/components/ClosingRules";

describe("cặp kết chuyển (DM12)", () => {
  it("chuyển qua lại giữa cặp và dòng nhập", () => {
    const pairs = [{ from: ["621", "622", "623", "627"], to: "154", memo: "Kết chuyển chi phí sản xuất" }];
    const rows = pairsToRows(pairs);
    expect(rows[0].from).toBe("621, 622, 623, 627");
    const back = rowsToPairs(rows);
    expect(back.error).toBe("");
    expect(sameAs(back.pairs, pairs)).toBe(true);
  });

  it("tách mã bằng phẩy, chấm phẩy, khoảng trắng và bỏ dòng trống", () => {
    const r = rowsToPairs([
      { id: "a", from: " 641;  642 ,6428", to: " 632 ", memo: " KC " },
      { id: "b", from: "", to: "", memo: "" },
    ]);
    expect(r.error).toBe("");
    expect(r.pairs).toEqual([{ from: ["641", "642", "6428"], to: "632", memo: "KC" }]);
  });

  it("báo lỗi theo dòng", () => {
    expect(rowsToPairs([{ id: "a", from: "156", to: "632", memo: "x" }]).error).toContain("Dòng 1");
    expect(rowsToPairs([{ id: "a", from: "641", to: "", memo: "x" }]).error).toContain("TK nhận");
    expect(rowsToPairs([{ id: "a", from: "641", to: "632", memo: "" }]).error).toContain("diễn giải");
    expect(rowsToPairs([]).error).toContain("ít nhất");
  });
});
