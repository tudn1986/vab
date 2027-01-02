import { readFileSync } from "node:fs";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { DataTable, ReportExcel, type Col } from "../src/components/DataTable";
import { CashBookView, DepositBookView, DetailLedgerView, SetBookView } from "../src/modules/Ledgers";
import { ReportsModule } from "../src/modules/Modules";
import { BuyModule, SellModule } from "../src/modules/Trade";
import { pageTotals } from "../src/modules/VoucherList";
import type { VoucherRow } from "../src/types";
import { CATALOG, mockApi, renderApp, ON_MODERN } from "./helpers";

afterEach(cleanup);
beforeEach(() => { history.replaceState(null, "", "/"); sessionStorage.clear(); });

const row = (n: number, memo: string, debit = 0, credit = 0) => ({ account_code: "1111", contra_code: "131", debit, credit, entry_no: n, memo, posting_date: "2026-12-0" + n, voucher_id: "v" + n, voucher_no: "PT0" + n, voucher_type: "PT", balance: 0 });

describe("DS-01: cột Diễn giải của các sổ có chữ", () => {
  it("nhật ký thu tiền S03a1, S35, S36 (cùng khung bộ sổ)", async () => {
    mockApi({ ...CATALOG, "GET /reports/books/journal": { form: "S03a1-DN", from: "2026-12-01", to: "2026-12-31", note: "", sections: [{ account: "1111", name: "Tiền mặt", book: { account: "1111", open_debit: 0, open_credit: 0, period_debit: 5, period_credit: 0, close_debit: 5, close_credit: 0, rows: [row(1, "Thu tiền bán hàng An Phát", 5)] } }], summary: [] } });
    renderApp(<SetBookView />);
    expect(await screen.findByText("Thu tiền bán hàng An Phát")).toBeTruthy();
    expect(screen.getByText(/Số dư đầu kỳ: Nợ 0, Có 0/)).toBeTruthy();
  });
  it("sổ quỹ S07", async () => {
    mockApi({ ...CATALOG, "GET /reports/cash-book": { closing: 5, opening: 0, total_receipt: 5, total_payment: 0, negative_days: [], gl_account: "1111", rows: [{ ...row(1, "Thu tạm ứng thừa", 5), balance: 5 }] } });
    renderApp(<CashBookView />);
    expect(await screen.findByText("Thu tạm ứng thừa")).toBeTruthy();
  });
  it("sổ tiền gửi S08", async () => {
    history.replaceState(null, "", "#/reports/bank?bank=b1");
    mockApi({ ...CATALOG, "GET /bank-accounts": [{ id: "b1", code: "VCB", number: "001", bank_name: "VCB", gl_account: "1121", active: true }], "GET /reports/deposit-book": { bank_account: { id: "b1", code: "VCB", number: "001", bank_name: "VCB" }, opening: 0, closing: 7, total_debit: 7, total_credit: 0, rows: [{ ...row(1, "Khách trả tiền qua ngân hàng", 7), balance: 7 }] } });
    renderApp(<DepositBookView />);
    expect(await screen.findByText("Khách trả tiền qua ngân hàng")).toBeTruthy();
  });
  it("sổ chi tiết S38", async () => {
    history.replaceState(null, "", "#/reports/detail?account=131");
    mockApi({ ...CATALOG, "GET /reports/detail-ledger": [{ object_code: "KH1", object_name: "An Phát", opening: 0, closing: 5, rows: [{ ...row(1, "Bán hàng cho An Phát", 5), original_debit: 0, original_credit: 0 }] }],
      "GET /reports/ledger": { account: "131", open_debit: 0, open_credit: 0, period_debit: 5, period_credit: 0, close_debit: 5, close_credit: 0, rows: [row(1, "Bán hàng cho An Phát", 5)] } });
    renderApp(<DetailLedgerView />);
    expect(await screen.findByText("Bán hàng cho An Phát")).toBeTruthy();
  });
  it("mọi cột không tự vẽ ô phải trỏ tới trường có thật (không còn cột tên m)", () => {
    for (const f of ["src/modules/Ledgers.tsx", "src/modules/Books.tsx"]) {
      const src = readFileSync(f, "utf8");
      expect(src).not.toMatch(/key: "m", title: "Diễn giải" \}/);
    }
  });
});

describe("DS-02, DS-06: in đủ cột, dòng thấp", () => {
  const css = readFileSync("src/styles.css", "utf8");
  it("khi in bỏ thanh cuộn của lưới, chữ xuống dòng, sổ từ 8 cột in khổ ngang", () => {
    expect(css).toMatch(/@media print \{[^}]*\.xlhome/);
    expect(css).toMatch(/\.gridwrap \{ overflow: visible !important/);
    expect(css).toMatch(/@page wide \{ size: A4 landscape/);
    expect(css).toMatch(/\.listpage:has\(\.gridwrap\.wide\) \{ page: wide; \}/);
    expect(css).toMatch(/\.app, \.main, \.page, \.pagebody, \.listpage \{ height: auto !important/);
  });
  it("ô đánh dấu không cao 30 px", () => {
    expect(css).toMatch(/input\[type="checkbox"\], input\[type="radio"\] \{ height: auto;/);
  });
  it("bảng từ 8 cột được đánh dấu để in ngang", () => {
    const cols: Col<{ k: string }>[] = Array.from({ length: 8 }, (_, i) => ({ key: "c" + i, title: "Cột " + i, render: () => "x" }));
    const { container } = render(<DataTable cols={cols} rows={[{ k: "1" }]} rowKey={(r) => r.k} />);
    expect(container.querySelector(".gridwrap.wide")).toBeTruthy();
  });
});

describe("DS-03: dòng tổng danh sách thu, chi", () => {
  const v = (id: string, type: string, status: VoucherRow["status"], total: number) => ({ id, voucher_type: type, voucher_no: id, voucher_date: "2026-12-01", posting_date: "2026-12-01", memo: "", status, total }) as VoucherRow;
  it("tách thu với chi, bỏ chứng từ đã hủy, đếm chứng từ chưa ghi sổ", () => {
    const t = pageTotals([v("1", "PT", "posted", 100), v("2", "PC", "posted", 30), v("3", "PC", "cancelled", 999), v("4", "PT", "draft", 5)]);
    expect(t).toMatchObject({ count: 3, cancelled: 1, receipt: 105, payment: 30, hasOther: false, unposted: 1 });
  });
  it("chứng từ nghiệp vụ khác ghi riêng", () => {
    expect(pageTotals([v("1", "PKT", "posted", 10)])).toMatchObject({ other: 10, hasOther: true, receipt: 0, payment: 0 });
  });
});

describe("DS-04: mỗi liên kết mở đúng báo cáo", () => {
  it.skipIf(ON_MODERN)("trang Danh sách báo cáo: B02, B03, S35, S36 mang theo mẫu", async () => {
    mockApi({ ...CATALOG });
    const go = vi.fn();
    renderApp(<ReportsModule tab="home" setTab={() => {}} go={go} />);
    fireEvent.click(await screen.findByRole("button", { name: /kết quả hoạt động kinh doanh/ }));
    expect(go).toHaveBeenLastCalledWith("reports", "fs", { code: "B02" });
    fireEvent.click(screen.getByRole("button", { name: /lưu chuyển tiền tệ/ }));
    expect(go).toHaveBeenLastCalledWith("reports", "fs", { code: "B03" });
    fireEvent.click(screen.getByRole("button", { name: /S35-DN/ }));
    expect(go).toHaveBeenLastCalledWith("reports", "books", { book: "s35" });
    fireEvent.click(screen.getByRole("button", { name: /S36-DN/ }));
    expect(go).toHaveBeenLastCalledWith("reports", "books", { book: "s36" });
    fireEvent.click(screen.getByRole("button", { name: /Tổng hợp công nợ phải trả/ }));
    expect(go).toHaveBeenLastCalledWith("buy", "debt", {});
  });
  it("Sổ cái TK 331 ở Mua hàng, TK 131 ở Bán hàng mở đúng tài khoản", async () => {
    mockApi({ ...CATALOG });
    const go = vi.fn();
    renderApp(<BuyModule tab="flow" setTab={() => {}} go={go} />);
    fireEvent.click(await screen.findByRole("button", { name: "Sổ cái TK 331" }));
    expect(go).toHaveBeenLastCalledWith("general", "ledger", { account: "331" });
    cleanup();
    renderApp(<SellModule tab="flow" setTab={() => {}} go={go} />);
    fireEvent.click(await screen.findByRole("button", { name: "Sổ cái TK 131" }));
    expect(go).toHaveBeenLastCalledWith("general", "ledger", { account: "131" });
  });
  it("bộ sổ đọc sổ đang xem từ địa chỉ trang", async () => {
    history.replaceState(null, "", "#/reports/books?book=s35");
    const calls = mockApi({ ...CATALOG, "GET /reports/books/sales": { form: "S35-DN", from: "", to: "", note: "", sections: [], summary: [] } });
    renderApp(<SetBookView />);
    expect(await screen.findByText("SỔ CHI TIẾT BÁN HÀNG")).toBeTruthy();
    await waitFor(() => expect(calls.some((c) => c.key === "GET /reports/books/sales")).toBe(true));
  });
});

type R = { k: string; d: string; amt: number; bal: number };
const COLS: Col<R>[] = [
  { key: "d", title: "Ngày", render: (r) => r.d, bookOrder: true },
  { key: "amt", title: "Thu", align: "right", render: (r) => String(r.amt) },
  { key: "bal", title: "Tồn", align: "right", render: (r) => String(r.bal), running: true },
];
const ROWS: R[] = [{ k: "1", d: "01/12/2026", amt: 5, bal: 5 }, { k: "2", d: "02/12/2026", amt: 9, bal: 14 }, { k: "3", d: "03/12/2026", amt: 1, bal: 15 }];

describe("DS-05: sắp xếp không làm hỏng số dư lũy kế", () => {
  it("sắp theo cột khác ngày thì ẩn cột Tồn, có nút Về thứ tự sổ", () => {
    render(<DataTable cols={COLS} rows={ROWS} rowKey={(r) => r.k} />);
    fireEvent.click(screen.getByRole("button", { name: /Thu/ }));
    expect(screen.queryByRole("columnheader", { name: /Tồn/ })).toBeNull();
    expect(screen.getByRole("status").textContent).toMatch(/ẩn cột Tồn/);
    fireEvent.click(screen.getByRole("button", { name: "Về thứ tự sổ" }));
    expect(screen.getByRole("columnheader", { name: /Tồn/ })).toBeTruthy();
  });
  it("sắp ngày tăng dần vẫn là thứ tự sổ, giữ cột Tồn", () => {
    render(<DataTable cols={COLS} rows={ROWS} rowKey={(r) => r.k} />);
    fireEvent.click(screen.getByRole("button", { name: /Ngày/ }));
    expect(screen.getByRole("columnheader", { name: /Tồn/ })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /Ngày/ }));
    expect(screen.queryByRole("columnheader", { name: /Tồn/ })).toBeNull();
  });
  it.skipIf(ON_MODERN)("dòng Cộng luôn ở cuối", () => {
    type T = { k: string; v: number };
    const rows = [{ k: "a", v: 1 }, { k: "b", v: 3 }, { k: "Cộng", v: 4 }];
    render(<DataTable<T> cols={[{ key: "k", title: "Chỉ tiêu", render: (r) => r.k }, { key: "v", title: "Số", align: "right", render: (r) => String(r.v) }]} rows={rows} rowKey={(r) => r.k} pinLast={(r) => r.k === "Cộng"} />);
    const btn = screen.getByRole("button", { name: /Số/ });
    fireEvent.click(btn); fireEvent.click(screen.getByRole("button", { name: /Số/ }));
    const body = screen.getAllByRole("row").slice(2);
    expect(within(body[body.length - 1]).getByText("Cộng")).toBeTruthy();
    expect(within(body[0]).getByText("b")).toBeTruthy();
  });
});

describe("DS-15, DS-18: một nút Excel; tiêu đề sắp xếp dùng bàn phím", () => {
  it("bảng trong báo cáo có nút Xuất Excel thì không có nút Excel nhỏ", () => {
    render(<ReportExcel.Provider value><DataTable cols={COLS} rows={ROWS} rowKey={(r) => r.k} /></ReportExcel.Provider>);
    expect(screen.queryByRole("button", { name: "Excel" })).toBeNull();
  });
  it("danh sách thường có nút Excel ngoài lưới; có thanh công cụ thì nút nằm trên thanh công cụ (Đợt 3)", () => {
    const { container } = render(<DataTable cols={COLS} rows={ROWS} rowKey={(r) => r.k} />);
    expect(container.querySelector(".xlbar button.gridxl")).toBeTruthy();
    expect(container.querySelector("table button.gridxl")).toBeNull();
    cleanup();
    const r = render(<div className="listpage"><div className="toolbar"><button>Thêm</button></div><DataTable cols={COLS} rows={ROWS} rowKey={(x) => x.k} /></div>);
    expect(r.container.querySelector(".toolbar button.gridxl")).toBeTruthy();
    expect(r.container.querySelector(".xlbar")).toBeNull();
  });
  it("tiêu đề sắp xếp là nút bấm; chỉ cột đang sắp mang aria-sort", () => {
    render(<DataTable cols={COLS} rows={ROWS} rowKey={(r) => r.k} />);
    const b = screen.getByRole("button", { name: /Thu/ });
    expect(b.tagName).toBe("BUTTON");
    expect(document.querySelectorAll("th[aria-sort]").length).toBe(0);
    fireEvent.click(b);
    const sorted = document.querySelectorAll("th[aria-sort]");
    expect(sorted.length).toBe(1);
    expect(sorted[0].getAttribute("aria-sort")).toBe("ascending");
  });
});
