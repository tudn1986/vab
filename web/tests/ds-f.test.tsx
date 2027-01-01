import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { condText, matchCell, parseDay, parseFilter, toCond } from "../src/rowfilter";
import { DataTable, type Col } from "../src/components/DataTable";
import { VoucherList } from "../src/modules/VoucherList";
import { CATALOG, find, mockApi, renderApp, ON_MODERN } from "./helpers";

afterEach(cleanup);
beforeEach(() => { history.replaceState(null, "", "#/cash/list"); sessionStorage.clear(); });

describe("rowfilter.ts", () => {
  it("hiểu ngày, tháng, năm, khoảng", () => {
    expect(parseDay("05/12/2026")).toEqual(["2026-12-05", "2026-12-05"]);
    expect(parseDay("02/2024")).toEqual(["2024-02-01", "2024-02-29"]);
    expect(parseDay("2026")).toEqual(["2026-01-01", "2026-12-31"]);
    expect(parseDay("31/02/2026")).toBeNull();
    expect(toCond("posting_date", "date", "12/2026")).toEqual({ field: "posting_date", op: "between", value: ["2026-12-01", "2026-12-31"] });
    expect(toCond("posting_date", "date", ">05/12/2026")).toEqual({ field: "posting_date", op: "after", value: "2026-12-05" });
    expect(toCond("posting_date", "date", ">=05/12/2026")).toEqual({ field: "posting_date", op: "after", value: "2026-12-04" });
    expect(toCond("posting_date", "date", "hôm qua")).toBe("bad");
  });
  it("số tiền: bằng, từ, đến, khoảng, khác 0", () => {
    expect(toCond("total", "amount", "1.000.000")).toEqual({ field: "total", op: "eq", value: 1000000 });
    expect(toCond("total", "amount", ">1000")).toEqual({ field: "total", op: "gte", value: 1001 });
    expect(toCond("total", "amount", "<=500")).toEqual({ field: "total", op: "lte", value: 500 });
    expect(toCond("total", "amount", "5000..1000")).toEqual({ field: "total", op: "between", value: [1000, 5000] });
    expect(toCond("total", "amount", "!0")).toEqual({ field: "total", op: "nonzero" });
    expect(toCond("total", "amount", "abc")).toBe("bad");
    const t = parseFilter("amount", ">=1000");
    expect(t !== null && t !== "bad" && matchCell(t, "1.000")).toBe(true);
    expect(t !== null && t !== "bad" && matchCell(t, "999")).toBe(false);
  });
  it("tài khoản, chữ; viết lại điều kiện đang áp thành chữ", () => {
    expect(toCond("debit_account", "account", "642")).toEqual({ field: "debit_account", op: "prefix", value: "642" });
    expect(toCond("debit_account", "account", "111, 112")).toEqual({ field: "debit_account", op: "in", value: ["111", "112"] });
    expect(toCond("memo", "text", "!điện")).toEqual({ field: "memo", op: "not_contains", value: "điện" });
    expect(toCond("memo", "text", "Chi*")).toEqual({ field: "memo", op: "starts", value: "Chi" });
    expect(condText({ field: "posting_date", op: "between", value: ["2026-12-01", "2026-12-31"] })).toBe("01/12/2026..31/12/2026");
    expect(condText({ field: "total", op: "gte", value: 5 })).toBe(">=5");
    const w = parseFilter("text", "tien dien");
    expect(w !== null && w !== "bad" && matchCell(w, "Chi trả tiền điện")).toBe(true);
  });
});

interface Row { d: string; memo: string; amt: number; bal: number }
const ROWS: Row[] = [
  { d: "01/12/2026", memo: "Thu tiền bán hàng", amt: 5_000_000, bal: 5_000_000 },
  { d: "03/12/2026", memo: "Chi trả tiền điện", amt: 900_000, bal: 4_100_000 },
  { d: "10/12/2026", memo: "Tạm ứng", amt: 300_000, bal: 3_800_000 },
];
const COLS: Col<Row>[] = [
  { key: "d", title: "Ngày", render: (r) => r.d },
  { key: "memo", title: "Diễn giải", render: (r) => r.memo },
  { key: "amt", title: "Số tiền", align: "right", render: (r) => r.amt.toLocaleString("vi-VN"), sum: (r) => r.amt },
  { key: "bal", title: "Tồn", align: "right", render: (r) => r.bal.toLocaleString("vi-VN"), running: true },
];

describe("Hàng lọc tại chỗ (bảng báo cáo, danh sách không phân trang)", () => {
  it.skipIf(ON_MODERN)("có hàng lọc dưới tiêu đề; gõ chữ không dấu lọc dòng, dòng tổng là phần đang lọc, ẩn cột lũy kế", () => {
    render(<DataTable cols={COLS} rows={ROWS} rowKey={(r) => r.d} exportTitle="Sổ quỹ" />);
    const memo = screen.getByRole("textbox", { name: "Lọc theo Diễn giải" });
    fireEvent.change(memo, { target: { value: "tien" } });
    expect(screen.queryByText("Tạm ứng")).toBeNull();
    expect(screen.getByText("Chi trả tiền điện")).toBeTruthy();
    expect(document.querySelector("tfoot")!.textContent).toContain("Cộng phần đang lọc (2/3 dòng)");
    expect(document.querySelector("tfoot")!.textContent).toContain("5.900.000");
    expect(screen.queryByText("Tồn")).toBeNull();
    expect(screen.getByRole("status").textContent).toContain("ẩn cột Tồn");
  });
  it.skipIf(ON_MODERN)("lọc số tiền, ngày theo tháng; Esc xóa điều kiện; không dòng nào khớp có nút Bỏ lọc", () => {
    render(<DataTable cols={COLS} rows={ROWS} rowKey={(r) => r.d} exportTitle="Sổ quỹ" />);
    const amt = screen.getByRole("textbox", { name: "Lọc theo Số tiền" });
    fireEvent.change(amt, { target: { value: "<1.000.000" } });
    expect(screen.queryByText("Thu tiền bán hàng")).toBeNull();
    fireEvent.keyDown(amt, { key: "Escape" });
    expect(screen.getByText("Thu tiền bán hàng")).toBeTruthy();
    fireEvent.change(screen.getByRole("textbox", { name: "Lọc theo Ngày" }), { target: { value: "11/2026" } });
    expect(screen.getByText(/Không có dòng khớp hàng lọc/)).toBeTruthy();
    fireEvent.click(screen.getAllByRole("button", { name: "Bỏ lọc" })[0]);
    expect(screen.getByText("Tạm ứng")).toBeTruthy();
  });
  it.skipIf(ON_MODERN)("nút sắp xếp trong hàng lọc", () => {
    render(<DataTable cols={COLS} rows={ROWS} rowKey={(r) => r.d} exportTitle="Sổ quỹ" />);
    const btn = document.querySelectorAll<HTMLButtonElement>(".filterrow .fsort")[2];
    fireEvent.click(btn);
    const memos = [...document.querySelectorAll("tbody tr td:nth-child(2)")].map((t) => t.textContent);
    expect(memos).toEqual(["Tạm ứng", "Chi trả tiền điện", "Thu tiền bán hàng"]);
  });
  it("bảng nhỏ trong hộp thoại (không xuất Excel) không có hàng lọc", () => {
    render(<DataTable cols={COLS} rows={ROWS} rowKey={(r) => r.d} noExport />);
    expect(screen.queryByRole("textbox", { name: "Lọc theo Diễn giải" })).toBeNull();
  });
});

const R = (id: string, no: string, memo: string, total: number) => ({
  id, voucher_no: no, voucher_type: no.startsWith("PT") ? "PT" : "PC", posting_date: "2026-03-02", voucher_date: "2026-03-02", memo, status: "posted", total,
  debit_account: no.startsWith("PT") ? "111" : "6428", credit_account: no.startsWith("PT") ? "511" : "111", object_name: "", currency: "VND",
});
const PAGE = {
  rows: [R("v1", "PT001", "Thu tiền bán hàng", 20_000_000), R("v2", "PC001", "Chi trả tiền điện", 900_000)],
  total: 2, vouchers: 2, lines: 2,
  totals: { posted_receipt: 20_000_000, posted_payment: 900_000, posted_other: 0, unposted_receipt: 0, unposted_payment: 0, unposted_other: 0, unposted_count: 0, cancelled_count: 0, sums: { total: 20_900_000 } },
  status_counts: { posted: 2 },
};

describe("Hàng lọc ở danh sách chứng từ (lọc ở lõi)", () => {
  it.skipIf(ON_MODERN)("gõ ở hàng lọc rồi Enter: gửi điều kiện cho lõi, hiện thẻ lọc; chữ không hiểu được thì báo đỏ", async () => {
    const calls = mockApi({ ...CATALOG, "GET /vouchers/grid": PAGE, "GET /view-templates": [], "GET /view-templates/default": { screen: "x", key: "" } });
    renderApp(<VoucherList types={["PT", "PC"]} addLabel="Thu tiền" />);
    expect(await screen.findByText("Chi trả tiền điện")).toBeTruthy();
    const box = screen.getByRole("textbox", { name: "Lọc theo TK Nợ" });
    fireEvent.change(box, { target: { value: "642" } });
    fireEvent.keyDown(box, { key: "Enter" });
    await waitFor(() => {
      const f = find(calls, "GET /vouchers/grid").at(-1)!.url.searchParams.get("filter");
      expect(JSON.parse(f!)).toEqual([{ field: "debit_account", op: "prefix", value: "642" }]);
    });
    expect(await screen.findByText(/TK Nợ bắt đầu bằng 642/)).toBeTruthy();
    const amt = screen.getByRole("textbox", { name: "Lọc theo Số tiền" });
    fireEvent.change(amt, { target: { value: "abc" } });
    fireEvent.keyDown(amt, { key: "Enter" });
    expect(amt.getAttribute("aria-invalid")).toBe("true");
  });
});
