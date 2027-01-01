import { AskHost } from "../src/components/Ask";
import { cleanup, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { advanceSlipHtml, advTotals, blankLine, buildSettlement, vatOf, type AdvForm, type Settlement } from "../src/modules/Advances";
import { buildRetro, compTotals, postedAccount, type CompRow, type RetroForm } from "../src/modules/Comparatives";
import { buildAlloc, fromBp, splitByWeight, toBp, type AllocForm } from "../src/modules/CostAlloc";
import { GeneralModule, ReportsModule } from "../src/modules/Modules";
import { blankRecInvoice, buildRecurring, monthInvoiceBody, type RecForm } from "../src/modules/Periodic";
import { CATALOG, fail, mockApi, renderApp, ON_MODERN } from "./helpers";

afterEach(() => { cleanup(); vi.restoreAllMocks(); });
const noop = () => {};
const acc = (code: string, name: string, object_kind: string | null = null) => ({ id: "a" + code, code, name, active: true, parent: null, object_kind });
const BASE: Record<string, unknown> = {
  ...CATALOG,
  "GET /accounts": [acc("1111", "Tiền mặt VND"), acc("1121", "Tiền gửi VND"), acc("141", "Tạm ứng", "employee"), acc("3341", "Phải trả công nhân viên", "employee"), acc("3311", "Phải trả người bán", "supplier"), acc("6422", "Chi phí quản lý"), acc("6428", "Chi phí khác bằng tiền"), acc("4211", "LNST chưa phân phối năm trước")],
  "GET /objects": [{ id: "o-nv1", code: "NV1", name: "Lê An", kind: "employee", tax_code: "", address: "", active: true }, { id: "o-ncc1", code: "NCC1", name: "Công ty Bình Minh", kind: "supplier", tax_code: "0202", address: "", active: true }],
  "GET /dimensions": [{ id: "d-kd", kind: "department", code: "KD", name: "Kinh doanh", active: true }, { id: "d-kt", kind: "department", code: "KT", name: "Kỹ thuật", active: true }],
};
const OPEN = { as_of: "2026-12-24", employees: [{ employee: "o-nv1", code: "NV1", name: "Lê An", account: "141", balance: 5_000_000, oldest: "2026-12-01", pending_differences: 1 }], items: [{ source_ref: "v-pc1", voucher_no: "PC001", voucher_type: "PC", date: "2026-12-01", memo: "Tạm ứng công tác", employee: "o-nv1", employee_code: "NV1", employee_name: "Lê An", account: "141", amount: 5_000_000, settled: 0, returned: 0, remaining: 5_000_000 }] };
const SETTLED: Settlement = {
  id: 7, voucher_id: "v-pkt9", voucher_no: "PKT009", date: "2026-12-20", memo: "Quyết toán công tác", employee: "o-nv1", employee_code: "NV1", employee_name: "Lê An", advance_account: "141", applied: 5_000_000, spent: 4_400_000, difference: 600_000, difference_state: "pending",
  items: [{ source_ref: "v-pc1", voucher_no: "PC001", date: "2026-12-01", amount: 5_000_000 }],
  lines: [{ debit_account: "6428", amount: 4_000_000, memo: "Khách sạn", vat_code: "10", vat_amount: 400_000, non_deductible: false, invoice: { kind: "gtgt", form_no: "1", series: "C26TAA", number: "15", date: "2026-12-18", party_tax_code: "0101", party_name: "Khách sạn A", party_address: "" }, dims: {} }], warnings: [],
};
const pick = async (user: ReturnType<typeof userEvent.setup>, label: string, text: string) => { const i = screen.getByLabelText(label); await user.click(i); await user.clear(i); await user.type(i, text); await user.keyboard("{Enter}"); };

describe("quyết toán tạm ứng", () => {
  const f: AdvForm = { no: "", date: "2026-12-20", memo: "Công tác", employee: "o-nv1", account: "141", perItem: true, items: { "v-pc1": 5_000_000 }, applied: 0, method: "", methodAccount: "", methodDate: "", lines: [{ ...blankLine("2026-12-18"), account: "6428", amount: 4_000_000, vatAmount: 400_000, series: "C26TAA", number: "15", seller: "Khách sạn A", mst: "0101" }] };
  it("tính chênh lệch và dựng thân lệnh", () => {
    expect(vatOf(1_234_567, 8)).toBe(98_765);
    expect(advTotals(f)).toEqual({ applied: 5_000_000, spent: 4_400_000, diff: 600_000 });
    expect(buildSettlement(f).body).toMatchObject({ employee: "o-nv1", advance_account: "141", applied: null, items: [{ source_ref: "v-pc1", amount: 5_000_000 }], difference: null, lines: [{ debit_account: "6428", amount: 4_000_000, vat_code: "10", vat_amount: 400_000, memo: "Công tác", invoice: { series: "C26TAA", number: "15" } }] });
    expect(buildSettlement({ ...f, method: "cash", methodAccount: "1111" }).body).toMatchObject({ difference: { method: "cash", account: "1111", date: null } });
    expect(buildSettlement({ ...f, perItem: false, applied: 0 }).body).toMatchObject({ applied: 0, items: [] });
  });
  it("bắt lỗi nhập", () => {
    expect(buildSettlement({ ...f, employee: "" }).error).toMatch(/nhân viên/);
    expect(buildSettlement({ ...f, lines: [] }).error).toMatch(/khoản chi/);
    expect(buildSettlement({ ...f, items: {} }).error).toMatch(/lần tạm ứng/);
    expect(buildSettlement({ ...f, lines: [{ ...f.lines[0], number: "" }] }).error).toMatch(/hóa đơn/);
    expect(buildSettlement({ ...f, lines: [{ ...f.lines[0], mst: "" }] }).error).toMatch(/mã số thuế/);
    expect(buildSettlement({ ...f, lines: [{ ...f.lines[0], inv: false, number: "" }] }).body).toMatchObject({ lines: [{ invoice: null, vat_code: null }] });
  });
  it("mẫu in có đủ ba phần và số bằng chữ", () => {
    const h = advanceSlipHtml(SETTLED, { name: "Công ty thử", address: "", tax_code: "" });
    expect(h).toContain("GIẤY THANH TOÁN TIỀN TẠM ỨNG");
    expect(h).toContain("5.000.000"); expect(h).toContain("4.400.000"); expect(h).toContain("600.000");
    expect(h).toContain("Bốn triệu bốn trăm nghìn đồng chẵn"); expect(h).toContain("C26TAA");
  });
  it("lập quyết toán trên màn hình, gửi đúng thân, báo phần phải nộp lại", async () => {
    const calls = mockApi({ ...BASE, "GET /advances/open": OPEN, "GET /advances/settlements": [], "POST /advances/settlements": SETTLED });
    renderApp(<GeneralModule tab="advances" setTab={noop} go={noop} />);
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: "Quyết toán" }));
    const dlg = within(await screen.findByRole("dialog"));
    await user.click(await dlg.findByRole("checkbox", { name: "Chọn PC001" }));
    await user.type(dlg.getByLabelText("Diễn giải"), "Công tác Đà Nẵng");
    await pick(user, "TK chi phí dòng 1", "6428");
    await user.type(dlg.getByLabelText("Tiền chưa thuế dòng 1"), "4000000");
    await user.type(dlg.getByLabelText("Ký hiệu hóa đơn dòng 1"), "C26TAA");
    await user.type(dlg.getByLabelText("Số hóa đơn dòng 1"), "15");
    await user.type(dlg.getByLabelText("Mã số thuế người bán dòng 1"), "0101");
    await user.type(dlg.getByLabelText("Tên người bán dòng 1"), "Khách sạn A");
    expect(dlg.getByText("Nhân viên nộp lại 600.000")).toBeTruthy();
    await user.click(dlg.getByRole("button", { name: "Cất và ghi sổ" }));
    expect(await dlg.findByText(/Đã ghi sổ quyết toán PKT009/)).toBeTruthy();
    const b = calls.find((c) => c.key === "POST /advances/settlements")!.body;
    expect(b).toMatchObject({ employee: "o-nv1", items: [{ source_ref: "v-pc1", amount: 5_000_000 }], lines: [{ debit_account: "6428", amount: 4_000_000, vat_amount: 400_000 }] });
  });
  it("thu lại phần thừa, và báo lỗi của lõi", async () => {
    const done = { ...SETTLED, difference_state: "done", difference_method: "cash", difference_voucher_id: "v-pt3", difference_voucher_no: "PT003", difference_voucher_type: "PT" };
    let n = 0;
    const calls = mockApi({ ...BASE, "GET /advances/open": OPEN, "GET /advances/settlements": [SETTLED], "POST /advances/settlements/7/difference": () => (n++ ? done : fail(409, "period_locked", "Kỳ đã khóa.")) });
    renderApp(<GeneralModule tab="advances" setTab={noop} go={noop} />);
    const user = userEvent.setup();
    await user.dblClick(await screen.findByText("Quyết toán công tác"));
    const dlg = within(await screen.findByRole("dialog"));
    await user.selectOptions(dlg.getByLabelText("Xử lý chênh lệch"), "cash");
    await user.click(dlg.getByRole("button", { name: "Ghi sổ thu lại" }));
    expect(await dlg.findByText(/Kỳ đã khóa/)).toBeTruthy();
    await user.selectOptions(dlg.getByLabelText("Xử lý chênh lệch"), "cash");
    await user.click(dlg.getByRole("button", { name: "Ghi sổ thu lại" }));
    expect(await dlg.findByText(/Đã ghi sổ chứng từ chênh lệch PT003/)).toBeTruthy();
    expect(calls.filter((c) => c.key.endsWith("/difference"))[0].body).toEqual({ method: "cash", account: "1111", date: null });
    expect(dlg.queryByRole("button", { name: "Sửa và ghi sổ lại" })).toBeNull();
  });
});

describe("phân bổ chi phí", () => {
  const f: AllocForm = { code: "PB12", name: "Quản lý tháng 12", kind: "department", from: "2026-12-01", to: "2026-12-31", basis: "manual", note: "", ratios: { a: "60", b: "40" }, costs: { "6422": { on: true, percent: "100", own: false, ratios: {} } } };
  it("đổi tỷ lệ và chia không lệch đồng nào", () => {
    expect(toBp("33,33")).toBe(3_333); expect(toBp("33.33")).toBe(3_333); expect(fromBp(3_333)).toBe("33,33");
    expect(splitByWeight(100, [1, 1, 1])).toEqual([34, 33, 33]);
    const p = splitByWeight(9_007_199_254_740_991, [3_333, 3_333, 3_334]);
    expect(p.reduce((a, b) => a + BigInt(b), 0n)).toBe(9_007_199_254_740_991n);
    expect(splitByWeight(0, [1])).toEqual([0]);
  });
  it("chỉ nhận khi tổng tỷ lệ đúng 100 %", () => {
    expect(buildAlloc(f).body).toMatchObject({ ratios: [{ dim: "a", ratio: 6_000 }, { dim: "b", ratio: 4_000 }], costs: [{ account: "6422", percent: 10_000, ratios: [] }] });
    expect(buildAlloc({ ...f, ratios: { a: "60" } }).error).toMatch(/100 %/);
    expect(buildAlloc({ ...f, costs: {} }).error).toMatch(/tài khoản/);
    expect(buildAlloc({ ...f, costs: { "6422": { on: true, percent: "100", own: true, ratios: { a: "50" } } } }).error).toMatch(/6422/);
  });
  it("lập bảng trên màn hình", async () => {
    const calls = mockApi({ ...BASE, "GET /cost-allocations": [], "GET /cost-allocations/sources": [{ account: "6422", name: "Chi phí quản lý", amount: 1_000_001, used_in: null }], "POST /cost-allocations": {} });
    renderApp(<GeneralModule tab="alloc" setTab={noop} go={noop} />);
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: "Thêm bảng" }));
    await user.type(screen.getByLabelText("Mã bảng"), "PB12");
    await user.type(screen.getByLabelText("Tên bảng"), "Quản lý");
    await user.click(await screen.findByRole("checkbox", { name: "Phân bổ TK 6422" }));
    await user.type(screen.getByLabelText("Tỷ lệ KD"), "50"); await user.type(screen.getByLabelText("Tỷ lệ KT"), "50");
    expect(screen.getAllByText("500.001").length).toBeGreaterThan(0);
    await user.click(screen.getByRole("button", { name: "Cất" }));
    await waitFor(() => expect(calls.some((c) => c.key === "POST /cost-allocations")).toBe(true));
    expect(calls.find((c) => c.key === "POST /cost-allocations")!.body).toMatchObject({ kind: "department", ratios: [{ dim: "d-kd", ratio: 5_000 }, { dim: "d-kt", ratio: 5_000 }] });
  });
  it("kết quả sau phân bổ mở được từ Tổng hợp và Báo cáo quản trị", async () => {
    const rep = { kind_label: "Phòng ban", rows: [{ dim: "d-kd", code: "KD", name: "Kinh doanh", revenue: 900, direct_cost: 100, allocated: 300, result: 500 }], total: {}, sheets: ["PB12"], warnings: ["Bảng PB12 cần tính lại."] };
    mockApi({ ...BASE, "GET /cost-allocations": [], "GET /cost-allocations/report": rep });
    renderApp(<GeneralModule tab="alloc" setTab={noop} go={noop} />);
    await userEvent.setup().click(await screen.findByRole("button", { name: "Kết quả sau phân bổ" }));
    expect(await screen.findByText("Kinh doanh")).toBeTruthy(); expect(screen.getByText("Bảng PB12 cần tính lại.")).toBeTruthy();
    cleanup();
    mockApi({ ...BASE, "GET /cost-allocations/report": rep });
    window.location.hash = "#/reports/mgmt?view=alloc";
    renderApp(<ReportsModule tab="mgmt" setTab={noop} go={noop} />);
    expect(await screen.findByText("Kinh doanh")).toBeTruthy();
    window.location.hash = "";
  });
});

describe("số so sánh và hồi tố", () => {
  const rows: CompRow[] = [
    { code: "01", name: "Doanh thu", level: 0, entry: true, amount: 0, parts: [] }, { code: "02", name: "Giảm trừ", level: 0, entry: true, amount: 0, parts: [] },
    { code: "10", name: "Doanh thu thuần", level: 0, entry: false, amount: 0, parts: [{ code: "01", sign: 1 }, { code: "02", sign: -1 }] },
    { code: "11", name: "Giá vốn", level: 0, entry: true, amount: 0, parts: [] }, { code: "20", name: "Lợi nhuận gộp", level: 0, entry: false, amount: 0, parts: [{ code: "10", sign: 1 }, { code: "11", sign: -1 }] },
  ];
  it("cộng chỉ tiêu qua nhiều tầng", () => expect(compTotals(rows, { "01": 1_000, "02": 50, "11": 600 })).toMatchObject({ "10": 950, "20": 350 }));
  it("nhập, xem tổng, cất đúng số", async () => {
    const y = new Date().getFullYear();
    const form = (over: object) => ({ statement: "B02", from: `${y - 1}-01-01`, to: `${y - 1}-12-31`, note: "", saved: false, books_start: `${y}-01-01`, rows, ...over });
    const calls = mockApi({ ...BASE, "GET /comparatives": [], "GET /comparatives/B02": form({}), "PUT /comparatives": form({}) });
    renderApp(<GeneralModule tab="compare" setTab={noop} go={noop} />);
    const user = userEvent.setup();
    await user.type(await screen.findByLabelText("Số 01"), "1000"); await user.type(screen.getByLabelText("Số 11"), "600");
    expect(screen.getByLabelText("Tổng 20").textContent).toBe("400");
    await user.click(screen.getByRole("button", { name: "Cất" }));
    await waitFor(() => expect(calls.find((c) => c.key === "PUT /comparatives")?.body).toEqual({ statement: "B02", from: `${y - 1}-01-01`, to: `${y - 1}-12-31`, note: "", figures: [{ code: "01", amount: 1000 }, { code: "11", amount: 600 }] }));
  });
  it("kỳ đã có sổ trên VAB thì không cho nhập", async () => {
    mockApi({ ...BASE, "GET /comparatives": [], "GET /comparatives/B02": { statement: "B02", from: "", to: "", note: "", saved: false, books_start: "2020-01-01", rows } });
    renderApp(<GeneralModule tab="compare" setTab={noop} go={noop} />);
    expect(await screen.findByText(/báo cáo tự lấy số từ sổ/)).toBeTruthy();
    expect((screen.getByRole("button", { name: "Cất" }) as HTMLButtonElement).disabled).toBe(true);
  });
  it("hồi tố: TK kết quả ghi qua 4211, bắt lỗi nhập", () => {
    expect(postedAccount("6422")).toBe("4211"); expect(postedAccount("3311")).toBe("3311");
    const f: RetroForm = { code: "HT1", posting: "2027-01-01", error: "2026-12-31", description: "Sót chi phí", lines: [{ k: "1", debit: "6422", credit: "3311", debitObj: "", creditObj: "o-ncc1", amount: 100, memo: "" }] };
    expect(buildRetro(f).body).toEqual({ code: "HT1", posting_date: "2027-01-01", error_date: "2026-12-31", description: "Sót chi phí", lines: [{ debit_code: "6422", credit_code: "3311", debit_object: null, credit_object: "o-ncc1", amount: 100, memo: "Sót chi phí" }] });
    expect(buildRetro({ ...f, error: "2027-02-01" }).error).toMatch(/năm trước/);
    expect(buildRetro({ ...f, description: "" }).error).toMatch(/thuyết minh/);
  });
  it("danh sách hồi tố kèm bảng số đã báo cáo, số trình bày lại", async () => {
    mockApi({ ...BASE, "GET /comparatives": [], "GET /comparatives/B02": { rows: [], books_start: "2027-01-01", note: "" }, "GET /retro-adjustments": [{ id: 1, code: "HT1", posting_date: "2027-01-01", error_date: "2026-12-31", description: "Sót chi phí thuê kho", voucher_id: "v1", voucher_no: "PKT001", retained_effect: -100, lines: [] }],
      "GET /reports/restatement": { from: "", to: "", items: [{ code: "HT1", description: "Sót chi phí thuê kho", error_date: "2026-12-31", posting_date: "2027-01-01" }], statements: [{ code: "B02", name: "Báo cáo kết quả", column: "Kỳ trước", rows: [{ code: "26", name: "Chi phí quản lý", reported: 700, adjustment: 100, restated: 800 }] }] } });
    renderApp(<GeneralModule tab="compare" setTab={noop} go={noop} />);
    if (ON_MODERN) await userEvent.setup().selectOptions(await screen.findByLabelText("Việc với số so sánh"), "retro");
    else await userEvent.setup().click(await screen.findByRole("button", { name: "Điều chỉnh hồi tố" }));
    expect(await screen.findByText("Sót chi phí thuê kho")).toBeTruthy(); expect(await screen.findByText("800")).toBeTruthy();
  });
});

describe("hóa đơn trên chứng từ định kỳ", () => {
  const f: RecForm = { code: "THUE", name: "Thuê nhà", type: "PKT", day: "5", start: "2026-01", end: "", memo: "Thuê nhà", active: true, objectId: "o-ncc1", currency: null, lines: [{ k: "1", debit: "6422", credit: "3311", amount: 20_000_000, memo: "", creditObj: "o-ncc1", dims: { department: "d-kd", project: null } }], invoice: { ...blankRecInvoice(), party_name: "Công ty Bình Minh", party_tax_code: "0202", series: "C26TBM" } };
  it("giữ đối tượng, phòng ban và hóa đơn khi cất mẫu", () => {
    expect(buildRecurring(f).body).toMatchObject({ object_id: "o-ncc1", invoice: { vat_code: "10", series: "C26TBM", party_name: "Công ty Bình Minh" }, lines: [{ credit_object: "o-ncc1", debit_object: null, dims: { department: "d-kd" } }] });
    expect(buildRecurring({ ...f, invoice: { ...f.invoice!, party_name: " " } }).error).toMatch(/hóa đơn/);
    expect(buildRecurring({ ...f, invoice: null }).body).toMatchObject({ invoice: null });
  });
  it("chỉ gửi số khác mẫu", () => {
    const m = { number: " 88 ", date: "2026-12-05", series: "C26TBM", amount: 100, vat: 10, vatTyped: false };
    expect(monthInvoiceBody(m, 100)).toEqual({ number: "88", date: "2026-12-05", series: "C26TBM", amount: null, vat_amount: null });
    expect(monthInvoiceBody({ ...m, amount: 120, vatTyped: true, vat: 11 }, 100)).toMatchObject({ amount: 120, vat_amount: 11 });
    expect(monthInvoiceBody({ ...m, number: "" }, 100)).toBeNull();
  });
  it("lập với hóa đơn của tháng, thêm hóa đơn về muộn, hiện lỗi từng mẫu", async () => {
    const view = { id: 1, code: "THUE", name: "Thuê nhà", voucher_type: "PKT", day_of_month: 5, start_month: "2026-01", active: true, memo: "", object_label: "", total: 20_000_000, runs: 0, invoice: f.invoice, lines: [{ debit_account: "6422", credit_account: "3311", amount: 20_000_000, memo: "", debit_object_label: "", credit_object_label: "" }] };
    const due = { id: 1, code: "THUE", name: "Thuê nhà", voucher_type: "PKT", date: "2026-12-05", state: "pending", total: 20_000_000, vat: 2_000_000, invoice_state: "needed" };
    const late = { ...due, id: 2, code: "DIEN", state: "done", invoice_state: "missing", voucher_no: "PKT044", voucher_id: "v44" };
    const calls = mockApi({ ...BASE, "GET /recurring": [view, { ...view, id: 2, code: "DIEN" }], "GET /recurring/due": [due, late], "POST /recurring/2/invoice": {}, "POST /recurring/run": { created: 0, skipped: 0, failed: 1, items: [{ code: "THUE", status: "error", message: "trùng hóa đơn" }] } });
    renderApp(<><GeneralModule tab="recurring" setTab={noop} go={noop} /><AskHost /></>);
    const user = userEvent.setup();
    expect(await screen.findByText("Đã lập, thiếu hóa đơn")).toBeTruthy();
    await waitFor(() => expect((screen.getByLabelText("Ký hiệu hóa đơn THUE") as HTMLInputElement).value).toBe("C26TBM"));
    await user.type(screen.getByLabelText("Số hóa đơn THUE"), "88");
    await user.click(screen.getByRole("button", { name: "Lập chứng từ đã chọn" }));
    await user.click(within(await screen.findByRole("alertdialog").catch(() => screen.findByRole("dialog"))).getByRole("button", { name: /^(Lập|Đồng ý)/ }));
    expect(await screen.findByText(/lỗi 1: THUE trùng hóa đơn/)).toBeTruthy();
    expect(calls.find((c) => c.key === "POST /recurring/run")!.body).toMatchObject({ ids: [1], without_invoice: false, invoices: [{ id: 1, invoice: { number: "88", date: "2026-12-05", amount: null } }] });
    expect((screen.getByLabelText("Số hóa đơn THUE") as HTMLInputElement).value).toBe("88");
    await user.type(screen.getByLabelText("Số hóa đơn DIEN"), "9");
    await user.click(screen.getByRole("button", { name: "Thêm vào PKT044" }));
    expect(await screen.findByText(/Đã thêm hóa đơn 9 vào chứng từ PKT044/)).toBeTruthy();
    expect(calls.find((c) => c.key === "POST /recurring/2/invoice")!.body).toMatchObject({ invoice: { number: "9" } });
  });
});
