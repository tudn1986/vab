import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it } from "vitest";
import { TradeForm } from "../src/components/TradeForm";
import { AdjustList, origDateOf } from "../src/modules/Adjust";
import { OrdersList } from "../src/modules/Orders";
import { InvoiceReceiptDialog } from "../src/modules/Purchase";
import { CATALOG, find, mockApi, renderApp } from "./helpers";

afterEach(cleanup);

const rates = (_b: unknown, url: URL) => {
  const on = url.searchParams.get("date") ?? "2027-01-05";
  return [{ code: "10", name: "10%", percent: "10" }, ...(on <= "2026-12-31" ? [{ code: "8", name: "8%", percent: "8" }] : [])];
};
const ROUTES = { ...CATALOG, "GET /vat-rates": rates };
const codes = (s: Element) => Array.from(s.querySelectorAll("option")).map((o) => o.value);
const setDate = (el: Element, v: string) => { fireEvent.focus(el); fireEvent.change(el, { target: { value: v } }); fireEvent.blur(el); };

const cand = {
  voucher_id: "v1", voucher_no: "MH01", date: "2026-12-20", partner: "NCC1", partner_name: "Công ty Bình Minh", net_amount: 1000000,
  lines: [{ line_no: 1, description: "Thép", item: "H1", unit: "hộp", qty: "2", account: "1561", amount: 1000000, suggested_vat_code: "8" }],
};

describe("Thuế suất theo ngày hóa đơn", () => {
  it("nhận hóa đơn tháng 12/2026 vẫn có 8% và tính đúng tiền thuế", async () => {
    const calls = mockApi({ ...ROUTES, "GET /trade/invoice-receipts/candidates": [cand] });
    renderApp(<InvoiceReceiptDialog init={{ partner: "NCC1", series: "C26TAA", number: "1", date: "2026-12-28" }} onClose={() => {}} />);
    await userEvent.setup().click(await screen.findByLabelText("Chọn MH01"));
    await waitFor(() => expect((screen.getByLabelText("Tiền thuế MH01 dòng 1") as HTMLInputElement).value).toBe("80.000"));
    expect(codes(screen.getByLabelText("Thuế suất MH01 dòng 1"))).toEqual(["10", "8"]);
    expect(find(calls, "GET /vat-rates").every((c) => c.url.searchParams.get("date"))).toBe(true);
  });
  it("hóa đơn từ 01/01/2027: mức 8% đang chọn được ghi chú không áp dụng, không âm thầm đổi sang mức khác", async () => {
    mockApi({ ...ROUTES, "GET /trade/invoice-receipts/candidates": [cand] });
    renderApp(<InvoiceReceiptDialog init={{ partner: "NCC1", series: "C27TAA", number: "1", date: "2027-01-04" }} onClose={() => {}} />);
    await userEvent.setup().click(await screen.findByLabelText("Chọn MH01"));
    const sel = screen.getByLabelText("Thuế suất MH01 dòng 1") as HTMLSelectElement;
    await waitFor(() => expect(sel.textContent).toContain("8% (không áp dụng vào ngày này)"));
    expect(sel.value).toBe("8");
  });
  it("trả lại hàng năm 2027 của hóa đơn 8% năm 2026: lấy thuế suất theo hóa đơn gốc", async () => {
    mockApi({ ...ROUTES, "GET /trade/adjustments": [] });
    renderApp(<AdjustList side="sale" />);
    await userEvent.setup().click(await screen.findByRole("button", { name: /Trả lại, giảm giá hàng bán/ }));
    const dlg = screen.getByRole("dialog");
    const vat = within(dlg).getByLabelText("Thuế suất dòng 1");
    setDate(within(dlg).getByLabelText("Ngày hạch toán"), "05/01/2027");
    await waitFor(() => expect(codes(vat)).toEqual(["", "10"]));
    fireEvent.change(within(dlg).getByLabelText("Số hóa đơn gốc"), { target: { value: "0000123" } });
    setDate(within(dlg).getByLabelText("Ngày hóa đơn gốc"), "20/12/2026");
    await waitFor(() => expect(codes(vat)).toEqual(["", "10", "8"]));
    fireEvent.change(vat, { target: { value: "8" } });
    fireEvent.change(within(dlg).getByLabelText("Số tiền dòng 1"), { target: { value: "200000" } });
    await waitFor(() => expect(dlg.textContent).toMatch(/Tổng( cộng| )216\.000/));
  });
  it("chứng từ bán: đổi ngày hóa đơn thì danh sách thuế suất đổi theo", async () => {
    mockApi(ROUTES);
    const { container } = renderApp(<TradeForm target={{ kind: "sale" }} />);
    const date = () => Array.from(container.querySelectorAll(".frow")).find((r) => r.querySelector("label")?.textContent === "Ngày hóa đơn")!.querySelector("input:not([type=date])")!;
    const vat = () => Array.from(container.querySelectorAll("select")).find((s) => codes(s).includes("10"))!;
    await waitFor(() => expect(vat()).toBeTruthy());
    setDate(date(), "31/12/2026");
    await waitFor(() => expect(codes(vat())).toEqual(["10", "8"]));
    setDate(date(), "01/01/2027");
    await waitFor(() => expect(codes(vat())).toEqual(["10"]));
  });
  it("đơn hàng lấy thuế suất theo ngày đơn", async () => {
    const calls = mockApi({ ...ROUTES, "GET /orders": [] });
    renderApp(<OrdersList kind="sales_order" />);
    await userEvent.setup().click(await screen.findByRole("button", { name: /Đơn bán hàng/ }));
    await waitFor(() => expect(find(calls, "GET /vat-rates").length).toBeGreaterThan(0));
    expect(find(calls, "GET /vat-rates").every((c) => /^\d{4}-\d\d-\d\d$/.test(c.url.searchParams.get("date") ?? ""))).toBe(true);
  });
  it("ngày xét thuế suất khớp thân gửi lõi: chưa có số hóa đơn gốc thì theo ngày hạch toán", () => {
    expect(origDateOf({ date: "2027-01-05", origNo: "", origDate: "2026-12-20" })).toBe("2027-01-05");
    expect(origDateOf({ date: "2027-01-05", origNo: "12", origDate: "2026-12-20" })).toBe("2026-12-20");
    expect(origDateOf({ date: "2027-01-05", origNo: "12", origDate: "" })).toBe("2027-01-05");
  });
});
