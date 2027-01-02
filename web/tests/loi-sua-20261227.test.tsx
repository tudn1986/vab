import { cleanup, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { S31View, s31Lines } from "../src/modules/DetailBooks";
import { TradeList } from "../src/modules/Trade";
import { CATALOG, find, mockApi, renderApp, ON_MODERN } from "./helpers";

afterEach(cleanup);
beforeEach(() => { history.replaceState(null, "", "#/buy/list"); sessionStorage.clear(); localStorage.clear(); });

const doc = (id: string, no: string, status: string) => ({ id, voucher_no: no, voucher_type: "PKT", posting_date: "2026-03-02", voucher_date: "2026-03-02", status, unposted: status === "draft", object_code: "NCC1", object_name: "Công ty Bình Minh", goods_amount: 1_000_000, tax_amount: 100_000, total: 1_100_000, settlement: "credit", currency: "VND" });
const PAGE = {
  rows: [doc("t1", "MH001", "posted"), doc("t2", "MH002", "draft")], total: 2, vouchers: 2, lines: 2,
  totals: { posted_receipt: 0, posted_payment: 0, posted_other: 1_100_000, unposted_receipt: 0, unposted_payment: 0, unposted_other: 1_100_000, unposted_count: 1, cancelled_count: 0, sums: { total: 2_200_000 } },
  status_counts: { posted: 1, unposted: 1 },
};
const base = { ...CATALOG, "GET /view-templates": [], "GET /view-templates/default": { screen: "x", key: "" } };

describe("A-02: chứng từ mua bán đang bỏ ghi", () => {
  it("cột Trạng thái ghi Bỏ ghi, không ghi Đã hủy hay Đã ghi sổ", async () => {
    mockApi({ ...base, "GET /trade/documents/grid": PAGE });
    renderApp(<TradeList kind="purchase" />);
    const row = (await screen.findByText("MH002")).closest("tr")!;
    expect(within(row).getByText("Bỏ ghi").className).toContain("unposted");
    expect(within(row).queryByText("Đã ghi sổ")).toBeNull();
    expect(within(screen.getByText("MH001").closest("tr")!).getByText("Đã ghi sổ")).toBeTruthy();
  });
  it.skipIf(ON_MODERN)("có thẻ Bỏ ghi để tìm lại và ghi sổ", async () => {
    const calls = mockApi({ ...base, "GET /trade/documents/grid": PAGE });
    renderApp(<TradeList kind="purchase" />);
    await screen.findByText("MH002");
    await userEvent.setup().click(screen.getByRole("tab", { name: /Bỏ ghi/ }));
    await waitFor(() => expect(find(calls, "GET /trade/documents/grid").at(-1)!.url.searchParams.get("status")).toBe("unposted"));
  });
});

describe("S31-DN: cột Ngày chứng từ", () => {
  const book = { object_code: "KH1", object_name: "Công ty A", opening: 0, closing: 2_000, rows: [
    { posting_date: "2026-03-10", voucher_date: "2026-03-05", voucher_no: "BH1", memo: "Bán hàng", contra_code: "5111", debit: 2_000, credit: 0, entry_no: 1 },
  ] };
  it("in ngày chứng từ, khác ngày ghi sổ", async () => {
    mockApi({ ...base, "GET /reports/debt-detail": [book] });
    renderApp(<S31View account="131" />);
    const cells = [...(await screen.findByText("BH1")).closest("tr")!.querySelectorAll("td")].map((c) => c.textContent);
    const heads = [...document.querySelectorAll("thead th")].map((c) => c.textContent ?? "");
    const at = (t: string) => cells[heads.findIndex((h) => h.includes(t))];
    expect(at("Ngày ghi sổ")).toBe("10/03/2026");
    expect(at("Ngày chứng từ")).toBe("05/03/2026");
  });
  it("lõi cũ chưa trả ngày chứng từ thì lấy ngày ghi sổ, không để trống", () => {
    const { voucher_date: _, ...old } = book.rows[0];
    void _;
    expect(s31Lines([{ ...book, rows: [old] }], () => "")[2]).toMatchObject({ date: "2026-03-10", docDate: "2026-03-10" });
  });
});
