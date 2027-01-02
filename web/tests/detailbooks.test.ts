import { describe, expect, it } from "vitest";
import { reconcileSentence, s10Lines, s31Lines } from "../src/modules/DetailBooks";
import type { StockCardLine } from "../src/types";

const line = (id: number, date: string, kind: string, qty: string, amount: number | null): StockCardLine => ({ id, item: "H1", warehouse: "K1", date, kind, qty, amount, voucher_id: null, costed_voucher_id: null, memo: "", running_qty: "0", voucher_no: `CT${id}`, contra_account: "331" });

describe("sổ S10-DN", () => {
  it("cộng dồn tồn đầu, nhập, xuất trong kỳ và tồn cuối", () => {
    const { rows, uncosted } = s10Lines([
      line(1, "2026-01-05", "receipt", "10", 1_000_000),
      line(2, "2026-02-03", "receipt", "5", 600_000),
      line(3, "2026-02-10", "issue", "4", 420_000),
      line(4, "2026-03-01", "issue", "1", 105_000),
    ], "2026-02-01", "2026-02-28");
    expect(rows[0]).toMatchObject({ kind: "open", balQty: 10, balAmt: 1_000_000 });
    expect(rows[1]).toMatchObject({ kind: "line", inQty: 5, inAmt: 600_000, price: 120_000, balQty: 15, balAmt: 1_600_000 });
    expect(rows[2]).toMatchObject({ kind: "line", outQty: 4, outAmt: 420_000, balQty: 11, balAmt: 1_180_000 });
    expect(rows[3]).toMatchObject({ kind: "total", inQty: 5, inAmt: 600_000, outQty: 4, outAmt: 420_000 });
    expect(rows[4]).toMatchObject({ kind: "close", balQty: 11, balAmt: 1_180_000 });
    expect(uncosted).toBe(false);
  });
  it("báo phiếu xuất chưa tính giá", () => {
    expect(s10Lines([line(1, "2026-02-01", "receipt", "2", 200), line(2, "2026-02-02", "issue", "1", null)], "2026-02-01", "2026-02-28").uncosted).toBe(true);
  });
});

describe("sổ S31-DN và biên bản đối chiếu", () => {
  it("trải từng đối tượng với số dư cộng dồn và tài khoản đối ứng", () => {
    const rows = s31Lines([{ object_code: "KH1", object_name: "Công ty A", opening: 1_000, closing: 500, rows: [
      { posting_date: "2026-02-01", voucher_no: "BH1", memo: "Bán hàng", contra_code: "511", debit: 2_000, credit: 0, entry_no: 1 },
      { posting_date: "2026-02-09", voucher_no: "PT1", memo: "Thu tiền", contra_code: "1111", debit: 0, credit: 2_500, entry_no: 2 },
    ] }, { object_code: "KH2", object_name: "Trống", opening: 0, closing: 0, rows: [] }], () => "0101");
    expect(rows.map((r) => r.kind)).toEqual(["head", "open", "line", "line", "total", "close"]);
    expect(rows[0].memo).toContain("MST 0101");
    expect(rows[2]).toMatchObject({ contra: "511", balD: 3_000, balC: 0 });
    expect(rows[3]).toMatchObject({ contra: "1111", balD: 500 });
    expect(rows[4]).toMatchObject({ debit: 2_000, credit: 2_500 });
  });
  it("nói đúng bên còn nợ", () => {
    expect(reconcileSentence("131", 500)).toBe("quý đơn vị còn nợ chúng tôi");
    expect(reconcileSentence("131", -500)).toBe("chúng tôi còn nợ quý đơn vị");
    expect(reconcileSentence("331", -500)).toBe("chúng tôi còn nợ quý đơn vị");
    expect(reconcileSentence("331", 0)).toBe("hai bên không còn công nợ");
  });
});
