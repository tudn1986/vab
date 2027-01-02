import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it } from "vitest";
import { TradeForm } from "../src/components/TradeForm";
import { Picker } from "../src/components/Picker";
import { accountPick } from "../src/accpick";
import { api } from "../src/api";
import { CATALOG, find, mockApi, renderApp, formErr, PARTNER } from "./helpers";

afterEach(cleanup);
const A = (code: string, name: string) => ({ id: "a" + code, code, name, active: true, parent: null, object_kind: null });
const ACC = [...CATALOG["GET /accounts"], A("6427", "Chi phí dịch vụ mua ngoài"), A("335", "Chi phí phải trả"), A("511", "Doanh thu"), A("3387", "Doanh thu chờ phân bổ"), A("3388", "Phải trả, phải nộp khác")];
const LINE = { description: "Phí kiểm toán", item: null, warehouse: null, qty: null, unit: null, unit_price: null, amount: 25000000, vat_code: "8", vat_amount: 2000000, mode: "direct", account: "6427", dims: {} };
const input = (acc: string) => ({ date: "2026-03-30", partner: "NCC1", settlement: "credit", memo: "Mua dịch vụ", costs: [], customs: null, invoice: { form_no: "1", series: "C26TAS", number: "127", date: "2026-03-30" }, lines: [{ ...LINE, account: acc }] });
const view = (kind = "purchase") => ({ voucher_id: "v1", voucher_no: "PKT2603-011", kind, date: "2026-03-30", partner: kind === "purchase" ? "NCC1" : "KH1", invoice_no: "127", net_amount: 25000000, vat_amount: 2000000, gross_amount: 27000000, settlement: "credit", stock_moves: [], active: true });
const routes = (acc: string, def?: object) => ({ ...CATALOG, "GET /accounts": ACC, "GET /trade/documents/v1": view(), "GET /trade/documents/v1/input": input(acc), "PUT /trade/documents/v1": view(),
  "GET /vouchers/v1": { voucher: { memo: "Mua dịch vụ", version: 1, lines: [] }, allowed_actions: [] }, ...(def ? { "GET /settings/default-accounts": { value: JSON.stringify(def) }, "GET /settings/app/default_accounts": { value: JSON.stringify(def) } } : {}) });
const tkCell = () => screen.queryByLabelText(/^Dòng 1, TK (Nợ|doanh thu)$/) as HTMLInputElement;
const puts = (calls: ReturnType<typeof mockApi>) => find(calls, "PUT /trade/documents/v1");
const errText = () => formErr()?.textContent ?? "";
async function open(acc: string, def?: object) {
  const calls = mockApi(routes(acc, def));
  renderApp(<TradeForm target={{ kind: "purchase", id: "v1" } as any} />);
  const u = userEvent.setup();
  await u.click(await screen.findByRole("button", { name: "Sửa" }));
  await waitFor(() => expect(tkCell()).toBeTruthy());
  await new Promise((r) => setTimeout(r, 50));
  return { calls, u };
}
const settle = () => new Promise((r) => setTimeout(r, 80));

describe("Ô TK của chứng từ mua, bán (lỗi TK 335, 22/12/2026)", () => {
  it("gõ 335 rồi Tab, bấm Cất và ghi sổ: bút toán Nợ 335, thuế và nhà cung cấp không đổi", async () => {
    const { calls, u } = await open("6427");
    const c = tkCell(); await u.click(c); await u.clear(c); await u.type(c, "335"); await u.tab();
    await u.click(screen.getByRole("button", { name: "Cất và ghi sổ" }));
    await waitFor(() => expect(puts(calls)).toHaveLength(1));
    const b = puts(calls)[0].body;
    expect(b.lines[0].account).toBe("335");
    expect(b.lines[0].vat_amount ?? b.lines[0].vat_code).toBeTruthy();
    expect(b.partner).toBe("NCC1");
    expect(b.settlement).toBe("credit");
  });
  it("gõ 335 rồi bấm ngay Ctrl+Enter (chưa rời ô): ghi 335, không ghi TK cũ 6427", async () => {
    const { calls, u } = await open("6427");
    const c = tkCell(); await u.click(c); await u.clear(c); await u.type(c, "335");
    await u.keyboard("{Control>}{Enter}{/Control}");
    await waitFor(() => expect(puts(calls)).toHaveLength(1));
    expect(puts(calls)[0].body.lines[0].account).toBe("335");
  });
  it("chọn 335 bằng chuột trong danh sách: ghi 335", async () => {
    const { calls, u } = await open("6427");
    const c = tkCell(); await u.click(c); await u.clear(c); await u.type(c, "335");
    const row = Array.from(document.querySelectorAll<HTMLElement>(".pickrow")).find((r) => r.querySelector(".pcode")?.textContent === "335")!;
    fireEvent.mouseDown(row);
    await u.click(screen.getByRole("button", { name: "Cất và ghi sổ" }));
    await waitFor(() => expect(puts(calls)).toHaveLength(1));
    expect(puts(calls)[0].body.lines[0].account).toBe("335");
  });
  it("đã khai TK ngầm định 6427: TK đã gõ 335 không bị thay", async () => {
    const { calls, u } = await open("6427", { purchase_service: "6427" });
    const c = tkCell(); await u.click(c); await u.clear(c); await u.type(c, "335"); await u.tab();
    await u.click(screen.getByRole("button", { name: "Cất và ghi sổ" }));
    await waitFor(() => expect(puts(calls)).toHaveLength(1));
    expect(puts(calls)[0].body.lines[0].account).toBe("335");
  });
  it("gõ mã không có 33599: không cất, báo dòng 1, cột TK, mã; con trỏ ở ô TK, viền đỏ", async () => {
    const { calls, u } = await open("6427", { purchase_service: "6427" });
    const c = tkCell(); await u.click(c); await u.clear(c); await u.type(c, "33599"); await u.tab();
    await u.click(screen.getByRole("button", { name: "Cất và ghi sổ" }));
    await waitFor(() => expect(errText()).toContain("33599"));
    expect(errText()).toContain("Dòng 1");
    expect(errText()).toContain("TK Nợ");
    await waitFor(() => expect(document.activeElement).toBe(tkCell()));
    expect(tkCell().className).toContain("invalid");
    expect(tkCell().value).toBe("33599");
    await settle();
    expect(puts(calls)).toHaveLength(0);
  });
  it("gõ 33599 rồi bấm ngay Ctrl+Enter: không cất, không ghi TK cũ", async () => {
    const { calls, u } = await open("6427");
    const c = tkCell(); await u.click(c); await u.clear(c); await u.type(c, "33599");
    await u.keyboard("{Control>}{Enter}{/Control}");
    await waitFor(() => expect(errText()).toContain("33599"));
    await settle();
    expect(puts(calls)).toHaveLength(0);
  });
  it("mở chứng từ đang ghi 335, đi qua ô TK rồi cất: TK không đổi", async () => {
    const { calls, u } = await open("335");
    expect(tkCell().value).toBe("335");
    await u.click(tkCell()); await u.tab();
    await u.click(screen.getByRole("button", { name: "Cất và ghi sổ" }));
    await waitFor(() => expect(puts(calls)).toHaveLength(1));
    expect(puts(calls)[0].body.lines[0].account).toBe("335");
  });
  it("TK ngoài nhóm gợi ý (3388) chọn thẳng được, ghi đúng 3388", async () => {
    const { calls, u } = await open("6427");
    const c = tkCell(); await u.click(c); await u.clear(c); await u.type(c, "3388");
    expect(document.querySelector(".pickrow.hi .phint")?.textContent).toBe("ngoài nhóm gợi ý");
    await u.tab();
    await u.click(screen.getByRole("button", { name: "Cất và ghi sổ" }));
    await waitFor(() => expect(puts(calls)).toHaveLength(1));
    expect(puts(calls)[0].body.lines[0].account).toBe("3388");
  });
  it("TK đang lưu đã ngừng dùng (3399): vẫn hiện, đi qua ô không bị xóa, lõi không nhận thì báo rõ, không ghi TK khác", async () => {
    const { calls, u } = await open("3399", { purchase_service: "6427" });
    expect(tkCell().value).toBe("3399");
    await u.click(tkCell()); await u.tab();
    expect(tkCell().value).toBe("3399");
    await u.click(screen.getByRole("button", { name: "Cất và ghi sổ" }));
    await waitFor(() => expect(errText()).toContain("3399"));
    await settle();
    expect(puts(calls)).toHaveLength(0);
  });
  it("bán hàng, gõ TK doanh thu 3387: gửi 3387, không để lõi tự ghi 511", async () => {
    const calls = mockApi({ ...CATALOG, "GET /accounts": ACC, "POST /trade/sales": view("sale"), "GET /trade/documents/v1": view("sale") });
    renderApp(<TradeForm target={{ kind: "sale" } as any} />);
    const u = userEvent.setup();
    await waitFor(() => expect(document.querySelectorAll('[data-tab="money"] select option').length).toBeGreaterThan(1));
    const kh = document.querySelector<HTMLInputElement>(PARTNER)!;
    await u.click(kh); await u.type(kh, "KH1{Enter}");
    fireEvent.click(screen.getByText(/Lập kèm hóa đơn/).querySelector("input")!);
    fireEvent.change(screen.getByLabelText("Thành tiền dòng 1"), { target: { value: "1000000" } });
    const c = tkCell(); await u.click(c); await u.type(c, "3387"); await u.tab();
    expect(tkCell().value).toBe("3387");
    await u.click(screen.getByRole("button", { name: "Cất và ghi sổ" }));
    await waitFor(() => expect(find(calls, "POST /trade/sales")).toHaveLength(1));
    expect(find(calls, "POST /trade/sales")[0].body.lines[0].account).toBe("3387");
  });
  it("tab Thống kê: gõ sai rồi chuyển tab vẫn giữ lỗi, không cất, mở lại tab Thống kê", async () => {
    const { calls, u } = await open("6427");
    await u.click(screen.getByText("Thống kê"));
    const stats = document.querySelector<HTMLElement>('[data-tab="stats"]')!;
    const d = stats.querySelector<HTMLInputElement>("tbody .picker input")!;
    await u.click(d); await u.type(d, "XYZ9"); await u.tab();
    await u.click(screen.getByText("Hàng tiền"));
    expect(stats.style.display).toBe("none");
    await u.click(screen.getByRole("button", { name: "Cất và ghi sổ" }));
    await waitFor(() => expect(errText()).toContain("XYZ9"));
    expect(errText()).toContain("Dòng 1");
    await waitFor(() => expect(stats.style.display).not.toBe("none"));
    await settle();
    expect(puts(calls)).toHaveLength(0);
  });
});

describe("Danh sách TK và lưới an toàn", () => {
  it("TK gợi ý đứng đầu, TK tiền, công nợ, thuế đứng cuối có ghi chú cảnh báo", () => {
    const acc = ["1111", "1121", "131", "1331", "331", "33311", "911", "6427", "3388", "335", "156", "4111"].map((c) => ({ code: c, name: "TK " + c }));
    const p = accountPick(acc, /^(15|2|335|6|8)/);
    expect(p.map((x) => x.code)).toEqual(["6427", "335", "156", "3388", "4111", "1111", "1121", "131", "1331", "331", "33311", "911"]);
    expect(p.find((x) => x.code === "3388")?.hint).toBe("ngoài nhóm gợi ý");
    expect(p.find((x) => x.code === "335")?.hint).toBeUndefined();
    expect(p.find((x) => x.code === "331")?.hint).toBe("ít dùng, có cảnh báo");
  });
  it("còn ô chọn đang giữ mã sai: lớp gọi lõi không gửi yêu cầu ghi, vẫn cho đọc", async () => {
    const calls = mockApi({ "PUT /x": {}, "GET /y": [] });
    render(<Picker label="Ô thử" items={[{ value: "A", code: "A", name: "Một" }]} value="" onChange={() => undefined} />);
    const u = userEvent.setup();
    const c = document.querySelector<HTMLInputElement>(".picker input")!;
    await u.click(c); await u.type(c, "ZZ"); await u.tab();
    await expect(api.put("/x", {})).rejects.toThrow(/Ô thử: mã "ZZ"/);
    expect(find(calls, "PUT /x")).toHaveLength(0);
    await expect(api.get("/y")).resolves.toEqual([]);
    cleanup();
    await expect(api.put("/x", {})).resolves.toEqual({});
  });
});
