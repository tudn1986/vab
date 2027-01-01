import { act, cleanup, fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { AskHost } from "../src/components/Ask";
import { MoneyInput } from "../src/components/MoneyInput";
import { VoucherForm } from "../src/components/VoucherForm";
import { VoucherList } from "../src/modules/VoucherList";
import * as F from "../src/format";
import { cellQty } from "../src/stockdoc";
import { PaneScope, useApp, type VoucherTarget } from "../src/store";
import { SCREENS } from "../src/screens";
import { ownerHash } from "../src/voucherform";
import { readFileSync } from "node:fs";
import { useState } from "react";
import { CATALOG, fail, find, mockApi, renderApp } from "./helpers";

beforeEach(() => { sessionStorage.clear(); localStorage.removeItem("vab.recon"); history.replaceState(null, "", "#"); });
afterEach(() => { cleanup(); vi.restoreAllMocks(); });

const ACC = (code: string, object_kind: string | null = null) => ({ id: "a" + code, code, name: "TK " + code, active: true, parent: null, object_kind });
const ACCOUNTS = [ACC("111"), ACC("112"), ACC("331", "supplier"), ACC("6427"), ACC("511"), ACC("911"), ACC("3381")];
const USD = { code: "USD", name: "Đô la Mỹ", minor_units: 2, active: true };
const BASE = {
  ...CATALOG, "GET /accounts": ACCOUNTS, "GET /vouchers/next-no": { voucher_no: "PC001" }, "GET /dimensions": [], "GET /account-pairs/rules": [],
  "GET /cash-items": [{ code: "CHI01", name: "Trả nhà cung cấp", active: true, kind: "chi" }, { code: "CHI02", name: "Chi khác", active: true, kind: "chi" }],
  "GET /currencies": [{ code: "VND", name: "Đồng", minor_units: 0, active: true }, USD], "GET /company": { foreign_enabled: true, functional_currency: "VND" },
  "GET /exchange-rates": [{ currency: "USD", date: "2000-01-01", rate: "25000" }], "POST /account-pairs/check": [],
  "GET /vouchers/v1/cash-item": { item: "" },
};
const view = (amount: number, over: Record<string, unknown> = {}, more: Record<string, unknown> = {}) => ({
  voucher: { id: "v1", voucher_type: "PC", voucher_no: "PC001", voucher_date: "2026-12-10", posting_date: "2026-12-10", created_at: "2026-12-10T00:00:00Z", memo: "Chi", object_id: null, version: 1, status: "draft", currency: null, exchange_rate: null,
    lines: [{ debit_account: "a6427", credit_account: "a111", debit_object: null, credit_object: null, amount: { amount }, memo: "Chi", dims: {} }], ...over },
  allowed_actions: ["self_post"], warnings: [], rate_reason: "", ...more,
});
const box = (l: string) => screen.getByLabelText(l) as HTMLInputElement;
const type = (l: string, v: string) => { fireEvent.focus(box(l)); fireEvent.change(box(l), { target: { value: v } }); fireEvent.blur(box(l)); };
const pick = async (l: string, v: string) => { const el = box(l), u = userEvent.setup(); await u.click(el); await u.clear(el); await u.type(el, v); await u.tab(); };
const press = async (name: string | RegExp) => userEvent.setup().click(await screen.findByRole("button", { name }));
const keys = (path: string) => (globalThis.fetch as unknown as ReturnType<typeof vi.fn>).mock.calls
  .filter(([u, i]) => String(u).split("?")[0].endsWith(path) && i?.method === "POST").map(([, i]) => (i.headers as Record<string, string>)["Idempotency-Key"]);
async function form(routes: Record<string, unknown>, target: VoucherTarget = { type: "PC" }) {
  const calls = mockApi({ ...BASE, ...routes });
  renderApp(<><VoucherForm target={target} /><AskHost /></>);
  await screen.findByDisplayValue("PC001");
  await screen.findAllByRole("option", { name: "USD" });
  return calls;
}
async function newPc(routes: Record<string, unknown>, amount = "10000000") {
  const calls = await form(routes);
  await pick("Dòng 1, TK Nợ", "6427");
  type("Số tiền dòng 1", amount);
  return calls;
}
async function editPc(routes: Record<string, unknown>) {
  const calls = await form({ "GET /vouchers/v1": view(1_000_000), ...routes }, { type: "PC", id: "v1" });
  await press("Sửa");
  await screen.findByLabelText("Số tiền dòng 1");
  return calls;
}

const TABLE: [string, string | null][] = [
  ["1.5", "1.5"], ["1,5", "1.5"], ["100.50", "100.5"], ["100,50", "100.5"], ["1.500", "1500"], ["1,500", "1.5"], ["25.450", "25450"], ["25.450,5", "25450.5"],
  ["25,450.5", "25450.5"], ["1,234.56", "1234.56"], ["1.234,56", "1234.56"], ["1.250.000", "1250000"], ["1,250,000", "1250000"], ["1.250.000,25", "1250000.25"], ["1,250,000.25", "1250000.25"],
  ["12.345.67", "1234567"], ["0.5", "0.5"], ["0,5", "0.5"], ["0.125", "0.125"], ["0,125", "0.125"], ["1234.567", "1234.567"], ["12.3456", "12.3456"], ["1000", "1000"], ["0", "0"],
  [" 1 250,5 ", "1250.5"], ["5.", "5"], ["5,", "5"], ["-1.5", "-1.5"], ["-1.500", "-1500"], ["", null], ["abc", null], ["1,2.3,4", null], ["-", null],
];
describe("web_008: một chuỗi số có một nghĩa ở mọi màn", () => {
  it("readDecimal theo bảng dùng chung", () => {
    const read = (F as unknown as { readDecimal: (s: string, o?: { maxFrac?: number }) => string | null }).readDecimal;
    expect(TABLE.length).toBeGreaterThanOrEqual(30);
    expect(TABLE.map(([s]) => [s, read(s)])).toEqual(TABLE);
    expect(read("1.005", { maxFrac: 2 })).toBe("1005");
    expect(read("1,005", { maxFrac: 2 })).toBe("1.01");
    expect(read("12.5", { maxFrac: 0 })).toBe("13");
  });
  it("parseDec, minorParse, rateParse, số lượng dán từ Excel cho cùng một số", () => {
    for (const [s, v] of TABLE) {
      expect([s, F.minorParse(s, 4)]).toEqual([s, v === null ? null : Math.round(Number(v) * 10_000)]);
      if (v === null) continue;
      expect([s, F.parseDec(s)]).toEqual([s, Number(v)]);
      expect([s, Number(F.rateParse(s))]).toEqual([s, Number(v)]);
      if (!v.startsWith("-")) expect([s, cellQty(s)]).toEqual([s, v]);
    }
    expect(F.minorParse("100.50", 2)).toBe(10050);
    expect(F.minorParse("1,234.56", 2)).toBe(123456);
    expect(F.parseDec("8,5%")).toBe(8.5);
  });
  it("phiếu chi ngoại tệ: gõ 100.50 là 100,5 USD, rời ô thấy cách VAB hiểu", async () => {
    const calls = await form({ "POST /vouchers": view(2_512_500, { currency: "USD", exchange_rate: "25000" }) });
    fireEvent.change(box("Loại tiền"), { target: { value: "USD" } });
    await waitFor(() => expect(box("Tỷ giá").value).toBe("25.000"));
    await pick("Dòng 1, TK Nợ", "6427");
    type("Nguyên tệ dòng 1", "100.50");
    expect(box("Nguyên tệ dòng 1").value).toBe("100,5");
    expect(box("Quy đổi dòng 1").value).toBe("2.512.500");
    await press(/^Cất$/);
    await waitFor(() => expect(find(calls, "POST /vouchers")[0]?.body.lines[0].original).toBe(10050));
  });
});

describe("web_009: xóa một chữ số ở ô tiền", () => {
  it("dấu cùng loại lặp lại là dấu nghìn", () => {
    const n = (s: string) => F.parseAmountText(s);
    expect(n("5.000.00")).toEqual({ n: 500_000, frac: false });
    expect(n("5,000,00")).toEqual({ n: 500_000, frac: false });
    expect(n("1.250.50")).toEqual({ n: 125_050, frac: false });
    expect(n("1,250,000.00")).toEqual({ n: 1_250_000, frac: false });
    expect(n("1.250.000,00")).toEqual({ n: 1_250_000, frac: false });
    expect(n("12.5")).toEqual({ n: 13, frac: true });
    expect(n("1.500")).toEqual({ n: 1500, frac: false });
    expect(n("1,500")).toEqual({ n: 1500, frac: false });
    expect(n("(500.000)")).toEqual({ n: -500_000, frac: false });
  });
  it("5.000.000 bấm Backspace một lần còn 500.000; con trỏ vào ô thì số không có dấu nghìn", async () => {
    const Box = () => { const [v, setV] = useState(5_000_000); return <><MoneyInput aria-label="Tiền" value={v} onValue={setV} /><button>khác</button></>; };
    renderApp(<Box />);
    const u = userEvent.setup();
    expect(box("Tiền").value).toBe("5.000.000");
    await u.click(box("Tiền"));
    expect(box("Tiền").value).toBe("5000000");
    await u.keyboard("{End}{Backspace}");
    await u.tab();
    expect(box("Tiền").value).toBe("500.000");
    await u.click(box("Tiền"));
    await u.keyboard("{End}{Backspace}{Backspace}");
    await u.tab();
    expect(box("Tiền").value).toBe("5.000");
  });
});

describe("web_004: gửi rồi mà không nhận được trả lời", () => {
  it("khóa form, Kiểm tra lại gửi đúng nội dung và khóa cũ, rồi hiện đúng chứng từ trên sổ", async () => {
    let n = 0;
    const calls = await newPc({ "POST /vouchers/save-and-post": () => { if (++n === 1) throw new TypeError("mất mạng"); return view(5_000_000, { status: "posted" }); } }, "5000000");
    await press("Cất và ghi sổ");
    const again = await screen.findByRole("button", { name: "Kiểm tra lại" });
    expect(screen.getAllByText(/chưa biết chứng từ đã ghi hay chưa/).length).toBeGreaterThan(0);
    expect(screen.queryByLabelText("Số tiền dòng 1")).toBeNull();
    expect(screen.queryByRole("button", { name: "Cất và ghi sổ" })).toBeNull();
    await userEvent.setup().click(again);
    await screen.findByText("Đã ghi sổ", { selector: ".badge" });
    const sent = find(calls, "POST /vouchers/save-and-post");
    expect(sent).toHaveLength(2);
    expect(sent[1].body).toEqual(sent[0].body);
    const k = keys("/vouchers/save-and-post");
    expect(k[1]).toBe(k[0]);
    expect(screen.queryByRole("button", { name: "Kiểm tra lại" })).toBeNull();
  });
  it("Kiểm tra lại vẫn không có trả lời thì vẫn khóa; máy chủ từ chối thì mở khóa để sửa", async () => {
    let n = 0;
    await newPc({ "POST /vouchers": () => { n++; if (n === 1) return fail(502, "http_502", "Lỗi máy chủ (502)"); if (n === 2) throw new TypeError("mất mạng"); return fail(422, "period_closed", "Kỳ 12/2026 đã khóa."); } });
    await press(/^Cất$/);
    await press("Kiểm tra lại");
    await waitFor(() => expect(n).toBe(2));
    expect(await screen.findByRole("button", { name: "Kiểm tra lại" })).toBeTruthy();
    await press("Kiểm tra lại");
    await screen.findAllByText(/Kỳ 12\/2026 đã khóa/);
    expect(box("Số tiền dòng 1").value).toBe("10.000.000");
  });
  it("409 idempotency_mismatch: mở chứng từ đã có và nêu phần khác nhau", async () => {
    await newPc({
      "POST /vouchers": { ...fail(409, "idempotency_mismatch", "Yêu cầu này đã gửi trước đó với nội dung khác. Tải lại chứng từ rồi sửa tiếp."), details: { saved: { voucher: { id: "v1" } } } },
      "GET /vouchers/v1": view(5_000_000),
    }, "7000000");
    await press(/^Cất$/);
    const diff = (await screen.findByText("Bạn đang gõ")).closest("table")!;
    expect(diff.textContent).toMatch(/7\.000\.000.*5\.000\.000/);
    expect(screen.getAllByText(/đã gửi trước đó/).length).toBeGreaterThan(0);
    await waitFor(() => expect(box("Số tiền dòng 1").value).toBe("5.000.000"));
  });
  it("sửa chứng từ mà mất trả lời: Kiểm tra lại đọc chứng từ, đã lưu thì không gửi lần hai", async () => {
    let saved = false;
    const calls = await editPc({ "GET /vouchers/v1": () => (saved ? view(3_000_000, { version: 2 }) : view(1_000_000)), "PUT /vouchers/v1": () => { saved = true; throw new TypeError("mất mạng"); } });
    type("Số tiền dòng 1", "3000000");
    await press(/^Cất$/);
    await press("Kiểm tra lại");
    await screen.findByRole("button", { name: "Sửa" });
    expect(screen.getAllByText("3.000.000").length).toBeGreaterThan(0);
    expect(find(calls, "PUT /vouchers/v1")).toHaveLength(1);
  });
  it("sửa rồi ghi sổ, mất trả lời ở bước ghi sổ: Kiểm tra lại thấy đã ghi sổ thì không ghi lần hai", async () => {
    let posted = false;
    const calls = await editPc({
      "GET /vouchers/v1": () => (posted ? view(3_000_000, { version: 3, status: "posted" }) : view(1_000_000)),
      "PUT /vouchers/v1": view(3_000_000, { version: 2 }), "POST /vouchers/v1/actions/self_post": () => { posted = true; return fail(504, "http_504", "Lỗi máy chủ (504)"); },
    });
    type("Số tiền dòng 1", "3000000");
    await press("Cất và ghi sổ");
    await press("Kiểm tra lại");
    await screen.findByText("Đã ghi sổ", { selector: ".badge" });
    expect(find(calls, "PUT /vouchers/v1")).toHaveLength(1);
    expect(find(calls, "POST /vouchers/v1/actions/self_post")).toHaveLength(1);
  });
  it("lần sửa chưa tới máy chủ thì Kiểm tra lại gửi lại đúng nội dung; người khác đã sửa thì báo, không ghi đè", async () => {
    let n = 0, other = false;
    const calls = await editPc({
      "GET /vouchers/v1": () => (other ? view(7_000_000, { version: 2 }) : view(1_000_000)), "GET /vouchers/v1/history": [],
      "PUT /vouchers/v1": () => { n++; throw new TypeError("mất mạng"); },
    });
    type("Số tiền dòng 1", "3000000");
    await press(/^Cất$/);
    await press("Kiểm tra lại");
    await waitFor(() => expect(n).toBe(2));
    const sent = find(calls, "PUT /vouchers/v1");
    expect(sent[1].body).toEqual(sent[0].body);
    other = true;
    await press("Kiểm tra lại");
    await screen.findAllByText(/Phần bạn đang nhập còn nguyên/);
    expect(n).toBe(2);
    expect(box("Số tiền dòng 1").value).toBe("3.000.000");
  });
});

describe("web_001: phiếu chi có mục thu chi bị từ chối ghi sổ rồi sửa lại", () => {
  it("một lần bấm là một yêu cầu; lần sau mang số mới", async () => {
    let n = 0;
    const calls = await newPc({ "POST /vouchers/save-and-post": () => (++n === 1 ? fail(409, "cash_negative", "Quỹ tiền mặt sẽ âm 8.000.000") : view(1_000_000, { status: "posted" })), "POST /vouchers": view(10_000_000) });
    fireEvent.change(box("Mục thu chi"), { target: { value: "CHI01" } });
    await press("Cất và ghi sổ");
    await screen.findAllByText(/Quỹ tiền mặt sẽ âm/);
    type("Số tiền dòng 1", "1000000");
    await press("Cất và ghi sổ");
    await screen.findByText("Đã ghi sổ", { selector: ".badge" });
    const sent = find(calls, "POST /vouchers/save-and-post");
    expect(sent.map((c) => [c.body.cash_item, c.body.lines[0].amount])).toEqual([["CHI01", 10_000_000], ["CHI01", 1_000_000]]);
    expect(find(calls, "POST /vouchers")).toHaveLength(0);
    expect(find(calls, "PUT /vouchers/v1/cash-item")).toHaveLength(0);
  });
  it("sửa nháp rồi ghi sổ bị từ chối: form nhận bản vừa cất, lần sau gửi đúng phiên bản và số mới", async () => {
    let n = 0;
    const calls = await editPc({
      "PUT /vouchers/v1": (b: { version: number; lines: { amount: number }[] }) => view(b.lines[0].amount, { version: b.version + 1 }),
      "POST /vouchers/v1/actions/self_post": () => (++n === 1 ? fail(409, "cash_negative", "Quỹ tiền mặt sẽ âm") : view(2_000_000, { version: 4, status: "posted" })),
    });
    fireEvent.change(box("Mục thu chi"), { target: { value: "CHI02" } });
    type("Số tiền dòng 1", "9000000");
    await press("Cất và ghi sổ");
    await screen.findAllByText(/Đã cất nháp.*chưa ghi sổ.*Quỹ tiền mặt sẽ âm/);
    type("Số tiền dòng 1", "2000000");
    await press("Cất và ghi sổ");
    await screen.findByText("Đã ghi sổ", { selector: ".badge" });
    expect(find(calls, "PUT /vouchers/v1").map((c) => [c.body.version, c.body.lines[0].amount])).toEqual([[1, 9_000_000], [2, 2_000_000]]);
    expect(find(calls, "PUT /vouchers/v1")[0].body.cash_item).toBe("CHI02");
  });
  it("không đụng tới mục thu chi thì không gửi mục", async () => {
    const calls = await editPc({ "PUT /vouchers/v1": view(1, { version: 2 }) });
    type("Số tiền dòng 1", "9000000");
    await press(/^Cất$/);
    await waitFor(() => expect(find(calls, "PUT /vouchers/v1")).toHaveLength(1));
    expect("cash_item" in find(calls, "PUT /vouchers/v1")[0].body).toBe(false);
  });
});

describe("web_007: danh mục có thêm tài khoản khi đang sửa", () => {
  it("số vừa sửa còn nguyên, ô chọn có thêm tài khoản mới", async () => {
    let accounts = ACCOUNTS;
    const calls = mockApi({ ...BASE, "GET /accounts": () => accounts, "GET /vouchers/v1": view(1_000_000) });
    const More = () => { const { reloadCatalog } = useApp(); return <button onClick={() => void reloadCatalog()}>nạp danh mục</button>; };
    renderApp(<><VoucherForm target={{ type: "PC", id: "v1" }} /><More /></>);
    await press("Sửa");
    await waitFor(() => expect(box("Dòng 1, TK Nợ").value).toBe("6427"));
    type("Số tiền dòng 1", "3000000");
    accounts = [...ACCOUNTS, ACC("6428")];
    await press("nạp danh mục");
    await waitFor(() => expect(find(calls, "GET /accounts").length).toBeGreaterThan(1));
    await act(async () => { await new Promise((r) => setTimeout(r, 60)); });
    expect(box("Số tiền dòng 1").value).toBe("3.000.000");
    await pick("Dòng 1, TK Nợ", "6428");
    expect(box("Dòng 1, TK Nợ").value).toBe("6428");
    expect(find(calls, "GET /vouchers/v1")).toHaveLength(1);
  });
  it("chứng từ về trước danh mục: mã tài khoản hiện ra khi danh mục về, số nguyên tệ theo số lẻ của loại tiền", async () => {
    let go = () => {}, cur = () => {};
    const wait = new Promise<void>((r) => { go = r; }), waitCur = new Promise<void>((r) => { cur = r; });
    const v = view(1_000_000, { currency: "JPY", exchange_rate: "160" });
    (v.voucher.lines[0].amount as Record<string, unknown>).foreign = { currency: "JPY", original: 6250, rate: "160", manual: false };
    mockApi({ ...BASE, "GET /accounts": async () => { await wait; return ACCOUNTS; }, "GET /currencies": async () => { await waitCur; return [{ ...USD, code: "JPY", minor_units: 0 }]; }, "GET /vouchers/v1": v });
    renderApp(<VoucherForm target={{ type: "PC", id: "v1" }} />);
    await screen.findByDisplayValue("PC001");
    await press("Sửa");
    await act(async () => { go(); cur(); await new Promise((r) => setTimeout(r, 30)); });
    await waitFor(() => expect(box("Dòng 1, TK Nợ").value).toBe("6427"));
    expect(box("Dòng 1, TK Có").value).toBe("111");
    expect(box("Nguyên tệ dòng 1").value).toBe("6.250");
  });
});

describe("web_007: chứng từ về sau danh mục", () => {
  it("mở chứng từ ngay sau F5: mã tài khoản hiện đúng", async () => {
    let go = () => {};
    const wait = new Promise<void>((r) => { go = r; });
    const calls = mockApi({ ...BASE, "GET /vouchers/v1": async () => { await wait; return view(1_000_000); } });
    renderApp(<VoucherForm target={{ type: "PC", id: "v1" }} />);
    await waitFor(() => expect(find(calls, "GET /accounts")).toHaveLength(1));
    await act(async () => { await new Promise((r) => setTimeout(r, 40)); go(); });
    await press("Sửa");
    expect(box("Dòng 1, TK Nợ").value).toBe("6427");
  });
});

describe("web_013: lõi đòi lý do tỷ giá", () => {
  it("hiện ô lý do, đưa con trỏ tới, gửi kèm lý do", async () => {
    let n = 0;
    const calls = await form({ "POST /vouchers": () => (++n === 1 ? fail(422, "fx_rate_reason_required", "Tỷ giá 25000 lệch 2% so với tỷ giá trong bảng, vượt mức cho phép; cần nhập lý do.") : view(1, { currency: "USD", exchange_rate: "25000" })) });
    fireEvent.change(box("Loại tiền"), { target: { value: "USD" } });
    await waitFor(() => expect(box("Tỷ giá").value).toBe("25.000"));
    await pick("Dòng 1, TK Nợ", "6427");
    type("Nguyên tệ dòng 1", "100");
    expect(screen.queryByLabelText("Lý do tỷ giá")).toBeNull();
    await press(/^Cất$/);
    const why = (await screen.findByLabelText("Lý do tỷ giá")) as HTMLInputElement;
    await waitFor(() => expect(document.activeElement).toBe(why));
    fireEvent.change(why, { target: { value: "Tỷ giá ngân hàng" } });
    await press(/^Cất$/);
    await waitFor(() => expect(find(calls, "POST /vouchers")[1]?.body.rate_reason).toBe("Tỷ giá ngân hàng"));
  });
  it("mở lại chứng từ có lý do tỷ giá thì lý do còn", async () => {
    await form({ "GET /vouchers/v1": view(2_510_000, { currency: "USD", exchange_rate: "25100" }, { rate_reason: "Tỷ giá ngân hàng" }) }, { type: "PC", id: "v1" });
    expect((await screen.findByLabelText("Lý do tỷ giá") as HTMLInputElement).value).toBe("Tỷ giá ngân hàng");
  });
});

describe("web_014: khôi phục phiếu đang nhập sau F5", () => {
  const Work = () => { const { work } = useApp(); return <>{work.tabs.filter((t) => t.kind === "voucher").map((t) => <PaneScope key={t.uid} tab={t} active><VoucherForm target={t.voucher!} /></PaneScope>)}</>; };
  const open = async (routes: Record<string, unknown> = {}, hash = "#/v/PC/new-t1") => {
    history.replaceState(null, "", hash);
    const calls = mockApi({ ...BASE, ...routes });
    renderApp(<><Work /><AskHost /></>);
    await screen.findByDisplayValue("PC001");
    await screen.findAllByRole("option", { name: "USD" });
    return calls;
  };
  const f5 = async (key: string) => {
    let kept = "";
    await waitFor(() => { kept = sessionStorage.getItem(key) ?? ""; expect(kept).not.toBe(""); }, { timeout: 3000 });
    await act(async () => { await new Promise((r) => setTimeout(r, 700)); });
    kept = sessionStorage.getItem(key)!;
    cleanup();
    sessionStorage.setItem(key, kept);
  };
  it("đủ loại tiền, tỷ giá gõ tay, lý do, mục thu chi; giữ khóa chống trùng cũ", async () => {
    await open({ "POST /vouchers": () => { throw new TypeError("mất mạng"); } });
    fireEvent.change(box("Mục thu chi"), { target: { value: "CHI01" } });
    fireEvent.change(box("Loại tiền"), { target: { value: "USD" } });
    await waitFor(() => expect(box("Tỷ giá").value).toBe("25.000"));
    type("Tỷ giá", "25.100");
    fireEvent.change(await screen.findByLabelText("Lý do tỷ giá"), { target: { value: "Theo ngân hàng" } });
    await pick("Dòng 1, TK Nợ", "6427");
    type("Nguyên tệ dòng 1", "100");
    await press(/^Cất$/);
    await screen.findByRole("button", { name: "Kiểm tra lại" });
    const [k1] = keys("/vouchers");
    await f5("vab.draft.v:new-t1");
    const calls = await open({ "POST /vouchers": view(2_510_000, { currency: "USD", exchange_rate: "25100" }) });
    await press("Khôi phục");
    expect(box("Loại tiền").value).toBe("USD");
    expect(box("Mục thu chi").value).toBe("CHI01");
    expect((await screen.findByLabelText("Lý do tỷ giá") as HTMLInputElement).value).toBe("Theo ngân hàng");
    await act(async () => { await new Promise((r) => setTimeout(r, 30)); });
    expect(box("Tỷ giá").value).toBe("25.100");
    expect(box("Quy đổi dòng 1").value).toBe("2.510.000");
    await press(/^Cất$/);
    await waitFor(() => expect(find(calls, "POST /vouchers")).toHaveLength(1));
    expect(find(calls, "POST /vouchers")[0].body).toMatchObject({ currency: "USD", exchange_rate: "25100", rate_reason: "Theo ngân hàng", cash_item: "CHI01" });
    expect(keys("/vouchers")).toEqual([k1]);
  });
  it("phiếu đang sửa: gửi phiên bản lúc bắt đầu sửa, để máy chủ báo nếu người khác vừa sửa", async () => {
    await open({ "GET /vouchers/v1": view(1_000_000) }, "#/v/PC/v1");
    await press("Sửa");
    type("Số tiền dòng 1", "3000000");
    await f5("vab.draft.v:v1");
    const calls = await open({ "GET /vouchers/v1": view(2_000_000, { version: 2 }), "PUT /vouchers/v1": view(3_000_000, { version: 3 }) }, "#/v/PC/v1");
    await press("Khôi phục");
    expect(box("Số tiền dòng 1").value).toBe("3.000.000");
    await press(/^Cất$/);
    await waitFor(() => expect(find(calls, "PUT /vouchers/v1")[0]?.body.version).toBe(1));
  });
});

describe("web_010: người khác vừa sửa chứng từ", () => {
  it("giữ phần đang nhập, nêu ai sửa, khi tải bản mới thì nêu chỗ khác nhau", async () => {
    let theirs = false;
    const calls = await editPc({
      "GET /vouchers/v1": () => (theirs ? view(2_000_000, { version: 2 }) : view(1_000_000)),
      "PUT /vouchers/v1": () => { theirs = true; return fail(409, "version_conflict", "Chứng từ đã được người khác sửa. Hãy tải lại."); },
      "GET /vouchers/v1/history": [{ seq: 1, at: "2026-12-10T01:00:00Z", actor: "ketoan", kind: "voucher_created", subject: "PC001", detail: "", snapshot: null }, { seq: 2, at: "2026-12-10T02:15:00Z", actor: "lan", kind: "voucher_updated", subject: "PC001", detail: "", snapshot: null }],
    });
    type("Số tiền dòng 1", "3000000");
    await press(/^Cất$/);
    await screen.findAllByText(/lan sửa lúc .*Phần bạn đang nhập còn nguyên/);
    expect(find(calls, "PUT /vouchers/v1")[0].body.version).toBe(1);
    expect(box("Số tiền dòng 1").value).toBe("3.000.000");
    await press("Tải lại bản mới nhất");
    await waitFor(() => expect(box("Số tiền dòng 1").value).toBe("2.000.000"));
    const diff = (await screen.findByText("Bạn đang gõ")).closest("table")!;
    expect(diff.textContent).toMatch(/3\.000\.000.*2\.000\.000/);
  });
});

describe("rep_004: gõ TK 911 bằng tay", () => {
  it("gợi ý dùng màn Kết chuyển, vẫn cất được", async () => {
    const calls = await form({ "POST /vouchers": view(1) }, { type: "PKT" });
    expect(screen.queryByText(/màn Kết chuyển/)).toBeNull();
    await pick("Dòng 1, TK Nợ", "511");
    await pick("Dòng 1, TK Có", "911");
    const link = await screen.findByRole("link", { name: "Mở Kết chuyển, khóa sổ" });
    expect(link.getAttribute("href")).toBe("#/general/closing");
    type("Số tiền dòng 1", "1000");
    await press(/^Cất$/);
    await waitFor(() => expect(find(calls, "POST /vouchers")).toHaveLength(1));
  });
});

describe("gl_019: thiếu tài khoản và TK chờ", () => {
  it("không đồng ý ghi tạm thì con trỏ tới ô còn thiếu", async () => {
    await form({ "POST /vouchers": { ...fail(422, "account_missing", "Dòng 2 chưa chọn TK Nợ. Chọn tài khoản, hoặc xác nhận ghi tạm 1.000 vào TK 1381."), details: { can_confirm: true, lines: [{ line: 2, field: "debit", side: "debit", account: "1381", amount: 1000 }] } } });
    await pick("Dòng 1, TK Nợ", "6427");
    type("Số tiền dòng 1", "1000");
    await press(/Thêm dòng/);
    type("Số tiền dòng 2", "1000");
    await press(/^Cất$/);
    const ask = (await screen.findByRole("button", { name: "Ghi vào TK chờ" })).closest<HTMLElement>(".modal")!;
    await userEvent.setup().click(within(ask).getAllByRole("button")[0]);
    await waitFor(() => expect(document.activeElement).toBe(box("Dòng 2, TK Nợ")));
  });
  it("chứng từ có dòng ở TK chờ mang dấu", async () => {
    await form({ "GET /vouchers/v1": view(1000, {}, { pending_account: "Dòng 1: TK 3381" }) }, { type: "PC", id: "v1" });
    expect(await screen.findByText("Có dòng ở TK chờ", { selector: ".badge" })).toBeTruthy();
    expect(screen.getByText(/Dòng 1: TK 3381/)).toBeTruthy();
  });
});

describe("trade_001: chứng từ của phân hệ", () => {
  const owned = (module: string, screenName: string) => ({ owner: { module, label: "chứng từ mua bán", screen: screenName, run: false }, unposted: true, allowed_actions: ["self_post", "cancel"] });
  it("chứng từ mua bán: không có Ghi sổ, Sửa, Xóa; có nút mở ở phân hệ", async () => {
    await form({ "GET /vouchers/v1": view(1000, {}, owned("trade", "Mua hàng, Bán hàng")), "GET /trade/documents/v1": { kind: "sale" } }, { type: "PC", id: "v1" });
    expect(await screen.findByRole("button", { name: "Mở ở Bán hàng" })).toBeTruthy();
    for (const name of ["Ghi sổ", "Sửa", "Xóa"]) expect(screen.queryByRole("button", { name })).toBeNull();
  });
  it("phân hệ khác: liên kết tới đúng màn", async () => {
    await form({ "GET /vouchers/v1": view(1000, {}, owned("prodcost", "Giá thành")) }, { type: "PC", id: "v1" });
    const link = await screen.findByRole("link", { name: "Mở ở Giá thành" });
    expect(link.getAttribute("href")).toBe("#/costing/prod");
    expect(screen.queryByRole("button", { name: "Ghi sổ" })).toBeNull();
  });
});

describe("trade_001: màn hình của phân hệ", () => {
  it("mọi phân hệ giữ chứng từ ở lõi đều có đường mở, và đường đó có thật", () => {
    const rs = readFileSync("../crates/vab-store-sqlite/src/cancel.rs", "utf8");
    const owners = rs.slice(rs.indexOf("const OWNERS"), rs.indexOf("];", rs.indexOf("const OWNERS")));
    const codes = [...new Set([...owners.matchAll(/\?1[^\n]*",\n\s+"([a-z_]+)",/g)].map((m) => m[1]))].filter((m) => m !== "trade");
    expect(codes.length).toBeGreaterThan(20);
    for (const module of codes) {
      const h = ownerHash({ module, label: "", screen: "", run: false }, [{ debit: "156", credit: "331" }]);
      const [mod, tab] = (h ?? "").replace("#/", "").split("/");
      expect([module, !!SCREENS[mod]?.some((x) => x.id === tab)]).toEqual([module, true]);
    }
  });
});

const ROW = (id: string, over: Record<string, unknown> = {}) => ({ id, voucher_type: "PC", voucher_no: "PC-" + id, voucher_date: "2026-12-10", posting_date: "2026-12-10", memo: "Chi " + id, status: "draft", unposted: false, total: 1000, source: "manual", ...over });
async function list(rows: object[], routes: Record<string, unknown>) {
  const calls = mockApi({ ...BASE, "GET /view-templates": [], "GET /vouchers/grid": { rows, total: rows.length, vouchers: rows.length, counts: { draft: rows.length }, totals: { posted_receipt: 0, posted_payment: 0, posted_other: 0, unposted_receipt: 0, unposted_payment: 1000, unposted_other: 0, unposted_count: rows.length, cancelled_count: 0 } }, ...routes });
  renderApp(<><VoucherList types={["PC"]} /><AskHost /></>);
  await screen.findByText("PC-1");
  return calls;
}
describe("web_015: in hàng loạt", () => {
  it("nêu số chứng từ không đọc được, vẫn in phần còn lại", async () => {
    let html = "";
    const w = { document: { open() {}, write(s: string) { html = s; }, close() {}, readyState: "loading" }, addEventListener() {}, setTimeout() {}, focus() {}, print() {}, close: vi.fn() };
    vi.spyOn(window, "open").mockReturnValue(w as unknown as Window);
    await list([ROW("1"), ROW("2"), ROW("3")], { "GET /vouchers/1": view(1000, { id: "1", voucher_no: "PC-1" }), "GET /vouchers/2": () => { throw new TypeError("mất mạng"); }, "GET /vouchers/3": fail(404, "not_found", "Không có chứng từ") });
    for (const c of screen.getAllByRole("checkbox").filter((x) => x.closest("tbody"))) fireEvent.click(c);
    await press("In (3)");
    const msg = await screen.findByText(/Không in được 2 chứng từ/);
    expect(msg.textContent).toMatch(/PC-2/);
    expect(msg.textContent).toMatch(/PC-3/);
    expect(msg.textContent).toMatch(/Đã in 1 chứng từ/);
    expect(html).toContain("PC-1");
  });
  it("không đọc được chứng từ nào thì đóng cửa sổ in, không in trang trắng", async () => {
    const w = { document: { open() {}, write: vi.fn(), close() {}, readyState: "loading" }, addEventListener() {}, close: vi.fn() };
    vi.spyOn(window, "open").mockReturnValue(w as unknown as Window);
    await list([ROW("1")], { "GET /vouchers/1": fail(500, "internal", "Lỗi máy chủ") });
    fireEvent.click(screen.getAllByRole("checkbox").filter((x) => x.closest("tbody"))[0]);
    await press("In (1)");
    await screen.findByText(/Không in được 1 chứng từ/);
    expect(w.close).toHaveBeenCalled();
    expect(w.document.write).not.toHaveBeenCalled();
  });
});
describe("trade_001: ghi sổ từ danh sách", () => {
  it("chứng từ của phân hệ: hỏi mở màn của phân hệ, không gọi ghi sổ", async () => {
    const calls = await list([ROW("1", { unposted: true })], { "GET /vouchers/1": view(1000, { id: "1", voucher_no: "PC-1" }, { allowed_actions: [], unposted: true, owner: { module: "trade", label: "chứng từ mua bán", screen: "Mua hàng, Bán hàng", run: false } }), "GET /trade/documents/1": { kind: "sale" } });
    fireEvent.click(screen.getAllByRole("button", { name: /Thao tác/ })[0]);
    fireEvent.click(await screen.findByRole("menuitem", { name: "Ghi sổ" }));
    expect(await screen.findByRole("button", { name: "Mở ở Bán hàng" })).toBeTruthy();
    expect(find(calls, "POST /vouchers/1/actions/self_post")).toHaveLength(0);
  });
});
