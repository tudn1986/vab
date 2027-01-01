import { cleanup, fireEvent, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { readFileSync } from "node:fs";
import { afterEach, describe, expect, it } from "vitest";
import { vatInPick } from "../src/accpick";
import { ACC_MODES, cellWarn, classWarn, missWarn, modesOf, waitWarn } from "../src/accwarn";
import { cutText } from "../src/celltip";
import { AskHost } from "../src/components/Ask";
import { TradeForm } from "../src/components/TradeForm";
import { VoucherForm } from "../src/components/VoucherForm";
import { AccountPairsView } from "../src/modules/AccountPairs";
import { popStyle } from "../src/pop";
import type { PairFinding } from "../src/pairs";
import { CATALOG, find, mockApi, renderApp, formErr } from "./helpers";

afterEach(cleanup);
const acc = (code: string, name = code) => ({ id: "a" + code, code, name, active: true, parent: null, object_kind: null });
const ACCOUNTS = [...CATALOG["GET /accounts"], ...["1381", "3381", "1331", "6427", "6422"].map((c) => acc(c))];
const F = (p: Partial<PairFinding>): PairFinding => ({ rule_id: 5, kind: "account_class", mode: "warn", message: "Dòng 1: ít dùng.", voucher_id: "", voucher_no: "", date: "", doc_type: "", item: "", debit: "", credit: "", amount: 0, memo: "", ...p });
const rule = (kind: string, mode: string) => ({ id: kind === "account_missing" ? 5 : 6, kind, doc_type: "", debit: "", credit: "", mode, message: "Xem lại tài khoản.", builtin: true, updated_by: "", updated_at: "" });
const type = async (el: HTMLElement, v: string) => { const u = userEvent.setup(); await u.click(el); await u.clear(el); await u.type(el, v); await u.tab(); };
const warned = (el: HTMLElement) => !!el.closest(".picker")?.classList.contains("warn");

describe("mức cảnh báo", () => {
  it("bỏ trống mặc định là chặn và cho xác nhận, tài khoản lạ mặc định chỉ cảnh báo; đọc mức và TK chờ xử lý đã khai", () => {
    expect(modesOf(null, "")).toEqual(ACC_MODES);
    expect(modesOf([{ kind: "account_missing", mode: "block", doc_type: "" }], '{"pending_debit":"1388"}')).toMatchObject({ missing: "block", klass: "warn", debit: "1388", credit: "3381" });
    expect(modesOf([], "hỏng")).toEqual(ACC_MODES);
    for (const old of ["allow", "warn", "ask"] as const) expect(modesOf([{ kind: "account_missing", mode: old, doc_type: "" }], "").missing).toBe("ask");
  });
  it("lời nhắc theo mức", () => {
    expect(missWarn(ACC_MODES, "debit", "TK chi phí")).toContain("phải xác nhận để dòng tạm vào TK 1381");
    expect(missWarn({ ...ACC_MODES, missing: "block" }, "debit", "TK chi phí")).toContain("chưa ghi sổ được");
    expect(classWarn(ACC_MODES, "331")).toContain("ít dùng");
    expect(classWarn(ACC_MODES, "6427")).toBe("");
    expect(waitWarn(ACC_MODES, "3381")).toContain("chờ xử lý");
  });
  it("lời nhắc của lõi vào đúng dòng, đúng ô", () => {
    const fs = [F({ line: 2, field: "debit", debit: "331", message: "Dòng 2: tK 331 ít dùng." }), F({ field: "", debit: "1561", item: "H1", message: "Kho không hợp." })];
    expect(cellWarn(fs, 2, ["debit"], "331")).toBe("TK 331 ít dùng.");
    expect(cellWarn(fs, 1, ["debit"], "331")).toBe("");
    expect(cellWarn(fs, 2, ["credit"], "331")).toBe("");
    expect(cellWarn(fs, 3, ["stock"], "1561", "H1")).toBe("Kho không hợp.");
    expect(cellWarn(fs, 3, ["stock"], "1561", "H2")).toBe("");
  });
});

describe("mua dịch vụ bỏ trống TK chi phí", () => {
  const saved = { voucher_id: "t1", voucher_no: "PKT1", kind: "purchase", date: "2026-12-25", partner: "NCC1", invoice_no: "", net_amount: 500000, vat_amount: 0, gross_amount: 500000, settlement: "credit", settlement_account: "3311", stock_moves: [], active: true, status: "posted" };
  const open = async (mode: string) => {
    const calls = mockApi({ ...CATALOG, "GET /accounts": ACCOUNTS, "GET /account-pairs/rules": [rule("account_missing", mode)], "POST /trade/purchases": saved, "GET /trade/documents/t1": saved });
    renderApp(<><TradeForm target={{ kind: "purchase" }} /><AskHost /></>);
    await waitFor(() => expect(find(calls, "GET /account-pairs/rules").length).toBeGreaterThan(0));
    await waitFor(() => expect(find(calls, "GET /accounts")).toHaveLength(1));
    await type(screen.getByLabelText("Nhà cung cấp"), "NCC1");
    fireEvent.change(screen.getByLabelText("Hình thức hóa đơn"), { target: { value: "later" } });
    fireEvent.change(screen.getByLabelText("Thành tiền dòng 1"), { target: { value: "500000" } });
    await userEvent.setup().click(screen.getByRole("button", { name: "Cất và ghi sổ" }));
    return calls;
  };
  it("mức mặc định: gửi ô trống để lõi từ chối và hỏi, giao diện không tự điền TK chờ", async () => {
    const calls = await open("ask");
    await waitFor(() => expect(find(calls, "POST /trade/purchases")).toHaveLength(1));
    expect(find(calls, "POST /trade/purchases")[0].body.lines[0].account).toBeNull();
  });
  it("mức Chặn: không gửi lệnh ghi", async () => {
    const calls = await open("block");
    await waitFor(() => expect(formErr()).not.toBeNull());
    expect(find(calls, "POST /trade/purchases")).toHaveLength(0);
  });
});

describe("chứng từ có đủ hai ô Nợ, Có", () => {
  const open = async (mode: string, check: PairFinding[], answer: object = { __status: 500, code: "x", message_vi: "dừng ở đây" }) => {
    const calls = mockApi({ ...CATALOG, "GET /accounts": ACCOUNTS, "GET /account-pairs/rules": [rule("account_missing", mode)], "POST /account-pairs/check": check, "POST /vouchers/save-and-post": answer });
    renderApp(<><VoucherForm target={{ type: "PKT" }} /><AskHost /></>);
    await waitFor(() => expect(find(calls, "GET /accounts")).toHaveLength(1));
    await waitFor(() => expect(find(calls, "GET /account-pairs/rules").length).toBeGreaterThan(0));
    await type(screen.getByLabelText("Dòng 1, TK Nợ"), "6422");
    const money = screen.getByLabelText("Số tiền dòng 1");
    fireEvent.change(money, { target: { value: "1000" } });
    fireEvent.blur(money);
    return calls;
  };
  it("bỏ trống TK Có: tô ô, gửi null để lõi hỏi xác nhận", async () => {
    const calls = await open("ask", [F({ line: 1, field: "debit", debit: "6422", message: "Dòng 1: phiếu thường ghi khác." })]);
    expect(warned(screen.getByLabelText("Dòng 1, TK Có"))).toBe(true);
    expect(screen.getByLabelText("Dòng 1, TK Có").getAttribute("title")).toContain("TK 3381");
    await waitFor(() => expect(warned(screen.getByLabelText("Dòng 1, TK Nợ"))).toBe(true));
    expect(find(calls, "POST /account-pairs/check").pop()!.body).toMatchObject({ voucher_type: "PKT", lines: [{ debit: "6422", credit: "", amount: 1000 }] });
    await userEvent.setup().click(screen.getByRole("button", { name: "Cất và ghi sổ" }));
    await waitFor(() => expect(find(calls, "POST /vouchers/save-and-post")).toHaveLength(1));
    expect(find(calls, "POST /vouchers/save-and-post")[0].body.lines[0]).toMatchObject({ debit_code: "6422", credit_code: null });
  });
  it("lõi từ chối vì thiếu tài khoản: đồng ý mới gửi lại, không đồng ý thì thôi", async () => {
    const no = { __status: 422, code: "account_missing", message_vi: "Dòng 1 chưa chọn TK Có. Chọn tài khoản, hoặc xác nhận ghi tạm 1.000 vào TK 3381.", details: { can_confirm: true, lines: [{ line: 1, field: "credit", account: "3381", amount: 1000 }] } };
    const calls = await open("ask", [], no);
    const go = () => userEvent.setup().click(screen.getByRole("button", { name: "Cất và ghi sổ" }));
    await go();
    expect(await screen.findByText(/hoặc xác nhận ghi tạm 1.000 vào TK 3381/)).toBeTruthy();
    expect(find(calls, "POST /vouchers/save-and-post")).toHaveLength(1);
    await userEvent.setup().click(screen.getByRole("button", { name: "Ghi vào TK chờ" }));
    await waitFor(() => expect(find(calls, "POST /vouchers/save-and-post")).toHaveLength(2));
  });
  it("mức Chặn thì phải chọn đủ", async () => {
    const calls = await open("block", []);
    await userEvent.setup().click(screen.getByRole("button", { name: "Cất và ghi sổ" }));
    expect((await screen.findAllByText(/chưa chọn đủ TK Nợ và TK Có/)).length).toBeGreaterThan(0);
    expect(find(calls, "POST /vouchers/save-and-post")).toHaveLength(0);
  });
});

it("Cặp tài khoản: quy tắc bỏ trống tài khoản chỉ có hai mức, đổi được, không thêm mới; quy tắc khác đủ bốn mức", async () => {
  const calls = mockApi({ ...CATALOG, "GET /accounts": ACCOUNTS, "GET /account-pairs/rules": [rule("account_missing", "warn"), rule("account_class", "warn")], "PUT /account-pairs/rules/5": {} });
  renderApp(<AccountPairsView />);
  const sel = await screen.findByLabelText(/^Mức của quy tắc Bỏ trống tài khoản/);
  expect([...(sel as HTMLSelectElement).options].map((o) => o.text)).toEqual(["Chặn, cho xác nhận ngoại lệ", "Chặn"]);
  expect((sel as HTMLSelectElement).value).toBe("ask");
  const other = screen.getByLabelText(/^Mức của quy tắc Tài khoản ngoài nhóm/);
  expect([...(other as HTMLSelectElement).options].map((o) => o.text)).toEqual(["Cho phép", "Cảnh báo tại ô", "Hỏi lại khi ghi", "Chặn"]);
  fireEvent.change(sel, { target: { value: "block" } });
  await waitFor(() => expect(find(calls, "PUT /account-pairs/rules/5")[0].body.mode).toBe("block"));
  fireEvent.click(screen.getByRole("button", { name: "Thêm quy tắc" }));
  expect([...(screen.getByLabelText("Kiểm việc gì") as HTMLSelectElement).options].map((o) => o.value)).not.toContain("account_missing");
});

describe("chữ và danh sách không tràn khỏi ô", () => {
  const css = readFileSync("src/styles.css", "utf8");
  it("ô của bảng nhập cắt phần tràn, danh sách chọn đặt theo màn hình", () => {
    expect(css).not.toMatch(/\.grid\.edit td\s*\{[^}]*overflow:\s*visible/);
    expect(css).toMatch(/\.picklist\s*\{[^}]*position:\s*fixed/);
    expect(css).toMatch(/\.rowmenu-list\s*\{[^}]*position:\s*fixed/);
  });
  it("danh sách mở lên khi hết chỗ phía dưới và không ra ngoài mép", () => {
    const win = { w: 1000, h: 700 };
    expect(popStyle({ left: 100, right: 200, top: 100, bottom: 130 }, { width: 380, height: 280 }, win)).toMatchObject({ left: 100, top: 130, maxHeight: 280 });
    expect(popStyle({ left: 900, right: 990, top: 600, bottom: 630 }, { width: 380, height: 280 }, win)).toMatchObject({ left: 612, bottom: 100 });
    expect(popStyle({ left: 0, right: 50, top: 100, bottom: 130 }, { width: 380, height: 280 }, { w: 320, h: 700 }).left).toBe(8);
  });
  it("chú thích đủ chữ chỉ khi ô đang bị cắt", () => {
    const el = document.createElement("td");
    el.textContent = "Phí dịch vụ quản lý vận hành";
    Object.defineProperty(el, "clientWidth", { value: 50 });
    expect(cutText(el)).toBe("");
    Object.defineProperty(el, "scrollWidth", { value: 200 });
    expect(cutText(el)).toBe("Phí dịch vụ quản lý vận hành");
  });
});

describe("mua hàng: kho, TK Nợ, TK Có sửa ngay trên dòng", () => {
  const start = async (docType?: string) => {
    const calls = mockApi({ ...CATALOG, "GET /accounts": [...ACCOUNTS, acc("152"), acc("151")], "POST /trade/purchases": { __status: 500, code: "x", message_vi: "dừng" } });
    renderApp(<><TradeForm target={{ kind: "purchase", docType } as never} /><AskHost /></>);
    await waitFor(() => expect(find(calls, "GET /accounts")).toHaveLength(1));
    await waitFor(() => expect(find(calls, "GET /stock/items").length).toBeGreaterThan(0));
    await type(screen.getByLabelText("Nhà cung cấp"), "NCC1");
    fireEvent.change(screen.getByLabelText("Hình thức hóa đơn"), { target: { value: "later" } });
    return calls;
  };
  const sent = async (calls: Awaited<ReturnType<typeof start>>) => {
    await userEvent.setup().click(screen.getByRole("button", { name: "Cất và ghi sổ" }));
    await waitFor(() => expect(find(calls, "POST /trade/purchases")).toHaveLength(1));
    return find(calls, "POST /trade/purchases")[0].body;
  };
  it("chọn kho trước mã hàng, đổi TK kho và TK Có ở dòng", async () => {
    const calls = await start();
    await type(screen.getByLabelText("Dòng 1, Kho"), "K2");
    fireEvent.change(screen.getByLabelText("Thành tiền dòng 1"), { target: { value: "500000" } });
    await userEvent.setup().click(screen.getByRole("button", { name: "Cất và ghi sổ" }));
    expect((await screen.findAllByText(/đã chọn kho K2, chọn thêm mã hàng/)).length).toBeGreaterThan(0);
    await type(screen.getByLabelText("Dòng 1, Mã hàng"), "H1");
    fireEvent.change(screen.getByLabelText("Số lượng dòng 1"), { target: { value: "5" } });
    fireEvent.change(screen.getByLabelText("Thành tiền dòng 1"), { target: { value: "500000" } });
    expect((screen.getByLabelText("Dòng 1, TK Nợ") as HTMLInputElement).placeholder).toBe("1561");
    await type(screen.getByLabelText("Dòng 1, TK Nợ"), "152");
    await type(screen.getByLabelText("Dòng 1, TK Có"), "1111");
    const b = await sent(calls);
    expect(b).toMatchObject({ settlement: "cash", settlement_account: "1111", lines: [{ item: "H1", warehouse: "K2", mode: "stock", stock_account: "152" }] });
  });
  it("chọn 151 ở TK Nợ thì thành hàng đi đường, chọn lại TK kho thì về nhập kho", async () => {
    await start();
    await type(screen.getByLabelText("Dòng 1, Mã hàng"), "H1");
    await type(screen.getByLabelText("Dòng 1, TK Nợ"), "151");
    expect((screen.getByLabelText("Cách ghi dòng 1") as HTMLSelectElement).value).toBe("transit");
    await type(screen.getByLabelText("Dòng 1, TK Nợ"), "152");
    expect((screen.getByLabelText("Cách ghi dòng 1") as HTMLSelectElement).value).toBe("stock");
    expect((screen.getByLabelText("Dòng 1, TK Nợ") as HTMLInputElement).value).toBe("152");
  });
  it("mua dịch vụ: chọn kho thì hỏi đổi sang nhập kho", async () => {
    await start("service");
    await type(screen.getByLabelText("Dòng 1, Kho"), "K1");
    await userEvent.setup().click(await screen.findByRole("button", { name: "Đổi loại chứng từ" }));
    await waitFor(() => expect((screen.getByLabelText("Loại chứng từ") as HTMLSelectElement).value).toBe("domestic_stock"));
    expect((screen.getByLabelText("Dòng 1, Kho") as HTMLInputElement).value).toBe("K1");
  });
  it("mua dịch vụ: thôi thì giữ nguyên, ô kho không giữ mã đã gõ", async () => {
    await start("service");
    await type(screen.getByLabelText("Dòng 1, Kho"), "K1");
    await userEvent.setup().click(await screen.findByRole("button", { name: "Thôi" }));
    expect((screen.getByLabelText("Loại chứng từ") as HTMLSelectElement).value).toBe("service");
    await waitFor(() => expect((screen.getByLabelText("Dòng 1, Kho") as HTMLInputElement).value).toBe(""));
  });
});

describe("thuế đầu vào không được khấu trừ", () => {
  const ACC = [...ACCOUNTS, acc("1561"), acc("811")];
  const start = async () => {
    const calls = mockApi({ ...CATALOG, "GET /accounts": ACC, "GET /account-pairs/rules": [], "PREVIEW POST /trade/purchases": { findings: [], lines: [] }, "POST /trade/purchases": { __status: 500, code: "x", message_vi: "dừng ở đây" } });
    renderApp(<><TradeForm target={{ kind: "purchase" }} /><AskHost /></>);
    await waitFor(() => expect(find(calls, "GET /accounts")).toHaveLength(1));
    await type(screen.getByLabelText("Nhà cung cấp"), "NCC1");
    fireEvent.change(screen.getByPlaceholderText("C26TAA"), { target: { value: "C26TET" } });
    fireEvent.change(screen.getByPlaceholderText("0000123"), { target: { value: "1897" } });
    await type(screen.getByLabelText("Dòng 1, TK Nợ"), "6427");
    fireEvent.change(screen.getByLabelText("Thành tiền dòng 1"), { target: { value: "90000000" } });
    return calls;
  };
  const save = async (calls: Awaited<ReturnType<typeof start>>) => {
    await userEvent.setup().click(screen.getByRole("button", { name: "Cất và ghi sổ" }));
    await waitFor(() => expect(find(calls, "POST /trade/purchases")).toHaveLength(1));
    return find(calls, "POST /trade/purchases")[0].body.lines[0];
  };
  it("133 đứng đầu, TK chi phí chọn được, không có TK kho", () => {
    const items = vatInPick(ACC);
    expect(items[0].code).toBe("1331");
    expect(items.find((x) => x.code === "6427")?.hint).toBe("không khấu trừ");
    expect(items.some((x) => x.code === "1561")).toBe(false);
  });
  it("gõ 6427 vào ô TK thuế: gửi đúng TK, dấu Không KT hiện theo", async () => {
    const calls = await start();
    fireEvent.click(screen.getByText("Hạch toán", { selector: ".tab" }));
    await type(await screen.findByLabelText("Dòng 1, TK thuế đầu vào"), "6427");
    expect((screen.getByLabelText("Dòng 1, thuế không khấu trừ") as HTMLInputElement).checked).toBe(true);
    expect((screen.getByLabelText("Dòng 1, không khấu trừ thuế") as HTMLInputElement).checked).toBe(true);
    const l = await save(calls);
    expect([l.vat_account, l.non_deductible]).toEqual(["6427", null]);
  });
  it("cột Không KT đứng ngay sau TK Có; tích thì cộng thuế vào TK Nợ", async () => {
    const calls = await start();
    const box = screen.getByLabelText("Dòng 1, không khấu trừ thuế");
    expect(box.closest("td")!.previousElementSibling!.contains(screen.getByLabelText("Dòng 1, TK Có"))).toBe(true);
    fireEvent.click(box);
    const l = await save(calls);
    expect([l.vat_account, l.non_deductible]).toEqual([null, true]);
  });
});

describe("dòng Cộng của bảng Hàng tiền", () => {
  it("đủ số ô và số tiền thẳng cột với đầu bảng", async () => {
    const calls = mockApi({ ...CATALOG, "GET /accounts": ACCOUNTS, "GET /account-pairs/rules": [] });
    renderApp(<><TradeForm target={{ kind: "purchase" }} /><AskHost /></>);
    await waitFor(() => expect(find(calls, "GET /accounts")).toHaveLength(1));
    fireEvent.change(screen.getByLabelText("Thành tiền dòng 1"), { target: { value: "500000" } });
    const table = screen.getByLabelText("Thành tiền dòng 1").closest("table")!;
    const head = [...table.querySelectorAll("thead th")], foot = [...table.querySelectorAll("tfoot td")];
    expect(foot).toHaveLength(head.length);
    expect(foot[head.findIndex((h) => h.textContent === "Thành tiền")].textContent).toBe("500.000");
    expect(table.querySelectorAll("tbody tr")[0].children).toHaveLength(head.length);
  });
});
