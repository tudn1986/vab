import { describe, expect, it } from "vitest";
import { checkBudget, checkDetail, dimTree, missingDims } from "../src/modules/DimExtra";

describe("DM14/DM15/DM22 chiều phân tích mở rộng", () => {
  it("dimTree xếp cấp dưới ngay sau cấp trên, mã mồ côi ở cấp 0", () => {
    const list = [{ code: "CT2", p: "" }, { code: "CT1-A", p: "CT1" }, { code: "CT1", p: "" }, { code: "X", p: "KHONGCO" }, { code: "CT1-A-1", p: "CT1-A" }];
    const t = dimTree(list, (x) => x.p);
    expect(t.map((x) => `${x.d.code}:${x.level}`)).toEqual(["CT1:0", "CT1-A:1", "CT1-A-1:2", "CT2:0", "X:0"]);
  });
  it("dimTree không lặp vô hạn khi có vòng", () => {
    const t = dimTree([{ code: "A", p: "B" }, { code: "B", p: "A" }], (x) => x.p);
    expect(t.map((x) => x.d.code).sort()).toEqual(["A", "B"]);
  });
  it("checkDetail", () => {
    expect(checkDetail({ code: "A", parent: "a", start_date: "", end_date: "" })).toMatch(/chính nó/);
    expect(checkDetail({ parent: "", start_date: "2026-03-01", end_date: "2026-02-01" })).toMatch(/Ngày kết thúc/);
    expect(checkDetail({ parent: "B", start_date: "2026-01-01", end_date: "2026-02-01" })).toBe("");
  });
  it("checkBudget", () => {
    expect(checkBudget([{ item: "VL", amount: 1 }, { item: "vl", amount: 2 }])).toMatch(/đã có/);
    expect(checkBudget([{ item: "VL", amount: -1 }])).toMatch(/âm/);
    expect(checkBudget([{ item: "VL", amount: 0 }, { item: "VL", amount: 5 }, { item: "", amount: 3 }])).toBe("");
  });
  it("missingDims theo TK Nợ và TK Có", () => {
    expect(missingDims({ project: "id1" }, ["project", "cost_object"], undefined, ["statistic"])).toEqual(["cost_object", "statistic"]);
    expect(missingDims({}, undefined, [])).toEqual([]);
  });
});
