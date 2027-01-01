import { cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it } from "vitest";
import { applyFefo, type LotLine } from "../src/components/LotTab";
import { StockSlipDialog } from "../src/components/StockSlip";
import { qtyNum, qtyShow, TradeForm } from "../src/components/TradeForm";
import { fefo, lotsOf, lotWarn, splitAmount } from "../src/lots";
import { buildCustody, custodyHtml, CustodyScreen, type CDoc } from "../src/modules/Custody";
import { buildReceive, TransitScreen, type Transit } from "../src/modules/StockTransit";
import { docActions, type LotBalance, type StockDocRow } from "../src/stockdoc";
import { CATALOG, find, mockApi, renderApp, PARTNER } from "./helpers";

afterEach(cleanup);
const lot = (lot_no: string, expiry: string | null, qty: string, warehouse = "K1"): LotBalance => ({ item: "H1", item_name: "Bút bi", unit: "hộp", warehouse, lot_no, expiry, qty, days_left: null });
const BAL = [lot("L3", null, "9"), lot("L2", "2026-09-01", "5"), lot("L1", "2026-06-01", "4"), lot("L0", "2026-01-01", "7"), lot("L1", "2026-06-01", "2", "K2")];

describe("số lô", () => {
  it("lấy lô hết hạn trước, bỏ lô đã hết hạn, lô không ghi hạn sau cùng", () => {
    const ls = lotsOf(BAL, "H1", "K1");
    expect(ls.map((l) => l.lot_no)).toEqual(["L0", "L1", "L2", "L3"]);
    expect(fefo(ls, 6, "2026-03-01").take).toEqual([{ lot: "L1", expiry: "2026-06-01", qty: 4 }, { lot: "L2", expiry: "2026-09-01", qty: 2 }]);
    expect(fefo(ls, 6, "2026-03-01", { L1: 4 }).take[0]).toMatchObject({ lot: "L2", qty: 5 });
    expect(fefo(ls, 30, "2026-03-01").short).toBe(12);
    expect(lotWarn(ls, "L0", 1, "2026-03-01")).toMatch(/hết hạn/);
    expect(lotWarn(ls, "L1", 5, "2026-03-01")).toMatch(/chỉ còn 4/);
    expect(lotWarn(ls, "LX", 1, "2026-03-01")).toMatch(/không còn/);
    expect(splitAmount(100, [1, 1, 1])).toEqual([33, 33, 34]);
  });
  it("tách dòng giữ nguyên tổng tiền, chiết khấu; dòng nguyên tệ không tách", () => {
    const base: LotLine = { k: "a", item: "H1", desc: "", wh: "K1", qty: "6", cf: 1, amount: 1000, disc: 100, orig: "", vatAmt: 90, direct: false, lot: "", hsd: "" };
    let n = 0;
    const go = (l: LotLine[]) => applyFefo(l, BAL, "2026-03-01", qtyNum, (x) => qtyShow(String(x)), () => `n${++n}`);
    const r = go([base]);
    expect(r.lines.map((l) => [l.lot, l.qty, l.amount, l.disc, l.vatAmt])).toEqual([["L1", "4", 667, 67, null], ["L2", "2", 333, 33, null]]);
    expect(new Set(r.lines.map((l) => l.k)).size).toBe(2);
    expect(go([{ ...base, orig: "10" }]).left).toEqual(["H1"]);
    expect(go([{ ...base, qty: "2", cf: 2 }]).lines[0]).toMatchObject({ lot: "L1", qty: "2", vatAmt: 90 });
    expect(go([{ ...base, lot: "L1", qty: "4" }, { ...base, k: "b", qty: "3" }]).lines[1]).toMatchObject({ lot: "L2" });
  });
  it("bán hàng: chọn lô ở thẻ Số lô, gửi số lô và hạn dùng; mặt hàng bắt buộc lô thì không cất thiếu", async () => {
    const v = { voucher_id: "v1", voucher_no: "PKT1", kind: "sale", date: "2026-03-01", partner: "KH1", invoice_no: "", net_amount: 1, vat_amount: 0, gross_amount: 1, settlement: "credit", active: true, stock_moves: [1] };
    const calls = mockApi({ ...CATALOG, "GET /catalog/ext/item": [{ key: "H1", data: { lot_tracked: "1" } }], "GET /stock/lot-balance": [lot("L1", "2099-06-01", "4"), lot("L2", "2099-09-01", "5")], "POST /trade/sales": v, "GET /trade/documents/v1": v });
    renderApp(<TradeForm target={{ kind: "sale" } as any} />);
    const u = userEvent.setup();
    await waitFor(() => expect(document.querySelectorAll('[data-tab="money"] select option').length).toBeGreaterThan(1));
    const kh = document.querySelector<HTMLInputElement>(PARTNER)!;
    await u.click(kh); await u.type(kh, "KH1{Enter}");
    fireEvent.click(screen.getByText(/Lập kèm hóa đơn/).querySelector("input")!);
    const ma = document.querySelector<HTMLInputElement>('[data-tab="money"] tbody .picker input')!;
    await u.click(ma); await u.type(ma, "H1{Enter}");
    fireEvent.change(screen.getByLabelText("Số lượng dòng 1"), { target: { value: "6" } });
    fireEvent.change(screen.getByLabelText("Thành tiền dòng 1"), { target: { value: "600000" } });
    await u.click(screen.getByRole("button", { name: "Cất và ghi sổ" }));
    expect((await screen.findAllByText(/theo dõi theo số lô/)).length).toBeGreaterThan(0);
    const auto = await screen.findByRole("button", { name: "Lấy lô hết hạn trước" });
    await waitFor(() => expect(find(calls, "GET /stock/lot-balance").length).toBeGreaterThan(0));
    await u.click(auto);
    await waitFor(() => expect(screen.getAllByText(/còn 5, HSD/).length).toBeGreaterThan(0));
    await u.click(screen.getByRole("button", { name: "Cất và ghi sổ" }));
    await waitFor(() => expect(find(calls, "POST /trade/sales")).toHaveLength(1));
    const ls = find(calls, "POST /trade/sales")[0].body.lines;
    expect(ls.map((l: any) => [l.lot_no, l.expiry, l.qty, l.amount])).toEqual([["L1", "2099-06-01", "4", 400000], ["L2", "2099-09-01", "2", 200000]]);
  });
});

const T: Transit = { id: 7, doc_no: "CK2026-00007", date: "2026-03-01", warehouse: "K1", transit_warehouse: "DC", final_warehouse: "K2", person: "Anh Ba", memo: "", days: 3, done: false, receipts: [],
  lines: [{ line: 1, item: "H1", item_name: "Bút bi", unit: "hộp", lot_no: "L1", expiry: null, qty: "10", received: "4", returned: "0", lost: "0", remaining: "6" }, { line: 2, item: "H2", item_name: "Giấy", unit: "ram", lot_no: "", expiry: null, qty: "1", received: "1", returned: "0", lost: "0", remaining: "0" }] };

describe("chuyển kho hai bước", () => {
  it("kiểm số nhận, số thiếu trước khi gửi", () => {
    const h = { date: "2026-03-02", back: false, person: "", memo: "", account: "", obj: "" };
    expect(buildReceive(T, [{ line: 1, qty: "5,5", lost: "0,5" }], h).body).toMatchObject({ lines: [{ line: 1, qty: "5.5", lost: "0.5" }], lost_account: null, back: false });
    expect(buildReceive(T, [{ line: 1, qty: "6", lost: "1" }], h).error).toMatch(/chỉ còn 6/);
    expect(buildReceive(T, [{ line: 1, qty: "", lost: "" }], h).error).toBeTruthy();
    expect(buildReceive(T, [{ line: 1, qty: "1", lost: "" }], { ...h, date: "2026-02-01" }).error).toMatch(/trước ngày chuyển/);
    expect(buildReceive(T, [{ line: 1, qty: "1", lost: "3" }], { ...h, back: true }).body).toMatchObject({ back: true, lines: [{ qty: "1", lost: "" }] });
  });
  it("kho nhận xác nhận thiếu", async () => {
    const calls = mockApi({ ...CATALOG, "GET /stock/transits": [T], "POST /stock/transits/7/receive": { ...T, done: true } });
    renderApp(<TransitScreen />);
    const u = userEvent.setup();
    await u.click(await screen.findByRole("button", { name: "Nhận hàng phiếu CK2026-00007" }));
    const box = await screen.findByRole("dialog");
    expect(within(box).queryByLabelText("Thực nhận dòng 2")).toBeNull();
    fireEvent.change(within(box).getByLabelText("Thực nhận dòng 1"), { target: { value: "5" } });
    await u.click(within(box).getByRole("button", { name: "Phần còn lại là thiếu" }));
    expect((within(box).getByLabelText("Thiếu dòng 1") as HTMLInputElement).value).toBe("1");
    await u.click(within(box).getByRole("button", { name: "Xác nhận đã nhận" }));
    await waitFor(() => expect(find(calls, "POST /stock/transits/7/receive")).toHaveLength(1));
    expect(find(calls, "POST /stock/transits/7/receive")[0].body.lines).toEqual([{ line: 1, qty: "5", lost: "1" }]);
  });
  it("phiếu chuyển đi hỏi kho trung chuyển và kho nhận cuối, không chọn tay được nghiệp vụ do VAB lập", async () => {
    const reason = (code: string, name: string) => ({ code, kind: "transfer", name, account: "", default_account: "", hint: "", active: true });
    mockApi({ ...CATALOG, "GET /stock/reasons": [reason("CK_KHO", "Chuyển giữa các kho"), reason("CK_DI", "Chuyển đi, chờ xác nhận"), reason("CK_DEN", "Nhận hàng đang chuyển")], "GET /stock/on-hand": [], "GET /stock/lot-balance": [] });
    renderApp(<StockSlipDialog kind="transfer" preset={{ reason: "CK_DI" }} onClose={() => {}} />);
    expect(await screen.findByLabelText("Kho nhận cuối")).toBeTruthy();
    expect(screen.queryByLabelText("TK kho nhận")).toBeNull();
    const sel = screen.getByLabelText("Loại nghiệp vụ") as HTMLSelectElement;
    await waitFor(() => expect(sel.options.length).toBe(2));
    expect([...sel.options].map((o) => o.value)).not.toContain("CK_DEN");
  });
  it("phiếu xác nhận chỉ xem, in, hủy", () => {
    const f = () => {};
    const row = { source: "slip", source_doc: 7, status: "posted", voucher_id: null } as unknown as StockDocRow;
    const acts = docActions(row, { view: f, edit: f, post: f, unpost: f, copy: f, print: f, voucher: f, cancel: f });
    expect(acts.filter((a) => !a.disabled).map((a) => a.label)).toEqual(["Xem", "In phiếu", "Hủy phiếu"]);
  });
});

describe("hàng giữ hộ", () => {
  const line = { k: "a", item: "", name: "Thùng sơn", unit: "thùng", lot: "", hsd: "", qty: "2,5", value: 500_000, disposal: "returned", note: "" };
  const form = { kind: "in" as const, purpose: "keep", no: "", date: "2026-03-01", partner: "KH1", person: "", contract: "", place: "", memo: "", lines: [line, { ...line, k: "b", name: "", qty: "" }] };
  it("dựng thân phiếu, bắt lỗi nhập", () => {
    expect(buildCustody(form).body).toMatchObject({ partner: "KH1", doc_no: null, lines: [{ name: "Thùng sơn", qty: "2.5", value: 500_000, disposal: "" }] });
    expect(buildCustody({ ...form, kind: "out" }).body).toMatchObject({ lines: [{ value: 0, disposal: "returned" }] });
    expect(buildCustody({ ...form, partner: "" }).error).toMatch(/chủ hàng/);
    expect(buildCustody({ ...form, lines: [{ ...line, qty: "0" }] }).error).toMatch(/số lượng/);
    expect(buildCustody({ ...form, lines: [{ ...line, hsd: "2026-09-01" }] }).error).toMatch(/số lô/);
  });
  it("xuất trả lấy từ hàng đang giữ của đúng chủ hàng", async () => {
    const b = { purpose: "keep", partner: "KH1", partner_name: "Công ty An Phát", item: "", name: "Thùng sơn", unit: "thùng", lot_no: "", expiry: null, opening_qty: "0", opening_value: 0, in_qty: "5", in_value: 1, out_qty: "0", out_value: 0, closing_qty: "5", closing_value: 1 };
    const calls = mockApi({ ...CATALOG, "GET /custody/docs": [], "GET /custody/balance": [b, { ...b, partner: "NCC1", name: "Hàng khác" }], "POST /custody/docs": { id: 1, doc_no: "GX2026-00001", lines: [] } });
    renderApp(<CustodyScreen />);
    const u = userEvent.setup();
    await u.click(await screen.findByRole("button", { name: /Xuất hàng/ }));
    const box = await screen.findByRole("dialog");
    const owner = within(box).getByLabelText("Chủ hàng") as HTMLInputElement;
    await waitFor(() => expect(find(calls, "GET /objects").length).toBeGreaterThan(0));
    await u.click(owner); await u.type(owner, "KH1{Enter}");
    await u.click(await within(box).findByRole("button", { name: /Thùng sơn: 5 thùng/ }));
    expect(within(box).queryByRole("button", { name: /Hàng khác/ })).toBeNull();
    await u.click(within(box).getByRole("button", { name: "Cất" }));
    await waitFor(() => expect(find(calls, "POST /custody/docs")).toHaveLength(1));
    expect(find(calls, "POST /custody/docs")[0].body).toMatchObject({ kind: "out", partner: "KH1", lines: [{ name: "Thùng sơn", qty: "5", disposal: "returned" }] });
  });
  it("bản in ghi rõ hàng không thuộc đơn vị", () => {
    const d: CDoc = { id: 1, kind: "in", purpose: "process", doc_no: "GN1", date: "2026-03-01", partner: "KH1", partner_name: "An <Phát>", person: "", contract: "HĐ1", place: "", memo: "", status: "posted", cancel_reason: "", version: 1, created_by: "", value: 5, lines: [{ item: "", name: "Vải", unit: "m", lot_no: "", expiry: null, qty: "2.5", value: 5, disposal: "", note: "" }] };
    const h = custodyHtml(d, { name: "Đơn vị" } as any);
    expect(h).toContain("PHIẾU NHẬN HÀNG GIỮ HỘ"); expect(h).toContain("2,5"); expect(h).toContain("An &lt;Phát&gt;"); expect(h).toContain("không ghi vào hàng tồn kho");
  });
});
