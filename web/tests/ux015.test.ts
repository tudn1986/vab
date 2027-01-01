import { describe, expect, it } from "vitest";
import { parseAmountText, parseMoney, rangeOf } from "../src/format";
import { parseDateText } from "../src/components/DateInput";

describe("UX-01 đọc số tiền", () => {
  it.each([
    ["1.250.000", 1250000], ["1250000", 1250000], ["1,250,000", 1250000], ["1,250,000.00", 1250000],
    ["1.250.000,00", 1250000], ["-500.000", -500000], ["(500.000)", -500000], ["", 0], ["1.250", 1250], ["15.000.000 đ", 15000000],
  ])("%s", (s, n) => expect(parseMoney(s)).toBe(n));
  it("báo phần lẻ khác 0", () => {
    expect(parseAmountText("1.250.000,50").frac).toBe(true);
    expect(parseAmountText("1,250,000.00").frac).toBe(false);
  });
});

describe("UX-04 đọc ngày", () => {
  const base = new Date(2026, 11, 20);
  it.each([
    ["15/12/2026", "2026-12-15"], ["1512", "2026-12-15"], ["151226", "2026-12-15"], ["15122026", "2026-12-15"],
    ["2026-12-15", "2026-12-15"], ["15", "2026-12-15"], ["15.12.2026", "2026-12-15"], ["31/02/2026", null], ["", ""],
  ])("%s", (s, v) => expect(parseDateText(s, false, base)).toBe(v));
  it("chỉ nhận đủ ngày khi đang gõ", () => {
    expect(parseDateText("1512", true, base)).toBe(null);
    expect(parseDateText("15/12/2026", true, base)).toBe("2026-12-15");
  });
});

describe("UX-24 kỳ", () => {
  it("quý trước, năm trước", () => {
    const b = new Date(2026, 1, 10);
    expect(rangeOf("lastquarter", b)).toEqual({ from: "2025-10-01", to: "2025-12-31" });
    expect(rangeOf("lastyear", b)).toEqual({ from: "2025-01-01", to: "2025-12-31" });
  });
});
