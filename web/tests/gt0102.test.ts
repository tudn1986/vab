import { describe, expect, it } from "vitest";
import { buildProdCost, wipEstimate, type OutRow } from "../src/modules/Costing";

const o = (code: string, qty: string, coef = ""): OutRow => ({ k: code + qty, code, qty, coef, warehouse: "" });

describe("GT01 đánh giá dở dang cuối kỳ", () => {
  it("theo NVL trực tiếp", () => {
    expect(wipEstimate({ opening: 10_000_000, nvl: 90_000_000, others: 40_000_000, qDone: 800, qWip: 200, pct: 50, method: "nvl" })).toBe(20_000_000);
  });
  it("theo sản lượng ước tính tương đương", () => {
    expect(wipEstimate({ opening: 10_000_000, nvl: 90_000_000, others: 40_000_000, qDone: 800, qWip: 200, pct: 50, method: "equiv" })).toBe(24_444_444);
  });
  it("không có dở dang thì bằng 0", () => {
    expect(wipEstimate({ opening: 1, nvl: 1, others: 1, qDone: 10, qWip: 0, pct: 50, method: "equiv" })).toBe(0);
  });
});

describe("GT02 phương pháp tính giá thành", () => {
  it("giản đơn bỏ hệ số", () => {
    const r = buildProdCost("2026-11", 0, [o("TP1", "10", "3")], "simple");
    expect((r.body as { outputs: { coef: string | null }[] }).outputs[0].coef).toBeNull();
  });
  it("tỷ lệ cần giá thành kế hoạch và gửi kế hoạch làm hệ số", () => {
    expect(buildProdCost("2026-11", 0, [o("TP1", "10")], "ratio").error).toMatch(/kế hoạch/);
    const r = buildProdCost("2026-11", 0, [o("TP1", "10", "150.000"), o("TP2", "5", "60.000")], "ratio");
    expect((r.body as { outputs: { coef: string | null }[] }).outputs.map((x) => x.coef)).toEqual(["150000", "60000"]);
  });
});
