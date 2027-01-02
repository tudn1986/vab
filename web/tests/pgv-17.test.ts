import { describe, expect, it } from "vitest";
import { GTGT_LINES } from "../src/modules/Tax";

describe("PGV-17", () => {
  it("mở [23] ra đủ các mã thuế suất mà lõi cộng", () => {
    expect(GTGT_LINES["23"]!.rate.split(",").sort()).toEqual(["0", "10", "5", "8", "KCT"]);
    expect(GTGT_LINES["24"]!.rate.split(",")).not.toContain("KCT");
  });
});
