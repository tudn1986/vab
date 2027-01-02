import { describe, expect, it } from "vitest";
import { payerBank, uncHtml } from "../src/printUnc";

describe("ủy nhiệm chi", () => {
  const banks = [
    { id: "a", gl_account: "1121", active: true, number: "001" },
    { id: "b", gl_account: "1122", active: true, number: "002" },
    { id: "c", gl_account: "1121", active: false, number: "003" },
  ];
  it("chọn tài khoản trả theo TK ghi Có", () => {
    expect(payerBank(banks, "1122")?.id).toBe("b");
    expect(payerBank(banks, "1121")?.id).toBe("a");
    expect(payerBank([{ id: "x", gl_account: "112", active: true }], "1121")?.id).toBe("x");
    expect(payerBank(banks, "1111")).toBeUndefined();
  });
  it("in hai liên, có số tiền bằng chữ và hai bên", () => {
    const h = uncHtml({ no: "BN00001", date: "2026-12-16", amount: 1_500_000, memo: "Trả tiền hàng <HĐ 12>",
      payer: { name: "Công ty A", number: "0011", bank: "VCB", branch: "HN" },
      payee: { name: "Công ty B", number: "", bank: "", branch: "" } }, { name: "Công ty A", address: "", tax_code: "" });
    expect(h.match(/ỦY NHIỆM CHI/g)?.length).toBe(2);
    expect(h).toContain("Một triệu năm trăm nghìn đồng chẵn");
    expect(h).toContain("Công ty B");
    expect(h).toContain("&lt;HĐ 12&gt;");
  });
});
