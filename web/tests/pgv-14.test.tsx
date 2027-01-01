import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ImportPreview } from "../src/components/ImportPreview";
import { checkImport, wholeOf } from "../src/importcheck";
import type { Cell } from "../src/xlsxread";

let table: Cell[][] = [];
vi.mock("../src/xlsxread", () => ({ readXlsx: async () => table.map((cells, i) => ({ n: i + 1, cells })) }));
afterEach(cleanup);

const rows = (x: Cell[][]) => x.map((cells, i) => ({ n: i + 1, cells }));
const check = (kind: string, x: Cell[][]) => checkImport(kind, rows(x), {}, (n) => String(n));
const MONEY: [string, number | null][] = [
  ["1.500.000,00", 1500000], ["1,500,000.00", 1500000], ["1.500.000,0", 1500000], ["1.500.000", 1500000], ["1,500,000", 1500000],
  ["1 500 000", 1500000], ["1\u00a0500\u00a0000,00", 1500000], ["1.500", 1500], ["1,500", 1500], ["1500", 1500], [" 1500 ", 1500], ["1500,00", 1500], ["1500000.00", 1500000],
  ["(1.000)", -1000], ["-1.000", -1000], ["", null],
  ["100,50", null], ["100.50", null], ["1.50", null], ["1500000,5", null], ["1.500.000,50", null], ["1.500.000.00", null], ["1.500.00", null], ["15.00.000", null],
  ["1.500,000.00", null], ["1500.000", null], ["0.500", null], ["1.500.000,000", null], ["1 5", null], ["1..500", null], [".500", null], ["500.", null],
  ["1.5e6", null], ["một triệu", null], ["1500đ", null], ["--5", null],
];
const VOUCHER = ["Loại chứng từ", "Số chứng từ", "Ngày", "Diễn giải", "TK Nợ", "TK Có", "Số tiền"];
const STOCK = ["Mã hàng", "Mã kho", "Ngày", "Số lượng", "Giá trị"];

describe("PGV-14: xem trước tệp Excel", () => {
  it.each(MONEY)("số tiền dạng chữ %j", (t, want) => expect(wholeOf(t)).toBe(want));
  it("ô kiểu số giữ như cũ", () => expect([wholeOf(1500000), wholeOf(5.5)]).toEqual([1500000, null]));

  it("ô tiền sai thì nêu cột và nội dung ô", () => {
    const c = check("vouchers", [VOUCHER, ["PC", "1", "05/12/2026", "", "331", "111", "100,50"], ["PC", "2", "05/12/2026", "", "331", "111", "1.500.000,00"]]);
    expect(c.rows[0].bad.join()).toContain("Số tiền: không đọc được “100,50”");
    expect([c.bad, c.total]).toEqual([1, 1500000]);
  });

  it("số lượng: “1.000” là 1000 và nói rõ cách hiểu; “1,250” phải hỏi lại", () => {
    const c = check("stock-opening", [STOCK, ["H1", "K1", "01/01/2026", "1.000", "10.000.000"], ["H2", "K1", "01/01/2026", "1,250", "1.000"], ["H3", "K1", "01/01/2026", "10,5", "1.000"]]);
    expect(c.rows[0].cells[3]).toBe("1.000 (hiểu là 1000)");
    expect(c.rows[1].bad.join()).toMatch(/Số lượng: “1,250” có thể là 1250 hoặc 1,25/);
    expect(c.rows[2].bad).toEqual([]);
    expect(c.rows[2].cells[3]).toBe("10,5");
  });

  it("tỷ giá “25.400” không rõ là 25400 hay 25,4", () => {
    const c = check("rates", [["Tiền tệ", "Ngày", "Tỷ giá"], ["USD", "05/03/2026", "25.400"], ["USD", "06/03/2026", "25.400,50"]]);
    expect(c.rows.map((r) => r.bad.length)).toEqual([1, 0]);
    expect(c.rows[0].bad[0]).toContain("25400 hoặc 25,4");
  });

  it("tệp quá 100.000 dòng thì báo trước", () => {
    const c = check("rates", [["Tiền tệ", "Ngày", "Tỷ giá"], ...Array.from({ length: 3 }, () => ["USD", "05/03/2026", 1] as Cell[])]);
    expect(c.warn.join()).not.toContain("100.000");
    const all = rows([["Tiền tệ", "Ngày", "Tỷ giá"], ["USD", "05/03/2026", 1]]); all[1].n = 100002;
    expect(checkImport("rates", all, {}, String).warn.join()).toContain("tối đa 100.000 dòng");
  });

  it("hiện tổng từng cột tiền để đối chiếu với tệp", async () => {
    table = [["Mã nhân viên", "Họ tên", "", "", "", "", "", "", "Lương thường kỳ", "Lương đóng bảo hiểm", "Ngày bắt đầu"], ["NV1", "An", "", "", "", "", "", "", "10.000.000,00", 5000000, "01/01/2026"], ["NV2", "Bình", "", "", "", "", "", "", 12000000, "5.500.000", "01/01/2026"]];
    render(<ImportPreview kind="employees" file={new File(["x"], "nv.xlsx")} known={{}} busy={false} onImport={() => undefined} onCancel={() => undefined} />);
    const t = await screen.findByLabelText("Tổng từng cột tiền");
    expect(t.textContent).toContain("Lương thường kỳ: 22.000.000");
    expect(t.textContent).toContain("Lương đóng bảo hiểm: 10.500.000");
  });

  it("sao kê ngoại tệ: tổng tiền vào, tiền ra có phần lẻ", () => {
    const c = check("bank-statement", [["Ngày", "Diễn giải", "Số tham chiếu", "Tiền vào", "Tiền ra"], ["05/01/2026", "", "", "1.250,50", ""], ["05/01/2026", "", "", "", "1,000.25"], ["06/01/2026", "", "", 10, ""], ["06/01/2026", "", "", "12.50.30", ""]]);
    expect(c.totals).toEqual([{ name: "Tiền vào", total: 1260.5 }, { name: "Tiền ra", total: 1000.25 }]);
    expect(c.rows.map((r) => r.bad.length)).toEqual([0, 0, 0, 1]);
  });
});
