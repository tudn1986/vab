import { describe, expect, it } from "vitest";
import { buildOrder, buildWip, checkOutputs, outputsFromOrder, type OutRow, type ProdOrder, type WipRow } from "../src/modules/Production";
import { slipDims } from "../src/components/StockSlip";

const row = (code: string, qty: string, coef = "", warehouse = ""): OutRow => ({ k: code + qty, code, qty, coef, warehouse });
const form = { code: "LSX01", name: "Lô bàn ghế", date: "2026-03-01", due: "2026-03-31", note: "" };
const wip = (p: Partial<WipRow>): WipRow => ({ k: Math.random().toString(), kind: "cost_object", code: "", account: "", material: 0, labor: 0, machine: 0, overhead: 0, ...p });

describe("KH04 lệnh sản xuất", () => {
  it("checkOutputs bỏ dòng trống, bắt lặp, số lượng và hệ số", () => {
    expect(checkOutputs([row("", "")], true).error).toBe("Cần ít nhất một thành phẩm.");
    expect(checkOutputs([row("", "")], false).rows).toEqual([]);
    expect(checkOutputs([row("TP1", "")], true).error).toMatch(/số lượng/);
    expect(checkOutputs([row("TP1", "2", "0")], true).error).toMatch(/hệ số/);
    expect(checkOutputs([row("TP1", "2"), row("tp1", "3")], true).error).toMatch(/bị lặp/);
    expect(checkOutputs([row("", "5")], true).error).toMatch(/chọn thành phẩm/);
  });
  it("buildOrder dựng thân lệnh, số lượng theo dấu chấm thập phân", () => {
    const b = buildOrder(form, [row("TP1", "1.000,5", "", "K1"), row("TP2", "5", "2")], true);
    expect(b.body).toEqual({
      code: "LSX01", name: "Lô bàn ghế", date: "2026-03-01", due_date: "2026-03-31", note: "",
      lines: [{ item: "TP1", qty: "1000.5", coef: "", warehouse: "K1" }, { item: "TP2", qty: "5", coef: "2", warehouse: "" }],
    });
    expect(buildOrder({ ...form, code: "" }, [row("TP1", "1")], true).error).toMatch(/số lệnh/);
    expect(buildOrder({ ...form, code: "LSX 01" }, [row("TP1", "1")], true).error).toMatch(/khoảng trắng/);
    expect(buildOrder({ ...form, due: "2026-02-01" }, [row("TP1", "1")], true).error).toMatch(/trước ngày lệnh/);
    expect((buildOrder({ ...form, code: "" }, [row("TP1", "1")], false).body as { code: string }).code).toBe("");
  });
  it("outputsFromOrder lấy thành phẩm của lệnh làm thành phẩm tính giá thành", () => {
    const o = { lines: [{ item: "TP1", qty: "10.5", coef: "", warehouse: "K1" }, { item: "TP2", qty: "5", coef: "2", warehouse: "" }] } as unknown as ProdOrder;
    expect(outputsFromOrder(o).map(({ k: _k, ...r }) => r)).toEqual([
      { code: "TP1", qty: "10,5", coef: "", warehouse: "K1" },
      { code: "TP2", qty: "5", coef: "2", warehouse: "" },
    ]);
  });
  it("slipDims gắn lệnh sản xuất, công trình vào phiếu xuất", () => {
    expect(slipDims("", "")).toBeNull();
    expect(slipDims("d1", "")).toEqual({ cost_object: "d1" });
    expect(slipDims("d1", "p2")).toEqual({ cost_object: "d1", project: "p2" });
  });
});

describe("SD08 dở dang đầu kỳ theo đối tượng", () => {
  it("buildWip bỏ dòng trống, mặc định TK 154, bắt số âm và dòng lặp", () => {
    const b = buildWip([wip({ code: "LSX01", material: 150_000, labor: 50_000 }), wip({})]);
    expect(b.body).toEqual({ lines: [{ kind: "cost_object", code: "LSX01", account: "154", material: 150_000, labor: 50_000, machine: 0, overhead: 0 }] });
    expect(buildWip([wip({ material: 5 })]).error).toMatch(/chọn đối tượng/);
    expect(buildWip([wip({ code: "A", labor: -1 })]).error).toMatch(/không được âm/);
    expect(buildWip([wip({ code: "A", material: 1 }), wip({ code: "a", account: "154", labor: 1 })]).error).toMatch(/bị lặp/);
    expect(buildWip([wip({ code: "A", material: 1 }), wip({ code: "A", kind: "project", labor: 1 })]).error).toBeUndefined();
  });
});
