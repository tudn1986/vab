import { describe, expect, it } from "vitest";
import { matchModules } from "../src/components/VoucherSearch";

describe("matchModules", () => {
  const mods = [{ id: "cash", label: "Tiền mặt" }, { id: "bank", label: "Tiền gửi" }, { id: "tax", label: "Thuế" }];
  it("matches without diacritics", () => {
    expect(matchModules(mods, "tien").map((m) => m.id)).toEqual(["cash", "bank"]);
    expect(matchModules(mods, "THUẾ").map((m) => m.id)).toEqual(["tax"]);
    expect(matchModules(mods, " ")).toEqual([]);
  });
});
