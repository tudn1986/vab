import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { bookFor, buildHash, parseHash, rangeFrom, traceLabel, traceTarget } from "../src/drill";
import { checkVoucherNo, RenumberDialog, suggestionOf } from "../src/components/Renumber";
import { ApiError } from "../src/api";
import { StatementView, TrialBalanceView, VNo } from "../src/modules/Books";
import { DetailLedgerView } from "../src/modules/Ledgers";
import type { Account } from "../src/types";
import { CATALOG, fail, mockApi, renderApp } from "./helpers";

afterEach(cleanup);
beforeEach(() => { history.replaceState(null, "", "/"); sessionStorage.clear(); });

const acc = (id: string, code: string, parent: string | null, object_kind: Account["object_kind"] = null) =>
  ({ id, code, name: code, parent, active: true, object_kind }) as Account;
const ACCS = [acc("a131", "131", null, "customer"), acc("a111", "111", null), acc("a1111", "1111", "a111"), acc("a112", "112", null), acc("a331", "331", null, "supplier"), acc("a3311", "3311", "a331", "supplier")];

describe("địa chỉ trang mang bộ lọc báo cáo", () => {
  it("tách và dựng lại", () => {
    const h = buildHash("reports", "ledger", { account: "131", from: "2026-01-01", to: "2026-11-30", back: "Bảng cân đối tài khoản" });
    expect(parseHash(h)).toEqual({ mod: "reports", tab: "ledger", params: { account: "131", from: "2026-01-01", to: "2026-11-30", back: "Bảng cân đối tài khoản" } });
    expect(parseHash("#/reports/tb")).toEqual({ mod: "reports", tab: "tb", params: {} });
  });
  it("kỳ đọc từ tham số, sai định dạng thì dùng kỳ mặc định", () => {
    const def = { key: "year" as const, from: "2026-01-01", to: "2026-12-31" };
    expect(rangeFrom({ from: "2026-03-01", to: "2026-03-31" }, def)).toEqual({ key: "custom", from: "2026-03-01", to: "2026-03-31" });
    expect(rangeFrom({ from: "1/3/2026", to: "2026-03-31" }, def)).toBe(def);
  });
});

describe("xuống sổ nào", () => {
  it("TK chi tiết theo dõi đối tượng xuống sổ chi tiết, TK khác hoặc TK tổng hợp xuống sổ cái", () => {
    expect(bookFor("131", ACCS)).toBe("detail");
    expect(bookFor("331", ACCS)).toBe("ledger");
    expect(bookFor("3311", ACCS)).toBe("detail");
    expect(bookFor("111", ACCS)).toBe("ledger");
    expect(bookFor("999", ACCS)).toBe("ledger");
  });
  it("nguồn số dư xuống sổ từ đầu năm, nguồn phát sinh đúng kỳ, không tài khoản thì không xuống", () => {
    expect(traceTarget({ kind: "call", func: "DuNo", account: "111", values: [1] }, "2026-07-01", "2026-09-30", ACCS))
      .toEqual({ tab: "ledger", params: { account: "111", from: "2026-01-01", to: "2026-09-30", rk: "custom" } });
    expect(traceTarget({ kind: "call", func: "PsCo", account: "131", values: [1] }, "2026-07-01", "2026-09-30", ACCS))
      .toEqual({ tab: "detail", params: { account: "131", from: "2026-07-01", to: "2026-09-30", rk: "custom" } });
    expect(traceTarget({ kind: "call", func: "DuCoChiTiet", account: "331", values: [1] }, "2026-01-01", "2026-12-31", ACCS)?.tab).toBe("ledger");
    expect(traceTarget({ kind: "call", func: "KqChuaKetChuyen", account: "", values: [1] }, "2026-01-01", "2026-12-31", ACCS)).toBeNull();
    expect(traceTarget({ kind: "ref", code: "111", values: [1] }, "2026-01-01", "2026-12-31", ACCS)).toBeNull();
  });
  it("diễn giải nguồn bằng lời", () => {
    expect(traceLabel({ kind: "call", func: "DuNoChiTiet", account: "131", values: [] })).toBe("Số dư Nợ chi tiết theo đối tượng TK 131");
    expect(traceLabel({ kind: "call", func: "PsCo", account: "511", exclude: ["521"], values: [] })).toBe("Phát sinh Có TK 511, trừ đối ứng 521");
    expect(traceLabel({ kind: "ref", code: "110", values: [] })).toBe("Chỉ tiêu mã 110");
  });
});

describe("kiểm số chứng từ gõ tay", () => {
  it.each([["", "Nhập số chứng từ mới."], ["PT-TAY-01", ""], ["123456789012345678901", "Số chứng từ dài tối đa 20 ký tự."], ["PT\u000101", "Số chứng từ có ký tự không in được."]])("%s", (s, m) => expect(checkVoucherNo(s)).toBe(m));
  it("số gợi ý khi lõi báo trùng", () => {
    expect(suggestionOf(new ApiError(409, "voucher_no_taken", "trùng", { suggestion: "PT2026-00009" } as never))).toBe("PT2026-00009");
    expect(suggestionOf(new ApiError(400, "invalid_input", "x"))).toBeNull();
  });
});

describe("Sửa số chứng từ đã ghi sổ", () => {
  it("bắt nhập lý do, báo trùng kèm số gợi ý, rồi gửi số mới", async () => {
    let n = 0;
    const calls = mockApi({
      ...CATALOG,
      "POST /vouchers/v1/renumber": (b: { voucher_no: string }) => (n++ === 0 ? { __status: 409, code: "voucher_no_taken", message_vi: `Số chứng từ ${b.voucher_no} đã được dùng. Gợi ý: PT2026-00009.`, details: { suggestion: "PT2026-00009" } }
        : { voucher: { id: "v1", voucher_no: b.voucher_no, version: 4 }, allowed_actions: ["renumber"], warnings: [] }),
    });
    let done = "";
    renderApp(<RenumberDialog id="v1" current="PT2026-00001" version={3} posted onClose={() => undefined} onDone={(v) => { done = v.voucher.voucher_no; }} />);
    const dlg = screen.getByRole("dialog");
    fireEvent.change(within(dlg).getByLabelText("Số mới"), { target: { value: "PT2026-00002" } });
    await userEvent.setup().click(within(dlg).getByRole("button", { name: "Đổi số" }));
    expect(within(dlg).getByRole("alert").textContent).toMatch(/lý do/);
    fireEvent.change(within(dlg).getByLabelText("Lý do"), { target: { value: "đánh lại theo sổ giấy" } });
    await userEvent.setup().click(within(dlg).getByRole("button", { name: "Đổi số" }));
    await userEvent.setup().click(await within(dlg).findByRole("button", { name: "Dùng số PT2026-00009" }));
    await userEvent.setup().click(within(dlg).getByRole("button", { name: "Đổi số" }));
    await waitFor(() => expect(done).toBe("PT2026-00009"));
    const sent = calls.filter((c) => c.key === "POST /vouchers/v1/renumber").map((c) => c.body);
    expect(sent).toEqual([
      { voucher_no: "PT2026-00002", reason: "đánh lại theo sổ giấy", version: 3 },
      { voucher_no: "PT2026-00009", reason: "đánh lại theo sổ giấy", version: 3 },
    ]);
  });
  it("lõi từ chối vì kỳ đã khóa: báo nguyên văn", async () => {
    mockApi({ ...CATALOG, "POST /vouchers/v1/renumber": fail(422, "period_closed", "Kỳ 03/2026 đã khóa sổ.") });
    renderApp(<RenumberDialog id="v1" current="PT1" posted onClose={() => undefined} onDone={() => undefined} />);
    const dlg = screen.getByRole("dialog");
    fireEvent.change(within(dlg).getByLabelText("Số mới"), { target: { value: "PT2" } });
    fireEvent.change(within(dlg).getByLabelText("Lý do"), { target: { value: "x" } });
    await userEvent.setup().click(within(dlg).getByRole("button", { name: "Đổi số" }));
    expect((await within(dlg).findByRole("alert")).textContent).toBe("Kỳ 03/2026 đã khóa sổ.");
  });
});

describe("đi sâu từ báo cáo", () => {
  const TB = { from: "2026-01-01", to: "2026-12-31", balanced: true, totals: { open_debit: 0, open_credit: 0, period_debit: 5, period_credit: 5, close_debit: 5, close_credit: 5 },
    rows: [{ code: "131", name: "Phải thu", level: 1, open_debit: 0, open_credit: 0, period_debit: 5, period_credit: 0, close_debit: 5, close_credit: 0 }] };
  it("Bảng cân đối tài khoản: bấm TK 131 xuống sổ chi tiết cùng kỳ, có Quay lại", async () => {
    history.replaceState(null, "", "#/reports/tb?from=2026-03-01&to=2026-03-31");
    const calls = mockApi({ ...CATALOG, "GET /reports/trial-balance": TB, "GET /reports/print-header": null });
    renderApp(<TrialBalanceView />);
    await waitFor(() => expect(calls.some((c) => c.key === "GET /reports/trial-balance" && c.url.searchParams.get("from") === "2026-03-01")).toBe(true));
    await userEvent.setup().click(await screen.findByRole("button", { name: "131" }));
    expect(parseHash(location.hash)).toEqual({ mod: "reports", tab: "detail", params: { account: "131", from: "2026-03-01", to: "2026-03-31", rk: "custom", back: "Bảng cân đối tài khoản" } });
  });
  it("Sổ chi tiết mở bằng địa chỉ: đọc tài khoản, kỳ; dòng có số chứng từ bấm được", async () => {
    history.replaceState(null, "", "#/reports/detail?account=131&from=2026-03-01&to=2026-03-31&back=B%E1%BA%A3ng");
    const calls = mockApi({ ...CATALOG, "GET /reports/print-header": null,
      "GET /reports/detail-ledger": [{ object_code: "KH1", object_name: "An Phát", opening: 0, closing: 5, rows: [{ entry_no: 1, posting_date: "2026-03-05", voucher_no: "PKT-TAY-1", voucher_id: "v7", voucher_type: "PKT", memo: "Bán", account_code: "131", debit: 5, credit: 0, original_debit: 0, original_credit: 0 }] }],
      "GET /reports/ledger": { account: "131", open_debit: 0, open_credit: 0, period_debit: 5, period_credit: 0, close_debit: 5, close_credit: 0, rows: [{ entry_no: 1, posting_date: "2026-03-05", voucher_no: "PKT-TAY-1", voucher_id: "v7", voucher_type: "PKT", memo: "Bán", account_code: "131", contra_code: null, debit: 5, credit: 0 }] },
      "GET /trade/documents/v7": fail(404, "not_found", "x"),
      "GET /vouchers/v7": { voucher: { id: "v7", voucher_type: "PKT", voucher_no: "PKT-TAY-1", status: "posted", lines: [], version: 1, voucher_date: "2026-03-05", posting_date: "2026-03-05", memo: "", object_id: null, created_at: "" }, allowed_actions: ["renumber"], warnings: [] } });
    renderApp(<DetailLedgerView />);
    await waitFor(() => expect(calls.some((c) => c.key === "GET /reports/detail-ledger" && c.url.searchParams.get("account") === "131" && c.url.searchParams.get("from") === "2026-03-01")).toBe(true));
    expect(await screen.findByRole("button", { name: /Quay lại Bảng/ })).toBeTruthy();
    await userEvent.setup().click(await screen.findByRole("button", { name: "PKT-TAY-1" }));
    await waitFor(() => expect(calls.some((c) => c.key === "GET /trade/documents/v7")).toBe(true));
  });
  it("BCTC: bấm chỉ tiêu xem nguồn, bấm nguồn xuống sổ cái", async () => {
    history.replaceState(null, "", "#/reports/fs?code=B01&from=2026-01-01&to=2026-06-30");
    mockApi({ ...CATALOG, "GET /reports/print-header": null,
      "GET /reports/statements/B01": { code: "B01", name: "Báo cáo tình hình tài chính", columns: ["Số cuối kỳ"], checks: [], review_status: "", from: "2026-01-01", to: "2026-06-30",
        rows: [{ code: "110", name: "Tiền và tương đương tiền", level: 2, values: [7], hidden: false, formula: "[111] + [112]", trace: [{ kind: "ref", code: "111", values: [7] }, { kind: "ref", code: "112", values: [0] }] },
          { code: "111", name: "Tiền", level: 3, values: [7], hidden: false, formula: "DuNo(111) + DuNo(112) + DuNo(113)", trace: [{ kind: "call", func: "DuNo", account: "111", values: [5] }, { kind: "call", func: "DuNo", account: "112", values: [2] }] }] } });
    renderApp(<StatementView />);
    await userEvent.setup().click(await screen.findByRole("button", { name: "Tiền và tương đương tiền" }));
    const dlg = screen.getByRole("dialog");
    await userEvent.setup().click(within(dlg).getAllByRole("button", { name: "Xem chỉ tiêu" })[0]);
    expect(within(dlg).getByText(/DuNo\(111\) \+ DuNo\(112\)/)).toBeTruthy();
    await userEvent.setup().click(within(dlg).getAllByRole("button", { name: "Xem sổ cái" })[0]);
    expect(parseHash(location.hash).params).toEqual({ account: "111", from: "2026-01-01", to: "2026-06-30", rk: "custom", back: "B01 mã 111" });
  });
  it("số chứng từ chưa có mã: tìm theo số trên mọi loại", async () => {
    const calls = mockApi({ ...CATALOG, "GET /vouchers": [{ id: "v9", voucher_no: "MH-TAY-01", voucher_type: "PKT" }], "GET /trade/documents/v9": { kind: "purchase" } });
    renderApp(<VNo no="MH-TAY-01" />);
    await userEvent.setup().click(screen.getByRole("button", { name: "MH-TAY-01" }));
    await waitFor(() => expect(calls.some((c) => c.key === "GET /trade/documents/v9")).toBe(true));
    expect(calls.find((c) => c.key === "GET /vouchers")!.url.searchParams.get("q")).toBe("MH-TAY-01");
  });
});
