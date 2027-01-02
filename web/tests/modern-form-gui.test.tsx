import { cleanup, fireEvent, screen, waitFor, act } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import type { ReactNode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AskHost } from "../src/components/Ask";
import { StockSlipDialog } from "../src/components/StockSlip";
import { TradeForm } from "../src/components/TradeForm";
import { VoucherForm } from "../src/components/VoucherForm";
import { AdjustList } from "../src/modules/Adjust";
import { setSkin, type Skin } from "../src/skin";
import { CATALOG, mockApi, renderApp } from "./helpers";

vi.setConfig({ testTimeout: 60000 });
afterEach(async () => { cleanup(); localStorage.clear(); sessionStorage.clear(); await setSkin("classic"); });

const acc = (code: string, name: string, object_kind: string | null = null, extra: object = {}) => ({ id: "a" + code, code, name, active: true, parent: null, object_kind, ...extra });
const dim = (kind: string, code: string) => ({ id: "d-" + code, kind, code, name: "Mục " + code, active: true });
const REASONS = [["NK_MUA", "receipt", "3311"], ["XK_QL", "issue", "6422"], ["CK_KHO", "transfer", ""], ["CK_DI", "transfer", ""]].map(([code, kind, a]) => ({ code, kind, name: code, account: a, default_account: a, hint: "", active: true }));
const TRADE = { voucher_id: "t1", voucher_no: "PKT1", kind: "purchase", date: "2026-12-15", partner: "NCC1", invoice_no: "", net_amount: 1, vat_amount: 0, gross_amount: 1, settlement: "credit", active: true, stock_moves: [] };
const VOUCHER = (status = "draft", type = "PC") => ({
  voucher: { id: "v1", voucher_type: type, voucher_no: `${type}001`, voucher_date: "2026-12-10", posting_date: "2026-12-10", created_at: "2026-12-10T00:00:00Z", memo: "Chi tiền điện", object_id: "o-ncc1", version: 3, status, currency: null, exchange_rate: null,
    lines: [{ memo: "Tiền điện", debit_account: "a6422", credit_account: "a1111", amount: { amount: 500000 }, debit_object: null, credit_object: null, dims: { department: "d-BP1" } }, { memo: "Trả nợ", debit_account: "a3311", credit_account: "a1111", amount: { amount: 200000 }, debit_object: "o-ncc1", credit_object: null, dims: {} }] },
  allowed_actions: ["post"], warnings: [],
});
const ROUTES = {
  ...CATALOG,
  "GET /accounts": [...CATALOG["GET /accounts"], acc("6422", "Chi phí quản lý"), acc("6427", "Chi phí dịch vụ"), acc("5111", "Doanh thu bán hàng"), acc("632", "Giá vốn"), acc("1331", "Thuế GTGT được khấu trừ"), acc("3339", "Thuế khác"), acc("151", "Hàng đi đường"), acc("1521", "Nguyên liệu"), acc("141", "Tạm ứng", "employee")],
  "GET /objects": [...CATALOG["GET /objects"], { id: "o-nv1", code: "NV1", name: "Nguyễn Văn Mẫu", kind: "employee", tax_code: "", address: "", active: true }],
  "GET /company": { foreign_enabled: true, functional_currency: "VND" },
  "GET /currencies": [{ code: "VND", name: "Đồng", minor_units: 0, active: true }, { code: "USD", name: "Đô la Mỹ", minor_units: 2, active: true }],
  "GET /exchange-rates": [{ currency: "USD", date: "2000-01-01", rate: "25000" }],
  "GET /vouchers/next-no": { voucher_no: "SO001" },
  "GET /cash-items": [{ code: "02", name: "Trả nhà cung cấp", active: true, kind: "chi" }, { code: "01", name: "Thu bán hàng", active: true, kind: "thu" }],
  "GET /dimensions": [dim("expense_item", "KM1"), dim("department", "BP1"), dim("cost_object", "SP1"), dim("project", "CT1"), dim("contract", "HD1"), dim("statistic", "TK1")],
  "GET /catalog/ext/item": [{ key: "H1", data: { conversions: "" } }],
  "GET /stock/reasons": REASONS,
  "GET /stock/on-hand": [{ item: "H1", item_name: "Bút bi", unit: "hộp", warehouse: "K1", account: "1561", qty: "50", available: "50" }],
  "GET /stock/warehouses": [...CATALOG["GET /stock/warehouses"], { code: "K3", name: "Kho ba", active: true }],
  "POST /account-pairs/check": [],
  "GET /vouchers/v1": VOUCHER(), "POST /vouchers": VOUCHER(), "POST /vouchers/save-and-post": VOUCHER("posted"), "PUT /vouchers/v1": VOUCHER(), "PUT /vouchers/v1/cash-item": {}, "GET /vouchers/v1/cash-item": { item: "" }, "POST /vouchers/v1/actions/post": VOUCHER("posted"),
  "POST /trade/purchases": TRADE, "POST /trade/sales": TRADE, "GET /trade/documents/t1": TRADE, "PUT /trade/documents/t1": TRADE,
  "GET /trade/adjustments": [], "POST /trade/adjustments": { voucher_id: "v9" },
  "POST /stock/docs": { id: 7, doc_no: "NK1", kind: "receipt", status: "posted" }, "PUT /stock/docs/7": { id: 7, doc_no: "NK1", kind: "receipt", status: "posted" },
};

type Ctl = HTMLInputElement | HTMLSelectElement;
const SAME: Record<string, string> = { "Tờ khai hải quan": "Ngày tờ khai", "Mã NCC": "Nhà cung cấp", "Lệnh SX, đối tượng THCP": "Lệnh sản xuất", "Công trình, vụ việc": "Công trình" };
const norm = (t: string) => { const x = t.replace(/\(\*\)|\*/g, "").replace(/\s+/g, " ").trim(); return SAME[x] ?? x; };
function nameOf(el: Element): string {
  const own = el.getAttribute("aria-label");
  if (own) return norm(own);
  const td = el.closest("td");
  if (td) {
    const tr = td.parentElement!, rows = [...tr.parentElement!.children].filter((r) => r.querySelector("input, select"));
    return `${norm(td.closest("table")!.querySelectorAll("thead th")[[...tr.children].indexOf(td)]?.textContent ?? "?")} [${rows.indexOf(tr) + 1}]`;
  }
  const wrap = el.closest("label, span.chk");
  if (wrap) return norm([...wrap.childNodes].filter((n) => n.nodeType === 3).map((n) => n.textContent).join(" "));
  for (let x: Element | null = el; x && !x.matches(".vform, .modal, .form2, .form4"); x = x.parentElement) for (let p = x.previousElementSibling; p; p = p.previousElementSibling) if (p.tagName === "LABEL") return norm(p.textContent ?? "");
  return "?";
}
const root = () => document.querySelector<HTMLElement>(".vform, .modal")!;
function fields(): Map<string, Ctl> {
  const m = new Map<string, Ctl>();
  for (const el of root().querySelectorAll<Ctl>("input, select")) {
    if (el.disabled || (el as HTMLInputElement).readOnly || el.tabIndex < 0 || el.type === "radio" || el.classList.contains("datepick")) continue;
    const n = nameOf(el);
    if (/^(Thanh toán|Hóa đơn|Chưa thu tiền.*|In phiếu sau khi cất)$/.test(n)) continue;
    m.set(m.has(n) ? `${n} (2)` : n, el);
  }
  return m;
}

const TEXT: [RegExp, string][] = [
  [/^Mẫu số/, "1"], [/^Ký hiệu/, "C26TAA"], [/^Số hóa đơn/, "0000123"], [/^Số (chứng từ|phiếu)$/, "TAY001"], [/^Số HĐ/, "77"], [/Hạn dùng/, "31/12/2027"], [/^Tỷ giá( HQ| hải quan)?$|^Loại tiền, tỷ giá$/, "25.100"], [/^% (thuế )?NK/, "10"], [/Nguyên tệ/, "120,5"],
  [/Số lượng/, "3"], [/Đơn giá/, "350000"], [/Thành tiền|Số tiền/, "1000000"], [/Chiết khấu/, "20000"], [/^Tiền thuế/, "81000"], [/Tiền GTGT NK/, "99000"], [/^Quy đổi/, "3100000"], [/Giá vốn/, "250000"], [/Thuế /, "15000"],
];
const settle = () => act(async () => { await new Promise((r) => setTimeout(r, 5)); });
type Step = { n: string; v: string };
async function put(el: Ctl, n: string, want?: string): Promise<string> {
  if (el.tagName === "SELECT") {
    const o = [...(el as HTMLSelectElement).options].map((x) => x.value), v = want ?? o[o.length - 1];
    fireEvent.change(el, { target: { value: v } }); await settle();
    return v;
  }
  const inp = el as HTMLInputElement;
  if (inp.type === "checkbox") { if (String(inp.checked) !== (want ?? "true")) fireEvent.click(inp); await settle(); return want ?? "true"; }
  if (inp.closest(".picker")) {
    fireEvent.focus(inp); fireEvent.click(inp);
    if (want === undefined) want = inp.closest(".picker")!.querySelector(".picklist .pcode")?.textContent?.trim() ?? "";
    if (want && inp.value === want) { fireEvent.keyDown(inp, { key: "Escape" }); fireEvent.blur(inp); await settle(); return want; }
    fireEvent.change(inp, { target: { value: want } }); fireEvent.keyDown(inp, { key: "Enter" }); fireEvent.blur(inp); await settle();
    return want;
  }
  const v = want ?? (inp.closest(".dateinput") && !/Hạn dùng/.test(n) ? "15/12/2026" : TEXT.find(([r]) => r.test(n))?.[1] ?? `Chữ ${n}`.slice(0, inp.maxLength > 0 ? inp.maxLength : 60));
  fireEvent.focus(inp); fireEvent.change(inp, { target: { value: v } }); fireEvent.blur(inp); await settle();
  return v;
}

interface Case { ui: () => ReactNode; ready: string;  set?: Record<string, string | null>;  first?: () => Promise<void>; tab?: string;  last?: [string, string][]; press: RegExp; routes?: object }
const go = async (c: Case, skin: Skin, steps?: Step[]) => {
  localStorage.clear();
  await setSkin(skin);
  localStorage.setItem("vab.trade.cols", "1");
  const calls = mockApi({ ...ROUTES, ...c.routes });
  renderApp(<>{c.ui()}<AskHost /></>);
  if (c.ready) await screen.findByLabelText(c.ready);
  await act(async () => { await new Promise((r) => setTimeout(r, 60)); });
  await c.first?.();
  await settle();
  const done: Step[] = [];
  if (steps) {
    for (const s of steps) {
      if (s.n === "\u0000tab") { fireEvent.click([...root().querySelectorAll("button")].find((b) => b.textContent?.startsWith(s.v))!); await settle(); continue; }
      const el = fields().get(s.n);
      if (!el) throw new Error(`VAB Modern thiếu ô: ${s.n}`);
      await put(el, s.n, s.v);
    }
  } else {
    const seen = new Set<string>();
    const fill = async () => {
      for (let more = true; more;) {
        more = false;
        for (const n of fields().keys()) {
          if (seen.has(n)) continue;
          seen.add(n);
          const want = c.set && n in c.set ? c.set[n] : undefined;
          if (want === null) continue;
          const el = fields().get(n);
          if (el) { done.push({ n, v: await put(el, n, want) }); more = true; }
        }
      }
    };
    await fill();
    if (c.tab) { done.push({ n: "\u0000tab", v: c.tab }); fireEvent.click([...root().querySelectorAll("button")].find((b) => b.textContent?.startsWith(c.tab!))!); await settle(); await fill(); }
    for (const [n, v] of c.last ?? []) done.push({ n, v: await put(fields().get(n)!, n, v) });
  }
  const names = [...fields().keys()].sort();
  const b = await waitFor(() => { const x = [...root().querySelectorAll("button")].find((y) => c.press.test(y.textContent ?? "")); expect(x).toBeTruthy(); return x!; });
  await userEvent.setup().click(b);
  const sent = () => calls.filter((x) => /^(POST|PUT) \/(vouchers|trade|stock)/.test(x.key) && x.body && !x.key.includes("/actions/")).map((x) => ({ key: x.key, body: x.body }));
  await waitFor(() => { if (!sent().length) throw new Error(`${skin} chưa gửi: ${document.querySelector(".alert.err, .m-sr")?.textContent}`); }, { timeout: 10000 });
  await settle();
  const out = sent();
  cleanup(); sessionStorage.clear();
  return { names, sent: out, steps: done };
};

async function same(c: Case) {
  const a = await go(c, "classic");
  const b = await go(c, "modern", a.steps);
  expect(b.names).toEqual(a.names);
  expect(b.sent).toEqual(a.sent);
  return a;
}
const click = async (t: string | RegExp) => { fireEvent.click((await screen.findAllByRole("button", { name: t, hidden: true }))[0]); };
const change = async (label: string, v: string) => { fireEvent.change(await screen.findByLabelText(label), { target: { value: v } }); await settle(); };
const VND = { "Loại tiền": "" };

describe("phiếu thu, phiếu chi, báo có, báo nợ, chứng từ nghiệp vụ khác", () => {
  for (const type of ["PT", "PC", "BC", "BN", "PKT"]) {
    it(`${type}: hai dòng, đồng Việt Nam, đủ chiều phân tích; cất và ghi sổ`, async () => {
      const r = await same({ ui: () => <VoucherForm target={{ type }} />, ready: "Mã số thuế", set: { ...VND, "Dòng 1, TK Nợ": type === "PT" ? "1111" : type === "BC" ? "1121" : "3311", "Dòng 1, TK Có": "131", "Dòng 2, TK Nợ": "6422", "Dòng 2, TK Có": type === "PKT" ? "3311" : "1111" }, first: () => click(/Thêm dòng/), press: /^Cất và ghi sổ/ });
      expect(r.sent[0].body.lines).toHaveLength(2);
      expect(r.sent[0].body.voucher_no).toBe("TAY001");
      expect(Object.values(r.sent[0].body.lines[0].dims).every(Boolean)).toBe(true);
    });
  }
  it("PC ngoại tệ: tỷ giá gõ tay, lý do, số quy đổi gõ tay; cất nháp kèm mục thu chi", async () => {
    const r = await same({ ui: () => <VoucherForm target={{ type: "PC" }} />, ready: "Mã số thuế", first: async () => { await screen.findAllByRole("option", { name: "USD" }); await change("Loại tiền", "USD"); }, set: { "Dòng 1, TK Nợ": "3311", "Dòng 1, TK Có": "1111", "Mục thu chi": "02" }, press: /^Cất$/ });
    expect(r.sent[0].body).toMatchObject({ currency: "USD", exchange_rate: "25100", lines: [{ original: 12050, amount: 3100000 }] });
    expect(r.sent[0].body.cash_item).toBe("02");
    expect(r.sent.map((x) => x.key)).toEqual(["POST /vouchers"]);
  });
  it("sửa phiếu chi nháp: gửi kèm phiên bản, giữ dòng không đổi", async () => {
    const r = await same({ ui: () => <VoucherForm target={{ type: "PC", id: "v1" }} />, ready: "Mã số thuế", first: async () => { await click("Sửa"); await screen.findByLabelText("Dòng 1, TK Nợ"); },
      set: { ...VND, "Số chứng từ": null, "Dòng 1, TK Nợ": null, "Dòng 1, TK Có": null, "Dòng 2, TK Nợ": null, "Dòng 2, TK Có": null, "Số tiền dòng 2": null, "Mục thu chi": null }, press: /^Cất$/ });
    expect(r.sent[0].key).toBe("PUT /vouchers/v1");
    expect(r.sent[0].body.version).toBe(3);
    expect(r.sent[0].body.lines[1].amount).toBe(200000);
  });
});

const L1 = { "Dòng 1, Mã hàng": "H1", "Dòng 1, Kho": "K1" };
describe("chứng từ mua, bán", () => {
  it("mua trong nước nhập kho: hóa đơn, chiết khấu, thuế sửa tay, chi phí mua hàng, số lô, thống kê", async () => {
    const r = await same({ ui: () => <TradeForm target={{ kind: "purchase" }} />, ready: "Loại chứng từ", first: async () => { await click(/Thêm người giao/); await click(/Thêm chi phí/); await click(/Thêm dòng/); }, tab: "Hạch toán",
      set: { ...VND, ...L1, "Loại chứng từ": null, "Hình thức hóa đơn": null, "TK công nợ": null, "Dòng 1, TK Có": null, "Dòng 2, TK Có": null, "Dòng 1, TK Nợ": null, "Dòng 2, Mã hàng": null, "Dòng 2, Kho": null, "Dòng 2, TK Nợ": "6427", "Cách ghi dòng 1": null, "Dòng 1, không khấu trừ thuế": null, "Dòng 2, thuế không khấu trừ": null, "Dòng 1, thuế không khấu trừ": null, "Chi phí mua hàng, TK Có": "3311", "Dòng 2, TK chi phí hạch toán": null, "Dòng 1, TK kho": "1521", "Dòng 1, TK thuế đầu vào": "1331", "Dòng 2, TK thuế đầu vào": null }, last: [["Tiền thuế [1]", "81000"]], press: /^Cất và ghi sổ/ });
    const b = r.sent[0].body;
    expect(b).toMatchObject({ doc_type: "domestic_stock", partner: "NCC1", buyer: "NV1", invoice: { series: "C26TAA", number: "0000123" }, vat_reason: expect.stringContaining("Chữ"), costs: [{ invoice: { number: "77" } }] });
    expect(b.lines).toHaveLength(2);
    expect(b.lines[0]).toMatchObject({ item: "H1", warehouse: "K1", discount: 20000, vat_amount: 81000, lot_no: expect.stringContaining("Chữ"), expiry: "2027-12-31", stock_account: "1521" });
  });
  it("mua hàng nhập khẩu, ngoại tệ: tờ khai, các loại thuế, phí trước thông quan", async () => {
    const r = await same({ ui: () => <TradeForm target={{ kind: "purchase" }} />, ready: "Loại chứng từ", first: async () => { await screen.findAllByRole("option", { name: "USD" }); await change("Loại chứng từ", "import_stock"); await change("Loại tiền", "USD"); await click(/Thêm phí trước thông quan/); },
      set: { ...L1, "Loại chứng từ": null, "TK công nợ": null, "Dòng 1, TK Có": null, "Dòng 1, TK Nợ": null, "Cách ghi dòng 1": null, "Dòng 1, TK thuế CBPG": "3339", "Loại tiền phí 1": null, "Dòng 1, Số lô": null }, press: /^Cất và ghi sổ/ });
    expect(r.sent[0].body).toMatchObject({ doc_type: "import_stock", currency: "USD", customs: { number: expect.stringContaining("Chữ") }, customs_rate: "25100", pre_costs: [{ partner: "NCC1" }], lines: [{ antidumping_account: "3339", import_vat_code: "8", original: 12050 }] });
    expect(r.sent[0].body.lines[0].import_duty).toBeGreaterThan(0);
  });
  for (const t of ["domestic_direct", "service", "import_direct"]) {
    it(`mua loại ${t}, trả ngay bằng tiền gửi`, async () => {
      const r = await same({ ui: () => <TradeForm target={{ kind: "purchase" }} />, ready: "Loại chứng từ", first: async () => { await change("Loại chứng từ", t); await change("Thanh toán", "unc"); },
        set: { ...VND, "Loại chứng từ": null, "Hình thức hóa đơn": null, "Là chi phí mua hàng": null, "TK tiền": "1121", "Dòng 1, Mã hàng": t === "service" ? null as never : "H1", "Dòng 1, Kho": null, "Dòng 1, TK Nợ": "6427", "Dòng 1, TK Có": null, "Dòng 1, TK thuế CBPG": "3339" }, press: /^Cất và ghi sổ/ });
      expect(r.sent[0].body).toMatchObject({ doc_type: t, settlement: "bank", payment_method: "unc", lines: [{ account: "6427" }] });
    });
  }
  it("bán hàng kèm hóa đơn, thu tiền mặt, TK giá vốn, TK kho xuất, số lô", async () => {
    const cash = async () => { const r = document.querySelectorAll<HTMLInputElement>('input[name="settle"]')[1]; if (r) fireEvent.click(r); else await change("Thanh toán", "cash"); await settle(); };
    const r = await same({ ui: () => <TradeForm target={{ kind: "sale" }} />, ready: "Mẫu số hóa đơn", first: cash, tab: "Hạch toán", set: { ...VND, ...L1, "Lập kèm hóa đơn": null, "Dòng 1, TK doanh thu": "5111", "Dòng 1, TK kho xuất": "1521", "Dòng 1, TK kho xuất (2)": "1521", "Số lô dòng 1": null, "Dòng 1, TK giá vốn": "6427" }, press: /^Cất và ghi sổ/ });
    expect(r.sent[0]).toMatchObject({ key: "POST /trade/sales", body: { settlement: "cash", invoice: { number: "0000123" }, lines: [{ account: "5111", stock_account: "1521", cogs_account: "6427" }] } });
  });
  it("sửa chứng từ mua đã ghi: PUT đúng nội dung cũ kèm phần đổi", async () => {
    const input = { date: "2026-12-10", partner: "NCC1", settlement: "credit", memo: "Mua bút", doc_type: "domestic_stock", invoice_mode: "with", invoice: { form_no: "1", series: "C26TBB", number: "5", date: "2026-12-10", kind: "" }, lines: [{ item: "H1", warehouse: "K1", qty: "2", unit: "hộp", unit_price: "50000", mode: "stock", account: null, amount: 100000, vat_code: "10", vat_amount: null, description: "Bút", dims: {} }] };
    const keep = Object.fromEntries(["Loại chứng từ", "Hình thức hóa đơn", "TK công nợ", "Nhà cung cấp", "Mẫu số hóa đơn", "Ký hiệu hóa đơn", "Số hóa đơn", "Số chứng từ", "Dòng 1, Mã hàng", "Dòng 1, Kho", "Dòng 1, TK Nợ", "Dòng 1, TK Có", "Cách ghi dòng 1", "Dòng 1, không khấu trừ thuế"].map((n) => [n, null]));
    const r = await same({ ui: () => <TradeForm target={{ kind: "purchase", id: "t1" }} />, ready: "Mã số thuế", routes: { "GET /trade/documents/t1/input": input, "GET /vouchers/t1": { ...VOUCHER("posted"), voucher: { ...VOUCHER("posted").voucher, id: "t1", version: 4 } } }, first: async () => { await click("Sửa"); await screen.findByLabelText("Mẫu số hóa đơn"); }, set: { ...VND, ...keep }, press: /^Cất và ghi sổ/ });
    expect(r.sent[0]).toMatchObject({ key: "PUT /trade/documents/t1", body: { invoice: { series: "C26TBB", number: "5" } } });
  });
});

describe("trả lại, giảm giá", () => {
  for (const [side, kind, name] of [["sale", 0, "sale_return"], ["sale", 1, "sale_discount"], ["purchase", 0, "purchase_return"], ["purchase", 1, "purchase_discount"]] as const) {
    it(name, async () => {
      const r = await same({ ui: () => <AdjustList side={side} />, ready: "", first: async () => { await click(/Trả lại, giảm giá hàng/); await screen.findByLabelText("Số tiền dòng 1"); fireEvent.click(document.querySelectorAll<HTMLInputElement>('input[name="adjkind"]')[kind]); await settle(); }, tab: name === "sale_discount" ? undefined : "Hạch toán",
        set: { "Mặt hàng [1]": "H1", "Kho [1]": "K1", "TK thanh toán": null, "TK dòng 1": side === "sale" ? "521" : null, "Dòng 1, TK kho nhận": "1521", "Dòng 1, TK giá vốn": "632" }, press: /^Cất và ghi sổ/ });
      expect(r.sent[0]).toMatchObject({ key: "POST /trade/adjustments", body: { kind: name, original_invoice: { number: "0000123" }, invoice: { number: "0000123" } } });
      if (name !== "sale_discount") expect(r.sent[0].body.lines[0].item).toBe("H1");
    });
  }
});

describe("phiếu kho", () => {
  const S1 = { "Mã hàng dòng 1": "H1", "Mã hàng dòng 2": null, "Mã hàng dòng 3": null };
  const only = (r: string) => Object.fromEntries([2, 3].flatMap((n) => ["Mã hàng dòng", "Diễn giải dòng", "Số lượng dòng", "Đơn giá dòng", "Thành tiền dòng", "TK Có dòng", "TK Nợ dòng", "TK kho dòng", "Bộ phận dòng", "Khoản mục dòng", "Số lô dòng", "Hạn dùng dòng"].map((x) => [`${x} ${n}`, null])).concat([["Loại nghiệp vụ", r]]));
  it("nhập kho: cất nháp", async () => {
    const r = await same({ ui: () => <StockSlipDialog kind="receipt" onClose={() => {}} />, ready: "Loại nghiệp vụ", set: { ...S1, ...only("NK_MUA"), "Đối tượng": "NCC1", "TK kho dòng 1": "1521", "TK Có dòng 1": "3311", Kho: "K2" }, press: /^Cất( nháp)?$/ });
    expect(r.sent[0].body).toMatchObject({ post: false, warehouse: "K2", object_code: "NCC1", doc_no: "TAY001", ref_date: "2026-12-15", lines: [{ item: "H1", inventory_account: "1521", expiry: "2027-12-31" }] });
  });
  it("xuất kho: lệnh sản xuất, công trình, chiều của dòng; cất và ghi sổ", async () => {
    const r = await same({ ui: () => <StockSlipDialog kind="issue" onClose={() => {}} />, ready: "Loại nghiệp vụ", set: { ...S1, ...only("XK_QL"), Kho: "K1", "Đối tượng": "NV1", "TK Nợ dòng 1": "6427", "TK kho dòng 1": "1521" }, press: /^Cất và ghi sổ/ });
    expect(r.sent[0].body).toMatchObject({ post: true, dims: { cost_object: "d-SP1", project: "d-CT1" }, lines: [{ dims: { department: "d-BP1", expense_item: "d-KM1" } }] });
  });
  it("chuyển kho một bước và hai bước", async () => {
    const one = await same({ ui: () => <StockSlipDialog kind="transfer" onClose={() => {}} />, ready: "Loại nghiệp vụ", set: { ...S1, ...only("CK_KHO"), Kho: "K1", "Kho nhận": "K2", "Đối tượng": "NV1", "TK kho nhận": "1521" }, press: /^Cất và ghi sổ/ });
    expect(one.sent[0].body).toMatchObject({ warehouse: "K1", to_warehouse: "K2", final_warehouse: null });
    const two = await same({ ui: () => <StockSlipDialog kind="transfer" onClose={() => {}} />, ready: "Loại nghiệp vụ", first: () => change("Loại nghiệp vụ", "CK_DI"), set: { ...S1, ...only("CK_DI"), Kho: "K1", "Kho trung chuyển": "K2", "Kho nhận cuối": "K3", "Đối tượng": "NV1" }, press: /^Cất và ghi sổ/ });
    expect(two.sent[0].body).toMatchObject({ to_warehouse: "K2", final_warehouse: "K3" });
  });
  it("sửa phiếu nhập đã ghi sổ: PUT kèm phiên bản, không còn nút Cất riêng", async () => {
    const input = { kind: "receipt", reason: "NK_MUA", doc_no: "NK9", date: "2026-12-05", warehouse: "K1", account: "3311", object_code: "NCC1", person: "Anh Ba", memo: "Nhập bút", dims: {}, post: true, lines: [{ item: "H1", qty: "10", amount: 500000, inventory_account: "1561" }] };
    const source = { id: 7, key: "d7", kind: "receipt", doc_no: "NK9", status: "posted", version: 5, input, sources: [] };
    const r = await same({ ui: () => <StockSlipDialog kind="receipt" source={source as never} edit onClose={() => {}} />, ready: "Loại nghiệp vụ", set: { "Loại nghiệp vụ": null, Kho: null, "Mã hàng dòng 1": null, "TK Có dòng 1": null, "TK kho dòng 1": null, "Đối tượng": null, "TK Có (đối ứng)": null }, press: /^Cất và ghi sổ/ });
    expect(r.sent[0]).toMatchObject({ key: "PUT /stock/docs/7", body: { version: 5, post: true } });
  });
});
