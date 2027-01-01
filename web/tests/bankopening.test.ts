import { describe, expect, it } from "vitest";
import { bankAccName, bankText, missingBankAccs, nextChildCode, sharedBankAccs, type BankLite } from "../src/bankOpening";

const b = (code: string, gl: string, active = true): BankLite => ({ code, bank_name: "VCB", number: code + "99", gl_account: gl, active });

describe("số dư đầu kỳ theo tài khoản ngân hàng", () => {
  const banks = [b("NH1", "11211"), b("NH2", "11212"), b("NH3", "11212"), b("NH4", "11213", false)];
  it("hiện tài khoản ngân hàng cạnh TK 112x", () => {
    expect(bankText("11211", banks)).toBe("VCB NH199");
    expect(bankText("11212", banks)).toBe("VCB NH299; VCB NH399");
    expect(bankText("11213", banks)).toBe("");
    expect(bankText("", banks)).toBe("");
  });
  it("thêm dòng cho TK chưa có, bỏ TK ngừng dùng", () => {
    expect(missingBankAccs(["11211"], banks)).toEqual(["11212"]);
    expect(missingBankAccs([], banks)).toEqual(["11211", "11212"]);
  });
  it("cảnh báo TK 112x gắn nhiều tài khoản ngân hàng", () => {
    expect(sharedBankAccs(banks)).toEqual(["11212"]);
  });
  it("mã và tên TK con", () => {
    expect(nextChildCode("1121", ["112", "1121", "11211", "11212"])).toBe("11213");
    expect(nextChildCode("112", ["112"])).toBe("1121");
    expect(bankAccName(" Vietcombank ", "0071 ")).toBe("Tiền gửi Vietcombank 0071");
  });
});
