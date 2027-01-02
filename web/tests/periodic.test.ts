import { describe, expect, it } from "vitest";
import { buildRecurring, countTotal, normRate, type RecForm } from "../src/modules/Periodic";

const base: RecForm = { code: "KH01", name: "Khấu hao văn phòng", type: "PKT", day: "28", start: "2026-01", end: "", memo: "Phân bổ chi phí thuê", active: true, lines: [{ k: "1", debit: "6422", credit: "242", amount: 5_000_000, memo: "" }, { k: "2", debit: "", credit: "", amount: 0, memo: "" }] };

describe("mẫu chứng từ định kỳ", () => {
  it("dựng thân lệnh, bỏ dòng trống, lấy diễn giải chung", () => {
    const r = buildRecurring(base);
    expect(r.error).toBeUndefined();
    expect(r.body).toMatchObject({ code: "KH01", day_of_month: 28, end_month: null, lines: [{ debit_code: "6422", credit_code: "242", amount: 5_000_000, memo: "Phân bổ chi phí thuê" }] });
  });
  it("báo lỗi khi thiếu dữ liệu", () => {
    expect(buildRecurring({ ...base, code: " " }).error).toMatch(/mã/);
    expect(buildRecurring({ ...base, day: "32" }).error).toMatch(/1 đến 31/);
    expect(buildRecurring({ ...base, end: "2025-12" }).error).toMatch(/sau tháng bắt đầu/);
    expect(buildRecurring({ ...base, lines: [{ k: "1", debit: "6422", credit: "", amount: 1, memo: "" }] }).error).toMatch(/TK Nợ và TK Có/);
    expect(buildRecurring({ ...base, lines: [{ k: "1", debit: "6422", credit: "242", amount: 0, memo: "x" }] }).error).toMatch(/lớn hơn 0/);
    expect(buildRecurring({ ...base, lines: [] }).error).toMatch(/chưa có dòng/);
  });
});

describe("kiểm kê quỹ", () => {
  it("cộng tiền theo mệnh giá và khoản khác", () => {
    expect(countTotal({ 500000: 3, 200000: 1, 1000: 7 }, 25000)).toBe(1_732_000);
    expect(countTotal({})).toBe(0);
  });
});

describe("tỷ giá", () => {
  it("chuẩn hóa cách nhập", () => {
    expect(normRate("25430")).toBe("25430");
    expect(normRate("25.430")).toBe("25430");
    expect(normRate("25.430,5")).toBe("25430.5");
    expect(normRate("25430.75")).toBe("25430.75");
    expect(normRate(" 1 234 ")).toBe("1234");
    expect(normRate("0")).toBeNull();
    expect(normRate("abc")).toBeNull();
    expect(normRate("")).toBeNull();
  });
});
