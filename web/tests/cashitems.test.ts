import { describe, expect, it } from "vitest";
import { checkCashItem, itemsFor, type CashItem } from "../src/modules/CashItems";

const it0 = (code: string, kind: CashItem["kind"], active = true): CashItem => ({ id: code, code, name: code, kind, b03: "", note: "", active, vouchers: 0 });
const list = [it0("THU01", "thu"), it0("CHI01", "chi"), it0("CA1", "ca"), it0("CHI02", "chi", false)];

describe("DM25 mục thu chi", () => {
  it("phiếu thu lấy mục thu, phiếu chi lấy mục chi, mục ngừng theo dõi chỉ hiện khi đang gắn", () => {
    expect(itemsFor("PT", list).map((i) => i.code)).toEqual(["THU01", "CA1"]);
    expect(itemsFor("BN", list).map((i) => i.code)).toEqual(["CHI01", "CA1"]);
    expect(itemsFor("PC", list, "CHI02").map((i) => i.code)).toEqual(["CHI01", "CA1", "CHI02"]);
  });
  it("kiểm tra dữ liệu nhập", () => {
    expect(checkCashItem({ code: "CHI99", name: "Chi khác", kind: "chi", b03: "07" })).toBe("");
    expect(checkCashItem({ code: "", name: "A", kind: "chi", b03: "" })).toMatch(/Mã mục/);
    expect(checkCashItem({ code: "A", name: "A", kind: "khac", b03: "" })).toMatch(/loại/);
    expect(checkCashItem({ code: "A", name: "A", kind: "thu", b03: "20" })).toMatch(/B03/);
  });
});
