import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { condLabel, nextSort, parseConds, parseSort, sortParam, viewDiffers } from "../src/listing";
import { VoucherList } from "../src/modules/VoucherList";
import { TradeList } from "../src/modules/Trade";
import { VOUCHER_SYSTEMS } from "../src/gridcols";
import { CATALOG, find, mockApi, renderApp, type Call, ON_MODERN } from "./helpers";

afterEach(cleanup);
beforeEach(() => { history.replaceState(null, "", "#/cash/list"); sessionStorage.clear(); });

const R = (id: string, no: string, memo: string, total: number, extra: Record<string, unknown> = {}) => ({
  id, voucher_no: no, voucher_type: no.startsWith("PT") ? "PT" : "PC", posting_date: "2026-03-02", voucher_date: "2026-03-02", memo, status: "posted", total,
  debit_account: no.startsWith("PT") ? "111" : "6428", credit_account: no.startsWith("PT") ? "511" : "111", object_name: "", currency: "VND", ...extra,
});
const PAGE = {
  rows: [R("v1", "PT001", "Thu tiền bán hàng", 20_000_000), R("v2", "PC001", "Chi trả tiền điện", 900_000), R("v3", "PC002", "Tạm ứng", 300_000, { status: "draft" })],
  total: 3, vouchers: 3, lines: 3,
  totals: { posted_receipt: 20_000_000, posted_payment: 900_000, posted_other: 0, unposted_receipt: 0, unposted_payment: 300_000, unposted_other: 0, unposted_count: 1, cancelled_count: 0, sums: { total: 21_200_000 } },
  status_counts: { posted: 2, draft: 1 },
};
const routes = (extra: Record<string, unknown> = {}) => ({ ...CATALOG, "GET /vouchers/grid": PAGE, "GET /view-templates": [], "GET /view-templates/default": { screen: "x", key: "" }, ...extra });
const grids = (calls: Call[]) => find(calls, "GET /vouchers/grid");
const last = (calls: Call[]) => grids(calls).at(-1)!.url.searchParams;

describe("listing.ts", () => {
  it("sắp nhiều cấp: bấm tăng, giảm, bỏ; Shift thêm cấp, tối đa ba", () => {
    expect(nextSort([], "total", false)).toEqual([["total", true]]);
    expect(nextSort([["total", true]], "total", false)).toEqual([["total", false]]);
    expect(nextSort([["total", false]], "total", false)).toEqual([]);
    const s = nextSort(nextSort(nextSort([["a", true]], "b", true), "c", true), "d", true);
    expect(s.map(([k]) => k)).toEqual(["a", "b", "c"]);
    expect(parseSort(sortParam([["total", false], ["voucher_no", true]]))).toEqual([["total", false], ["voucher_no", true]]);
  });
  it("thẻ lọc bằng lời; điều kiện hỏng bị bỏ qua", () => {
    expect(condLabel({ field: "debit_account", op: "prefix", value: "642" }, "TK Nợ", "account", true)).toBe("có dòng TK Nợ bắt đầu bằng 642");
    expect(condLabel({ field: "total", op: "between", value: [1000000, 5000000] }, "Số tiền", "amount")).toBe("Số tiền trong khoảng 1.000.000 đến 5.000.000");
    expect(parseConds("không phải json")).toEqual([]);
    expect(viewDiffers(VOUCHER_SYSTEMS[0].content, { ...VOUCHER_SYSTEMS[0].content })).toBe(false);
  });
  it("mẫu Cơ bản có TK Nợ, TK Có, Đối tượng (quyết định 4)", () => {
    expect(VOUCHER_SYSTEMS.map((s) => s.name)).toEqual(["Cơ bản", "Định khoản", "Ngoại tệ", "Phân tích chi phí", "Soát xét"]);
    expect(VOUCHER_SYSTEMS[0].content.cols).toEqual(expect.arrayContaining(["debit_account", "credit_account", "object_name"]));
  });
});

describe("Danh sách thu, chi trên khung chung", () => {
  it.skipIf(ON_MODERN)("lấy trang từ lõi theo kỳ Tháng này; dòng tổng của cả bộ lọc tách thu, chi, chưa ghi sổ", async () => {
    const calls = mockApi(routes());
    renderApp(<VoucherList types={["PT", "PC"]} addLabel="Thu tiền" />);
    expect(await screen.findByText("Chi trả tiền điện")).toBeTruthy();
    const q = last(calls);
    expect(q.get("types")).toBe("PT,PC");
    expect(q.get("from")!.slice(8)).toBe("01");
    const foot = document.querySelector(".listtotals")!.textContent!;
    expect(foot).toContain("Tổng theo bộ lọc (3 chứng từ");
    expect(foot).toContain("Đã ghi sổ: Thu 20.000.000, Chi 900.000");
    expect(foot).toContain("Chưa ghi sổ: Thu 0, Chi 300.000");
    expect(screen.getByRole("tab", { name: /Tất cả\s*3/ })).toBeTruthy();
    expect(screen.getByRole("tab", { name: /Nháp\s*1/ })).toBeTruthy();
  });

  it("bấm tiêu đề Số tiền: lõi sắp cả kỳ (giảm dần ở lần bấm thứ hai); tiêu đề là nút bấm", async () => {
    const calls = mockApi(routes());
    renderApp(<VoucherList types={["PT", "PC"]} />);
    await screen.findByText("Chi trả tiền điện");
    const hd = screen.getByRole("button", { name: /^Số tiền/ });
    fireEvent.click(hd);
    await waitFor(() => expect(last(calls).get("sort")).toBe("total:asc"));
    fireEvent.click(screen.getByRole("button", { name: /^Số tiền/ }));
    await waitFor(() => expect(last(calls).get("sort")).toBe("total:desc"));
    expect(location.hash).toContain("sort=total%3Adesc");
    fireEvent.click(screen.getByRole("button", { name: /^Ngày hạch toán/ }), { shiftKey: true });
    await waitFor(() => expect(last(calls).get("sort")).toBe("total:desc,posting_date:asc"));
  });

  it.skipIf(ON_MODERN)("lọc cột TK Nợ bằng phễu, thẻ lọc bằng lời; đổi thẻ trạng thái vẫn giữ bộ lọc", async () => {
    const calls = mockApi(routes());
    renderApp(<VoucherList types={["PT", "PC"]} />);
    await screen.findByText("Chi trả tiền điện");
    fireEvent.click(screen.getByRole("button", { name: "Lọc cột TK Nợ" }));
    const dlg = screen.getByRole("dialog");
    fireEvent.change(within(dlg).getByLabelText("Giá trị"), { target: { value: "642" } });
    fireEvent.click(within(dlg).getByRole("button", { name: "Lọc" }));
    await waitFor(() => expect(JSON.parse(last(calls).get("filter")!)).toEqual([{ field: "debit_account", op: "prefix", value: "642" }]));
    expect(screen.getByText("có dòng TK Nợ bắt đầu bằng 642")).toBeTruthy();
    fireEvent.click(screen.getByRole("tab", { name: /Nháp/ }));
    await waitFor(() => expect(last(calls).get("status")).toBe("draft"));
    expect(last(calls).get("filter")).toContain("642");
    fireEvent.click(screen.getByRole("button", { name: "Xóa lọc" }));
    await waitFor(() => expect(last(calls).get("filter")).toBeNull());
  });

  it("tìm gửi nguyên chữ cho lõi (lõi tìm không dấu)", async () => {
    const calls = mockApi(routes());
    renderApp(<VoucherList types={["PT", "PC"]} />);
    await screen.findByText("Chi trả tiền điện");
    fireEvent.change(screen.getByLabelText("Tìm trong danh sách"), { target: { value: "tien dien" } });
    await waitFor(() => expect(last(calls).get("q")).toBe("tien dien"), { timeout: 2000 });
  });

  it.skipIf(ON_MODERN)("Tùy chỉnh: thêm cột Loại tiền không tải lại; dời cột bằng nút (bàn phím được)", async () => {
    const calls = mockApi(routes());
    renderApp(<VoucherList types={["PT", "PC"]} />);
    await screen.findByText("Chi trả tiền điện");
    const n = grids(calls).length;
    fireEvent.click(screen.getByRole("button", { name: /Tùy chỉnh/ }));
    const panel = screen.getByRole("dialog", { name: "Tùy chỉnh danh sách" });
    fireEvent.click(within(panel).getByLabelText("Loại tiền"));
    fireEvent.click(within(panel).getByRole("button", { name: "Đưa cột Diễn giải lên" }));
    expect(screen.getByRole("columnheader", { name: /Loại tiền/ })).toBeTruthy();
    const heads = screen.getAllByRole("columnheader").map((h) => h.textContent);
    expect(heads.findIndex((h) => h?.startsWith("Diễn giải"))).toBeLessThan(heads.findIndex((h) => h?.startsWith("Số chứng từ")));
    expect(grids(calls).length).toBe(n);
    expect(screen.getByRole("button", { name: "Lưu thành mẫu mới" })).toBeTruthy();
  });

  it.skipIf(ON_MODERN)("lưu thành mẫu cá nhân; người không có quyền không chọn được Dùng chung", async () => {
    const calls = mockApi(routes({ "POST /view-templates": (b: { name: string }) => ({ id: 7, screen: "vouchers.PT-PC", name: b.name, scope: "personal", mine: true, owner_name: "Kế toán", content: "{\"cols\":[]}", version: 1, book_form: false, updated_by: "ketoan", updated_at: "" }) }));
    renderApp(<VoucherList types={["PT", "PC"]} />);
    await screen.findByText("Chi trả tiền điện");
    fireEvent.click(screen.getByRole("button", { name: /Tùy chỉnh/ }));
    fireEvent.click(within(screen.getByRole("dialog", { name: "Tùy chỉnh danh sách" })).getByLabelText("Loại tiền"));
    fireEvent.keyDown(document, { key: "Escape" });
    fireEvent.click(screen.getByRole("button", { name: "Lưu thành mẫu mới" }));
    const dlg = screen.getByRole("dialog", { name: "Lưu thành mẫu mới" });
    expect((within(dlg).getByLabelText(/Dùng chung/) as HTMLInputElement).disabled).toBe(true);
    fireEvent.change(within(dlg).getByLabelText("Tên mẫu"), { target: { value: "Thu chi của tôi" } });
    fireEvent.click(within(dlg).getByRole("button", { name: "Lưu" }));
    await waitFor(() => expect(find(calls, "POST /view-templates")).toHaveLength(1));
    const body = find(calls, "POST /view-templates")[0].body;
    expect(body).toMatchObject({ screen: "vouchers.PT-PC", name: "Thu chi của tôi", scope: "personal" });
    expect(JSON.parse(body.content).cols).toContain("currency");
  });

  it("xuất Excel theo mẫu: đúng cột, thứ tự, lấy mọi trang, ghi bản lọc", async () => {
    URL.createObjectURL = vi.fn(() => "blob:x");
    URL.revokeObjectURL = vi.fn();
    history.replaceState(null, "", "#/cash/list?f=" + encodeURIComponent(JSON.stringify([{ field: "debit_account", op: "prefix", value: "642" }])));
    const calls = mockApi(routes({ "POST /reports/export-table": {} }));
    renderApp(<VoucherList types={["PT", "PC"]} />);
    await screen.findByText("Chi trả tiền điện");
    fireEvent.click(screen.getByRole("button", { name: "Excel" }));
    await waitFor(() => expect(find(calls, "POST /reports/export-table")).toHaveLength(1));
    const b = find(calls, "POST /reports/export-table")[0].body;
    expect(b.columns.map((c: { label: string }) => c.label)).toEqual(["Ngày hạch toán", "Số chứng từ", "Diễn giải", "TK Nợ", "TK Có", "Tên đối tượng", "Số tiền", "Loại chứng từ", "Trạng thái"]);
    expect(b.rows).toHaveLength(3);
    expect(b.notes.join(" ")).toContain("Bản lọc: có dòng TK Nợ bắt đầu bằng 642");
    expect(last(calls).get("limit")).toBe("1000");
  });

  it("chọn cả bộ lọc: lấy mọi chứng từ khớp, không chỉ trang đang xem", async () => {
    const calls = mockApi(routes({ "GET /vouchers/grid": (_: unknown, u: URL) => ({ ...PAGE, total: 120, vouchers: 120, rows: u.searchParams.get("limit") === "1000" ? Array.from({ length: 120 }, (_, i) => R("x" + i, "PC" + i, "m", 1)) : PAGE.rows }) }));
    renderApp(<VoucherList types={["PT", "PC"]} />);
    await screen.findByText("Chi trả tiền điện");
    fireEvent.click(screen.getByLabelText("Chọn tất cả"));
    fireEvent.click(await screen.findByRole("button", { name: "Chọn cả 120 chứng từ theo bộ lọc" }));
    await waitFor(() => expect(screen.getByText(/\(cả bộ lọc\)/)).toBeTruthy());
    expect(screen.getByRole("button", { name: "Ghi sổ (0)" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Bỏ ghi (120)" })).toBeTruthy();
    expect(grids(calls).some((c) => c.url.searchParams.get("limit") === "1000")).toBe(true);
  });

  it.skipIf(ON_MODERN)("lõi cũ chưa có /vouchers/grid: tải theo cách cũ", async () => {
    const calls = mockApi({ ...CATALOG, "GET /vouchers": [R("v1", "PT001", "Thu tiền bán hàng", 5)] });
    renderApp(<VoucherList types={["PT", "PC"]} />);
    expect((await screen.findAllByText("Thu tiền bán hàng")).length).toBeGreaterThan(0);
    expect(find(calls, "GET /vouchers").length).toBeGreaterThan(0);
    expect(document.querySelector(".listtotals")!.textContent).toContain("Tổng trang này");
  });
});

describe("Danh sách mua hàng trên khung chung", () => {
  it.skipIf(ON_MODERN)("lấy /trade/documents/grid, thẻ Đang hiệu lực mặc định, dòng tổng tiền hàng, thuế", async () => {
    history.replaceState(null, "", "#/buy/list");
    const calls = mockApi({ ...routes(), "GET /trade/documents/grid": { ...PAGE, rows: [{ ...R("t1", "MH01", "", 1_100_000), voucher_type: "PKT", object_code: "NCC1", object_name: "Công ty Bình Minh", goods_amount: 1_000_000, tax_amount: 100_000, trade_invoice: "123", settlement: "credit", doc_type: "" }], totals: { ...PAGE.totals, sums: { goods_amount: 1_000_000, tax_amount: 100_000, total: 1_100_000 } } } });
    renderApp(<TradeList kind="purchase" />);
    expect(await screen.findByText("Công ty Bình Minh")).toBeTruthy();
    const q = find(calls, "GET /trade/documents/grid").at(-1)!.url.searchParams;
    expect(q.get("kind")).toBe("purchase");
    expect(q.get("status")).toBe("posted");
    expect(document.querySelector(".listtotals")!.textContent).toContain("Tiền hàng 1.000.000");
    expect(within(document.querySelector("tbody")!).getByText("Chưa thanh toán")).toBeTruthy();
    await userEvent.setup().click(screen.getByRole("tab", { name: /Tất cả/ }));
    await waitFor(() => expect(find(calls, "GET /trade/documents/grid").at(-1)!.url.searchParams.get("status")).toBeNull());
  });
});
