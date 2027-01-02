import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it } from "vitest";
import { AskHost } from "../src/components/Ask";
import { DEFAULT_ACCOUNT_SLOTS, lineAccount, TradeForm } from "../src/components/TradeForm";
import { AccountPairsView, checkRule, EMPTY_RULE } from "../src/modules/AccountPairs";
import { buildAdjust } from "../src/modules/Adjust";
import { buildDispose, DisposeDialog, disposeDefault } from "../src/modules/AssetDispose";
import type { AssetView } from "../src/modules/Assets";
import { leafFor, NATURE_STOCK, stockAccountOf } from "../src/modules/CatalogMore";
import type { RunView } from "../src/modules/Payroll";
import { PostPayrollDialog } from "../src/modules/PayrollPost";
import { SettleByInvoice } from "../src/modules/Settle";
import { costItems } from "../src/modules/StockCosting";
import { buildAssembly, ProdCostScreen } from "../src/modules/Costing";
import { pairText, uniqueFindings, type PairFinding } from "../src/pairs";
import { CATALOG, find, mockApi, renderApp } from "./helpers";

afterEach(cleanup);
const acc = (code: string, name = code) => ({ id: "a" + code, code, name, active: true, parent: null, object_kind: null });
const ACCOUNTS = [...CATALOG["GET /accounts"], ...["141", "1331", "1332", "1531", "331", "5111", "632", "811", "6422", "6421", "622"].map((c) => acc(c))];
const LINE = { debit: "1561", debit_name: "Giá mua hàng hóa", debit_object: "", credit: "331", credit_name: "Phải trả người bán", credit_object: "NCC1 Công ty Bình Minh", amount: 500000, memo: "Mua hàng" };
const FIND: PairFinding = { rule_id: 1, kind: "stock_nature", mode: "warn", message: "Tài khoản kho không hợp tính chất.", voucher_id: "", voucher_no: "", date: "", doc_type: "purchase", item: "H1", debit: "1561", credit: "", amount: 500000, memo: "" };
const type = async (el: HTMLElement, v: string) => { const u = userEvent.setup(); await u.click(el); await u.clear(el); await u.type(el, v); await u.tab(); };
const saved = { voucher_id: "t1", voucher_no: "MH01", kind: "purchase", date: "2026-03-28", partner: "NCC1", invoice_no: "", net_amount: 500000, vat_amount: 0, gross_amount: 500000, settlement: "credit", settlement_account: "331", stock_moves: [], active: true, status: "posted" };

async function buying(preview: unknown) {
  const calls = mockApi({ ...CATALOG, "GET /accounts": ACCOUNTS, "PREVIEW POST /trade/purchases": preview, "POST /trade/purchases": saved, "GET /trade/documents/t1": saved });
  renderApp(<><TradeForm target={{ kind: "purchase" }} /><AskHost /></>);
  await waitFor(() => expect(find(calls, "GET /stock/items").length).toBeGreaterThan(0));
  await waitFor(() => expect(find(calls, "GET /accounts")).toHaveLength(1));
  await type(screen.getByLabelText("Nhà cung cấp"), "NCC1");
  await type(screen.getByLabelText("Dòng 1, Mã hàng"), "H1");
  fireEvent.change(screen.getByLabelText("Hình thức hóa đơn"), { target: { value: "later" } });
  fireEvent.change(screen.getByLabelText("Số lượng dòng 1"), { target: { value: "5" } });
  fireEvent.change(screen.getByLabelText("Thành tiền dòng 1"), { target: { value: "500000" } });
  return calls;
}

describe("Chứng từ mua: thẻ Hạch toán", () => {
  it("đổi TK kho của dòng, thấy bút toán sẽ ghi, gửi đúng TK đã chọn", async () => {
    const calls = await buying({ lines: [LINE], later: [], findings: [] });
    fireEvent.click(screen.getByText("Hạch toán"));
    await type(screen.getByLabelText("Dòng 1, TK kho"), "1531");
    const panel = screen.getByLabelText("Bút toán sẽ ghi");
    await waitFor(() => expect(panel.textContent).toContain("Phải trả người bán"), { timeout: 3000 });
    expect(find(calls, "PREVIEW POST /trade/purchases").at(-1)!.body.lines[0].stock_account).toBe("1531");
    expect(find(calls, "POST /trade/purchases")).toHaveLength(0);
    await userEvent.setup().click(screen.getByRole("button", { name: "Cất và ghi sổ" }));
    await waitFor(() => expect(find(calls, "POST /trade/purchases")).toHaveLength(1));
    expect(find(calls, "POST /trade/purchases")[0].body.lines[0]).toMatchObject({ item: "H1", stock_account: "1531", account: null });
  });
  it("quy tắc mức Cảnh báo tại ô: không hỏi, tô ô TK kho và vẫn ghi", async () => {
    const calls = await buying({ lines: [LINE], later: [], findings: [FIND, FIND] });
    fireEvent.click(screen.getByText("Hạch toán"));
    const cell = screen.getByLabelText("Dòng 1, TK kho");
    await waitFor(() => expect(cell.closest(".picker")?.className).toContain("warn"));
    expect(cell.getAttribute("title")).toContain("Tài khoản kho không hợp tính chất.");
    await userEvent.setup().click(screen.getByRole("button", { name: "Cất và ghi sổ" }));
    await waitFor(() => expect(find(calls, "POST /trade/purchases")).toHaveLength(1));
    expect(screen.queryByRole("alertdialog")).toBeNull();
  });
  it("quy tắc mức Hỏi lại khi ghi: Thôi thì không ghi, Vẫn ghi sổ thì ghi", async () => {
    const ASK = { ...FIND, mode: "ask" as const };
    const calls = await buying({ lines: [LINE], later: [], findings: [ASK, ASK] });
    await userEvent.setup().click(screen.getByRole("button", { name: "Cất và ghi sổ" }));
    let box = await screen.findByRole("alertdialog");
    expect(box.textContent).toContain("Nợ 1561 (H1) 1.000.000: Tài khoản kho không hợp tính chất.");
    await userEvent.setup().click(within(box).getByRole("button", { name: "Thôi" }));
    expect(find(calls, "POST /trade/purchases")).toHaveLength(0);
    await waitFor(() => expect((screen.getByRole("button", { name: "Cất và ghi sổ" }) as HTMLButtonElement).disabled).toBe(false));
    await userEvent.setup().click(screen.getByRole("button", { name: "Cất và ghi sổ" }));
    box = await screen.findByRole("alertdialog");
    await userEvent.setup().click(within(box).getByRole("button", { name: "Vẫn ghi sổ" }));
    await waitFor(() => expect(find(calls, "POST /trade/purchases")).toHaveLength(1));
  });
  it("TK công nợ khác 331 thì chọn được đối tượng riêng", async () => {
    const calls = await buying({ lines: [], later: [], findings: [] });
    await type(screen.getByLabelText("TK công nợ"), "141");
    await type(screen.getByLabelText("Đối tượng công nợ"), "KH1");
    await userEvent.setup().click(screen.getByRole("button", { name: "Cất và ghi sổ" }));
    await waitFor(() => expect(find(calls, "POST /trade/purchases")).toHaveLength(1));
    expect(find(calls, "POST /trade/purchases")[0].body).toMatchObject({ settlement: "credit", settlement_account: "141", settlement_object: "KH1" });
  });
});

describe("Ghi giảm tài sản, công cụ dụng cụ", () => {
  const tool = { id: 7, code: "CC1", name: "Máy tính bảng", kind: "prepaid", expense_account: "6422", remaining: 3000000 } as AssetView;
  it("TK mặc định: 811 với tài sản, TK chi phí của thẻ với công cụ", () => {
    expect(disposeDefault({ kind: "fixed", expense_account: "6422" })).toBe("811");
    expect(disposeDefault(tool)).toBe("6422");
    expect(buildDispose({ date: "2026-03-31", reason: " ", account: "" })).toBe("Nhập lý do ghi giảm.");
  });
  it("chọn ngày, TK rồi gửi; câu nhắc nêu đúng TK của công cụ", async () => {
    const calls = mockApi({ ...CATALOG, "GET /accounts": ACCOUNTS, "POST /assets/7/dispose": {} });
    let done = false;
    renderApp(<DisposeDialog asset={tool} onClose={() => {}} onDone={() => { done = true; }} />);
    await waitFor(() => expect(find(calls, "GET /accounts")).toHaveLength(1));
    expect(screen.getByRole("dialog").textContent).toContain("ghi vào 6422, tài khoản chi phí khai trên thẻ");
    fireEvent.change(screen.getByLabelText("Lý do ghi giảm"), { target: { value: "Hỏng" } });
    await type(screen.getByLabelText("TK nhận giá trị còn lại"), "811");
    await userEvent.setup().click(screen.getByRole("button", { name: "Ghi giảm" }));
    await waitFor(() => expect(done).toBe(true));
    expect(find(calls, "POST /assets/7/dispose")[0].body).toMatchObject({ reason: "Hỏng", loss_account: "811" });
  });
});

it("Ghi sổ lương: đổi TK chi phí của nhóm có trong bảng cho riêng lần này", async () => {
  const run = { id: 3, month: "2026-03", lines: [{ group: "selling" }], totals: {} } as unknown as RunView;
  const calls = mockApi({ ...CATALOG, "GET /accounts": ACCOUNTS, "GET /payroll/setting": { acct_selling: "6421", acct_admin: "6422" }, "POST /payroll/runs/3/post": run });
  renderApp(<PostPayrollDialog run={run} onClose={() => {}} onDone={() => {}} />);
  await waitFor(() => expect(find(calls, "GET /accounts")).toHaveLength(1));
  expect(screen.queryByLabelText("TK chi phí: quản lý doanh nghiệp")).toBeNull();
  await type(screen.getByLabelText("TK chi phí: bán hàng"), "6422");
  await userEvent.setup().click(screen.getByRole("button", { name: "Ghi sổ lương" }));
  await waitFor(() => expect(find(calls, "POST /payroll/runs/3/post")).toHaveLength(1));
  expect(find(calls, "POST /payroll/runs/3/post")[0].body).toMatchObject({ acct_selling: "6422", acct_admin: "" });
});

describe("Quy tắc cặp tài khoản", () => {
  const rule = { id: 1, kind: "stock_nature", doc_type: "", debit: "", credit: "", mode: "warn", message: "Kiểm tra lại.", builtin: true, updated_by: "", updated_at: "" };
  it("đổi mức gửi PUT, dò theo kỳ, quy tắc có sẵn không có nút Xóa", async () => {
    const calls = mockApi({ ...CATALOG, "GET /account-pairs/rules": [rule], "PUT /account-pairs/rules/1": rule, "GET /account-pairs/scan": [{ ...FIND, voucher_id: "v1", voucher_no: "MH01", date: "2026-03-05" }] });
    renderApp(<AccountPairsView />);
    const sel = await screen.findByLabelText(/^Mức của quy tắc/);
    fireEvent.change(sel, { target: { value: "block" } });
    await waitFor(() => expect(find(calls, "PUT /account-pairs/rules/1")[0]?.body).toMatchObject({ mode: "block", message: "Kiểm tra lại." }));
    expect(screen.queryByRole("button", { name: "Xóa" })).toBeNull();
    await userEvent.setup().click(screen.getByRole("button", { name: "Dò cặp tài khoản" }));
    expect((await screen.findByText("MH01")).textContent).toBe("MH01");
  });
  it("kiểm quy tắc trước khi gửi", () => {
    expect(checkRule(EMPTY_RULE)).toContain("Nhập đầu số");
    expect(checkRule({ ...EMPTY_RULE, debit: "64a" })).toContain("chỉ gồm chữ số");
    expect(checkRule({ ...EMPTY_RULE, debit: "642, 641" })).toContain("lời báo");
    expect(checkRule({ ...EMPTY_RULE, debit: "642", mode: "allow" })).toBe("");
  });
});

describe("Tài khoản mặc định", () => {
  const leaf = [{ code: "152" }, { code: "1531" }, { code: "1532" }, { code: "155" }, { code: "156" }];
  it("mặt hàng mới lấy TK kho theo tính chất; nhiều TK con thì để trống", () => {
    expect(stockAccountOf("goods", leaf)).toBe("156");
    expect(stockAccountOf("material", leaf)).toBe("152");
    expect(stockAccountOf("finished", leaf)).toBe("155");
    expect(stockAccountOf("tool", leaf)).toBe("");
    expect(leafFor("632", [{ code: "6321" }])).toBe("6321");
    expect(Object.keys(NATURE_STOCK)).toEqual(["goods", "material", "tool", "finished"]);
  });
  it("dịch vụ có ô riêng, bỏ trống thì theo TK bán hàng; đủ các vế công nợ, tiền", () => {
    const d = { sale_revenue: "5111", sale_service: "5113" }, ok = () => true;
    expect(lineAccount("", false, false, false, d, ok)).toBe("5113");
    expect(lineAccount("", false, false, true, d, ok)).toBe("5111");
    expect(lineAccount("", false, false, false, { sale_revenue: "5111" }, ok)).toBe("5111");
    expect(DEFAULT_ACCOUNT_SLOTS.map((s) => s.key)).toEqual(expect.arrayContaining(["receivable", "payable", "cash", "bank", "sale_return", "sale_discount"]));
  });
});

it("Trả lại hàng bán gửi TK kho, TK giá vốn, TK thanh toán đã chọn", () => {
  const f = { kind: "sale_return", date: "2026-03-10", partner: "KH1", origNo: "", origSeries: "", origDate: "", settlement: "cash", settleAcc: "1111", memo: "" };
  const b = buildAdjust("sale", f, [{ k: "1", desc: "Trả", amount: 100, vat: "10", account: "", item: "H1", wh: "K1", qty: "1", stockAcc: "1531", cogsAcc: "632" }]);
  expect(b).toMatchObject({ settlement_account: "1111", lines: [{ stock_account: "1531", cogs_account: "632" }] });
});

it("gộp cảnh báo trùng, ghép cặp, cộng TK của phiếu chờ tính giá", () => {
  expect(uniqueFindings([FIND, FIND, { ...FIND, item: "H2" }]).map((f) => f.amount)).toEqual([1000000, 500000]);
  expect(pairText("642", "")).toBe("Nợ 642");
  const l = (debit_account: string) => ({ move_id: 1, doc_no: "", date: "", item: "H1", item_name: "", unit: "", warehouse: "K1", qty: "1", cost: 10, debit_account, credit_account: "156", transfer: false });
  expect(costItems([l("632"), l("6422"), l("632")])[0]).toMatchObject({ debit: "632, 6422", credit: "156", cost: 30 });
});

describe("Giá thành, mua hàng: chọn tài khoản", () => {
  it("giá thành sản xuất gửi TK dở dang, TK thành phẩm đã chọn khi tính thử", async () => {
    const calls = mockApi({ ...CATALOG, "GET /accounts": [...ACCOUNTS, acc("1541"), acc("1551")], "GET /prodcost/runs": [], "POST /prodcost/preview": { wip_balance: 0, pool: 900000, total_cost: 900000, finished: 900000, wip_close: 0, lines: [], outputs: [] }, "PREVIEW POST /prodcost/runs": { lines: [{ ...LINE, debit: "1551", credit: "1541", debit_name: "Thành phẩm" }], later: [], findings: [] } });
    renderApp(<ProdCostScreen />);
    await waitFor(() => expect(find(calls, "GET /accounts")).toHaveLength(1));
    await type(screen.getByLabelText("TK dở dang"), "1541");
    await type(screen.getByLabelText("TK nhận giá thành"), "1551");
    await type(screen.getByPlaceholderText("Chọn thành phẩm"), "H1");
    fireEvent.change(screen.getByPlaceholderText("Chọn thành phẩm").closest("tr")!.querySelector("input.num")!, { target: { value: "8" } });
    await userEvent.setup().click(screen.getByRole("button", { name: "Tính thử" }));
    await waitFor(() => expect(find(calls, "POST /prodcost/preview")).toHaveLength(1));
    expect(find(calls, "POST /prodcost/preview")[0].body).toMatchObject({ acct_wip: "1541", acct_finished: "1551", outputs: [{ code: "H1" }] });
    await waitFor(() => expect(screen.getByLabelText("Bút toán sẽ ghi").textContent).toContain("1551"), { timeout: 3000 });
    expect(find(calls, "POST /prodcost/runs")).toHaveLength(0);
  });
  it("lắp ráp gửi TK trung gian", () => {
    const row = { k: "1", item: "H1", warehouse: "K1", qty: "1", weight: "100" };
    expect(buildAssembly("assemble", "2026-03-01", "", [row], [row], 0, "", "1541").body).toMatchObject({ transit_account: "1541" });
    expect(buildAssembly("assemble", "2026-03-01", "", [row], [row], 0, "").body).toMatchObject({ transit_account: null });
  });
});

it("Thu tiền theo hóa đơn: hai quỹ, hai TK 131 thì lấy TK đầu tiên, cảnh báo tại ô và đổi được", async () => {
  const doc = { voucher_id: "a", voucher_no: "BH01", kind: "sale", date: "2026-01-05", partner: "KH1", invoice_no: "00001", net_amount: 500, vat_amount: 0, gross_amount: 500, settlement: "credit", active: true };
  const open = { raises: [{ doc_ref: "v:a", voucher_no: "BH01", date: "2026-01-05", invoice_no: "00001", amount: 500, open: 500 }], settles: [] };
  const calls = mockApi({
    ...CATALOG, "GET /accounts": [acc("1111"), acc("1113", "Quỹ chi nhánh"), acc("1311"), acc("1312"), acc("5111")],
    "GET /partners/open-docs": open, "GET /reports/partner-balances": { rows: [{ object_code: "KH1", closing_debit: 500, closing_credit: 0 }] }, "GET /trade/documents": [doc],
    "POST /partners/settlements": { voucher: { voucher_no: "PT01" }, allowed_actions: [], warnings: [], offsets: [] },
  });
  renderApp(<SettleByInvoice side="sale" />);
  await waitFor(() => expect(find(calls, "GET /accounts")).toHaveLength(1));
  await type(screen.getByPlaceholderText("Gõ mã hoặc tên"), "KH1");
  const cash = screen.getByLabelText("TK tiền") as HTMLInputElement;
  expect(cash.value).toBe("1111");
  expect(cash.getAttribute("title")).toContain("Có 2 tài khoản chi tiết, đang lấy 1111");
  expect(screen.getByLabelText("TK công nợ").closest(".picker")?.className).toContain("warn");
  await type(screen.getByLabelText("TK công nợ"), "1312");
  await type(screen.getByLabelText("TK tiền"), "1113");
  expect(screen.getByLabelText("TK tiền").closest(".picker")?.className).not.toContain("warn");
  await userEvent.setup().click(await screen.findByLabelText("Chọn BH01"));
  await userEvent.setup().click(screen.getByRole("button", { name: /^Thu tiền 500/ }));
  await waitFor(() => expect(find(calls, "POST /partners/settlements")).toHaveLength(1));
  expect(find(calls, "POST /vouchers/save-and-post")).toHaveLength(0);
  const sent = find(calls, "POST /partners/settlements")[0].body;
  expect(sent).toMatchObject({ account: "1312", object_code: "KH1", pairs: [{ raise_ref: "v:a", amount: 500 }] });
  expect(sent.voucher.lines[0]).toMatchObject({ debit_code: "1113", credit_code: "1312", amount: 500 });
});
