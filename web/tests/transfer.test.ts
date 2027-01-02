import { describe, expect, it } from "vitest";
import { transferVoucher, type Place } from "../src/modules/Transfer";

const cash: Place = { key: "gl:1111", label: "1111 Tiền mặt", gl: "1111", bank: false };
const b1: Place = { key: "bank:1", label: "VCB", gl: "11211", bank: true };
const b2: Place = { key: "bank:2", label: "ACB", gl: "11212", bank: true };
const b3: Place = { key: "bank:3", label: "TCB", gl: "11211", bank: true };

describe("transferVoucher", () => {
  it("builds a BN from a bank and a PC from cash", () => {
    const v = transferVoucher(b1, b2, "2026-03-01", 5000000, "");
    expect(typeof v).toBe("object");
    if (typeof v === "string") return;
    expect(v.voucher_type).toBe("BN");
    expect(v.lines[0]).toMatchObject({ debit_code: "11212", credit_code: "11211", amount: 5000000 });
    const c = transferVoucher(cash, b1, "2026-03-01", 1, "nộp tiền");
    expect(typeof c !== "string" && c.voucher_type).toBe("PC");
  });
  it("refuses same place, same GL account and empty amount", () => {
    expect(typeof transferVoucher(b1, b1, "2026-03-01", 1, "")).toBe("string");
    expect(typeof transferVoucher(b1, b3, "2026-03-01", 1, "")).toBe("string");
    expect(typeof transferVoucher(b1, b2, "2026-03-01", 0, "")).toBe("string");
  });
});
