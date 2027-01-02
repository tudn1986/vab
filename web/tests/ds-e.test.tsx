import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { VoucherList } from "../src/modules/VoucherList";
import { CATALOG, find, mockApi, renderApp, ON_MODERN } from "./helpers";

afterEach(cleanup);
beforeEach(() => { history.replaceState(null, "", "#/cash/list"); sessionStorage.clear(); localStorage.clear(); });

const R = (id: string, no: string, memo: string, total: number) => ({ id, voucher_no: no, voucher_type: "PC", posting_date: "2026-12-02", voucher_date: "2026-12-02", memo, status: "posted", total, debit_account: "6428", credit_account: "1111" });
const T0 = { posted_receipt: 0, posted_payment: 0, posted_other: 0, unposted_receipt: 0, unposted_payment: 0, unposted_other: 0, unposted_count: 0, cancelled_count: 0 };
const PAGE = { rows: [R("v1", "PC001", "Chi trả tiền điện", 900_000), R("v2", "PC002", "Chi văn phòng phẩm", 300_000)], total: 2, vouchers: 2, lines: 3, totals: T0, status_counts: { posted: 2 } };
const LINES = { ...PAGE, rows: [{ ...PAGE.rows[0], amount: 800_000, line_memo: "Tiền điện tầng 1" }, { ...PAGE.rows[0], amount: 100_000, line_memo: "Tiền điện tầng 2" }, { ...PAGE.rows[1], amount: 300_000, line_memo: "Giấy" }] };
const routes = {
  ...CATALOG, "GET /view-templates": [], "GET /view-templates/default": { screen: "", key: "" },
  "GET /vouchers/grid": (_: unknown, u: URL) => (u.searchParams.get("grain") === "line" ? LINES : PAGE),
};

describe("Xem nhanh", () => {
  it.skipIf(ON_MODERN)("bật trong menu; bấm một dòng thì thấy các dòng hạch toán của đúng chứng từ đó", async () => {
    mockApi(routes);
    renderApp(<VoucherList types={["PT", "PC"]} />);
    await screen.findByText("Chi trả tiền điện");
    fireEvent.click(screen.getByRole("button", { name: "Thêm lệnh" }));
    fireEvent.click(screen.getByRole("menuitemcheckbox", { name: /Xem nhanh/ }));
    fireEvent.click(screen.getByText("Chi trả tiền điện"));
    const qv = screen.getByRole("region", { name: "Xem nhanh" });
    expect(await within(qv).findByText("Tiền điện tầng 1")).toBeTruthy();
    expect(within(qv).getByText("Tiền điện tầng 2")).toBeTruthy();
    expect(within(qv).queryByText("Giấy")).toBeNull();
    expect(localStorage.getItem("vab.qv")).toBe("1");
  });
});

describe("In hàng loạt", () => {
  it("lấy từng chứng từ đã chọn, in mỗi chứng từ một trang trong một cửa sổ", async () => {
    const written: string[] = [];
    const fake = { document: { open: vi.fn(), write: (h: string) => written.push(h), close: vi.fn() }, addEventListener: (_: string, go: () => void) => go(), focus: vi.fn(), print: vi.fn() };
    vi.spyOn(window, "open").mockReturnValue(fake as unknown as Window);
    const voucher = (id: string, no: string) => ({ voucher: { id, voucher_type: "PC", voucher_no: no, voucher_date: "2026-12-02", posting_date: "2026-12-02", memo: "Chi", object_id: null, status: "posted", version: 1, created_at: "", lines: [{ debit_account: "a1111", credit_account: "a1111", amount: { amount: 5 }, debit_object: null, credit_object: null, memo: "x" }] }, allowed_actions: [], warnings: [] });
    const calls = mockApi({ ...routes, "GET /vouchers/v1": voucher("v1", "PC001"), "GET /vouchers/v2": voucher("v2", "PC002"), "GET /settings/print-header": {} });
    renderApp(<VoucherList types={["PT", "PC"]} />);
    await screen.findByText("Chi trả tiền điện");
    fireEvent.click(screen.getByLabelText("Chọn tất cả"));
    fireEvent.click(screen.getByRole("button", { name: /^In \(2\)/ }));
    await waitFor(() => expect(written.length).toBe(1));
    expect(find(calls, "GET /vouchers/v1")).toHaveLength(1);
    expect(find(calls, "GET /vouchers/v2")).toHaveLength(1);
    expect(written[0].match(/break-after: page/g)).toHaveLength(2);
    expect(written[0]).toContain("PC002");
  });
});
