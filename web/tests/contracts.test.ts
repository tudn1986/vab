import { describe, expect, it } from "vitest";
import { base, buildContract, pct, type CForm, type SRow } from "../src/modules/Contracts";

const f: CForm = { code: "HD01", name: "Cung cấp thiết bị", partner: "KH01", signed: "2026-03-01", end: "2026-12-31", value: 1_100_000, note: "" };
const row = (date: string, amount: number): SRow => ({ k: date + amount, date, amount, note: "" });

describe("hợp đồng mua, bán (MH02, BH03)", () => {
  it("dựng thân hợp đồng, bỏ đợt trống và kiểm tổng các đợt", () => {
    const b = buildContract("sale", f, [row("2026-04-30", 330_000), row("", 0), row("2026-06-30", 770_000)], true);
    expect(b.error).toBeUndefined();
    expect(b.body).toMatchObject({ side: "sale", code: "HD01", partner_code: "KH01", value: 1_100_000 });
    expect((b.body as { stages: unknown[] }).stages).toHaveLength(2);
    expect(buildContract("sale", f, [row("2026-04-30", 100)], true).error).toMatch(/Tổng các đợt/);
    expect(buildContract("sale", f, [row("2026-04-30", 550_000), row("2026-04-30", 550_000)], true).error).toMatch(/trùng ngày/);
  });

  it("bắt lỗi nhập và không gửi mã khi sửa", () => {
    expect(buildContract("purchase", { ...f, partner: "" }, [], true).error).toBe("Chọn nhà cung cấp.");
    expect(buildContract("sale", { ...f, code: "HD 01" }, [], true).error).toMatch(/khoảng trắng/);
    expect(buildContract("sale", { ...f, end: "2026-01-01" }, [], true).error).toMatch(/hết hiệu lực/);
    expect(buildContract("sale", { ...f, value: 0 }, [], true).error).toMatch(/lớn hơn 0/);
    expect((buildContract("sale", f, [], false).body as { code: string }).code).toBe("");
    expect(pct(600)).toBe("60%");
    expect(pct(909)).toBe("90,9%");
    expect(base("sale")).toBe("/sale-contracts");
    expect(base("purchase")).toBe("/purchase-contracts");
  });
});
