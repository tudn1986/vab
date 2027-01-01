import { describe, expect, it } from "vitest";
import { moveLabel } from "../src/components/StockCount";
import { checkCount, diffOf, gainOf, type CountRow } from "../src/modules/StockCounts";

const row = (item: string, book: string, bookAmt: number, counted: string, p: Partial<CountRow> = {}): CountRow => ({ k: item, item, name: `Hàng ${item}`, unit: "cái", account: "156", book, bookAmt, counted, poor: "", lost: "", gain: 0, note: "", ...p });

describe("biên bản kiểm kê", () => {
  it("chênh lệch và giá trị thừa gợi ý theo đơn giá sổ sách", () => {
    expect(diffOf(row("H1", "10.5", 1_050_000, "12,5"))).toBe(2);
    expect(gainOf(row("H1", "10", 1_000_000, "12"))).toBe(200_000);
    expect(gainOf(row("H1", "10", 1_000_000, "8"))).toBe(0);
    expect(gainOf(row("H1", "0", 0, "3"))).toBe(0);
  });

  it("chặn biên bản trống, dòng chưa đếm, dòng trùng, phẩm chất quá số đếm và hàng thừa không có giá", () => {
    const ok = row("H1", "10", 1_000_000, "10");
    expect(checkCount([])).toMatch(/chưa có mặt hàng/);
    expect(checkCount([row("H1", "10", 1_000_000, "")])).toMatch(/H1: chưa có số đếm/);
    expect(checkCount([ok, { ...ok, k: "2" }])).toMatch(/hai dòng/);
    expect(checkCount([row("H1", "10", 1_000_000, "10", { poor: "8", lost: "3" })])).toMatch(/phẩm chất/);
    expect(checkCount([row("H9", "0", 0, "3")])).toMatch(/nhập giá trị phần thừa/);
    expect(checkCount([row("H9", "0", 0, "3", { gain: 90_000 }), ok, row("H2", "5", 500_000, "0")])).toBe("");
  });

  it("thẻ kho ghi rõ loại phiếu sinh tự động", () => {
    expect(moveLabel("receipt", "Nhập lại kho hàng bán bị trả lại H1 2")).toBe("Nhập hàng bán trả lại");
    expect(moveLabel("issue", "Xuất kho trả lại người bán H1 3")).toBe("Xuất trả lại người bán");
    expect(moveLabel("issue", "Kiểm kê thiếu K1 — H1 2")).toBe("Xuất kiểm kê thiếu");
    expect(moveLabel("receipt", "Mua hàng")).toBe("Nhập kho");
    expect(moveLabel("transfer_in", null)).toBe("Chuyển đến");
  });
});
