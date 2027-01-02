import { describe, expect, it } from "vitest";
import { docLabel, pairUp } from "../src/modules/DocOffset";
import type { DebtDoc } from "../src/types";

const doc = (p: Partial<DebtDoc>): DebtDoc => ({
  doc_ref: "e:1:D", account: "131", object_code: "KH01", date: "2026-02-10", due_date: "", voucher_no: "", voucher_type: "",
  invoice_no: "", memo: "", amount: 0, offset: 0, open: 0, ...p,
});

describe("đối trừ chứng từ", () => {
  it("ghép khoản thanh toán vào các hóa đơn đã chọn theo thứ tự", () => {
    expect(pairUp([{ ref: "a", amount: 300 }, { ref: "b", amount: 200 }], [{ ref: "x", amount: 400 }, { ref: "y", amount: 100 }])).toEqual([
      { raise_ref: "a", settle_ref: "x", amount: 300 },
      { raise_ref: "b", settle_ref: "x", amount: 100 },
      { raise_ref: "b", settle_ref: "y", amount: 100 },
    ]);
    expect(pairUp([{ ref: "a", amount: 100 }], [{ ref: "x", amount: 250 }])).toEqual([{ raise_ref: "a", settle_ref: "x", amount: 100 }]);
    expect(pairUp([], [{ ref: "x", amount: 1 }])).toEqual([]);
  });

  it("tên chứng từ: số chứng từ kèm số hóa đơn, hóa đơn đầu kỳ, số dư đầu kỳ", () => {
    expect(docLabel(doc({ voucher_no: "BH0001", invoice_no: "0000123" }))).toBe("BH0001 (HĐ 0000123)");
    expect(docLabel(doc({ invoice_no: "0000101" }))).toBe("HĐ 0000101");
    expect(docLabel(doc({ voucher_no: "PT0002" }))).toBe("PT0002");
    expect(docLabel(doc({ memo: "Số dư đầu kỳ" }))).toBe("Số dư đầu kỳ");
  });
});
