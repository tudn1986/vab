import { describe, expect, it } from "vitest";
import { checkInvoiceLines, withConverted, type InvLine } from "../src/modules/CatalogMore";
import { s32Currencies, s32Lines } from "../src/modules/DetailBooks";

const row = { posting_date: "2026-01-10", memo: "Thu nợ", debit: 0, credit: 101_200_000, entry_no: 2, currency: "USD", original_debit: 0, original_credit: 400_000, rate: "25300" };
const book = { object_code: "KH01", object_name: "Khách 1", opening: 260_000_000, closing: 158_800_000, rows: [row, { ...row, currency: null, credit: 5, original_credit: 0, entry_no: 3 }], opening_fc: { USD: 1_000_000 }, opening_fc_dong: { USD: 250_000_000 } };

describe("S32-DN", () => {
  it("cộng dồn riêng loại tiền đang xem, cả đồng và nguyên tệ", () => {
    expect(s32Currencies([book])).toEqual(["USD"]);
    const rows = s32Lines([book], "USD", () => "");
    expect(rows.map((r) => r.kind)).toEqual(["head", "open", "line", "total", "close"]);
    expect(rows[1]).toMatchObject({ balD: 250_000_000, fcBalD: 1_000_000 });
    expect(rows[2]).toMatchObject({ fcCredit: 400_000, fcBalD: 600_000, balD: 148_800_000, rate: "25300" });
    expect(rows[4]).toMatchObject({ balD: 148_800_000, fcBalD: 600_000 });
  });

  it("vẫn lên sổ đối tượng chỉ còn nguyên tệ, số đồng bằng 0", () => {
    const rows = s32Lines([{ ...book, rows: [], opening_fc_dong: { USD: 0 } }], "USD", () => "");
    expect(rows[rows.length - 1]).toMatchObject({ kind: "close", balD: 0, balC: 0, fcBalD: 1_000_000 });
  });
});

describe("hóa đơn đầu kỳ ngoại tệ", () => {
  const line: InvLine = { k: "1", obj: "KH01", no: "HD1", date: "2025-12-01", due: "", amount: 0, note: "", cur: "USD" };

  it("tính số đồng từ nguyên tệ và tỷ giá, không đè số người dùng gõ", () => {
    const a = withConverted(line, { original: 1_000_000 }, 2);
    const b = withConverted(a, { rate: "25.400" }, 2);
    expect(b.amount).toBe(254_000_000);
    expect(withConverted(b, { rate: "25.500" }, 2).amount).toBe(255_000_000);
    expect(withConverted({ ...b, amount: 254_100_000 }, { rate: "25.500" }, 2).amount).toBe(254_100_000);
  });

  it("đòi nguyên tệ và tỷ giá", () => {
    const codes = new Set(["KH01"]);
    expect(checkInvoiceLines([{ ...line, amount: 1 }], codes, "")).toContain("nhập số còn nợ theo USD");
    expect(checkInvoiceLines([{ ...line, amount: 1, original: 5 }], codes, "")).toContain("nhập tỷ giá USD");
    expect(checkInvoiceLines([{ ...line, amount: 1, original: 5, rate: "25.400" }], codes, "")).toBe("");
  });
});
