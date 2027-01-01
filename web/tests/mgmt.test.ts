import { describe, expect, it } from "vitest";
import { bpText, DIMS, monthShort } from "../src/modules/MgmtReports";

describe("báo cáo quản trị", () => {
  it("định dạng phần vạn và tháng", () => {
    expect(bpText(1234)).toBe("12,3 %");
    expect(bpText(-500)).toBe("-5,0 %");
    expect(bpText(null)).toBe("");
    expect(monthShort("2026-03")).toBe("T3/2026");
  });
  it("chiều phân tích khớp lõi", () => {
    expect(DIMS.map(([k]) => k)).toEqual(["department", "expense_item", "project", "contract", "cost_object", "statistic"]);
  });
});

import { interimPeriods } from "../src/modules/Notes";
describe("kỳ giữa niên độ", () => {
  it("bốn quý và sáu tháng", () => {
    const p = interimPeriods(2026);
    expect(p.map(([, f, t]) => `${f}..${t}`)).toEqual(["2026-01-01..2026-03-31", "2026-04-01..2026-06-30", "2026-01-01..2026-06-30", "2026-07-01..2026-09-30", "2026-10-01..2026-12-31"]);
  });
});
