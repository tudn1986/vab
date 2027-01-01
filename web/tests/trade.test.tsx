import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it } from "vitest";
import { AdjustList, OffsetDialog, buildAdjust } from "../src/modules/Adjust";
import { OrdersList, buildOrder, lineAmount } from "../src/modules/Orders";
import { SettleByInvoice, allocateOpen } from "../src/modules/Settle";
import type { TradeView } from "../src/types";
import { CATALOG, find, mockApi, renderApp } from "./helpers";

afterEach(cleanup);

async function pick(input: HTMLInputElement, code: string) {
  const u = userEvent.setup();
  await u.click(input);
  await u.clear(input);
  await u.type(input, code + "{Enter}");
}
const firstPicker = (root: ParentNode = document) => root.querySelector<HTMLInputElement>(".picker input")!;
const doc = (id: string, no: string, date: string, gross: number): TradeView => ({
  voucher_id: id, voucher_no: no, kind: "sale", date, partner: "KH1", invoice_no: "000" + no.slice(-2), net_amount: gross, vat_amount: 0,
  gross_amount: gross, settlement: "credit", stock_moves: [], active: true,
});

describe("allocateOpen", () => {
  it("hóa đơn cũ coi như đã thu trước, hóa đơn mới giữ số còn nợ", () => {
    const r = allocateOpen(1500, [doc("a", "BH01", "2026-01-05", 1000), doc("b", "BH02", "2026-02-01", 1000)]);
    expect(r.map((x) => [x.voucher_no, x.open])).toEqual([["BH01", 500], ["BH02", 1000]]);
  });
  it("số còn nợ lớn hơn các hóa đơn thì thêm dòng số dư khác, đứng đầu vì là nợ cũ nhất", () => {
    const r = allocateOpen(1200, [doc("a", "BH01", "2026-01-05", 1000)]);
    expect(r.map((x) => [x.voucher_no, x.open])).toEqual([["", 200], ["BH01", 1000]]);
  });
  it("không còn nợ thì không có dòng nào", () => {
    expect(allocateOpen(0, [doc("a", "BH01", "2026-01-05", 1000)])).toEqual([]);
  });
});

describe("buildAdjust và buildOrder", () => {
  const f = { kind: "purchase_return", date: "2026-03-01", partner: "NCC1", origNo: "", origSeries: "", origDate: "", settlement: "credit", memo: "" };
  it("hàng mua trả lại phải chọn tài khoản ghi giảm", () => {
    expect(buildAdjust("purchase", f, [{ k: "1", desc: "Trả hàng", amount: 100, vat: "10", account: "" }], true)).toMatch(/^Dòng 1: chọn tài khoản/);
  });
  it("đơn hàng: hạn không trước ngày lập, thành tiền làm tròn", () => {
    expect(buildOrder("sales_order", { date: "2026-03-05", due: "2026-03-01", partner: "KH1", memo: "", terms: "" }, [])).toMatch(/không được trước ngày lập/);
    expect(lineAmount("2,5", 333)).toBe(833);
  });
});

describe("Trả lại hàng bán", () => {
  it("lập chứng từ trả lại từ danh sách và gửi /trade/adjustments", async () => {
    const calls = mockApi({ ...CATALOG, "GET /trade/adjustments": [], "POST /trade/adjustments": { voucher_id: "v9" } });
    renderApp(<AdjustList side="sale" />);
    await userEvent.setup().click(await screen.findByRole("button", { name: /Trả lại, giảm giá hàng bán/ }));
    const dlg = screen.getByRole("dialog");
    await waitFor(() => expect(within(dlg).getAllByRole("option").length).toBeGreaterThan(3));
    await pick(dlg.querySelectorAll<HTMLInputElement>(".picker input")[1], "KH1");
    fireEvent.change(within(dlg).getByLabelText("Số hóa đơn gốc"), { target: { value: "0000123" } });
    fireEvent.change(within(dlg).getByLabelText("Diễn giải dòng 1"), { target: { value: "Khách trả 2 hộp bút" } });
    fireEvent.change(within(dlg).getByLabelText("Số tiền dòng 1"), { target: { value: "200000" } });
    expect(dlg.textContent).toMatch(/Tổng( cộng| )220\.000/);
    await userEvent.setup().click(within(dlg).getByRole("button", { name: "Cất và ghi sổ" }));
    await waitFor(() => expect(find(calls, "POST /trade/adjustments")).toHaveLength(1));
    expect(find(calls, "POST /trade/adjustments")[0].body).toMatchObject({
      kind: "sale_return", partner: "KH1", settlement: "credit",
      original_invoice: { number: "0000123" },
      lines: [{ description: "Khách trả 2 hộp bút", amount: 200000, vat_code: "10", account: null }],
    });
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });
});

describe("Bù trừ công nợ", () => {
  it("gửi /trade/offset và báo số chứng từ", async () => {
    const objects = (CATALOG["GET /objects"] as { tax_code: string }[]).map((o) => ({ ...o, tax_code: "0101234567" }));
    const calls = mockApi({ ...CATALOG, "GET /objects": objects, "POST /trade/offset": { voucher: { voucher_no: "PKT00012" } } });
    renderApp(<OffsetDialog onClose={() => {}} />);
    const dlg = screen.getByRole("dialog");
    await waitFor(() => expect(find(calls, "GET /objects")).toHaveLength(1));
    const [cust, sup] = Array.from(dlg.querySelectorAll<HTMLInputElement>(".picker input"));
    await pick(cust, "KH1");
    await pick(sup, "NCC1");
    fireEvent.change(within(dlg).getByLabelText("Số tiền"), { target: { value: "3000000" } });
    await userEvent.setup().click(within(dlg).getByRole("button", { name: "Ghi bù trừ" }));
    expect((await screen.findByRole("status")).textContent).toContain("PKT00012");
    expect(find(calls, "POST /trade/offset")[0].body).toMatchObject({ customer: "KH1", supplier: "NCC1", amount: 3000000 });
  });
});

describe("Báo giá", () => {
  it("lập báo giá nháp rồi chốt", async () => {
    const saved = {
      id: 7, kind: "quote", order_no: "BG0001", date: "2026-12-15", due_date: null, partner: "KH1", partner_name: "Công ty An Phát", status: "draft",
      memo: "", terms: "", net_amount: 1000000, vat_amount: 100000, gross_amount: 1100000, source_no: null, converted_to: null, cancel_reason: "",
      created_by: "ketoan", documents: [], fulfilled_net: 0, fulfilment: "n/a", overdue: false,
      lines: [{ line_no: 1, description: "Tư vấn", item: null, unit: "", qty: "2", unit_price: 500000, amount: 1000000, vat_code: "10", vat_amount: 100000, fulfilled_qty: null, remaining_qty: null }],
    };
    const calls = mockApi({ ...CATALOG, "GET /orders": [], "POST /orders": saved, "POST /orders/7/confirm": { ...saved, status: "confirmed" } });
    renderApp(<OrdersList kind="quote" />);
    await userEvent.setup().click(await screen.findByRole("button", { name: /Báo giá/ }));
    const dlg = screen.getByRole("dialog");
    await pick(firstPicker(dlg), "KH1");
    fireEvent.change(within(dlg).getByLabelText("Diễn giải dòng 1"), { target: { value: "Tư vấn" } });
    fireEvent.change(within(dlg).getByLabelText("Số lượng dòng 1"), { target: { value: "2" } });
    fireEvent.change(within(dlg).getByLabelText("Đơn giá dòng 1"), { target: { value: "500000" } });
    await userEvent.setup().click(within(dlg).getByRole("button", { name: "Lưu nháp" }));
    await within(dlg).findByText(/BG0001/);
    expect(find(calls, "POST /orders")[0].body).toMatchObject({ kind: "quote", partner: "KH1", lines: [{ description: "Tư vấn", item: null, qty: "2", unit_price: 500000, vat_code: "10" }] });
    await userEvent.setup().click(within(dlg).getByRole("button", { name: "Chốt" }));
    await within(dlg).findByText("Đã chốt");
    expect(find(calls, "POST /orders/7/confirm")).toHaveLength(1);
    expect(within(dlg).getByRole("button", { name: "Lập đơn bán hàng" })).toBeTruthy();
  });
});

describe("Thu tiền theo hóa đơn", () => {
  it("chọn khách, tick hóa đơn cũ, ghi phiếu thu một dòng có số hóa đơn", async () => {
    const calls = mockApi({
      ...CATALOG,
      "GET /reports/partner-balances": { account: "131", from: "", to: "", rows: [{ object_code: "KH1", object_name: "", object_kind: "customer", opening_debit: 0, opening_credit: 0, debit: 0, credit: 0, closing_debit: 1500, closing_credit: 0 }], total: {} },
      "GET /trade/documents": [doc("a", "BH01", "2026-01-05", 1000), doc("b", "BH02", "2026-02-01", 1000), { ...doc("c", "BH03", "2026-02-02", 700), settlement: "cash" }],
      "POST /vouchers/save-and-post": { voucher: { voucher_no: "PT00005" }, allowed_actions: [], warnings: [] },
    });
    renderApp(<SettleByInvoice side="sale" />);
    await waitFor(() => expect(find(calls, "GET /objects")).toHaveLength(1));
    await pick(firstPicker(), "KH1");
    await screen.findByText("BH02");
    expect(screen.queryByText("BH03")).toBeNull();
    await userEvent.setup().click(screen.getByLabelText("Chọn BH01"));
    await userEvent.setup().click(screen.getByRole("button", { name: /^Thu tiền 500/ }));
    expect((await screen.findByRole("status")).textContent).toContain("PT00005");
    const body = find(calls, "POST /vouchers/save-and-post")[0].body;
    expect(body).toMatchObject({ voucher_type: "PT", object_id: "o-kh1" });
    expect(body.lines).toEqual([{ debit_code: "1111", credit_code: "131", debit_object: null, credit_object: "o-kh1", amount: 500, memo: "Thu hóa đơn 00001 ngày 05/01/2026" }]);
  });
});
