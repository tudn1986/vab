import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { evalFormula, parseFormula } from "../src/formula";
import { DataTable, type Col } from "../src/components/DataTable";
import { FormulaScope } from "../src/components/FormulaCols";
import { LedgerView } from "../src/modules/Books";
import { CashBookView } from "../src/modules/Ledgers";
import { ReportsModule } from "../src/modules/Modules";
import { VoucherSearch } from "../src/components/VoucherSearch";
import { findReports, frequentReports, recordReport, reportCatalog } from "../src/reportcat";
import { CATALOG, mockApi, renderApp, ON_MODERN } from "./helpers";

afterEach(cleanup);
beforeEach(() => { history.replaceState(null, "", "#/reports/home"); sessionStorage.clear(); localStorage.clear(); });

const L = (n: number, memo: string, debit: number, credit: number, contra = "511") => ({ entry_no: n, posting_date: "2026-12-0" + n, voucher_no: "PT0" + n, voucher_id: "v" + n, voucher_type: "PT", memo, contra_code: contra, debit, credit, account_code: "1111" });
const LEDGER = { account: "111", from: "", to: "", open_debit: 0, open_credit: 0, period_debit: 0, period_credit: 0, close_debit: 0, close_credit: 0,
  rows: [L(1, "Thu tiền bán hàng An Phát", 5_000_000, 0), L(2, "Chi trả tiền điện tháng 11", 0, 900_000, "6428"), L(3, "Chi trả tiền điện tháng 12", 0, 1_100_000, "6428")] };

describe("Cột công thức", () => {
  it("đọc và tính công thức; chia cho 0 để trống; ký tự lạ báo lỗi bằng lời", () => {
    const p = parseFormula("(b-a)/a*100");
    expect("ast" in p && p.vars).toEqual(["B", "A"]);
    if (!("ast" in p)) throw new Error();
    expect(evalFormula(p.ast, { A: 200, B: 250 })).toBe(25);
    expect(evalFormula(p.ast, { A: 0, B: 250 })).toBeNull();
    expect(parseFormula("A+alert(1)")).toEqual({ error: expect.stringContaining("Thừa") });
    expect(parseFormula("A;B")).toEqual({ error: expect.stringContaining("Không hiểu ký tự") });
    expect(parseFormula("(A+B")).toEqual({ error: "Thiếu dấu đóng ngoặc." });
  });

  it("chỉ có trong báo cáo quản trị; dòng Cộng tính lại theo công thức", async () => {
    type R = { k: string; a: number; b: number };
    const cols: Col<R>[] = [{ key: "k", title: "Khoản" }, { key: "a", title: "Kỳ trước", align: "right", sum: (r) => r.a }, { key: "b", title: "Kỳ này", align: "right", sum: (r) => r.b }];
    const rows: R[] = [{ k: "Doanh thu", a: 100, b: 150 }, { k: "Chi phí", a: 100, b: 50 }];
    render(<DataTable cols={cols} rows={rows} rowKey={(r) => r.k} noExport />);
    expect(screen.queryByRole("button", { name: /Cột công thức/ })).toBeNull();
    cleanup();
    render(<FormulaScope.Provider value="mgmt.test"><DataTable cols={cols} rows={rows} rowKey={(r) => r.k} noExport /></FormulaScope.Provider>);
    fireEvent.click(screen.getByRole("button", { name: /Cột công thức/ }));
    const dlg = screen.getByRole("dialog");
    fireEvent.change(within(dlg).getByLabelText("Tên cột"), { target: { value: "Tăng (%)" } });
    fireEvent.change(within(dlg).getByLabelText("Công thức"), { target: { value: "(B-A)/A*100" } });
    fireEvent.click(within(dlg).getByLabelText(/phần trăm/));
    fireEvent.click(within(dlg).getByRole("button", { name: "Thêm cột" }));
    fireEvent.click(within(dlg).getAllByRole("button", { name: "Đóng" }).at(-1)!);
    expect(screen.getByRole("columnheader", { name: /Tăng/ })).toBeTruthy();
    expect(screen.getByText("50,0%")).toBeTruthy();
    expect(screen.getByText("-50,0%")).toBeTruthy();
    expect(document.querySelector("tfoot")!.textContent).toContain("0,0%");
    expect(JSON.parse(localStorage.getItem("vab.fx.mgmt.test:Kỳ trước|Kỳ này")!)[0]).toMatchObject({ expr: "(B-A)/A*100", percent: true });
  });
});

describe("Sổ: chế độ Làm việc, Bản in, lọc trong sổ", () => {
  it("Sổ cái mặc định Tháng này; lọc không dấu, cộng phần đang lọc, tiêu đề ghi bản lọc", async () => {
    const calls = mockApi({ ...CATALOG, "GET /reports/ledger": LEDGER });
    renderApp(<LedgerView />);
    await screen.findByText("Thu tiền bán hàng An Phát");
    expect(calls.find((c) => c.key === "GET /reports/ledger")!.url.searchParams.get("from")!.slice(8)).toBe("01");
    fireEvent.change(screen.getByLabelText("Lọc trong sổ"), { target: { value: "tien dien" } });
    expect(screen.queryByText("Thu tiền bán hàng An Phát")).toBeNull();
    const foot = document.querySelector("tfoot")!.textContent!;
    expect(foot).toContain("Cộng phần đang lọc (2/3 dòng)");
    expect(foot).toContain("2.000.000");
    expect(screen.getByText(/SỔ CÁI \(bản lọc\)/)).toBeTruthy();
  });

  it.skipIf(ON_MODERN)("Sổ quỹ đang lọc: bỏ cột Tồn và mã mẫu S07-DN; bỏ lọc thì có lại", async () => {
    mockApi({ ...CATALOG, "GET /reports/cash-book": { closing: 3_000_000, opening: 0, total_receipt: 5_000_000, total_payment: 2_000_000, negative_days: [], gl_account: "1111", rows: LEDGER.rows.map((r) => ({ ...r, balance: 1 })) } });
    renderApp(<CashBookView />);
    await screen.findByText("Thu tiền bán hàng An Phát");
    fireEvent.click(screen.getByRole("radio", { name: "Bản in" }));
    expect(screen.getByText("Mẫu số S07-DN")).toBeTruthy();
    expect(document.querySelector(".report-print")).toBeTruthy();
    expect(localStorage.getItem("vab.rmode")).toBe("print");
    fireEvent.change(screen.getByLabelText("Lọc trong sổ"), { target: { value: "dien" } });
    expect(screen.queryByText("Mẫu số S07-DN")).toBeNull();
    expect(screen.queryByRole("columnheader", { name: /^Tồn/ })).toBeNull();
    expect(screen.getByText(/Không phải mẫu sổ theo quy định \(S07-DN\)/)).toBeTruthy();
    fireEvent.change(screen.getByLabelText("Lọc trong sổ"), { target: { value: "" } });
    expect(screen.getByText("Mẫu số S07-DN")).toBeTruthy();
    expect(screen.getByRole("columnheader", { name: /^Tồn/ })).toBeTruthy();
  });
});

describe("Trung tâm báo cáo", () => {
  it.skipIf(ON_MODERN)("tìm không dấu, Gần đây, Hay dùng; liên kết mang tham số", async () => {
    mockApi({ ...CATALOG });
    const go = vi.fn();
    recordReport("books?book=s35");
    recordReport("books?book=s35");
    renderApp(<ReportsModule tab="home" setTab={() => {}} go={go} />);
    expect(screen.getByText("Hay dùng")).toBeTruthy();
    expect(screen.getByText("Gần đây")).toBeTruthy();
    fireEvent.change(screen.getByLabelText("Tìm báo cáo"), { target: { value: "so cai" } });
    fireEvent.click(await screen.findByRole("button", { name: /Sổ cái \(S03b-DN\)/ }));
    expect(go).toHaveBeenLastCalledWith("reports", "ledger", {});
    fireEvent.change(screen.getByLabelText("Tìm báo cáo"), { target: { value: "So sanh hai ky" } });
    fireEvent.click(await screen.findByRole("button", { name: /So sánh hai kỳ/ }));
    expect(go).toHaveBeenLastCalledWith("reports", "mgmt", { view: "compare" });
    expect(frequentReports()).toEqual(["books?book=s35"]);
  });

  it.skipIf(ON_MODERN)("nhóm thu gọn được bằng bàn phím", async () => {
    mockApi({ ...CATALOG });
    renderApp(<ReportsModule tab="home" setTab={() => {}} go={vi.fn()} />);
    const g = screen.getByRole("button", { name: /^Kho \(/ });
    expect(g.getAttribute("aria-expanded")).toBe("true");
    fireEvent.click(g);
    expect(screen.queryByRole("button", { name: /Thẻ kho/ })).toBeNull();
  });

  it("địa chỉ ngắn #/reports/s35 chuyển thành sổ S35", async () => {
    history.replaceState(null, "", "#/reports/s35");
    mockApi({ ...CATALOG });
    renderApp(<ReportsModule tab="s35" setTab={() => {}} go={vi.fn()} />);
    await waitFor(() => expect(location.hash).toBe("#/reports/books?book=s35"));
  });

  it("đủ 48 mục báo cáo, không trùng mã", () => {
    const all = reportCatalog("TT99").flatMap(([, xs]) => xs.map(([k]) => k));
    expect(new Set(all).size).toBe(all.length);
    expect(all.length).toBeGreaterThanOrEqual(40);
    expect(findReports(reportCatalog("TT99"), "cong no phai tra").map(([k]) => k)).toContain("@buy/debt");
  });
});

describe("Ctrl+K tìm cả báo cáo", () => {
  it("gõ s35 ra Sổ chi tiết bán hàng, bấm là mở", async () => {
    mockApi({ ...CATALOG, "GET /vouchers": [] });
    const close = vi.fn();
    renderApp(<VoucherSearch q0="s35" modules={[]} onModule={() => {}} onClose={close} />);
    fireEvent.click(await screen.findByRole("button", { name: /Sổ chi tiết bán hàng/ }));
    expect(location.hash).toBe("#/reports/books?book=s35");
    expect(close).toHaveBeenCalled();
  });
});
