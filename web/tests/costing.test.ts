import { describe, expect, it } from "vitest";
import { buildAssembly, buildProdCost } from "../src/modules/Costing";
import { buildRevalue, buildUpgrade } from "../src/modules/AssetsMore";

describe("giá thành sản xuất", () => {
  const o = (code: string, qty: string, coef = "") => ({ k: code + qty, code, qty, coef, warehouse: "" });
  it("dựng thân lệnh, đổi dấu phẩy thập phân", () => {
    const r = buildProdCost("2026-11", 5_000_000, [o("TP1", "1.000"), o("TP2", "250,5", "1,2"), o("", "")]);
    expect(r.error).toBeUndefined();
    expect(r.body).toEqual({ month: "2026-11", wip_close: 5_000_000, outputs: [{ code: "TP1", qty: "1000", coef: null, warehouse: null }, { code: "TP2", qty: "250.5", coef: "1.2", warehouse: null }] });
  });
  it("báo lỗi", () => {
    expect(buildProdCost("", 0, [o("TP1", "1")]).error).toMatch(/tháng/);
    expect(buildProdCost("2026-11", 0, []).error).toMatch(/thành phẩm/);
    expect(buildProdCost("2026-11", 0, [o("TP1", "1"), o("TP1", "2")]).error).toMatch(/lặp/);
    expect(buildProdCost("2026-11", 0, [o("TP1", "0")]).error).toMatch(/lớn hơn 0/);
    expect(buildProdCost("2026-11", -1, [o("TP1", "1")]).error).toMatch(/âm/);
  });
});

describe("lắp ráp", () => {
  const r = (item: string, qty: string, weight = "") => ({ k: item, item, warehouse: "K1", qty, weight });
  it("dựng lệnh lắp ráp", () => {
    const b = buildAssembly("assemble", "2026-12-15", "Lắp máy", [r("LK1", "2"), r("LK2", "4")], [r("MAY", "1")], 100000, "1111");
    expect(b.body).toMatchObject({ kind: "assemble", extra_cost: 100000, extra_account: "1111", inputs: [{ item: "LK1", qty: "2", weight: null }, { item: "LK2" }], outputs: [{ item: "MAY", qty: "1" }] });
  });
  it("báo lỗi", () => {
    expect(buildAssembly("assemble", "2026-12-15", "", [], [r("MAY", "1")], 0, "").error).toMatch(/Linh kiện/);
    expect(buildAssembly("disassemble", "2026-12-15", "", [r("MAY", "1")], [r("LK1", "0")], 0, "").error).toMatch(/Linh kiện thu được dòng 1/);
    expect(buildAssembly("assemble", "2026-12-15", "", [r("LK1", "1")], [r("MAY", "1")], 5000, "", "", true).error).toMatch(/TK đối ứng/);
    expect(buildAssembly("assemble", "2026-12-15", "", [r("LK1", "1")], [r("MAY", "1")], 5000, "").body).toMatchObject({ extra_cost: 5000, extra_account: null });
    expect(buildAssembly("assemble", "2026-12-15", "", [{ k: "x", item: "LK1", warehouse: "", qty: "1", weight: "" }], [r("MAY", "1")], 0, "").error).toMatch(/kho/);
  });
});

describe("tài sản", () => {
  it("đánh giá lại", () => {
    const base = { date: "2026-12-15", cost: 120_000_000, acc: "", months: "36", reserve: "", note: "BB 01" };
    expect(buildRevalue(base).body).toMatchObject({ new_cost: 120_000_000, new_accumulated: null, months: 36 });
    expect(buildRevalue({ ...base, acc: "30.000.000" }).body).toMatchObject({ new_accumulated: 30_000_000 });
    expect(buildRevalue({ ...base, acc: "130.000.000" }).error).toMatch(/từ 0 đến/);
    expect(buildRevalue({ ...base, months: "0" }).error).toMatch(/số tháng/);
    expect(buildRevalue({ ...base, note: " " }).error).toMatch(/căn cứ/);
  });
  it("nâng cấp", () => {
    const base = { date: "2026-12-15", added: 20_000_000, months: "24", source: "", object: "", note: "Thay động cơ" };
    expect(buildUpgrade(base).body).toMatchObject({ added_cost: 20_000_000, months: 24 });
    expect(buildUpgrade({ ...base, added: 0 }).error).toMatch(/chi phí/);
  });
});
