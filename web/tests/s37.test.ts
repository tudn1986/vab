import { describe, expect, it } from "vitest";
import { s37Rows } from "../src/modules/S37";
import type { ProdCost } from "../src/modules/Costing";

const run = (id: number, month: string, status = "posted"): ProdCost => ({
  id, month, status, pool: 900, wip_balance: 100, wip_close: 200, finished: 800, total_cost: 1000,
  lines: [{ account: "621", amount: 600 }, { account: "622", amount: 300 }],
  outputs: [{ code: "SP1", coef: "1", qty: "10", total: 800, unit: 80 }], voucher_no: "GT001", acct_wip: "154", acct_finished: "155",
});

describe("thẻ tính giá thành S37", () => {
  it("chỉ lấy lần đã ghi sổ trong khoảng, mỗi tháng một khối theo thứ tự", () => {
    const rows = s37Rows([run(2, "2026-03"), run(1, "2026-02"), run(3, "2026-02", "cancelled"), run(4, "2026-05")], "2026-02", "2026-04");
    expect(rows.filter((r) => r.kind === "head").map((r) => r.label.slice(0, 13))).toEqual(["Tháng 02/2026", "Tháng 03/2026"]);
    expect(rows.length).toBe(2 * 9);
    const f = rows.find((r) => r.label.startsWith("Giá thành sản phẩm"))!;
    expect([f.kind, f.amount]).toEqual(["strong", 800]);
    const o = rows.find((r) => r.label === "Thành phẩm SP1")!;
    expect([o.qty, o.unit, o.amount]).toEqual(["10", 80, 800]);
  });
});
