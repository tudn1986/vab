import { describe, expect, it } from "vitest";
import { buildDeferred, splitAmount, type DForm } from "../src/modules/Deferred";

const f: DForm = { code: "THUE01", name: "Tiền thuê nhận trước", object: "", deferred: "", revenue: "511", amount: 1_000, months: "3", start: "2026-02", note: "" };

describe("doanh thu chưa thực hiện", () => {
  it("chia đều như lõi, tháng cuối nhận phần lẻ", () => {
    expect(splitAmount(1_000, 3)).toEqual([333, 333, 334]);
    expect(splitAmount(1_200_000, 12).every((x) => x === 100_000)).toBe(true);
    expect(splitAmount(1_000, 0)).toEqual([]);
    expect(splitAmount(0, 3)).toEqual([]);
  });

  it("dựng thân khoản và bắt lỗi nhập", () => {
    expect(buildDeferred(f, true).body).toEqual({ code: "THUE01", name: "Tiền thuê nhận trước", object_code: "", deferred_account: "", revenue_account: "511", amount: 1_000, months: 3, start_month: "2026-02", note: "" });
    expect(buildDeferred({ ...f, code: "" }, false).body).toMatchObject({ code: "" });
    expect(buildDeferred({ ...f, code: "" }, true).error).toBeTruthy();
    expect(buildDeferred({ ...f, code: "A B" }, true).error).toBeTruthy();
    expect(buildDeferred({ ...f, revenue: "" }, true).error).toBeTruthy();
    expect(buildDeferred({ ...f, amount: 0 }, true).error).toBeTruthy();
    expect(buildDeferred({ ...f, months: "0" }, true).error).toBeTruthy();
    expect(buildDeferred({ ...f, months: "601" }, true).error).toBeTruthy();
    expect(buildDeferred({ ...f, start: "2026-13" }, true).error).toBeTruthy();
  });
});
