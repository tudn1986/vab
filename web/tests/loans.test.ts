import { describe, expect, it } from "vitest";
import { buildLoan, evenSchedule, type LForm } from "../src/modules/Loans";

const f: LForm = { code: "KU01", name: "Vay đầu tư", lender: "NH01", account: "", amount: 1_200, rate: "8,5", start: "2026-03-10", maturity: "2028-12-31", purpose: "", note: "", side: "borrow", basis: 365, dayRule: "first", interest: "", accrual: "", rates: [] };

describe("khế ước vay", () => {
  it("dựng thân khế ước, lãi suất dấu phẩy thành dấu chấm", () => {
    const b = buildLoan(f, [], true).body as Record<string, unknown>;
    expect(b).toMatchObject({ code: "KU01", lender_code: "NH01", rate: "8.5", installments: [] });
    const rows = [{ k: "a", date: "2027-06-30", amount: 600 }, { k: "b", date: "2028-12-31", amount: 600 }, { k: "c", date: "", amount: 0 }];
    expect((buildLoan(f, rows, false).body as { installments: unknown[]; code: string }).installments).toHaveLength(2);
    expect((buildLoan(f, rows, false).body as { code: string }).code).toBe("");
  });

  it("bắt lỗi nhập", () => {
    expect(buildLoan({ ...f, code: "" }, [], true).error).toBeTruthy();
    expect(buildLoan({ ...f, lender: "" }, [], true).error).toBeTruthy();
    expect(buildLoan({ ...f, amount: 0 }, [], true).error).toBeTruthy();
    expect(buildLoan({ ...f, rate: "8.5%" }, [], true).error).toBeTruthy();
    expect(buildLoan({ ...f, maturity: "2026-01-01" }, [], true).error).toBeTruthy();
    expect(buildLoan(f, [{ k: "a", date: "2027-06-30", amount: 600 }], true).error).toMatch(/phải bằng/);
    expect(buildLoan(f, [{ k: "a", date: "2029-06-30", amount: 1_200 }], true).error).toMatch(/thời hạn/);
  });

  it("chia đều lịch trả gốc", () => {
    const r = evenSchedule(1_000, "2026-01-31", "2026-12-31", 3);
    expect(r.map((x) => x.amount)).toEqual([333, 333, 334]);
    expect(r.map((x) => x.date)).toEqual(["2026-04-30", "2026-07-31", "2026-12-31"]);
    expect(evenSchedule(1_000, "2026-01-31", "", 3)).toEqual([]);
  });
});
