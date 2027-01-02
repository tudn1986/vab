import { describe, expect, it } from "vitest";
import { provinceOf, summarizeLines, type TradeLine } from "../src/modules/MgmtReports";

const L = (item: string, partner: string, qty: string, amount: number): TradeLine => ({ voucher_no: "X", kind: "sale", date: "2026-01-01", partner, partner_name: partner + " Co", invoice_no: "", line_no: 1, item, description: item + " name", unit: "cái", qty, unit_price: "", cost_price: "", amount, vat_code: "" });

describe("summarizeLines", () => {
  const rows = [L("A", "K1", "2", 200), L("A", "K2", "1.5", 150), L("B", "K1", "1", 50)];
  it("groups by item", () => {
    const s = summarizeLines(rows, "item");
    expect(s.map((x) => [x.item, x.qty, x.amount, x.lines])).toEqual([["A", 3.5, 350, 2], ["B", 1, 50, 1]]);
  });
  it("groups by partner and by both", () => {
    expect(summarizeLines(rows, "partner").map((x) => [x.partner, x.amount])).toEqual([["K1", 250], ["K2", 150]]);
    expect(summarizeLines(rows, "both")).toHaveLength(3);
  });
});

describe("tổng hợp theo nhóm hàng và địa phương", () => {
  const rows = [L("A", "K1", "2", 200), L("A", "K2", "1.5", 150), L("B", "K1", "1", 50), L("C", "K3", "1", 10)];
  const look = {
    itemGroup: (i: string) => ({ A: "Điện tử", B: "Điện tử" } as Record<string, string>)[i] ?? "",
    province: (p: string) => ({ K1: "Hà Nội", K2: "Hồ Chí Minh" } as Record<string, string>)[p] ?? "",
  };
  it("gộp theo nhóm, dòng chưa có nhóm để riêng, lớn trước", () => {
    expect(summarizeLines(rows, "item_group", look).map((x) => [x.description, x.amount, x.lines])).toEqual([["Điện tử", 400, 3], ["(Chưa phân nhóm)", 10, 1]]);
  });
  it("gộp theo tỉnh của đối tượng", () => {
    expect(summarizeLines(rows, "province", look).map((x) => [x.description, x.amount])).toEqual([["Hà Nội", 250], ["Hồ Chí Minh", 150], ["(Chưa có tỉnh, thành phố)", 10]]);
  });
  it("lấy tỉnh từ phần cuối địa chỉ", () => {
    expect(provinceOf("12 Lê Lợi, Quận 1, TP. Hồ Chí Minh")).toBe("Hồ Chí Minh");
    expect(provinceOf("Xã A, Tỉnh Bắc Ninh")).toBe("Bắc Ninh");
    expect(provinceOf("1 Phố Thử, Hà Nội")).toBe("Hà Nội");
    expect(provinceOf("")).toBe("");
  });
});
