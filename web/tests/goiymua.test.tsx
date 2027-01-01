import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { TradeForm } from "../src/components/TradeForm";
import { addLookup, heldRows } from "../src/gdtheld";
import { clearHeld, getHeld, heldEpoch, setHeld } from "../src/inboxheld";
import { InboxView } from "../src/modules/Inbox";
import type { InboxRow } from "../src/modules/Inbox";
import { InboxBatchDialog, planBatch } from "../src/modules/InboxBatch";
import { GdtSettingsDialog } from "../src/modules/gdtTools";
import { applyAnswer, checkConfig, diffOf, dropFills, fillCount, givenOf, oldPayload, readConfig, restoreOf, sameLines, sameSeller, seeAll, seeOne, toFetch, touchLine, type FormLine, type SugAnswer, type SugField, type SugLine } from "../src/suggest";
import type { TradeDraft } from "../src/types";
import { CATALOG, find, mockApi, renderApp } from "./helpers";

afterEach(cleanup);
beforeEach(() => { localStorage.clear(); clearHeld(); });

const opt = (value: string, x: Partial<SugField["options"][number]> = {}) => ({ value, name: "", basis: "same_name", count: 3, total: 3, last_date: "2026-11-05", why: "3 trên 3 phiếu cùng hàng, dịch vụ", evidence: [], hidden: 0, ...x });
const one = (field: string, value: string, prefill = true): SugField => ({ field, label: "thong_nhat", prefill, options: [opt(value)], note: "" });
const sl = (n: number, fields: SugField[], x: Partial<SugLine> = {}): SugLine => ({ line_no: n, group: n, fields, holds: [], notes: [], sources: ["3 phiếu cùng nhà cung cấp"], ...x });
const ans = (lines: SugLine[], x: Partial<SugAnswer> = {}): SugAnswer => ({ mode: "fill", months: 24, lines, doc_type: null, habits: [], vouchers: 3, related: [], maybe: [], portal: { invoices: 0, linked: 0, unbooked: 0, void: 0, lines: 0, paired: 0 }, ...x });
const fl = (n: number, x: Partial<FormLine> = {}): FormLine => ({ k: `k${n}`, item: "", desc: "Cước tháng 12", wh: "", qty: "1", price: 100, amount: 100, disc: 0, account: "", vat: "10", vatAmt: 10, dep: "", exp: "", prj: "", ctr: "", co: "", st: "", direct: false, transit: false, cu: "", cf: 1, sn: n,
  seller: { code: "", name: "Cước tháng 12", unit: "tháng", qty: "1", unit_price: "100", amount: 100, discount: 0, vat_code: "10", vat_amount: 10 }, ...x });

describe("điền sẵn và quyền của kế toán (phần tính)", () => {
  it("chỉ điền ô lõi cho phép; cần chọn, tham khảo để trống", () => {
    const [l] = applyAnswer([fl(1)], ans([sl(1, [one("account", "6427"), { ...one("department", "PB1", false), label: "can_chon" }, { ...one("expense_item", "KM", false), label: "tham_khao" }])]));
    expect(l).toMatchObject({ account: "6427", dep: "", exp: "", fill: { account: { value: "6427", state: "new" } } });
    expect(l).toMatchObject({ desc: "Cước tháng 12", qty: "1", price: 100, amount: 100, vat: "10", vatAmt: 10 });
  });
  it("ô kế toán gõ trước khi gợi ý tới thì giữ nguyên, kể cả khi gõ rồi xóa trống", () => {
    const b = fl(1); const t = touchLine(b, { ...b, account: "6421" }, { account: "6421" });
    expect(applyAnswer([t], ans([sl(1, [one("account", "6427")])]))[0]).toMatchObject({ account: "6421" });
    const c = touchLine(t, { ...t, account: "" }, { account: "" });
    expect(applyAnswer([c], ans([sl(1, [one("account", "6427")])]))[0].account).toBe("");
    expect(givenOf([t])).toEqual([{ line_no: 1, item: null, mode: null, account: "6421" }]);
  });
  it("sửa ô VAB điền thì thành đã sửa; chọn lại đúng giá trị cũ là đã xem", () => {
    const [l] = applyAnswer([fl(1)], ans([sl(1, [one("account", "6427")])]));
    const e = touchLine(l, { ...l, account: "6421" }, { account: "6421" });
    expect(e.fill?.account?.state).toBe("edited");
    expect(touchLine(l, { ...l, account: "6427" }, { account: "6427" }).fill?.account?.state).toBe("seen");
    expect(applyAnswer([e], ans([sl(1, [one("account", "6427")])]))[0].account).toBe("6421");
  });
  it("kế toán đổi mã hàng thì ô VAB điền chưa xem được tính lại, ô đã xem giữ", () => {
    const a1 = ans([sl(1, [one("account", "6427"), one("department", "PB1")])]);
    const [l] = applyAnswer([fl(1)], a1);
    const seen = seeOne([l], "k1", "department")[0];
    expect(applyAnswer([seen], ans([sl(1, [])]))[0]).toMatchObject({ account: "", dep: "PB1", fill: { department: { state: "seen" } } });
  });
  it("bỏ các ô VAB điền: chỉ còn ô kế toán gõ, và VAB không điền lại", () => {
    const a = ans([sl(1, [one("item", "H1"), one("warehouse", "K1"), one("department", "PB1")])]);
    const [l] = applyAnswer([fl(1)], a);
    expect(l).toMatchObject({ item: "H1", wh: "K1", dep: "PB1" });
    const e = touchLine(l, { ...l, dep: "PB2" }, { dep: "PB2" });
    const [d] = dropFills([e]);
    expect(d).toMatchObject({ item: "", wh: "", dep: "PB2" });
    expect(applyAnswer([d], a)[0]).toMatchObject({ item: "", wh: "", dep: "PB2" });
    expect(fillCount([l])).toEqual({ filled: 3, unseen: 3 });
    expect(fillCount(seeAll([l]))).toEqual({ filled: 3, unseen: 0 });
  });
  it("quy đổi đơn vị theo tên trên hóa đơn, không đổi số lượng của hóa đơn", () => {
    const [l] = applyAnswer([fl(1, { seller: { ...fl(1).seller!, unit: "thùng" } })], ans([sl(1, [one("item", "H1"), one("factor", "24"), one("warehouse", "K1")])]));
    expect(l).toMatchObject({ item: "H1", cu: "thùng", cf: 24, qty: "1", price: 100, amount: 100 });
  });
  it("áp cho dòng giống: chỉ dòng cùng nhóm, chỉ ô kế toán đã quyết, không đè dòng đã gõ", () => {
    const a = ans([sl(1, [], { group: 1 }), sl(2, [], { group: 1 }), sl(3, [], { group: 2 }), sl(4, [], { group: 1 })]);
    const t = touchLine(fl(1), { ...fl(1), account: "6427" }, { account: "6427" });
    const own = touchLine(fl(4), { ...fl(4), account: "1561" }, { account: "1561" });
    const r = sameLines([t, fl(2), fl(3), own], a, t);
    expect(r.map((x) => [x.line.sn, x.patch, x.fields])).toEqual([[2, { account: "6427" }, ["account"]]]);
  });
  it("khác hóa đơn được nêu tên và lấy lại đúng số", () => {
    const l = fl(1, { price: 99, amount: 99, vat: "8", vatAmt: null });
    expect(diffOf(l, (q) => q)).toEqual(["đơn giá", "thành tiền", "thuế suất"]);
    expect(diffOf({ ...l, ...restoreOf(l.seller!, (q) => q) }, (q) => q)).toEqual([]);
  });
});

describe("hóa đơn cũ trong trình duyệt", () => {
  const r = (n: number, x: Partial<InboxRow> = {}) => ({ id: n, direction: "purchase", source: "gdt", seller_tax_code: "0202", series: "C26TAA", number: String(n), issue_date: `2026-01-${String(n).padStart(2, "0")}`, invoice_status: "1", ...x }) as InboxRow;
  it("chỉ lấy cùng người bán, mới trước, bỏ hóa đơn đang lập; gửi hóa đơn đã có dòng hàng; tự lấy tối đa 12", () => {
    const all = [r(1), r(2, { detail: { a: 1 } }), r(3, { seller_tax_code: "9" }), r(4, { invoice_status: "6" }), r(5)];
    const p = sameSeller(all, r(5));
    expect(p.map((x) => x.number)).toEqual(["4", "2", "1"]);
    expect(oldPayload(p, (x) => ({ number: x.number }))).toEqual([{ number: "2" }]);
    expect(toFetch(p).map((x) => x.number)).toEqual(["1"]);
    expect(toFetch(Array.from({ length: 30 }, (_, i) => r(i + 1))).length).toBe(12);
    expect(sameSeller([r(1), r(1, { detail: {} })], r(9))[0].detail).toEqual({});
  });
  it("đăng xuất hoặc mở dữ liệu khác thì bỏ hóa đơn tra cứu của công ty trước", () => {
    addLookup([r(1)]);
    expect(heldRows().length).toBe(1);
    clearHeld();
    expect(heldRows()).toEqual([]);
    addLookup([r(2)]);
    expect(heldRows().map((x) => x.number)).toEqual(["2"]);
  });
  it("cấu hình đọc sai thì về mặc định, nhập ngoài khoảng thì báo", () => {
    expect(readConfig("[hỏng").mode).toBe("fill");
    expect(checkConfig({ ...readConfig(""), months: 0 })).toMatch(/1 đến 60/);
  });
});

const line = { description: "Bút bi xanh", seller_item_code: "BB", unit: "hộp", qty: "2", unit_price: "50000", amount: 100_000, vat_code: "10", vat_amount: 10_000, item: null, item_basis: "", warehouse: null, account: null };
const draft = (x: Partial<TradeDraft> = {}): TradeDraft => ({
  inbox_id: 0, kind: "purchase", source: "xml", date: "2026-03-05", partner: "NCC1", partner_name: "Bình Minh", partner_tax_code: "0202", seller_tax_code: "0202", form_no: "1", series: "C26TBM", number: "123", memo: "Mua hàng",
  lines: [line], total_net: 100_000, total_vat: 10_000, total_gross: 110_000, warnings: [], suggest: "fill", ...x,
});
const src = { id: 1, direction: "purchase", source: "xml", seller_tax_code: "0202", series: "C26TBM", number: "123", form_no: "1", issue_date: "2026-03-05", xml: "<a/>" } as unknown as InboxRow;
const SAVED = { "POST /trade/purchases": { voucher_id: "v1", voucher_no: "MH1" }, "GET /trade/documents/v1": { voucher_id: "v1", voucher_no: "MH1", kind: "purchase", date: "2026-03-05", partner: "NCC1", settlement: "credit", stock_moves: [], active: true }, "GET /vouchers/v1": null };
const CAT = { ...CATALOG, "GET /accounts": [...CATALOG["GET /accounts"], { id: "x1", code: "6427", name: "Chi phí dịch vụ mua ngoài", active: true, parent: null, object_kind: null }, { id: "x2", code: "6421", name: "Chi phí nhân viên", active: true, parent: null, object_kind: null }],
  "GET /catalog/ext/item": [{ key: "H1", data: { purchase_price: "77777", vat_rate: "8" } }] };
const STOCK = ans([sl(1, [one("item", "H1"), one("mode", "stock"), one("warehouse", "K1"), { ...one("department", "PB1", false), label: "can_chon", options: [opt("PB1"), opt("PB2")] }])], { doc_type: one("doc_type", "domestic_stock") });
const LATE = ans([sl(1, [one("account", "6427"), { ...one("mode", "none", false) }, { ...one("department", "PB1", false), label: "can_chon", options: [opt("PB1", { count: 2, total: 3 }), opt("PB2", { count: 1, total: 3 })] }])]);
const val = (label: string) => (screen.getByLabelText(label) as HTMLInputElement).value;
const save = () => userEvent.setup().click(screen.getByRole("button", { name: "Cất và ghi sổ" }));

describe("phiếu mua mở từ hóa đơn", () => {
  it("điền ô Thống nhất kèm nền xanh, ô khác để trống; cất được ngay, không hỏi thêm; gửi dấu chưa xem và giá trị gốc", async () => {
    const calls = mockApi({ ...CAT, ...SAVED, "POST /gdt/suggest": STOCK });
    renderApp(<TradeForm target={{ kind: "purchase", draft: draft(), source: src }} />);
    await waitFor(() => expect(val("Dòng 1, Mã hàng")).toBe("H1"));
    expect(val("Dòng 1, Kho")).toBe("K1");
    expect(screen.getByLabelText("Dòng 1, Mã hàng").closest("td")!.className).toBe("vabfill");
    expect(screen.getAllByText("VAB điền 2 ô, chưa xem 2").length).toBeGreaterThan(0);
    expect(screen.getByRole("button", { name: /Dòng 1, Bộ phận: cần chọn/ })).toBeTruthy();
    expect(screen.getByText(/Khớp hóa đơn/)).toBeTruthy();
    const row = document.querySelector<HTMLTableRowElement>("tr.sugtr")!;
    expect(row.closest("table")!.querySelectorAll("thead tr:last-child th").length).toBe(1 + row.cells[1].colSpan);
    await save();
    await waitFor(() => expect(find(calls, "POST /trade/purchases").length).toBe(1));
    expect(screen.queryByRole("dialog")).toBeNull();
    const l = find(calls, "POST /trade/purchases")[0].body.lines[0];
    expect(l).toMatchObject({ item: "H1", warehouse: "K1", qty: "2", unit_price: "50000", amount: 100_000, vat_code: "10", description: "Bút bi xanh", seller: { code: "BB", name: "Bút bi xanh", unit: "hộp", amount: 100_000 } });
    expect(l.dims.department).toBeNull();
    expect(l.filled).toEqual(expect.arrayContaining([{ field: "item", value: "H1", state: "new" }, { field: "warehouse", value: "K1", state: "new" }]));
    expect(find(calls, "POST /gdt/item-map").length).toBe(0);
  });

  it("duyệt bằng bàn phím: bấm một nhãn thì con trỏ tới nhãn kế sau nó, không quay về đầu phiếu", async () => {
    mockApi({ ...CAT, ...SAVED, "POST /gdt/suggest": STOCK });
    renderApp(<TradeForm target={{ kind: "purchase", draft: draft(), source: src }} />);
    const wh = await screen.findByRole("button", { name: /Dòng 1, Kho K1.*chưa xem/ });
    wh.focus(); await userEvent.setup().keyboard("{Enter}");
    await waitFor(() => expect(document.activeElement?.getAttribute("aria-label")).toMatch(/^Dòng 1, Bộ phận: cần chọn/));
    expect(screen.getAllByText("VAB điền 2 ô, chưa xem 1").length).toBeGreaterThan(0);
  });

  it("chọn mã hàng tay: sáu thông tin của hóa đơn không đổi theo danh mục, kho không tự lấy kho đầu", async () => {
    const calls = mockApi({ ...CAT, ...SAVED, "POST /gdt/suggest": ans([sl(1, [])]) });
    renderApp(<TradeForm target={{ kind: "purchase", draft: draft(), source: src }} />);
    await waitFor(() => expect(find(calls, "POST /gdt/suggest").length).toBe(1));
    const u = userEvent.setup();
    await u.click(await screen.findByLabelText("Dòng 1, Mã hàng"));
    await u.type(screen.getByLabelText("Dòng 1, Mã hàng"), "H1{Enter}");
    expect(val("Dòng 1, Kho")).toBe("");
    expect(val("Số lượng dòng 1")).toBe("2");
    expect(screen.queryByText(/Khác hóa đơn/)).toBeNull();
    await waitFor(() => expect(find(calls, "POST /gdt/suggest").at(-1)!.body.given).toEqual([{ line_no: 1, item: "H1", mode: "stock", account: null }]));
  });

  it("gõ TK trước khi gợi ý tới: ô giữ nguyên; bấm nhãn cam chọn được ngay tại dòng", async () => {
    let go: () => void = () => {};
    const wait = new Promise<void>((r) => { go = r; });
    const calls = mockApi({ ...CAT, ...SAVED, "POST /gdt/suggest": LATE });
    const quick = globalThis.fetch;
    globalThis.fetch = (async (i: RequestInfo | URL, o?: RequestInit) => { const r = await quick(i, o); if (String(i).includes("/gdt/suggest")) await wait; return r; }) as typeof fetch;
    renderApp(<TradeForm target={{ kind: "purchase", draft: draft(), source: src }} />);
    const u = userEvent.setup();
    const acc = await screen.findByLabelText("Dòng 1, TK Nợ");
    await waitFor(() => expect(find(calls, "GET /accounts").length).toBeGreaterThan(0));
    await u.click(acc); await u.type(acc, "6421{Enter}");
    await waitFor(() => expect(find(calls, "POST /gdt/suggest").length).toBe(2));
    go();
    const chip = await screen.findByRole("button", { name: /Bộ phận: cần chọn PB1 hoặc PB2/ });
    expect(val("Dòng 1, TK Nợ")).toBe("6421");
    await u.click(chip);
    await u.click(screen.getByRole("button", { name: /PB2 · 1\/3/ }));
    await save();
    await waitFor(() => expect(find(calls, "POST /trade/purchases")[0].body.lines[0]).toMatchObject({ account: "6421", dims: { department: "PB2" } }));
    expect(find(calls, "POST /trade/purchases")[0].body.lines[0].filled).toBeUndefined();
  });

  it("đã xem cả phiếu, bỏ các ô VAB điền, chỉ hiện trên máy này", async () => {
    const calls = mockApi({ ...CAT, ...SAVED, "POST /gdt/suggest": (b: { show_only: boolean }) => (b.show_only ? { ...STOCK, mode: "show", doc_type: null, lines: [sl(1, [one("item", "H1", false)])] } : STOCK) });
    renderApp(<TradeForm target={{ kind: "purchase", draft: draft(), source: src }} />);
    await waitFor(() => expect(val("Dòng 1, Mã hàng")).toBe("H1"));
    const u = userEvent.setup();
    await u.click(screen.getByRole("button", { name: "Đã xem cả phiếu" }));
    expect(screen.getByLabelText("Dòng 1, Mã hàng").closest("td")!.className).toBe("");
    await u.click(screen.getByRole("button", { name: "Bỏ ô VAB điền" }));
    expect(val("Dòng 1, Mã hàng")).toBe("");
    expect(val("Dòng 1, Kho")).toBe("");
    await u.click(screen.getByLabelText(/Chỉ hiện, không điền/));
    await waitFor(() => expect(find(calls, "POST /gdt/suggest").at(-1)!.body.show_only).toBe(true));
    expect(localStorage.getItem("vab.suggest.showOnly")).toBe("1");
  });

  it("lõi lỗi hoặc mức Tắt: phiếu mở và cất như không có tính năng", async () => {
    const calls = mockApi({ ...CAT, ...SAVED });
    renderApp(<TradeForm target={{ kind: "purchase", draft: draft({ lines: [{ ...line, account: "6427" }] }), source: src }} />);
    expect(await screen.findByText(/Chưa lấy được gợi ý/)).toBeTruthy();
    await save();
    await waitFor(() => expect(find(calls, "POST /trade/purchases").length).toBe(1));
    cleanup();
    const c2 = mockApi({ ...CAT, ...SAVED, "POST /gdt/item-map": {} });
    renderApp(<TradeForm target={{ kind: "purchase", draft: draft({ suggest: "off", lines: [{ ...line, item: "H1", warehouse: "K1" }] }), source: src }} />);
    await waitFor(() => expect(find(c2, "GET /stock/items").length).toBe(1));
    await save();
    await waitFor(() => expect(find(c2, "POST /gdt/item-map").length).toBe(1));
    expect(find(c2, "POST /gdt/suggest").length).toBe(0);
  });

  it("loại chứng từ do VAB chọn thì đổi được ngay, không hộp hỏi; hóa đơn có chiết khấu giữ đơn giá, thành tiền", async () => {
    const calls = mockApi({ ...CAT, ...SAVED, "POST /gdt/suggest": ans([sl(1, [one("mode", "none"), one("account", "6427")])], { doc_type: one("doc_type", "service") }) });
    renderApp(<TradeForm target={{ kind: "purchase", draft: draft({ lines: [{ ...line, discount: 10_000, vat_amount: 9_000 }] }), source: src }} />);
    await waitFor(() => expect(val("Loại chứng từ")).toBe("service"));
    await waitFor(() => expect(val("Dòng 1, TK Nợ")).toBe("6427"));
    const u = userEvent.setup();
    await u.click(screen.getByLabelText("Dòng 1, Mã hàng"));
    await u.type(screen.getByLabelText("Dòng 1, Mã hàng"), "H1{Enter}");
    await waitFor(() => expect(val("Loại chứng từ")).toBe("domestic_stock"));
    expect(screen.queryByRole("dialog")).toBeNull();
    await u.click(screen.getByLabelText("Dòng 1, Kho")); await u.type(screen.getByLabelText("Dòng 1, Kho"), "K2{Enter}");
    await save();
    await waitFor(() => expect(find(calls, "POST /trade/purchases")[0].body.lines[0]).toMatchObject({ item: "H1", warehouse: "K2", qty: "2", unit_price: "50000", amount: 100_000, discount: 10_000, vat_code: "10" }));
  });

  it("đổi loại chứng từ sang Mua dịch vụ không làm mất số lượng trên hóa đơn", async () => {
    const calls = mockApi({ ...CAT, ...SAVED, "POST /gdt/suggest": ans([sl(1, [])]) });
    renderApp(<TradeForm target={{ kind: "purchase", draft: draft({ lines: [{ ...line, account: "6427" }] }), source: src }} />);
    fireEvent.change(await screen.findByLabelText("Loại chứng từ"), { target: { value: "service" } });
    expect(val("Số lượng dòng 1")).toBe("2");
    const row = document.querySelector<HTMLTableRowElement>("tr.sugtr");
    if (row) expect(row.closest("table")!.querySelectorAll("thead tr:last-child th").length).toBe(1 + row.cells[1].colSpan);
    await waitFor(() => expect(find(calls, "POST /gdt/suggest").at(-1)!.body.given[0]).toMatchObject({ mode: "none" }));
    await save();
    await waitFor(() => expect(find(calls, "POST /trade/purchases")[0].body).toMatchObject({ doc_type: "service", lines: [{ item: null, qty: "2", unit: "hộp", amount: 100_000 }] }));
  });

  it("hóa đơn cũ cùng nhà cung cấp trong trình duyệt được gửi kèm; phiếu đã ghi được nêu ra", async () => {
    addLookup([{ ...src, number: "88", issue_date: "2026-02-01" } as InboxRow]);
    const calls = mockApi({ ...CAT, "POST /gdt/suggest": ans([sl(1, [])], { related: [{ kind: "booked", voucher_id: "p", voucher_no: "MH0009", date: "2026-03-06", amount: 110_000, trade: true, reason: "" }] }) });
    renderApp(<TradeForm target={{ kind: "purchase", draft: draft(), source: src }} />);
    expect(await screen.findByText(/Hóa đơn này đã ghi ở phiếu MH0009/)).toBeTruthy();
    expect(find(calls, "POST /gdt/suggest")[0].body.old.map((x: InboxRow) => x.number)).toEqual(["88"]);
  });

  it("mở lại phiếu còn ô chưa xem: nêu ô, ghi nhận đã xem mà không ghi lại phiếu", async () => {
    let seen = false;
    const calls = mockApi({ ...CAT, "GET /vouchers/v1": null, "GET /trade/documents/v1": () => ({ ...SAVED["GET /trade/documents/v1"], unseen_cells: seen ? 0 : 1 }),
      "GET /trade/documents/v1/input": { date: "2026-03-05", partner: "NCC1", settlement: "credit", memo: "", lines: [{ item: null, account: "6427", amount: 1, filled: [{ field: "account", value: "6427", state: "new" }] }] },
      "POST /trade/documents/v1/seen": () => { seen = true; return {}; } });
    renderApp(<TradeForm target={{ kind: "purchase", id: "v1" }} />);
    expect(await screen.findByText(/còn 1 ô chưa ai xem: dòng 1 TK Nợ 6427/)).toBeTruthy();
    await userEvent.setup().click(screen.getByRole("button", { name: "Đã xem cả phiếu" }));
    await waitFor(() => expect(find(calls, "POST /trade/documents/v1/seen").length).toBe(1));
    await waitFor(() => expect(screen.queryByText(/chưa ai xem/)).toBeNull());
    expect(calls.some((c) => c.key.startsWith("PUT "))).toBe(false);
  });
});

describe("lập loạt và cấu hình", () => {
  it("không hóa đơn nào được chọn sẵn khi phần gợi ý bật; chọn nhanh các hóa đơn không có gì cần xem", async () => {
    const plain = draft({ lines: [{ ...line, item: "H1", warehouse: "K1" }] });
    mockApi({ ...CAT });
    renderApp(<InboxBatchDialog rows={[src]} draftFor={() => Promise.resolve(plain)} onClose={() => {}} />);
    const box = (await screen.findByLabelText("Chọn hóa đơn C26TBM 123")) as HTMLInputElement;
    const all = await screen.findByRole("button", { name: /Chọn 1 hóa đơn không có gì cần xem/ });
    expect(box.checked).toBe(false);
    await waitFor(() => expect((all as HTMLButtonElement).disabled).toBe(false));
    await userEvent.setup().click(all);
    expect(box.checked).toBe(true);
  });
  it("lập loạt chỉ điền ô Thống nhất và gửi dấu chưa xem", () => {
    const p = planBatch(draft({ answer: STOCK }), { warehouse: "", account: "" }, [{ code: "10", name: "10%", percent: "10" }]);
    expect(p.look.join(" ")).toMatch(/VAB điền 2 ô/);
    expect(p.body).toMatchObject({ doc_type: "domestic_stock", lines: [{ item: "H1", warehouse: "K1", mode: "stock", seller: { code: "BB" }, filled: [{ field: "item", state: "new" }, { field: "warehouse", state: "new" }] }] });
    const d = planBatch(draft({ lines: [{ ...line, discount: 10_000, vat_amount: 9_000, account: "6427" }], total_net: 90_000, total_vat: 9_000, total_gross: 99_000 }), { warehouse: "", account: "" }, [{ code: "10", name: "10%", percent: "10" }]);
    expect(d.look).toEqual([]);
    expect(d.body?.lines[0]).toMatchObject({ amount: 100_000, discount: 10_000, vat_amount: null, qty: "2" });
  });
  it("kế toán trưởng đặt mức Tắt; chỉ ghi khi có sửa", async () => {
    const calls = mockApi({ "GET /settings/app/purchase_suggest": { value: "" }, "PUT /settings/app/purchase_suggest": {}, "PUT /settings/app/gdt_lookup": {} });
    renderApp(<GdtSettingsDialog onClose={() => {}} />);
    fireEvent.change(await screen.findByLabelText("Mức trợ giúp"), { target: { value: "off" } });
    await userEvent.setup().click(within(screen.getByRole("dialog")).getByRole("button", { name: "Cất" }));
    await waitFor(() => expect(JSON.parse(find(calls, "PUT /settings/app/purchase_suggest")[0].body.value)).toMatchObject({ mode: "off", months: 24 }));
  });
  it("lập phiếu ở tab khác rồi quay lại: dòng đã lập mang số chứng từ, không mời lập lần hai", async () => {
    getHeld("Công ty thử");
    const today = new Date().toISOString().slice(0, 10);
    setHeld(heldEpoch(), { format: "vab-hddt-dataset", version: 1, direction: "purchase", coverage: [], invoices: [{ ...src, issue_date: today, voucher_no: null }] }, false);
    const calls = mockApi({ ...CAT, "GET /company": {}, "GET /gdt/status": { logged_in: false, username: "" }, "POST /gdt/booked": ["PKT2026-00006"] });
    renderApp(<InboxView />);
    await waitFor(() => expect(find(calls, "POST /gdt/booked").length).toBeGreaterThan(0));
    await waitFor(() => expect(screen.queryByRole("button", { name: /^Lập chứng từ/ })).toBeNull());
    fireEvent.change(screen.getByLabelText("Hiện"), { target: { value: "all" } });
    expect(await screen.findByText("PKT2026-00006")).toBeTruthy();
  });
});
