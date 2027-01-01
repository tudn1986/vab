import { describe, expect, it } from "vitest";
import { yearRow, yearTable, type YearCard } from "../src/modules/AssetYear";
import type { AssetView } from "../src/modules/Assets";

const asset = (p: Partial<AssetView>): AssetView => ({
  id: 1, code: "TS1", name: "Máy", kind: "fixed", cost_account: "2112", credit_account: "2141", expense_account: "6274",
  cost: 1_200_000, salvage: 0, life_months: 12, in_service: "2025-07-01", start_rule: "next_month", method: "straight", total_units: 0,
  depreciated_before: 0, first_month: "2025-08", monthly: 100_000, months: 12, accumulated: 0, remaining: 0, runs: 0,
  active: true, disposed_on: null, note: "", upgrades: 0, ...p,
});
const sched = (from: string, n: number, amt: number) => {
  const out = [];
  let [y, m] = from.split("-").map(Number);
  let acc = 0;
  for (let i = 0; i < n; i++) {
    acc += amt;
    out.push({ month: `${y}-${String(m).padStart(2, "0")}`, amount: amt, accumulated: acc });
    m++; if (m > 12) { m = 1; y++; }
  }
  return out;
};

describe("bảng khấu hao theo năm", () => {
  const c1: YearCard = { asset: asset({}), schedule: sched("2025-08", 12, 100_000) };
  it("tách lũy kế đầu năm, 12 tháng và cuối năm", () => {
    const r = yearRow(c1, 2026)!;
    expect(r.open).toBe(500_000);
    expect(r.months.slice(0, 7)).toEqual(Array(7).fill(100_000));
    expect(r.months[7]).toBe(0);
    expect(r.total).toBe(700_000);
    expect(r.close).toBe(1_200_000);
    expect(r.remaining).toBe(0);
    expect(yearRow(c1, 2025)!.open).toBe(0);
    expect(yearRow(c1, 2024)).toBeNull();
  });
  it("năm sau khi hết khấu hao vẫn hiện lũy kế; ghi giảm trước năm thì bỏ", () => {
    const r = yearRow(c1, 2027)!;
    expect([r.open, r.total, r.close]).toEqual([1_200_000, 0, 1_200_000]);
    expect(yearRow({ ...c1, asset: asset({ disposed_on: "2026-03-10" }) }, 2027)).toBeNull();
  });
  it("nhóm theo TK chi phí, có cộng nhóm và tổng cộng, lọc theo loại", () => {
    const c2: YearCard = { asset: asset({ id: 2, code: "TS2", expense_account: "6424" }), schedule: sched("2026-01", 3, 50_000) };
    const c3: YearCard = { asset: asset({ id: 3, code: "CC1", kind: "prepaid", expense_account: "6424" }), schedule: sched("2026-01", 3, 10_000) };
    const g = yearTable([c2, c1, c3], 2026, "fixed");
    expect(g.map((x) => x.group)).toEqual(["6274", "6424", ""]);
    expect(g[1].sum.total).toBe(150_000);
    expect(g[2].sum.total).toBe(850_000);
    expect(g[2].sum.months[0]).toBe(150_000);
    expect(yearTable([c1, c2, c3], 2026, "prepaid")[1].sum.total).toBe(30_000);
  });
});
