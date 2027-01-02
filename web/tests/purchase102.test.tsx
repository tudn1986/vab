import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it } from "vitest";
import { allocateDiscount } from "../src/components/PurchaseTools";
import { moveLabel } from "../src/components/StockCount";
import { TradeForm } from "../src/components/TradeForm";
import { buildAdjust } from "../src/modules/Adjust";
import { InboxView } from "../src/modules/Inbox";
import { InvoiceReceiptDialog, PurchaseCostDialog, PurchaseReports, TransitScreen, buildInvoiceReceipt, buildPurchaseCost, buildTransitArrival } from "../src/modules/Purchase";
import { PartnerDebt } from "../src/modules/Trade";
import { CATALOG, find, mockApi, renderApp } from "./helpers";

afterEach(cleanup);

const NV1 = { id: "o-nv1", code: "NV1", name: "Nguyễn Văn An", kind: "employee", tax_code: "", address: "", active: true };
const ROUTES = { ...CATALOG, "GET /objects": [...CATALOG["GET /objects"], NV1] };
const RATES = CATALOG["GET /vat-rates"];
const tick = () => new Promise((r) => setTimeout(r, 30));
async function pick(input: HTMLInputElement, code: string) {
  const u = userEvent.setup();
  await u.click(input);
  await u.clear(input);
  await u.type(input, code + "{Enter}");
}
const pickers = (root: ParentNode = document) => Array.from(root.querySelectorAll<HTMLInputElement>(".picker input"));

const cand = (id: string, no: string, date: string, amount: number, vat: string) => ({
  voucher_id: id, voucher_no: no, date, partner: "NCC1", partner_name: "Công ty Bình Minh", net_amount: amount,
  lines: [{ line_no: 1, description: "Thép " + no, item: "H1", unit: "hộp", qty: "2", account: "1561", amount, suggested_vat_code: vat }],
});
const C1 = cand("v1", "MH01", "2026-03-05", 1000000, "10");
const C2 = cand("v2", "MH02", "2026-03-08", 500000, "8");
const RECV = { date: "2026-03-12", partner: "NCC1", form_no: "1", series: "c26taa", number: "123", invDate: "2026-03-12", settlement: "credit", settleAcc: "", memo: "", vatReason: "" };

describe("MUA-08: phân bổ chiết khấu", () => {
  it("chia theo giá trị, phần lẻ dồn vào dòng có thành tiền lớn nhất", () => {
    expect(allocateDiscount([{ amount: 100, qty: 1 }, { amount: 100, qty: 1 }, { amount: 100, qty: 1 }], 100, "value")).toEqual([34, 33, 33]);
    expect(allocateDiscount([{ amount: 100, qty: 1 }, { amount: 200, qty: 1 }, { amount: 300, qty: 1 }], 100, "value")).toEqual([16, 33, 51]);
  });
  it("chia theo số lượng; báo lỗi khi không có gì để chia", () => {
    expect(allocateDiscount([{ amount: 1000, qty: 1 }, { amount: 500, qty: 3 }], 100, "qty")).toEqual([25, 75]);
    expect(allocateDiscount([{ amount: 0, qty: 0 }], 100, "value")).toMatch(/chưa có thành tiền/);
    expect(allocateDiscount([{ amount: 100, qty: 1 }], 0, "value")).toMatch(/lớn hơn 0/);
  });
});

describe("MUA-01: nhận hóa đơn mua hàng", () => {
  it("dựng thân yêu cầu: mỗi dòng gốc một dòng, thuế suất gợi ý, ký hiệu viết hoa", () => {
    const b = buildInvoiceReceipt(RECV, [C1, C2], {}, RATES);
    expect(b).toMatchObject({
      partner: "NCC1", sources: ["v1", "v2"], invoice: { form_no: "1", series: "C26TAA", number: "123", date: "2026-03-12" },
      lines: [{ voucher_id: "v1", line_no: 1, vat_code: "10", vat_amount: null, non_deductible: null }, { voucher_id: "v2", line_no: 1, vat_code: "8", vat_amount: null }],
      settlement: "credit", settlement_account: null, vat_reason: null,
    });
  });
  it("chặn ngày nhận trước chứng từ gốc và thuế sửa tay không có lý do", () => {
    expect(buildInvoiceReceipt({ ...RECV, date: "2026-03-06" }, [C1, C2], {}, RATES)).toMatch(/không được trước ngày chứng từ gốc muộn nhất \(08\/03\/2026\)/);
    expect(buildInvoiceReceipt(RECV, [C1], { "v1#1": { vat: "10", vatAmt: 99999, nonDed: false } }, RATES)).toMatch(/lý do/);
    expect(buildInvoiceReceipt({ ...RECV, vatReason: "Theo hóa đơn" }, [C1], { "v1#1": { vat: "10", vatAmt: 99999, nonDed: true } }, RATES))
      .toMatchObject({ lines: [{ vat_amount: 99999, non_deductible: true }], vat_reason: "Theo hóa đơn" });
  });
  it("form: lấy chứng từ chưa có hóa đơn của NCC, đánh dấu, tính thuế rồi gửi /trade/invoice-receipts", async () => {
    const calls = mockApi({ ...ROUTES, "GET /trade/invoice-receipts/candidates": [C1, C2], "POST /trade/invoice-receipts": { voucher_id: "r1", voucher_no: "NHD01" } });
    renderApp(<InvoiceReceiptDialog init={{ partner: "NCC1", series: "C26TAA", number: "0000123", date: "2026-03-12" }} onClose={() => {}} />);
    await screen.findByText("MH01");
    expect(find(calls, "GET /trade/invoice-receipts/candidates")[0].url.searchParams.get("partner")).toBe("NCC1");
    await userEvent.setup().click(screen.getByLabelText("Chọn MH01"));
    await waitFor(() => expect((screen.getByLabelText("Tiền thuế MH01 dòng 1") as HTMLInputElement).value).toBe("100.000"));
    expect(screen.getByText(/Tổng thanh toán 1\.100\.000/)).toBeTruthy();
    await userEvent.setup().click(screen.getByRole("button", { name: "Cất và ghi sổ" }));
    await waitFor(() => expect(find(calls, "POST /trade/invoice-receipts")).toHaveLength(1));
    const post = find(calls, "POST /trade/invoice-receipts")[0];
    expect(post.body).toMatchObject({ partner: "NCC1", sources: ["v1"], invoice: { form_no: "1", series: "C26TAA", number: "0000123", date: "2026-03-12" }, lines: [{ voucher_id: "v1", line_no: 1, vat_code: "10" }] });
  });
  it("MUA-09: hóa đơn trong dataset mở form nhận hóa đơn điền sẵn NCC theo mã số thuế", async () => {
    const inv = {
      direction: "purchase", source: "xml", portal: "", seller_tax_code: "0202", form_no: "1", series: "C26TBM", number: "0000456", issue_date: "2026-03-12",
      party_name: "Công ty Bình Minh", party_tax_code: "0202", net_amount: 1000000, vat_amount: 100000, gross_amount: 1100000, gdt_status: "", voucher_no: null,
    };
    const calls = mockApi({ ...ROUTES, "POST /gdt/booked": [""], "GET /trade/invoice-receipts/candidates": [C1] });
    const { container } = renderApp(<InboxView />);
    const ds = JSON.stringify({ format: "vab-hddt-dataset", version: 1, direction: "purchase", coverage: [], invoices: [inv] });
    fireEvent.change(container.querySelector('input[accept^=".json"]') as HTMLInputElement, { target: { files: [new File([ds], "HDDT.json", { type: "application/json" })] } });
    await screen.findByText("0000456");
    expect(find(calls, "POST /gdt/booked")[0].body).toMatchObject({ direction: "purchase", keys: [{ seller_tax_code: "0202", series: "C26TBM", number: "0000456" }] });
    await waitFor(() => expect(find(calls, "GET /objects")).toHaveLength(1));
    await tick();
    await userEvent.setup().click(screen.getByRole("button", { name: "Nhận cho chứng từ đã có" }));
    const dlg = await screen.findByRole("dialog");
    expect((within(dlg).getByLabelText("Ký hiệu hóa đơn") as HTMLInputElement).value).toBe("C26TBM");
    expect((within(dlg).getByLabelText("Số hóa đơn") as HTMLInputElement).value).toBe("0000456");
    await within(dlg).findByText("MH01");
    expect(find(calls, "GET /trade/invoice-receipts/candidates")[0].url.searchParams.get("partner")).toBe("NCC1");
  });
});

const TRANSIT = {
  move_id: 11, voucher_id: "v5", voucher_no: "MH05", date: "2026-03-28", partner: "NCC1", partner_name: "Công ty Bình Minh", item: "H1", item_name: "Bút bi",
  unit: "hộp", warehouse: "K2", account: "151", qty: "200", arrived_qty: "0", remaining_qty: "200", value: 2000000, arrived_value: 0, remaining_value: 2000000,
};

describe("MUA-02: hàng mua đi đường", () => {
  it("không cho nhập quá số còn đi đường, phải chọn kho nhận", () => {
    expect(buildTransitArrival("2026-04-03", "", [TRANSIT], { 11: { qty: "250", wh: "K1", acc: "" } })).toMatch(/không được quá số còn đi đường \(200\)/);
    expect(buildTransitArrival("2026-04-03", "", [TRANSIT], { 11: { qty: "150", wh: "", acc: "" } })).toMatch(/chọn kho nhận/);
    expect(buildTransitArrival("2026-04-03", " Về đợt 1 ", [TRANSIT], { 11: { qty: "150,5", wh: "K1", acc: "1561" } }))
      .toEqual({ date: "2026-04-03", memo: "Về đợt 1", lines: [{ receipt_move_id: 11, qty: "150.5", warehouse: "K1", inventory_account: "1561" }] });
  });
  it("đánh dấu dòng còn đi đường, nhập kho hàng về với số lượng sửa lại và kho nhận mặc định", async () => {
    const calls = mockApi({ ...ROUTES, "GET /trade/transit-open": [TRANSIT], "POST /trade/transit-arrivals": { voucher_id: "t1", voucher_no: "NK01" } });
    renderApp(<TransitScreen />);
    await screen.findByText("MH05");
    expect(find(calls, "GET /trade/transit-open")[0].url.searchParams.get("as_of")).toBeTruthy();
    await userEvent.setup().click(screen.getAllByLabelText("Chọn dòng")[0]);
    await userEvent.setup().click(screen.getByRole("button", { name: /Nhập kho hàng về/ }));
    const dlg = screen.getByRole("dialog");
    const qty = within(dlg).getByLabelText("Số lượng về MH05 H1") as HTMLInputElement;
    expect(qty.value).toBe("200");
    fireEvent.change(qty, { target: { value: "150" } });
    await waitFor(() => expect(pickers(dlg).some((i) => i.value === "K1")).toBe(true));
    expect(dlg.textContent).toContain("1.500.000");
    await userEvent.setup().click(within(dlg).getByRole("button", { name: "Cất và ghi sổ" }));
    await waitFor(() => expect(find(calls, "POST /trade/transit-arrivals")).toHaveLength(1));
    expect(find(calls, "POST /trade/transit-arrivals")[0].body).toMatchObject({ lines: [{ receipt_move_id: 11, qty: "150", warehouse: "K1", inventory_account: null }] });
  });
});

const doc = (id: string, no: string, amount: number, moves: number[]) => ({
  voucher_id: id, voucher_no: no, kind: "purchase", date: "2026-03-10", partner: "NCC1", invoice_no: "00" + no.slice(-1), net_amount: amount, vat_amount: 0,
  gross_amount: amount, settlement: "credit", stock_moves: moves, active: true,
});
const ALLOC = {
  voucher_id: "", voucher_no: "", date: "2026-03-15", partner: "NCC1", partner_name: "", description: "Cước", amount: 6000000, vat_amount: 0, allocated: 6000000,
  allocate: "manual", invoice_no: "", settlement: "credit", active: true,
  allocations: [
    { target_voucher_id: "m1", target_voucher_no: "MH01", target_move_id: 1, item: "H1", warehouse: "K1", account: "1561", qty: "10", value: 4000000, amount: 2000000, adjust_move_id: null },
    { target_voucher_id: "m2", target_voucher_no: "MH02", target_move_id: 2, item: "H2", warehouse: "K1", account: "1561", qty: "20", value: 6000000, amount: 4000000, adjust_move_id: null },
  ],
};

describe("MUA-03: chi phí mua hàng phân bổ cho nhiều chứng từ mua", () => {
  it("nhập tay: tổng các chứng từ phải bằng số chi phí; có hóa đơn thì gửi thuế suất", () => {
    const f = { date: "2026-03-15", partner: "NCC1", description: "", amount: 6000000, hasInv: true, series: "c26t", number: "9", invDate: "2026-03-15", vat: "10", vatAmt: null, nonDed: false, vatReason: "", settlement: "credit", settleAcc: "", allocate: "manual" as const, memo: "" };
    expect(buildPurchaseCost(f, [{ voucher_id: "m1", amount: 1000000 }], RATES)).toMatch(/phải bằng số chi phí/);
    expect(buildPurchaseCost({ ...f, allocate: "value" }, [{ voucher_id: "m1", amount: 0 }], RATES)).toMatchObject({
      description: "Chi phí mua hàng", invoice: { series: "C26T", number: "9" }, vat_code: "10", vat_amount: null, allocate: "value", targets: [{ voucher_id: "m1", amount: null }],
    });
  });
  it("chọn chứng từ mua có nhập kho, xem phân bổ rồi cất", async () => {
    const calls = mockApi({
      ...ROUTES, "GET /trade/documents": [doc("m1", "MH01", 4000000, [1]), doc("m2", "MH02", 6000000, [2]), doc("m3", "MH03", 900000, [])],
      "POST /trade/purchase-costs/preview": ALLOC, "POST /trade/purchase-costs": { ...ALLOC, voucher_id: "c1", voucher_no: "CP01" },
    });
    renderApp(<PurchaseCostDialog onClose={() => {}} />);
    const dlg = screen.getByRole("dialog");
    await waitFor(() => expect(find(calls, "GET /objects")).toHaveLength(1));
    await tick();
    await pick(pickers(dlg)[1], "NCC1");
    fireEvent.change(within(dlg).getByLabelText("Ngày chứng từ"), { target: { value: "2026-03-15" } });
    fireEvent.change(within(dlg).getByLabelText("Số tiền chi phí"), { target: { value: "6000000" } });
    await within(dlg).findByText("MH01");
    expect(within(dlg).queryByText("MH03")).toBeNull();
    await userEvent.setup().click(within(dlg).getByLabelText("Chọn MH01"));
    await userEvent.setup().click(within(dlg).getByLabelText("Chọn MH02"));
    fireEvent.change(within(dlg).getByLabelText("Tiêu thức phân bổ"), { target: { value: "manual" } });
    fireEvent.change(within(dlg).getByLabelText("Phân bổ MH01"), { target: { value: "2000000" } });
    fireEvent.change(within(dlg).getByLabelText("Phân bổ MH02"), { target: { value: "3000000" } });
    await userEvent.setup().click(within(dlg).getByRole("button", { name: "Xem phân bổ" }));
    expect((await within(dlg).findByRole("alert")).textContent).toContain("phải bằng số chi phí");
    expect(find(calls, "POST /trade/purchase-costs/preview")).toHaveLength(0);
    fireEvent.change(within(dlg).getByLabelText("Phân bổ MH02"), { target: { value: "4000000" } });
    await userEvent.setup().click(within(dlg).getByRole("button", { name: "Xem phân bổ" }));
    await waitFor(() => expect(find(calls, "POST /trade/purchase-costs/preview")).toHaveLength(1));
    expect(find(calls, "POST /trade/purchase-costs/preview")[0].body).toMatchObject({
      partner: "NCC1", amount: 6000000, allocate: "manual", invoice: null, targets: [{ voucher_id: "m1", amount: 2000000 }, { voucher_id: "m2", amount: 4000000 }],
    });
    await within(dlg).findByText(/Bảng phân bổ/);
    expect(within(dlg).getAllByText("4.000.000").length).toBeGreaterThan(0);
    await userEvent.setup().click(within(dlg).getByRole("button", { name: "Cất và ghi sổ" }));
    await waitFor(() => expect(find(calls, "POST /trade/purchase-costs")).toHaveLength(1));
  });
});

describe("MUA-07: báo cáo mua hàng", () => {
  it("sổ chi tiết mua hàng: gọi đúng API theo kỳ, có tiêu đề và dòng tổng", async () => {
    const row = (no: string, kind: string, amount: number, ret: number) => ({
      kind, date: "2026-03-05", voucher_no: no, invoice_date: "2026-03-05", invoice_no: "123", partner: "NCC1", partner_name: "Công ty Bình Minh", buyer: "NV1",
      item: "H1", item_name: "Bút bi", unit: "hộp", qty: kind === "purchase" ? "10" : "0", unit_price: "100000", amount, discount: 0, return_qty: ret ? "2" : "0",
      return_amount: ret, reduction: 0, vat_amount: (amount - ret) / 10,
    });
    const calls = mockApi({ ...ROUTES, "GET /reports/purchase/detail": [row("MH01", "purchase", 1000000, 0), row("TL01", "purchase_return", 0, 200000)] });
    renderApp(<PurchaseReports view="detail" setView={() => {}} />);
    expect(await screen.findByText("SỔ CHI TIẾT MUA HÀNG")).toBeTruthy();
    await screen.findByText("TL01");
    expect(screen.getByText("Tổng (2 dòng)")).toBeTruthy();
    expect(screen.getByText("Trả lại")).toBeTruthy();
    const u = find(calls, "GET /reports/purchase/detail")[0].url;
    expect(u.searchParams.get("from")).toMatch(/-01-01$/);
    expect(u.searchParams.get("to")).toMatch(/-12-31$/);
  });
  it("công nợ phải trả theo hóa đơn: theo ngày, cột quá hạn", async () => {
    const calls = mockApi({ ...ROUTES, "GET /reports/purchase/payable-invoices": [{ partner: "NCC1", partner_name: "Công ty Bình Minh", date: "2026-01-05", voucher_no: "MH07", invoice_no: "77", due_date: "2026-02-04", amount: 500000, paid: 200000, open: 300000, overdue_days: 45 }] });
    renderApp(<PurchaseReports view="payable" setView={() => {}} />);
    expect(await screen.findByText("CHI TIẾT CÔNG NỢ PHẢI TRẢ THEO HÓA ĐƠN")).toBeTruthy();
    await screen.findByText("MH07");
    expect(screen.getByText("45")).toBeTruthy();
    expect(find(calls, "GET /reports/purchase/payable-invoices")[0].url.searchParams.get("as_of")).toBeTruthy();
  });
});

describe("MUA-10: công nợ phải trả theo nhóm", () => {
  it("chọn theo đơn mua hàng thì gửi group_by và hiện cột nhóm", async () => {
    const zero = { opening_debit: 0, opening_credit: 0, debit: 0, credit: 500, closing_debit: 0, closing_credit: 500 };
    const calls = mockApi({
      ...ROUTES,
      "GET /reports/partner-balances": (_b: unknown, u: URL) => ({
        account: "331", from: "", to: "", group_by: u.searchParams.get("group_by") ?? "",
        rows: [{ object_code: "NCC1", object_name: "Công ty Bình Minh", object_kind: "supplier", group_code: u.searchParams.get("group_by") ? "DMH01" : "", group_name: "Đơn mua 01", ...zero }],
        total: { object_code: "", object_name: "", object_kind: "", ...zero },
      }),
    });
    renderApp(<PartnerDebt account="331" />);
    await screen.findByText("Công ty Bình Minh");
    fireEvent.change(screen.getByLabelText("Nhóm công nợ"), { target: { value: "order" } });
    await screen.findByText("DMH01");
    expect(screen.getByText("Đơn mua hàng")).toBeTruthy();
    expect(find(calls, "GET /reports/partner-balances").at(-1)!.url.searchParams.get("group_by")).toBe("order");
  });
});

describe("MUA-04 và thẻ kho", () => {
  it("giảm giá hàng mua theo mặt hàng gửi item, warehouse; không cần TK", () => {
    const f = { kind: "purchase_discount", date: "2026-03-01", partner: "NCC1", origNo: "", origSeries: "", origDate: "", settlement: "credit", memo: "" };
    const line = { k: "1", desc: "Giảm giá", amount: 100000, vat: "10", account: "", item: "H1", wh: "K1", qty: "" };
    expect(buildAdjust("purchase", f, [line])).toMatchObject({ kind: "purchase_discount", lines: [{ item: "H1", warehouse: "K1", account: null, amount: 100000 }] });
    expect(buildAdjust("purchase", f, [{ ...line, wh: "" }])).toMatch(/chọn kho/);
    expect(buildAdjust("purchase", f, [{ ...line, item: "" }], true)).toMatch(/chọn tài khoản/);
    expect(buildAdjust("purchase", f, [{ ...line, item: "" }])).toMatchObject({ lines: [{ account: null }] });
  });
  it("nhãn phiếu điều chỉnh giá trị và xuất hàng đi đường", () => {
    expect(moveLabel("receipt", "Chi phí mua hàng", { adjust_of: 5 })).toBe("Điều chỉnh giá trị");
    expect(moveLabel("issue", "", { transit_of: 7 })).toBe("Xuất hàng đi đường");
    expect(moveLabel("receipt", "")).toBe("Nhập kho");
  });
});

describe("MUA-02, 05, 06, 08: chứng từ mua", () => {
  it("dòng hàng đi đường, người giao hàng, NV mua hàng, kèm theo, tham chiếu, phân bổ chiết khấu", async () => {
    const saved = { voucher_id: "t9", voucher_no: "MH09", kind: "purchase", date: "2026-03-28", partner: "NCC1", invoice_no: "", net_amount: 450000, vat_amount: 0, gross_amount: 450000, settlement: "credit", stock_moves: [9], active: true, deliverer: "Anh Ba", buyer: "NV1", buyer_name: "Nguyễn Văn An" };
    const calls = mockApi({ ...ROUTES, "POST /trade/purchases": saved, "GET /trade/documents/t9": saved });
    renderApp(<TradeForm target={{ kind: "purchase" }} />);
    await waitFor(() => expect(find(calls, "GET /stock/warehouses")).toHaveLength(1));
    await waitFor(() => expect(find(calls, "GET /objects")).toHaveLength(1));
    await tick();
    await pick(shownOnly(pickers())[1], "NCC1");
    fireEvent.click(screen.getByRole("button", { name: /^Thêm người giao/ }));
    await pick(shownOnly(pickers())[2], "NV1");
    await pick(shownOnly(pickers())[3], "H1");
    fireEvent.change(screen.getByLabelText("Hình thức hóa đơn"), { target: { value: "later" } });
    fireEvent.change(screen.getByLabelText("Cách ghi dòng 1"), { target: { value: "transit" } });
    fireEvent.change(screen.getByLabelText("Số lượng dòng 1"), { target: { value: "5" } });
    fireEvent.change(screen.getByLabelText("Thành tiền dòng 1"), { target: { value: "500000" } });
    fireEvent.change(screen.getByLabelText("Người giao hàng"), { target: { value: "Anh Ba" } });
    fireEvent.change(screen.getByLabelText("Kèm theo"), { target: { value: "2" } });
    fireEvent.change(screen.getByLabelText("Tham chiếu"), { target: { value: "PGH-01" } });
    expect(screen.getByRole("button", { name: "Công nợ NCC" })).toBeTruthy();
    await userEvent.setup().click(screen.getByRole("button", { name: "Phân bổ chiết khấu" }));
    const dlg = screen.getByRole("dialog");
    fireEvent.change(within(dlg).getByLabelText("Tổng chiết khấu"), { target: { value: "50000" } });
    await userEvent.setup().click(within(dlg).getByRole("button", { name: "Phân bổ" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect((screen.getByLabelText("Chiết khấu dòng 1") as HTMLInputElement).value).toBe("50.000");
    await userEvent.setup().click(screen.getByRole("button", { name: "Cất và ghi sổ" }));
    await waitFor(() => expect(find(calls, "POST /trade/purchases")).toHaveLength(1));
    expect(find(calls, "POST /trade/purchases")[0].body).toMatchObject({
      partner: "NCC1", invoice: null, doc_type: "domestic_stock", invoice_mode: "later", deliverer: "Anh Ba", buyer: "NV1", attachments: "2", reference: "PGH-01",
      lines: [{ item: "H1", warehouse: "K1", qty: "5", mode: "transit", account: null, amount: 500000, discount: 50000 }],
    });
  });
});

function shownOnly<T extends Element>(xs: ArrayLike<T>): T[] { return Array.from(xs).filter((x) => !x.closest("[style*=\"display: none\"]")); }
