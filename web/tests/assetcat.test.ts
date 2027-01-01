import { describe, expect, it } from "vitest";
import { categoryList, fillFromCategory } from "../src/modules/Assets";

const blank = { life: "", cost_account: "", credit_account: "", expense_account: "", name: "Xe" };

describe("DM19 asset and tool categories", () => {
  it("uses the asset or the tool category list", () => {
    expect(categoryList("fixed")).toBe("asset_category");
    expect(categoryList("prepaid")).toBe("tool_category");
  });
  it("fills the empty fields of a new card from the category", () => {
    const f = fillFromCategory("fixed", blank, { life_months: "96", cost_account: "2113", dep_account: "2141", expense_account: "6424" });
    expect([f.life, f.cost_account, f.credit_account, f.expense_account, f.name]).toEqual(["96", "2113", "2141", "6424", "Xe"]);
    const t = fillFromCategory("prepaid", { ...blank, expense_account: "6274" }, { alloc_months: "12", account: "242", expense_account: "6424" });
    expect([t.life, t.cost_account, t.credit_account, t.expense_account]).toEqual(["12", "242", "242", "6274"]);
    expect(fillFromCategory("fixed", blank, undefined)).toBe(blank);
  });
});
