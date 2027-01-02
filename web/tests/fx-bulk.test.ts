import { describe, expect, it } from "vitest";
import { fxConvert, minorParse, minorText, rateOn, rateParse, rateText } from "../src/format";
import { bulkAction, bulkOrder, bulkText, runBulk } from "../src/bulk";
import { buildAdjust } from "../src/modules/Adjust";
import type { VoucherRow } from "../src/types";

describe("ngoại tệ", () => {
  it("nguyên tệ theo đơn vị nhỏ nhất và quy đổi", () => {
    expect(minorParse("100,5", 2)).toBe(10050);
    expect(minorParse("1.000", 0)).toBe(1000);
    expect(minorParse("", 2)).toBeNull();
    expect(minorText(10050, 2)).toBe("100,5");
    expect(rateParse("25.450,5")).toBe("25450.5");
    expect(rateText("25450")).toBe("25.450");
    expect(fxConvert(10000, 2, "25450")).toBe(2_545_000);
    expect(fxConvert(1050, 0, "170.25")).toBe(178_763);
  });
  it("tỷ giá theo ngày lấy dòng gần nhất không sau ngày đó", () => {
    const rs = [{ date: "2026-03-01", rate: "24000" }, { date: "2026-06-01", rate: "25000" }, { date: "2026-09-01", rate: "26000" }];
    expect(rateOn(rs, "2026-07-15")).toBe("25000");
    expect(rateOn(rs, "2026-06-01")).toBe("25000");
    expect(rateOn(rs, "2026-01-01")).toBeNull();
  });
});

const row = (id: string, d: string, status: VoucherRow["status"]): VoucherRow => ({ id, voucher_type: "PC", voucher_no: id, voucher_date: d, posting_date: d, memo: "", status, total: 1 });

describe("ghi sổ hàng loạt", () => {
  it("chọn hành động theo trạng thái và thứ tự ngày", () => {
    expect(bulkAction("post", "draft")).toBe("self_post");
    expect(bulkAction("post", "approved")).toBe("post");
    expect(bulkAction("post", "posted")).toBeNull();
    expect(bulkAction("unpost", "posted")).toBe("unpost");
    const rs = [row("B", "2026-02-01", "draft"), row("A", "2026-01-01", "draft")];
    expect(bulkOrder("post", rs).map((r) => r.id)).toEqual(["A", "B"]);
    expect(bulkOrder("unpost", rs).map((r) => r.id)).toEqual(["B", "A"]);
  });
  it("chứng từ lỗi không làm dừng chứng từ khác", async () => {
    const calls: string[] = [];
    const r = await runBulk("post", [row("PC1", "2026-01-01", "draft"), row("PC2", "2026-01-02", "posted"), row("PC3", "2026-01-03", "approved"), row("PC4", "2026-01-04", "draft")], async (id, a) => {
      calls.push(`${id}:${a}`);
      if (id === "PC3") throw new Error("Kỳ đã khóa sổ.");
    });
    expect(calls).toEqual(["PC1:self_post", "PC3:post", "PC4:self_post"]);
    expect(r.ok).toEqual(["PC1", "PC4"]);
    expect(r.skipped).toEqual(["PC2"]);
    expect(bulkText("post", r)).toContain("PC3: Kỳ đã khóa sổ.");
  });
});

describe("trả lại hàng bán nhập lại kho", () => {
  const f = { kind: "sale_return", date: "2026-03-01", partner: "KH1", origNo: "", origSeries: "", origDate: "", settlement: "credit", memo: "", invNo: "0000002", invSeries: "c26tbb", invDate: "" };
  it("gửi mặt hàng, kho, số lượng và hóa đơn điều chỉnh", () => {
    const b = buildAdjust("sale", f, [{ k: "1", desc: "", amount: 200000, vat: "10", account: "", item: "H1", wh: "K1", qty: "1,5", cost: 0 }]);
    expect(typeof b).not.toBe("string");
    const x = b as Exclude<typeof b, string>;
    expect(x.invoice).toEqual({ form_no: "1", series: "C26TBB", number: "0000002", date: "2026-03-01", kind: "" });
    expect(x.lines[0]).toMatchObject({ item: "H1", warehouse: "K1", qty: "1.5", cost: null });
  });
  it("thiếu kho hoặc số lượng thì báo lỗi; giảm giá không nhận mặt hàng", () => {
    expect(buildAdjust("sale", f, [{ k: "1", desc: "", amount: 1, vat: "10", account: "", item: "H1", wh: "", qty: "1" }])).toMatch(/chọn kho/);
    expect(buildAdjust("sale", f, [{ k: "1", desc: "", amount: 1, vat: "10", account: "", item: "H1", wh: "K1", qty: "" }])).toMatch(/số lượng/);
    const g = buildAdjust("sale", { ...f, kind: "sale_discount" }, [{ k: "1", desc: "", amount: 1, vat: "10", account: "", item: "H1", wh: "K1", qty: "1" }]);
    expect(g).toMatch(/chỉ hàng bán bị trả lại/);
  });
});

describe("trả lại hàng mua xuất khỏi kho", () => {
  const f = { kind: "purchase_return", date: "2026-03-01", partner: "NCC1", origNo: "", origSeries: "", origDate: "", settlement: "credit", memo: "", invNo: "", invSeries: "", invDate: "" };
  it("gửi mặt hàng, kho, số lượng; không bắt nhập TK khi có mặt hàng", () => {
    const b = buildAdjust("purchase", f, [{ k: "1", desc: "", amount: 300000, vat: "10", account: "", item: "H1", wh: "K1", qty: "3", cost: 0 }]);
    expect(typeof b).not.toBe("string");
    const x = b as Exclude<typeof b, string>;
    expect(x.lines[0]).toMatchObject({ item: "H1", warehouse: "K1", qty: "3", account: null });
    expect(x.lines[0]).not.toHaveProperty("cost");
  });
  it("không có mặt hàng thì phải chọn TK ghi giảm khi quy tắc đặt mức Chặn", () => {
    expect(buildAdjust("purchase", f, [{ k: "1", desc: "", amount: 1, vat: "10", account: "" }], true)).toMatch(/tài khoản/);
  });
});
