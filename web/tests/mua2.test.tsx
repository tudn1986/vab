import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it } from "vitest";
import { blankPre, buildPre, preShares, readPre, splitShares } from "../src/components/PreCosts";
import { TradeForm } from "../src/components/TradeForm";
import type { InboxRow } from "../src/modules/Inbox";
import { InboxBatchDialog, planBatch } from "../src/modules/InboxBatch";
import { buildInvoiceReceipt, InvoiceReceiptDialog, PurchaseCostDialog, recvBase, type RecvForm } from "../src/modules/Purchase";
import type { InvoiceCandidate, TradeDraft, VatRate } from "../src/types";
import { CATALOG, fail, find, mockApi, renderApp, PARTNER } from "./helpers";

afterEach(cleanup);
const RATES: VatRate[] = [{ code: "10", name: "10%", percent: "10" }, { code: "8", name: "8%", percent: "8" }];
const FX = {
  ...CATALOG,
  "GET /company": { foreign_enabled: true },
  "GET /currencies": [{ code: "VND", name: "Đồng", minor_units: 0, active: true }, { code: "USD", name: "Đô la Mỹ", minor_units: 2, active: true }, { code: "EUR", name: "Euro", minor_units: 2, active: true }],
  "GET /exchange-rates": [{ date: "2020-01-01", rate: "27000" }],
};
const T = { EUR: [{ date: "2026-04-01", rate: "27000" }] };
const pick = async (u: ReturnType<typeof userEvent.setup>, el: HTMLElement, v: string) => { await u.click(el); await u.type(el, `${v}{Enter}`); };

describe("phí trước thông quan", () => {
  it("chia theo giá trị, số lượng; phần lẻ vào dòng lớn nhất; dòng không qua kho không nhận", () => {
    expect(splitShares(100, [1, 1, 1])).toEqual([34, 33, 33]);
    const lines = [{ stocked: true, value: 15_000_000, qty: 60 }, { stocked: false, value: 9_000_000, qty: 5 }, { stocked: true, value: 10_000_000, qty: 40 }];
    expect(preShares([{ vnd: 5_400_000, alloc: "value" }, { vnd: 300_000, alloc: "qty" }], lines)).toEqual([3_420_000, 0, 2_280_000]);
    expect(preShares([{ vnd: 10, alloc: "value" }], [{ stocked: false, value: 1, qty: 1 }])).toEqual([0]);
  });
  it("kiểm đủ nhà cung cấp, số tiền, tỷ giá trước khi gửi; mở lại đúng nội dung", () => {
    const m = () => 2;
    const p = { ...blankPre(), partner: "HT", desc: "Cước tàu", cur: "EUR", orig: "200" };
    expect(buildPre([p], T, "2026-04-10", m)).toEqual([{ description: "Cước tàu", partner: "HT", allocate: "value", currency: "EUR", exchange_rate: "27000", rate_reason: "", original: 20000, amount: 0 }]);
    expect(buildPre([{ ...p, partner: "" }], T, "2026-04-10", m)).toMatch(/chọn nhà cung cấp/);
    expect(buildPre([{ ...p, orig: "" }], T, "2026-04-10", m)).toMatch(/số tiền EUR/);
    expect(buildPre([p], {}, "2026-04-10", m)).toMatch(/chưa có tỷ giá/);
    expect(buildPre([{ ...p, rate: "27.500" }], T, "2026-04-10", m)).toMatch(/nhập lý do/);
    expect(buildPre([{ ...blankPre(), partner: "BH" }], T, "2026-04-10", m)).toMatch(/lớn hơn 0/);
    const sent = buildPre([p], T, "2026-04-10", m);
    if (typeof sent === "string") throw new Error(sent);
    expect(readPre(sent, m)[0]).toMatchObject({ desc: "Cước tàu", partner: "HT", cur: "EUR", rate: "27.000", orig: "200", alloc: "value" });
  });
  it("chứng từ nhập khẩu: phí vào giá tính thuế NK, thuế GTGT NK và được gửi kèm chứng từ", async () => {
    const v = { voucher_id: "v1", voucher_no: "PKT1", kind: "purchase", date: "2026-04-10", partner: "NCC1", invoice_no: "", net_amount: 1, vat_amount: 0, gross_amount: 1, settlement: "credit", active: true, stock_moves: [1] };
    const calls = mockApi({ ...FX, "POST /trade/purchases": v, "GET /trade/documents/v1": v });
    renderApp(<TradeForm target={{ kind: "purchase", docType: "domestic_stock" } as any} />);
    const u = userEvent.setup();
    expect(screen.queryByText(/Phí trước thông quan \(trả/)).toBeNull();
    fireEvent.change(await screen.findByLabelText("Loại chứng từ"), { target: { value: "import_stock" } });
    await pick(u, document.querySelector<HTMLInputElement>(PARTNER)!, "NCC1");
    fireEvent.change(screen.getByLabelText("Số tờ khai hải quan"), { target: { value: "TK01" } });
    await u.click(screen.getByText("Hàng tiền"));
    await pick(u, document.querySelector<HTMLInputElement>('[data-tab="money"] tbody .picker input')!, "H1");
    fireEvent.change(screen.getByLabelText("Số lượng dòng 1"), { target: { value: "10" } });
    fireEvent.change(screen.getByLabelText("Thành tiền dòng 1"), { target: { value: "10000000" } });
    fireEvent.change(screen.getByLabelText("% thuế NK dòng 1"), { target: { value: "10" } });
    expect((screen.getByLabelText("Thuế NK dòng 1") as HTMLInputElement).value).toBe("1.000.000");
    await u.click(screen.getByRole("button", { name: /Thêm phí trước thông quan/ }));
    await u.click(screen.getByRole("button", { name: "Cất và ghi sổ" }));
    expect((await screen.findAllByText(/Phí trước thông quan 1: chọn nhà cung cấp/)).length).toBeGreaterThan(0);
    fireEvent.change(await screen.findByLabelText("Loại tiền phí 1"), { target: { value: "EUR" } });
    await waitFor(() => expect((screen.getByLabelText("Tỷ giá phí 1") as HTMLInputElement).value).toBe("27.000"));
    fireEvent.change(screen.getByLabelText("Nguyên tệ phí 1"), { target: { value: "100" } });
    await waitFor(() => expect((screen.getByLabelText("Thuế NK dòng 1") as HTMLInputElement).value).toBe("1.270.000"));
    const row = screen.getByLabelText("Loại tiền phí 1").closest("tr")!;
    await pick(u, row.querySelector<HTMLInputElement>(".picker input")!, "NCC1");
    await u.click(screen.getByRole("button", { name: "Cất và ghi sổ" }));
    await waitFor(() => expect(find(calls, "POST /trade/purchases")).toHaveLength(1));
    const b = find(calls, "POST /trade/purchases")[0].body;
    expect(b.pre_costs).toEqual([expect.objectContaining({ partner: "NCC1", currency: "EUR", exchange_rate: "27000", original: 10000 })]);
    expect(b.lines[0].import_duty).toBe(1_270_000);
  });
});

const cand = (x: Partial<InvoiceCandidate>): InvoiceCandidate => ({
  voucher_id: "a", voucher_no: "PKT1", date: "2026-04-05", partner: "NCC1", partner_name: "Bình Minh", net_amount: 25_000_000, currency: "USD", exchange_rate: "25000",
  lines: [{ line_no: 1, description: "Bút", item: "H1", unit: "hộp", qty: "10", account: "1561", amount: 25_000_000, original: 100_000, suggested_vat_code: "10" }], ...x,
});

describe("hóa đơn về sau cho chứng từ ngoại tệ", () => {
  const f: RecvForm = { date: "2026-04-20", partner: "NCC1", form_no: "1", series: "C26TAA", number: "9", invDate: "2026-04-20", settlement: "credit", settleAcc: "", memo: "", vatReason: "", rate: "" };
  it("quy đổi theo tỷ giá trên hóa đơn; khác tỷ giá thì đòi nhập; không ghép với chứng từ đồng", () => {
    const a = cand({}), b = cand({ voucher_id: "b", exchange_rate: "25200" }), d = cand({ voucher_id: "d", currency: "", exchange_rate: "" });
    expect(recvBase(a.lines[0], a, "", 2)).toBe(25_000_000);
    expect(recvBase(a.lines[0], a, "25.100", 2)).toBe(25_100_000);
    expect(buildInvoiceReceipt(f, [a], {}, RATES)).not.toHaveProperty("exchange_rate");
    expect(buildInvoiceReceipt(f, [a, b], {}, RATES)).toMatch(/tỷ giá khác nhau/);
    expect(buildInvoiceReceipt({ ...f, rate: "25.100" }, [a, b], {}, RATES)).toMatchObject({ exchange_rate: "25100", sources: ["a", "b"] });
    expect(buildInvoiceReceipt(f, [a, d], {}, RATES)).toMatch(/cùng loại tiền/);
    const r = buildInvoiceReceipt({ ...f, rate: "25100" }, [a], { "a#1": { vat: "10", vatAmt: 2_510_000, nonDed: false } }, RATES);
    expect(r).toMatchObject({ vat_reason: null });
  });
  it("màn hình hiện nguyên tệ, nhận tỷ giá trên hóa đơn", async () => {
    const calls = mockApi({ ...FX, "GET /trade/invoice-receipts/candidates": [cand({})], "POST /trade/invoice-receipts": {} });
    renderApp(<InvoiceReceiptDialog init={{ partner: "NCC1", series: "C26TAA", number: "9" }} onClose={() => {}} />);
    const u = userEvent.setup();
    await u.click(await screen.findByLabelText("Chọn PKT1"));
    fireEvent.change(await screen.findByLabelText("Tỷ giá trên hóa đơn"), { target: { value: "25.100" } });
    await waitFor(() => expect((screen.getByLabelText("Tiền thuế PKT1 dòng 1") as HTMLInputElement).value).toBe("2.510.000"));
    expect(screen.getAllByText(/1\.000 USD/).length).toBeGreaterThan(0);
    await u.click(screen.getByRole("button", { name: "Cất và ghi sổ" }));
    await waitFor(() => expect(find(calls, "POST /trade/invoice-receipts")[0]?.body).toMatchObject({ exchange_rate: "25100", lines: [{ vat_code: "10", vat_amount: null }] }));
  });
});

describe("chi phí mua hàng ngoại tệ", () => {
  it("nhập nguyên tệ, gửi loại tiền và tỷ giá, không kèm hóa đơn GTGT", async () => {
    const doc = { voucher_id: "p1", voucher_no: "PKT9", kind: "purchase", date: "2026-01-02", partner: "NCC1", invoice_no: "", net_amount: 5_000_000, vat_amount: 0, gross_amount: 5_000_000, settlement: "credit", active: true, stock_moves: [1] };
    const calls = mockApi({ ...FX, "GET /trade/documents": [doc], "POST /trade/purchase-costs": {} });
    renderApp(<PurchaseCostDialog onClose={() => {}} />);
    const u = userEvent.setup();
    await pick(u, (await screen.findByPlaceholderText("Nhà vận chuyển, bốc xếp")) as HTMLElement, "NCC1");
    fireEvent.change(await screen.findByLabelText("Loại tiền chi phí"), { target: { value: "USD" } });
    fireEvent.change(await screen.findByLabelText("Số tiền chi phí USD"), { target: { value: "100,5" } });
    expect(await screen.findByText(/2\.713\.500 đồng/)).toBeTruthy();
    await u.click(await screen.findByLabelText("Chọn PKT9"));
    await u.click(screen.getByRole("button", { name: "Cất và ghi sổ" }));
    await waitFor(() => expect(find(calls, "POST /trade/purchase-costs")[0]?.body).toMatchObject({ currency: "USD", exchange_rate: "27000", original: 10050, amount: 2_713_500, invoice: null }));
  });
});

const draft = (x: Partial<TradeDraft>): TradeDraft => ({
  inbox_id: 0, kind: "purchase", source: "xml", date: "2026-04-03", partner: "NCC1", partner_name: "Bình Minh", partner_tax_code: "0202", seller_tax_code: "0202", form_no: "1", series: "C26TAA", number: "1",
  memo: "Mua hàng", total_net: 100_000, total_vat: 10_000, total_gross: 110_000, warnings: [],
  lines: [{ description: "Bút", seller_item_code: "B1", unit: "hộp", qty: "2", unit_price: "50000", amount: 100_000, vat_code: "10", vat_amount: 10_000, item: "H1", item_basis: "map", warehouse: "K1", account: null }], ...x,
});

describe("lập loạt chứng từ từ nhiều hóa đơn", () => {
  const def = { warehouse: "", account: "" };
  it("chỉ dựng chứng từ khi đủ dữ kiện, nêu lý do khi thiếu", () => {
    const ok = planBatch(draft({}), def, RATES);
    expect(ok).toMatchObject({ stop: "", look: [], body: { doc_type: "domestic_stock", partner: "NCC1", vat_reason: null, lines: [{ item: "H1", warehouse: "K1", vat_amount: null }] } });
    const svc = { ...draft({}).lines[0], item: null, warehouse: null };
    expect(planBatch(draft({ lines: [svc] }), def, RATES, true).stop).toMatch(/chưa có mã hàng hoặc TK/);
    expect(planBatch(draft({ lines: [svc] }), def, RATES)).toMatchObject({ stop: "", look: expect.arrayContaining([expect.stringMatching(/ghi tạm vào TK chờ xử lý/)]), body: { lines: [{ account: null }] } });
    expect(planBatch(draft({ lines: [svc] }), { ...def, account: "6427" }, RATES).body).toMatchObject({ doc_type: "service", lines: [{ account: "6427", mode: null }] });
    expect(planBatch(draft({ lines: [draft({}).lines[0], { ...svc, account: "6427" }], total_gross: 220_000 }), def, RATES).body?.doc_type).toBeNull();
    expect(planBatch(draft({ partner: null }), def, RATES).stop).toMatch(/Chưa có nhà cung cấp/);
    expect(planBatch(draft({ currency: "USD" }), def, RATES).stop).toMatch(/USD/);
    expect(planBatch(draft({ decrease: true }), def, RATES).stop).toMatch(/giảm/);
    expect(planBatch(draft({ lines: [{ ...draft({}).lines[0], warehouse: null }] }), def, RATES).stop).toMatch(/kho/);
    expect(planBatch(draft({ total_gross: 111_000 }), def, RATES).look[0]).toMatch(/hóa đơn ghi 111\.000/);
    const odd = planBatch(draft({ lines: [{ ...draft({}).lines[0], vat_amount: 9_999 }], total_gross: 109_999 }), def, RATES);
    expect(odd.body).toMatchObject({ vat_reason: expect.stringMatching(/hóa đơn/), lines: [{ vat_amount: 9_999 }] });
  });
  it("hóa đơn lỗi không chặn hóa đơn khác; hóa đơn cần xem không được chọn sẵn", async () => {
    const rows = ["1", "2", "3", "4"].map((number) => ({ direction: "purchase", source: "xml", portal: "standard", seller_tax_code: "0202", form_no: "1", series: "C26TAA", number, issue_date: "2026-04-03", party_name: "Bình Minh", party_tax_code: "0202", net_amount: 100_000, vat_amount: 10_000, gross_amount: 110_000, gdt_status: "", voucher_no: null } as InboxRow));
    const calls = mockApi({ ...FX, "POST /trade/purchases": (b: any) => (b.invoice.number === "2" ? fail(409, "invoice_duplicate", "Hóa đơn này đã ghi sổ") : { voucher_id: `v${b.invoice.number}`, voucher_no: `PKT${b.invoice.number}` }) });
    let made: boolean | null = null;
    renderApp(<InboxBatchDialog rows={rows} onClose={(m) => { made = m; }} draftFor={async (r) => draft({ number: r.number, ...(r.number === "3" ? { warnings: ["Dòng có chiết khấu."] } : r.number === "4" ? { partner: null } : {}) })} />);
    const u = userEvent.setup();
    const go = await screen.findByRole("button", { name: "Lập và ghi sổ 2 chứng từ" });
    await waitFor(() => expect((go as HTMLButtonElement).disabled).toBe(false));
    const box = screen.getByRole("dialog");
    expect((within(box).getByLabelText("Chọn hóa đơn C26TAA 3") as HTMLInputElement).checked).toBe(false);
    expect((within(box).getByLabelText("Chọn hóa đơn C26TAA 4") as HTMLInputElement).disabled).toBe(true);
    await u.click(go);
    expect(await screen.findByText("PKT1")).toBeTruthy();
    await waitFor(() => expect(find(calls, "POST /trade/purchases")).toHaveLength(2));
    expect(await screen.findByText(/Đã lập 1 chứng từ mua\. 1 hóa đơn chưa lập được/)).toBeTruthy();
    await u.click(within(box).getAllByRole("button", { name: "Đóng" }).pop()!);
    expect(made).toBe(true);
  });
});
