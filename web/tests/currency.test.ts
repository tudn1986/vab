import { describe, expect, it } from "vitest";
import { CUR_BLANK, currencyBody } from "../src/modules/Periodic";

describe("currencyBody", () => {
  it("normalises a valid currency", () => {
    expect(currencyBody({ ...CUR_BLANK, code: "krw", name: " Won ", minor_units: "0" })).toEqual({ code: "KRW", name: "Won", minor_units: 0, conversion: "M", active: true });
  });
  it("rejects bad input", () => {
    expect(typeof currencyBody({ ...CUR_BLANK, code: "KR", name: "x" })).toBe("string");
    expect(typeof currencyBody({ ...CUR_BLANK, code: "KRW", name: " " })).toBe("string");
    expect(typeof currencyBody({ ...CUR_BLANK, code: "KRW", name: "x", minor_units: "5" })).toBe("string");
  });
});
