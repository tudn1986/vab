import { describe, expect, it } from "vitest";
import { basePrice, baseQty, checkUnits, parseUnits } from "../src/units";
import { slipNote, slipQty } from "../src/components/StockSlip";

describe("DM09 đơn vị tính quy đổi", () => {
  it("đọc chuỗi quy đổi, bỏ mục sai, trùng hoặc trùng đơn vị chính", () => {
    expect(parseUnits("thùng=24; hộp = 6\nlốc=0,5; sai; cái=1; Thùng=12; x=0", "cái")).toEqual([
      { unit: "thùng", factor: 24 }, { unit: "hộp", factor: 6 }, { unit: "lốc", factor: 0.5 },
    ]);
    expect(parseUnits(undefined)).toEqual([]);
  });
  it("báo lỗi khi cất danh mục", () => {
    expect(checkUnits("thùng=24; hộp=6", "cái")).toBe("");
    expect(checkUnits("", "cái")).toBe("");
    expect(checkUnits("thùng", "cái")).toMatch(/tên=hệ số/);
    expect(checkUnits("thùng=0", "cái")).toMatch(/lớn hơn 0/);
    expect(checkUnits("thùng=1", "cái")).toMatch(/hệ số 1/);
    expect(checkUnits("Cái=3", "cái")).toMatch(/trùng đơn vị tính chính/);
    expect(checkUnits("thùng=24; THÙNG=12", "cái")).toMatch(/bị lặp/);
  });
  it("đổi số lượng, đơn giá về đơn vị chính, thành tiền giữ nguyên", () => {
    expect(baseQty(2, 24)).toBe("48");
    expect(baseQty(1.5, 6)).toBe("9");
    const price = 240000;
    expect(basePrice(price, 24)).toBe(10000);
    expect(Math.round(Number(baseQty(2, 24)) * basePrice(price, 24))).toBe(2 * price);
  });
  it("phiếu kho gửi số lượng theo đơn vị chính và ghi chú số lượng quy đổi", () => {
    expect(slipQty({ qty: "2", cf: 24 })).toBe("48");
    expect(slipQty({ qty: "1,5" })).toBe("1.5");
    expect(slipNote({ qty: "2", cf: 24, cu: "thùng" })).toBe(" (2 thùng)");
    expect(slipNote({ qty: "2", cf: 1, cu: "" })).toBe("");
  });
});
