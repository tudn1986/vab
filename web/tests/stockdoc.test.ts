import { describe, expect, it } from "vitest";
import { cardRows } from "../src/modules/Stock";
import { costItems } from "../src/modules/StockCosting";
import { cellQty, groupLines, normLines, parsePasted, pivotOnHand, provisionNeed, type StockCount, type StockDocLine } from "../src/stockdoc";
import { cardHtml, countHtml } from "../src/stockprint";
import type { StockCardLine } from "../src/types";

const U = { name: "Công ty thử", address: "Hà Nội", tax_code: "0100" };

describe("dán từ Excel", () => {
  it("đọc số kiểu Việt Nam và kiểu Anh", () => {
    expect(["1.250", "1.250,5", "12.5", "3", "abc", ""].map(cellQty)).toEqual(["1250", "1250.5", "12.5", "3", "", ""]);
  });
  it("bỏ dòng tiêu đề, báo mã lạ và số sai theo dòng", () => {
    const r = parsePasted("issue", "Mã hàng\tSL\nh1\t5\tL1\tXuất\nZZ\t1\nH2\tx\n", [{ code: "H1" }, { code: "H2" }]);
    expect(r.lines).toEqual([{ item: "H1", qty: "5", price: 0, amount: 0, lot_no: "L1", memo: "Xuất" }]);
    expect(r.errors).toEqual(['Dòng 3: không có mã hàng "ZZ" trong danh mục.', 'Dòng 4 (H2): số lượng "x" không đọc được.']);
  });
  it("phiếu nhập thiếu giá thì báo", () => {
    expect(parsePasted("receipt", "H1\t5", [{ code: "H1" }]).errors[0]).toMatch(/thiếu đơn giá/);
  });
});

describe("tính trên màn hình", () => {
  it("định mức nhân số thành phẩm, làm tròn 4 số lẻ", () => {
    const n = { product: "TP", product_name: "", unit: "cái", lines: [{ component: "A", qty: "0.3333", note: "" }, { component: "B", qty: "2", note: "" }] };
    expect(normLines(n, 3)).toEqual([{ item: "A", qty: "0.9999" }, { item: "B", qty: "6" }]);
    expect(normLines(undefined, 3)).toEqual([]);
  });
  it("tồn nhiều kho cộng theo mặt hàng và so mức tối thiểu", () => {
    const h = (item: string, warehouse: string, qty: string) => ({ item, item_name: item, unit: "", warehouse, account: "156", qty, available: qty });
    const [a, b] = pivotOnHand([h("H1", "K1", "3"), h("H1", "K2", "2.5"), h("H2", "K1", "9")], (i) => (i === "H1" ? "10" : undefined));
    expect(a).toMatchObject({ by: { K1: 3, K2: 2.5 }, total: 5.5, min: 10, short: 4.5 });
    expect(b).toMatchObject({ total: 9, min: null, short: 0 });
  });
  it("cộng sổ chi tiết theo tài khoản đối ứng, đếm dòng chưa tính giá", () => {
    const l = (kind: string, debit_account: string, credit_account: string, amount: number | null) => ({ kind, debit_account, credit_account, amount, reason_name: "", source: "slip" }) as StockDocLine;
    expect(groupLines([l("receipt", "156", "331", 100), l("issue", "642", "156", 40), l("issue", "642", "156", null)], "contra")).toEqual([
      { key: "331", label: "331", lines: 1, amount: 100, uncosted: 0 }, { key: "642", label: "642", lines: 2, amount: 40, uncosted: 1 }]);
  });
  it("dự phòng chỉ phần giá gốc cao hơn giá trị thuần", () => {
    expect([provisionNeed("10", 1_000_000, 80_000), provisionNeed("10", 1_000_000, 120_000), provisionNeed("10", 1_000_000, null)]).toEqual([200_000, 0, 0]);
  });
  it("chờ tính giá cộng theo mặt hàng", () => {
    const c = (item: string, qty: string, cost: number) => ({ item, item_name: item, unit: "", qty, cost, move_id: 1, doc_no: "", date: "", warehouse: "", debit_account: "", credit_account: "", transfer: false });
    expect(costItems([c("B", "1", 10), c("A", "2.5", 20), c("B", "2", 30)]).map((x) => [x.item, x.lines, x.qty, x.cost])).toEqual([["A", 1, 2.5, 20], ["B", 2, 3, 40]]);
  });
});

describe("thẻ kho S12-DN và biên bản 05-VT", () => {
  const m = (id: number, date: string, kind: string, qty: string, p: Partial<StockCardLine> = {}) => ({ id, date, kind, qty, amount: 0, memo: "", item: "H1", warehouse: "K1", voucher_id: null, costed_voucher_id: null, running_qty: "", ...p }) as StockCardLine;
  it("tồn đầu cộng từ trước kỳ, số phiếu vào đúng cột nhập hoặc xuất, bỏ dòng điều chỉnh giá trị", () => {
    const r = cardRows([m(1, "2025-12-31", "opening", "5"), m(2, "2026-01-05", "receipt", "10", { doc_no: "NK1" }), m(3, "2026-01-06", "receipt", "0", { adjust_of: 2 }), m(4, "2026-01-10", "issue", "4", { doc_no: "XK1" }), m(5, "2026-02-01", "issue", "1")], "2026-01-01", "2026-01-31");
    expect(r.opening).toBe(5);
    expect(r.rows.map((x) => [x.noIn, x.noOut, x.bal])).toEqual([["NK1", "", 15], ["", "XK1", 11]]);
    const h = cardHtml({ item: "H1", name: "Bút <bi>", unit: "hộp", warehouse: "K1", from: "2026-01-01", to: "2026-01-31", ...r }, U);
    expect(h).toContain("S12-DN"); expect(h).toContain("Bút &lt;bi&gt;"); expect(h).toContain("<b>11</b>");
  });
  it("05-VT tách thừa, thiếu, phẩm chất", () => {
    const line = (p: object) => ({ line_no: 1, item: "H1", item_name: "Bút", unit: "hộp", inventory_account: "156", book_qty: "10", book_amount: 100000, counted_qty: "8", poor_qty: "1", lost_qty: "0", diff_qty: "-2", diff_amount: -20000, gain_amount: null, note: "", move_id: null, ...p });
    const c = { doc_no: "KK01", date: "2026-01-31", warehouse: "K1", warehouse_name: "Kho chính", purpose: "", conclusion: "", members: [{ name: "Bà Lan", title: "Kế toán", role: "Trưởng ban" }], lines: [line({}), line({ item: "H2", counted_qty: "11", poor_qty: "0", diff_qty: "1", diff_amount: 10000 })] } as unknown as StockCount;
    const h = countHtml(c, U);
    expect(h).toContain("05-VT");
    expect(h).toMatch(/<b>200\.000<\/b>.*<b>190\.000<\/b>.*<b>10\.000<\/b>.*<b>20\.000<\/b>/s);
    expect(h).toContain("Bà Lan");
  });
});
