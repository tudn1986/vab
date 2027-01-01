import { describe, expect, it } from "vitest";
import { buildAdvance, buildAttendance, buildDependent, buildLeave, buildParamSet, LEAVE_KINDS } from "../src/modules/PayrollMore";

const att = { std: "26", worked: "24,5", leave: "1", otw: "4", otr: "", oth: "", night: "", taxable: 0, exempt: 500000, note: " x " };

describe("chấm công", () => {
  it("dựng thân và đổi dấu phẩy thập phân", () => {
    const b = buildAttendance(3, "2026-12", att);
    expect(b).toMatchObject({ employee_id: 3, month: "2026-12", std_days: "26", worked_days: "24.5", paid_leave_days: "1", ot_weekday_hours: "4", ot_rest_hours: "0", extra_exempt: 500000, note: "x" });
  });
  it("bắt lỗi", () => {
    expect(buildAttendance(0, "2026-12", att)).toBe("Chọn nhân viên.");
    expect(buildAttendance(3, "2026-12", { ...att, worked: "abc" })).toMatch(/phải là số/);
    expect(buildAttendance(3, "2026-12", { ...att, worked: "26" })).toMatch(/vượt công chuẩn/);
    expect(buildAttendance(3, "2026-12", { ...att, std: "0" })).toMatch(/công chuẩn/);
  });
});

describe("tạm ứng, nghỉ, người phụ thuộc", () => {
  it("tạm ứng chỉ từ 111, 112", () => {
    expect(buildAdvance({ employee: "2", account: "1111", amount: 1000, date: "2026-12-15", memo: "" })).toMatchObject({ employee_id: 2, account: "1111", amount: 1000 });
    expect(buildAdvance({ employee: "2", account: "141", amount: 1000, date: "2026-12-15", memo: "" })).toMatch(/tiền mặt/);
    expect(buildAdvance({ employee: "2", account: "1121", amount: 0, date: "2026-12-15", memo: "" })).toBe("Nhập số tiền.");
  });
  it("loại nghỉ khớp lõi", () => {
    expect(LEAVE_KINDS.map(([k]) => k).sort()).toEqual(["maternity", "sick", "unpaid"]);
    expect(buildLeave({ employee: "1", kind: "sick", from: "2026-12-10", to: "2026-12-01", note: "" })).toMatch(/sau ngày bắt đầu/);
    expect(buildLeave({ employee: "1", kind: "sick", from: "2026-12-01", to: "2026-12-10", note: "" })).toMatchObject({ kind: "sick", from_date: "2026-12-01" });
  });
  it("người phụ thuộc", () => {
    expect(buildDependent({ name: "An", relation: "Con", birth: "", tax: "123", idNo: "", from: "2026-01", to: "" })).toMatch(/10 số|12 số/);
    expect(buildDependent({ name: "An", relation: "Con", birth: "", tax: "0123456789", idNo: "", from: "2026-01", to: "" })).toMatchObject({ to_month: null, id_type: "" });
  });
});

describe("tham số lương", () => {
  const base = { base_salary: 1, personal_deduction: 1, dependent_deduction: 1, min_wage: [1, 1, 1, 1], source: "cũ", cap_multiple: 20 } as never;
  it("giữ các tham số khác, thay phần sửa", () => {
    const b = buildParamSet(base, { from: "2027-01-01", base_salary: 2340000, personal: 11000000, dependent: 4400000, min_wage: [4960000, 4410000, 3860000, 3450000], source: "NĐ mới" });
    expect(b).toMatchObject({ effective_from: "2027-01-01", params: { cap_multiple: 20, base_salary: 2340000, source: "NĐ mới" } });
    expect(buildParamSet(base, { from: "2027-01-01", base_salary: 1, personal: 1, dependent: 1, min_wage: [1, 1, 1], source: "x" })).toMatch(/bốn vùng/);
  });
});

import { checkSlipLines } from "../src/components/StockSlip";
describe("xuất kho đích danh", () => {
  const line = { k: "a", item: "HH1", qty: "3", amount: 0, memo: "" };
  const spec = (c: string) => c === "HH1";
  it("bắt chọn lô và đủ số lượng", () => {
    expect(checkSlipLines("issue", [line], spec).error).toMatch(/Chọn lô/);
    expect(checkSlipLines("transfer", [line], spec).error).toMatch(/chưa chuyển kho/);
    expect(checkSlipLines("issue", [{ ...line, lots: [{ receipt_move_id: 1, qty: "2" }] }], spec).error).toMatch(/phải bằng/);
    expect(checkSlipLines("issue", [{ ...line, lots: [{ receipt_move_id: 1, qty: "2" }, { receipt_move_id: 2, qty: "1" }] }], spec).error).toBe("");
    expect(checkSlipLines("issue", [line]).error).toBe("");
  });
});
