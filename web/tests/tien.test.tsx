import { cleanup, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it } from "vitest";
import { BankRecView, parseStmtLines } from "../src/modules/BankRec";
import { batchText, blankVLine, buildBankVoucher } from "../src/modules/BankVoucher";
import { buildPlan, CashForecastScreen, pivot, type FlowItem } from "../src/modules/CashForecast";
import { buildLoan, type LForm } from "../src/modules/Loans";
import { buildInterest, buildLoanVoucher, InterestDialog, type InterestLine } from "../src/modules/LoanWork";
import { CATALOG, find, mockApi, renderApp } from "./helpers";

afterEach(cleanup);
const line = (id: number, amount: number, description: string, more: object = {}) => ({ id, date: "2026-12-05", amount, description, reference: "", entry_no: null, line_no: null, voucher_no: null, match_id: null, suggestion: null, ...more });
const rec = (over: object = {}) => ({
  account: "1121", currency: "", minor_units: 0, from: "2026-12-01", to: "2026-12-31", book_balance: 5_000_000, book_unmatched: 5_000_000, stmt_unmatched: 4_978_000,
  statement: [line(1, 3_000_000, "Đợt 1"), line(2, 2_000_000, "Đợt 2"), line(3, -22_000, "Phí SMS", { suggestion: { rule_id: 1, contra_account: "6428", object: null, object_code: "", memo: "Phí ngân hàng" } })],
  book: [{ date: "2026-12-05", entry_no: 7, line_no: 1, amount: 5_000_000, memo: "Khách trả", voucher_no: "BC1", stmt_id: null }], ...over,
});
const base = () => ({ ...CATALOG, "GET /bank-accounts": [], "GET /company": { foreign_enabled: true, functional_currency: "VND" }, "GET /currencies": [{ code: "VND", name: "", minor_units: 0, active: true }, { code: "USD", name: "", minor_units: 2, active: true }] });

describe("đối chiếu ngân hàng theo nhóm", () => {
  it("chỉ ghép được khi tổng hai bên bằng nhau, gửi cả nhóm", async () => {
    const calls = mockApi({ ...base(), "GET /bank/reconciliation": rec(), "POST /bank/match-group": { ok: true } });
    renderApp(<BankRecView />);
    const u = userEvent.setup();
    const btn = () => screen.getByRole("button", { name: "Ghép dòng đã chọn" }) as HTMLButtonElement;
    await u.click(await screen.findByLabelText("Chọn sao kê 1"));
    await u.click(screen.getByLabelText("Chọn dòng sổ 7/1"));
    expect(btn().disabled).toBe(true);
    expect(screen.getByText(/lệch -2\.000\.000/)).toBeTruthy();
    await u.click(screen.getByLabelText("Chọn sao kê 2"));
    expect(btn().disabled).toBe(false);
    await u.click(btn());
    await waitFor(() => expect(find(calls, "POST /bank/match-group")[0]?.body).toEqual({ stmt_ids: [1, 2], book: [{ entry_no: 7, line_no: 1 }] }));
  });

  it("lập chứng từ từ dòng sao kê, điền sẵn TK theo quy tắc; hai chiều tiền thì không lập được", async () => {
    const calls = mockApi({ ...base(), "GET /accounts": [...CATALOG["GET /accounts"], { id: "a6428", code: "6428", name: "Chi phí khác", active: true, parent: null, object_kind: null }], "GET /bank/reconciliation": rec(), "POST /bank/vouchers": { voucher_no: "BN9" } });
    renderApp(<BankRecView />);
    const u = userEvent.setup();
    await u.click(await screen.findByLabelText("Chọn sao kê 3"));
    await u.click(screen.getByLabelText("Chọn sao kê 1"));
    expect((screen.getByRole("button", { name: "Lập chứng từ" }) as HTMLButtonElement).disabled).toBe(true);
    await u.click(screen.getByLabelText("Chọn sao kê 1"));
    await u.click(screen.getByRole("button", { name: "Lập chứng từ" }));
    const dlg = within(await screen.findByRole("dialog"));
    await u.click(dlg.getByRole("button", { name: "Cất và ghi sổ" }));
    await waitFor(() => expect(find(calls, "POST /bank/vouchers")[0]?.body).toMatchObject({ stmt_ids: [3], date: "2026-12-05", memo: "Phí ngân hàng", lines: [{ account: "6428", amount: 22_000, invoice: null }] }));
    expect(await screen.findByText(/BN9/)).toBeTruthy();
  });

  it("tài khoản theo dõi ngoại tệ: chọn USD thì hỏi lõi theo USD và hiện số lẻ", async () => {
    const acc = CATALOG["GET /accounts"].map((a) => (a.code === "1121" ? { ...a, track_fx: true } : a));
    const calls = mockApi({ ...base(), "GET /accounts": acc, "GET /bank/reconciliation": (_: unknown, url: URL) => (url.searchParams.get("currency") === "USD" ? rec({ currency: "USD", minor_units: 2, statement: [line(5, 100_050, "TT in")], book: [] }) : rec()) });
    renderApp(<BankRecView />);
    await userEvent.setup().selectOptions(await screen.findByLabelText("Loại tiền sao kê"), "USD");
    expect((await screen.findAllByText("1.000,5")).length).toBe(2);
    expect(find(calls, "GET /bank/reconciliation").at(-1)?.url.searchParams.get("currency")).toBe("USD");
  });

  it("dòng sao kê gõ tay bằng ngoại tệ tính theo đơn vị nhỏ nhất", () => {
    expect(parseStmtLines([{ date: "2026-12-02", amount: "-12,34", description: "Fee", reference: "" }], 2)).toEqual([{ date: "2026-12-02", amount: -1234, description: "Fee", reference: "" }]);
  });

  it("thân chứng từ: tổng gồm thuế phải bằng sao kê, hóa đơn không đi với ngoại tệ", () => {
    const l = { ...blankVLine("2026-12-05", 20_000), account: "6428", inv: true, vatAmount: 2_000, series: "C26T", number: "1", seller: "NH", mst: "01" };
    const f = { date: "2026-12-05", memo: "Phí", object: "", rate: "", lines: [l] };
    expect(buildBankVoucher([3], 22_000, f, false).body).toMatchObject({ lines: [{ amount: 20_000, vat_code: "10", vat_amount: 2_000, invoice: { number: "1" } }] });
    expect(buildBankVoucher([3], 20_000, f, false).error).toMatch(/phải bằng/);
    expect(buildBankVoucher([3], 22_000, f, true).error).toMatch(/hóa đơn/);
    expect(batchText({ created: [{}], skipped: [{ stmt_id: 3, reason: "thiếu TK" }] }, [line(3, -1, "Phí")])).toBe("Đã lập 1 chứng từ.\nBỏ qua dòng 05/12/2026 Phí: thiếu TK");
  });
});

describe("khế ước: lãi và chứng từ", () => {
  const il = { contract_id: 1, code: "KU01", name: "Vay", side: "borrow", lender_code: "NH", lender_name: "Ngân hàng", from: "2026-03-01", to: "2026-03-31", segments: [{ from: "2026-03-01", to: "2026-03-31", days: 31, balance: 73_000_000, rate: "10", interest: 620_000 }], computed: 620_000, interest_account: "635", accrual_account: "335", note: "" } as InterestLine;

  it("số lãi khác số tính được phải có lý do", () => {
    expect(buildInterest("a", "b", [il], { 1: { on: true, amount: 620_000, note: "" } }).body).toEqual({ from: "a", to: "b", contracts: [{ contract_id: 1, amount: null, note: "" }] });
    expect(buildInterest("a", "b", [il], { 1: { on: true, amount: 600_000, note: "" } }).error).toMatch(/lý do/);
    expect(buildInterest("a", "b", [il], { 1: { on: false, amount: 1, note: "" } }).error).toMatch(/ít nhất/);
  });

  it("màn tính lãi hiện từng khoảng dư nợ và ghi sổ", async () => {
    const calls = mockApi({ ...base(), "GET /loan-interest/preview": [il], "POST /loan-interest": [{ voucher_no: "PKT5" }] });
    let done = "";
    renderApp(<InterestDialog onClose={() => {}} onDone={(t) => { done = t; }} />);
    expect(await screen.findByText(/31 ngày × 73\.000\.000 × 10%/)).toBeTruthy();
    await userEvent.setup().click(screen.getByRole("button", { name: "Ghi sổ lãi" }));
    await waitFor(() => expect(find(calls, "POST /loan-interest")).toHaveLength(1));
    await waitFor(() => expect(done).toMatch(/PKT5/));
  });

  it("chứng từ khế ước và lần đổi lãi suất", () => {
    const f = { date: "2026-03-01", cash: "112", principal: 0, accrued: 5, interest: 0, memo: "" };
    expect(buildLoanVoucher("settle", f).body).toMatchObject({ accrued: 5 });
    expect(buildLoanVoucher("draw", f).error).toMatch(/gốc/);
    const l: LForm = { code: "CV", name: "Cho vay", lender: "DT", account: "", amount: 10, rate: "7", start: "2026-01-01", maturity: "2027-01-01", purpose: "", note: "", side: "lend", basis: 365, dayRule: "first", interest: "", accrual: "", rates: [{ k: "a", date: "2026-06-01", rate: "7,5" }] };
    expect(buildLoan(l, [], true).body).toMatchObject({ side: "lend", rates: [{ from_date: "2026-06-01", rate: "7.5" }] });
    expect(buildLoan({ ...l, rates: [{ k: "a", date: "2026-01-01", rate: "7,5" }] }, [], true).error).toMatch(/đổi lãi suất/);
  });
});

describe("dự báo dòng tiền", () => {
  const it0 = (source: string, amount: number, bucket: number): FlowItem => ({ date: "2026-12-30", bucket, source, amount, code: "", name: "", memo: source, plan_id: null });
  const items = [it0("receivable", 30, -1), it0("payable", -12, 0), it0("plan", -8, 1)];

  it("bảng nguồn theo kỳ, khoản quá hạn chỉ vào kỳ đầu khi có chọn", () => {
    expect(pivot(items, 2, false)).toEqual([{ source: "receivable", dir: "in", cells: [0, 0], overdue: 30 }, { source: "payable", dir: "out", cells: [12, 0], overdue: 0 }, { source: "plan", dir: "out", cells: [0, 8], overdue: 0 }]);
    expect(pivot(items, 2, true)[0].cells).toEqual([30, 0]);
    expect(buildPlan({ date: "2026-12-30", direction: "out", amount: 0, memo: "x", repeat: "none", until: "" }).error).toBeTruthy();
  });

  it("cảnh báo ngày thiếu tiền và lọc chi tiết theo kỳ", async () => {
    mockApi({ ...base(), "GET /cash-plans": [], "GET /cash-forecast": { as_of: "2026-12-25", step: "week", with_overdue: false, opening: 10, accounts: [], overdue_in: 30, overdue_out: 0, lowest: -10, lowest_on: "2027-01-07", items, buckets: [{ from: "2026-12-26", to: "2026-12-31", opening: 10, inflow: 0, outflow: 12, closing: -2 }, { from: "2027-01-01", to: "2027-01-07", opening: -2, inflow: 0, outflow: 8, closing: -10 }] } });
    renderApp(<CashForecastScreen />);
    expect(await screen.findByText(/Đến 07\/01\/2027 thiếu khoảng 10 đồng/)).toBeTruthy();
    expect(screen.getByText("receivable")).toBeTruthy();
    await userEvent.setup().click(screen.getByRole("button", { name: "26/12 đến 31/12" }));
    expect(screen.queryByText("receivable")).toBeNull();
    expect(screen.getByText("payable")).toBeTruthy();
  });
});
