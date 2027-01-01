import { describe, expect, it } from "vitest";
import { cashSlipHtml, docSo, esc, journalSlipHtml, voucherHtml } from "../src/print";

describe("đọc số tiền bằng chữ", () => {
  it.each([
    [0, "Không đồng"],
    [15, "Mười lăm đồng"],
    [21105, "Hai mươi mốt nghìn một trăm linh năm đồng"],
    [1250000, "Một triệu hai trăm năm mươi nghìn đồng chẵn"],
    [1000005, "Một triệu không trăm linh năm đồng"],
    [2015000000, "Hai tỷ không trăm mười lăm triệu đồng chẵn"],
    [110, "Một trăm mười đồng"],
    [45, "Bốn mươi lăm đồng"],
    [-300000, "Âm ba trăm nghìn đồng chẵn"],
  ])("%d", (n, s) => expect(docSo(n)).toBe(s));
});

const unit = { name: "Công ty A", address: "Hà Nội", tax_code: "0177777777", chief: "Kế Toán", director: "Giám Đốc" };
describe("mẫu in", () => {
  it("phiếu thu có số, định khoản, số tiền bằng chữ", () => {
    const h = cashSlipHtml({ type: "PT", no: "PT00012", date: "2026-12-15", memo: "Thu tiền hàng", person: { name: "Nguyễn <B>", address: "HCM" }, lines: [{ debit: "1111", credit: "131", amount: 1250000, memo: "" }] }, unit);
    expect(h).toContain("PHIẾU THU");
    expect(h).toContain("01-TT");
    expect(h).toContain("PT00012");
    expect(h).toContain("Nợ 1111: 1.250.000");
    expect(h).toContain("Có 131: 1.250.000");
    expect(h).toContain("Một triệu hai trăm năm mươi nghìn đồng chẵn");
    expect(h).toContain("Nguyễn &lt;B&gt;");
    expect(h).toContain("Ngày 15 tháng 12 năm 2026");
  });
  it("phiếu chi theo mẫu 02-TT, PKT theo bảng", () => {
    expect(voucherHtml({ type: "PC", no: "PC1", date: "2026-12-01", memo: "", lines: [{ debit: "6422", credit: "1111", amount: 5000, memo: "Mua bút" }] }, unit)).toContain("02-TT");
    const j = journalSlipHtml({ type: "PKT", no: "PKT1", date: "2026-12-01", memo: "Trích khấu hao", lines: [{ debit: "6424", credit: "2141", amount: 300000, memo: "" }, { debit: "6274", credit: "2141", amount: 200000, memo: "" }] }, unit);
    expect(j).toContain("CHỨNG TỪ KẾ TOÁN");
    expect(j).toContain("500.000");
    expect(j).toContain("Năm trăm nghìn đồng chẵn");
  });
  it("thoát ký tự HTML", () => expect(esc(`a&"<`)).toBe("a&amp;&quot;&lt;"));
});

import { stockSlipHtml } from "../src/print";
describe("phiếu kho", () => {
  it("phiếu nhập 01-VT có đơn giá suy từ thành tiền", () => {
    const h = stockSlipHtml({ kind: "receipt", no: "NK001", date: "2026-12-10", memo: "Nhập hàng", warehouse: "K1 Kho chính", person: "Công ty B", counter: "3311", inventory: "1561", lines: [{ code: "VT01", name: "Giấy A4", unit: "ram", qty: "10", amount: 650000 }] }, unit);
    expect(h).toContain("PHIẾU NHẬP KHO");
    expect(h).toContain("01-VT");
    expect(h).toContain("65.000");
    expect(h).toContain("Sáu trăm năm mươi nghìn đồng chẵn");
    expect(h).toContain("Nợ 1561<br>Có 3311");
  });
  it("phiếu xuất 02-VT chưa tính giá để trống tiền", () => {
    const h = stockSlipHtml({ kind: "issue", no: "XK001", date: "2026-12-10", memo: "Xuất dùng", warehouse: "K1", lines: [{ code: "VT01", name: "Giấy A4", unit: "ram", qty: "2", amount: null }] }, unit);
    expect(h).toContain("02-VT");
    expect(h).toContain("Giá xuất kho được tính khi chạy tính giá cuối kỳ");
  });
});

describe("bản in phiếu kho: số lượng và mẫu số", () => {
  it("số lượng lẻ in dấu phẩy, phiếu chuyển kho không in mẫu số trống", () => {
    const u = { name: "A", address: "B", tax_code: "", director: "", chief: "", cashier: "", storekeeper: "", director_title: "" } as never;
    const h = stockSlipHtml({ kind: "transfer", no: "CK1", date: "2026-01-05", memo: "x", warehouse: "K1", toWarehouse: "K2", lines: [{ code: "H", name: "Hàng", unit: "cái", qty: "12.5", amount: 1250 }] }, u);
    expect(h).toContain(">12,5<");
    expect(h).not.toContain("12.5");
    expect(h).not.toContain("Mẫu số");
  });
});
