import { describe, expect, it } from "vitest";
import { stockByGroup } from "../src/modules/Stock";
import { summarizeLines, type TradeLine } from "../src/modules/MgmtReports";
import type { StockSummaryRow } from "../src/types";

const row = (item: string, warehouse: string, o: number, i: number, x: number): StockSummaryRow => ({
  item, item_name: item, unit: "cái", warehouse, method: "moving_average",
  opening_qty: "0", opening_amount: o, in_qty: "0", in_amount: i, out_qty: "0", out_amount: x,
  closing_qty: "0", closing_amount: o + i - x, provisional: false,
});

describe("DM07 stock summary by item group", () => {
  it("adds amounts per group and counts distinct items", () => {
    const g = (i: string) => (i.startsWith("A") ? "Nhóm A" : i === "B1" ? "Nhóm B" : "");
    const out = stockByGroup([row("A1", "K1", 100, 50, 30), row("A1", "K2", 10, 0, 0), row("A2", "K1", 0, 20, 5), row("B1", "K1", 5, 5, 5), row("C1", "K1", 1, 0, 0)], g);
    expect(out.map((r) => r.group)).toEqual(["(Chưa phân nhóm)", "Nhóm A", "Nhóm B"]);
    const a = out.find((r) => r.group === "Nhóm A")!;
    expect(a.items).toBe(2);
    expect([a.opening_amount, a.in_amount, a.out_amount, a.closing_amount]).toEqual([110, 70, 35, 145]);
  });
});

describe("DM04 trade lines by partner group", () => {
  it("groups by the partner's object group", () => {
    const l = (partner: string, amount: number) => ({ partner, amount, item: "H", qty: "1" }) as unknown as TradeLine;
    const out = summarizeLines([l("KH1", 100), l("KH2", 50), l("KH3", 30)], "partner_group", { partnerGroup: (p) => (p === "KH3" ? "" : "Đại lý") });
    expect(out.map((r) => [r.description, r.amount, r.lines])).toEqual([["Đại lý", 150, 2], ["(Chưa phân nhóm)", 30, 1]]);
  });
});
